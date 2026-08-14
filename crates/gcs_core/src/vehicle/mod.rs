//! Vehicle session: link lifecycle and orchestration facade.
//!
//! Domain logic lives in sibling modules (`state`, `params`, `mission`, `commands`, `mavftp`).
//! This module owns the MAVLink connection. Ops live in `flight`, `params_ops`,
//! `mission_ops`, and `ftp_ops` (protocol lock held for the duration of each exchange).

mod flight;
mod ftp_ops;
mod mission_ops;
mod params_ops;

use crate::commands;
use crate::mavlog::{LogDir, MavLogger};
use crate::messages::{connect, gcs_header, gcs_heartbeat, summarize_message};
use crate::mission::Mission;
use crate::params::{self, ParamStore};
use crate::state::VehicleState;
use crate::GcsError;
use mavlink::dialects::ardupilotmega::{MavCmd, MavMessage, MavResult};
use mavlink::error::MessageReadError;
use mavlink::{Connection, MavConnection, MavHeader};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Default wait for COMMAND_ACK after flight commands.
pub const COMMAND_ACK_TIMEOUT: Duration = Duration::from_secs(5);

/// Live MAVLink session with one ArduPilot vehicle.
pub struct Vehicle {
    pub(crate) conn: Arc<Connection<MavMessage>>,
    pub(crate) state: Arc<Mutex<VehicleState>>,
    pub(crate) params: Arc<Mutex<ParamStore>>,
    pub(crate) mission: Arc<Mutex<Mission>>,
    seq: AtomicU8,
    stop_hb: Arc<AtomicBool>,
    _hb_thread: Option<JoinHandle<()>>,
    streams_requested: AtomicBool,
    connection: String,
    /// Held for the duration of a protocol exchange (mission/params/FTP) so the UI
    /// poll thread does not steal those replies.
    protocol: Mutex<()>,
    loggers: Mutex<Vec<Arc<dyn MavLogger>>>,
}

impl Vehicle {
    /// Connect and start periodic GCS heartbeats.
    pub fn connect(connection: &str) -> Result<Self, GcsError> {
        let conn = Arc::new(connect(connection)?);
        let state = Arc::new(Mutex::new(VehicleState::default()));
        let params = Arc::new(Mutex::new(ParamStore::default()));
        let mission = Arc::new(Mutex::new(Mission::empty()));
        let stop_hb = Arc::new(AtomicBool::new(false));

        let hb_thread = {
            let conn = Arc::clone(&conn);
            let stop_hb = Arc::clone(&stop_hb);
            let seq = AtomicU8::new(0);
            thread::spawn(move || {
                while !stop_hb.load(Ordering::Relaxed) {
                    let s = seq.fetch_add(1, Ordering::Relaxed);
                    if conn.send(&gcs_header(s), &gcs_heartbeat()).is_err() {
                        break;
                    }
                    for _ in 0..20 {
                        if stop_hb.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            })
        };

        Ok(Self {
            conn,
            state,
            params,
            mission,
            seq: AtomicU8::new(0),
            stop_hb,
            _hb_thread: Some(hb_thread),
            streams_requested: AtomicBool::new(false),
            connection: connection.to_string(),
            protocol: Mutex::new(()),
            loggers: Mutex::new(Vec::new()),
        })
    }

    /// Attach a session logger (JSONL and/or `.tlog`). Multiple loggers are allowed.
    pub fn attach_logger(&self, log: Arc<dyn MavLogger>) {
        self.loggers.lock().expect("loggers lock").push(log);
    }

    /// Back-compat alias for [`Self::attach_logger`].
    pub fn attach_log(&self, log: Arc<dyn MavLogger>) {
        self.attach_logger(log);
    }

    pub(crate) fn lock_protocol(&self) -> std::sync::MutexGuard<'_, ()> {
        self.protocol.lock().expect("protocol lock")
    }

    pub fn connection_string(&self) -> &str {
        &self.connection
    }

    pub fn snapshot(&self) -> VehicleState {
        self.state.lock().expect("state lock").clone()
    }

    pub fn params_snapshot(&self) -> ParamStore {
        self.params.lock().expect("params lock").clone()
    }

    pub fn mission_snapshot(&self) -> Mission {
        self.mission.lock().expect("mission lock").clone()
    }

    pub(crate) fn ingest(&self, header: &MavHeader, msg: &MavMessage) {
        {
            let mut state = self.state.lock().expect("state lock");
            let _ = state.apply(header, msg);
        }
        if let Some(pv) = params::as_param_value(msg) {
            let mut store = self.params.lock().expect("params lock");
            let _ = store.apply_param_value(pv);
        }
    }

    pub(crate) fn maybe_request_streams(&self) -> Result<(), GcsError> {
        if self.streams_requested.load(Ordering::Relaxed) {
            return Ok(());
        }
        let snap = self.snapshot();
        if let (Some(sys), Some(comp)) = (snap.system_id, snap.component_id) {
            self.send_raw(&commands::request_all_data_streams(sys, comp, 4))?;
            self.streams_requested.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Receive one message. `blocking` uses the crate `recv()` (TCP ~100ms read
    /// timeout). Polling must use non-blocking `try_recv()` or the HTTP bridge
    /// stalls behind telemetry.
    pub(crate) fn recv_next(&self) -> Result<Option<(MavHeader, MavMessage)>, GcsError> {
        self.recv_one(true)
    }

    pub(crate) fn try_recv_next(&self) -> Result<Option<(MavHeader, MavMessage)>, GcsError> {
        self.recv_one(false)
    }

    fn recv_one(&self, blocking: bool) -> Result<Option<(MavHeader, MavMessage)>, GcsError> {
        let result = if blocking {
            self.conn.recv()
        } else {
            self.conn.try_recv()
        };
        match result {
            Ok((header, msg)) => {
                self.log_msg(LogDir::Rx, &header, &msg);
                self.ingest(&header, &msg);
                self.maybe_request_streams()?;
                Ok(Some((header, msg)))
            }
            Err(MessageReadError::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            Err(MessageReadError::Io(e)) => Err(GcsError::Io(e)),
            Err(_) => Ok(None),
        }
    }

    /// Process available inbound messages. Returns count received.
    ///
    /// No-op while a mission/param exchange holds [`Self::lock_protocol`].
    pub fn poll(&self) -> Result<usize, GcsError> {
        let Ok(_guard) = self.protocol.try_lock() else {
            return Ok(0);
        };
        self.poll_unlocked()
    }

    pub(crate) fn poll_unlocked(&self) -> Result<usize, GcsError> {
        let mut received = 0usize;
        for _ in 0..128 {
            match self.try_recv_next()? {
                Some(_) => received += 1,
                None => break,
            }
        }
        Ok(received)
    }

    pub fn wait_for_heartbeat(&self, timeout: Duration) -> Result<(), GcsError> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.poll()?;
            if self.snapshot().is_locked() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err(GcsError::HeartbeatTimeout)
    }

    pub fn spin_for(
        &self,
        duration: Duration,
        mut on_line: impl FnMut(String),
        state_every: Option<Duration>,
    ) -> Result<(), GcsError> {
        let end = Instant::now() + duration;
        let mut last_state = Instant::now();
        while Instant::now() < end {
            match self.recv_next()? {
                Some((header, msg)) => {
                    if let Some(line) = summarize_message(&header, &msg) {
                        on_line(line);
                    }
                }
                None => thread::sleep(Duration::from_millis(20)),
            }
            if let Some(every) = state_every {
                if last_state.elapsed() >= every {
                    on_line(self.snapshot().summary_line());
                    last_state = Instant::now();
                }
            }
        }
        Ok(())
    }

    pub fn monitor(
        &self,
        mut on_line: impl FnMut(String),
        state_every: Duration,
    ) -> Result<(), GcsError> {
        on_line(format!("connected to {}", self.connection));
        self.wait_for_heartbeat(Duration::from_secs(30))?;
        let snap = self.snapshot();
        on_line(format!(
            "locked onto vehicle sys={} comp={}",
            snap.system_id.unwrap(),
            snap.component_id.unwrap()
        ));
        self.maybe_request_streams()?;

        let mut last_state = Instant::now();
        loop {
            match self.recv_next()? {
                Some((header, msg)) => {
                    if let Some(line) = summarize_message(&header, &msg) {
                        if matches!(
                            msg,
                            MavMessage::STATUSTEXT(_)
                                | MavMessage::COMMAND_ACK(_)
                                | MavMessage::HEARTBEAT(_)
                                | MavMessage::MISSION_ACK(_)
                        ) {
                            on_line(line);
                        }
                    }
                }
                None => thread::sleep(Duration::from_millis(20)),
            }
            if last_state.elapsed() >= state_every {
                on_line(self.snapshot().summary_line());
                last_state = Instant::now();
            }
        }
    }

    pub(crate) fn next_header(&self) -> MavHeader {
        gcs_header(self.seq.fetch_add(1, Ordering::Relaxed))
    }

    fn log_msg(&self, dir: LogDir, header: &MavHeader, msg: &MavMessage) {
        if let Ok(guard) = self.loggers.lock() {
            for log in guard.iter() {
                log.log(dir, header, msg);
            }
        }
    }

    pub(crate) fn send_raw(&self, msg: &MavMessage) -> Result<(), GcsError> {
        let header = self.next_header();
        self.conn.send(&header, msg)?;
        self.log_msg(LogDir::Tx, &header, msg);
        Ok(())
    }

    /// Send a COMMAND_LONG and wait for a matching COMMAND_ACK.
    ///
    /// Holds the protocol lock so the UI poller does not steal the ACK.
    pub fn send_command_expect_ack(
        &self,
        msg: &MavMessage,
        timeout: Duration,
    ) -> Result<(), GcsError> {
        let command = commands::command_of(msg).ok_or_else(|| {
            GcsError::CommandTimeout("expected COMMAND_LONG or COMMAND_INT".into())
        })?;
        let _protocol = self.lock_protocol();
        self.send_raw(msg)?;
        self.wait_for_command_ack_locked(command, timeout)
    }

    fn wait_for_command_ack_locked(
        &self,
        command: MavCmd,
        timeout: Duration,
    ) -> Result<(), GcsError> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            match self.recv_next()? {
                Some((_, MavMessage::COMMAND_ACK(ack))) if ack.command == command => {
                    match ack.result {
                        MavResult::MAV_RESULT_ACCEPTED => return Ok(()),
                        MavResult::MAV_RESULT_IN_PROGRESS => {
                            // Keep waiting for a terminal result.
                        }
                        other => {
                            return Err(GcsError::CommandRejected {
                                command: format!("{command:?}"),
                                result: format!("{other:?}"),
                            });
                        }
                    }
                }
                Some(_) => {}
                None => thread::sleep(Duration::from_millis(20)),
            }
        }
        Err(GcsError::CommandTimeout(format!("{command:?}")))
    }

    pub(crate) fn target(&self) -> Result<(u8, u8), GcsError> {
        let s = self.snapshot();
        match (s.system_id, s.component_id) {
            (Some(sys), Some(comp)) => Ok((sys, comp)),
            _ => Err(GcsError::NoVehicle),
        }
    }

    pub fn request_streams(&self, rate_hz: u16) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::request_all_data_streams(sys, comp, rate_hz))?;
        self.streams_requested.store(true, Ordering::Relaxed);
        Ok(())
    }
}

impl Drop for Vehicle {
    fn drop(&mut self) {
        self.stop_hb.store(true, Ordering::Relaxed);
        if let Some(handle) = self._hb_thread.take() {
            let _ = handle.join();
        }
    }
}
