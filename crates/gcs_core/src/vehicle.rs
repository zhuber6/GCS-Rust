//! Connected single-vehicle session: link lifecycle, state, and commands.

use crate::commands;
use crate::error::GcsError;
use crate::messages::{connect, gcs_header, gcs_heartbeat, summarize_message};
use crate::mode::CopterMode;
use crate::state::VehicleState;
use mavlink::dialects::ardupilotmega::MavMessage;
use mavlink::error::MessageReadError;
use mavlink::{Connection, MavConnection};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Live MAVLink session with one ArduPilot vehicle.
pub struct Vehicle {
    conn: Arc<Connection<MavMessage>>,
    state: Arc<Mutex<VehicleState>>,
    seq: AtomicU8,
    stop_hb: Arc<AtomicBool>,
    _hb_thread: Option<JoinHandle<()>>,
    streams_requested: AtomicBool,
    connection: String,
}

impl Vehicle {
    /// Connect and start periodic GCS heartbeats.
    pub fn connect(connection: &str) -> Result<Self, GcsError> {
        let conn = Arc::new(connect(connection)?);
        let state = Arc::new(Mutex::new(VehicleState::default()));
        let stop_hb = Arc::new(AtomicBool::new(false));

        let hb_thread = {
            let conn = Arc::clone(&conn);
            let stop_hb = Arc::clone(&stop_hb);
            let seq = AtomicU8::new(0);
            // sequence for heartbeat thread is local; Vehicle.seq used for commands
            thread::spawn(move || {
                while !stop_hb.load(Ordering::Relaxed) {
                    let s = seq.fetch_add(1, Ordering::Relaxed);
                    if conn.send(&gcs_header(s), &gcs_heartbeat()).is_err() {
                        break;
                    }
                    thread::sleep(Duration::from_secs(1));
                }
            })
        };

        Ok(Self {
            conn,
            state,
            seq: AtomicU8::new(0),
            stop_hb,
            _hb_thread: Some(hb_thread),
            streams_requested: AtomicBool::new(false),
            connection: connection.to_string(),
        })
    }

    pub fn connection_string(&self) -> &str {
        &self.connection
    }

    pub fn snapshot(&self) -> VehicleState {
        self.state.lock().expect("state lock").clone()
    }

    /// Process available inbound messages (non-blocking-ish). Returns count applied.
    pub fn poll(&self) -> Result<usize, GcsError> {
        let mut applied = 0usize;
        // Drain a burst so callers can keep up with high-rate streams.
        for _ in 0..64 {
            match self.conn.recv() {
                Ok((header, msg)) => {
                    let mut state = self.state.lock().expect("state lock");
                    if state.apply(&header, &msg) {
                        applied += 1;
                    }
                    // Auto-request streams once locked.
                    if state.is_locked() && !self.streams_requested.load(Ordering::Relaxed) {
                        if let (Some(sys), Some(comp)) = (state.system_id, state.component_id) {
                            drop(state);
                            self.send_raw(&commands::request_all_data_streams(sys, comp, 4))?;
                            self.streams_requested.store(true, Ordering::Relaxed);
                        }
                    }
                }
                Err(MessageReadError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    break;
                }
                Err(MessageReadError::Io(e)) => return Err(GcsError::Io(e)),
                Err(_) => {
                    // CRC / parse errors — ignore
                }
            }
        }
        Ok(applied)
    }

    /// Poll until heartbeat lock or timeout.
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

    /// Poll for `duration`, optionally printing summarized lines / periodic state.
    pub fn spin_for(
        &self,
        duration: Duration,
        mut on_line: impl FnMut(String),
        state_every: Option<Duration>,
    ) -> Result<(), GcsError> {
        let end = Instant::now() + duration;
        let mut last_state = Instant::now();
        while Instant::now() < end {
            match self.conn.recv() {
                Ok((header, msg)) => {
                    {
                        let mut state = self.state.lock().expect("state lock");
                        let _ = state.apply(&header, &msg);
                        if state.is_locked() && !self.streams_requested.load(Ordering::Relaxed) {
                            if let (Some(sys), Some(comp)) = (state.system_id, state.component_id) {
                                drop(state);
                                self.send_raw(&commands::request_all_data_streams(sys, comp, 4))?;
                                self.streams_requested.store(true, Ordering::Relaxed);
                                on_line("requested DATA_STREAM_ALL @ 4 Hz".into());
                            }
                        }
                    }
                    if let Some(line) = summarize_message(&header, &msg) {
                        on_line(line);
                    }
                }
                Err(MessageReadError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(MessageReadError::Io(e)) => return Err(GcsError::Io(e)),
                Err(_) => {}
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

    /// Blocking monitor loop until the link fails.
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

        let mut last_state = Instant::now();
        loop {
            match self.conn.recv() {
                Ok((header, msg)) => {
                    {
                        let mut state = self.state.lock().expect("state lock");
                        let _ = state.apply(&header, &msg);
                        if !self.streams_requested.load(Ordering::Relaxed) {
                            if let (Some(sys), Some(comp)) = (state.system_id, state.component_id) {
                                drop(state);
                                self.send_raw(&commands::request_all_data_streams(sys, comp, 4))?;
                                self.streams_requested.store(true, Ordering::Relaxed);
                                on_line("requested DATA_STREAM_ALL @ 4 Hz".into());
                            }
                        }
                    }
                    if let Some(line) = summarize_message(&header, &msg) {
                        // Keep monitor quieter: only print STATUSTEXT / COMMAND_ACK at message level
                        // plus periodic state. Still useful during debugging to see key events.
                        if matches!(
                            msg,
                            MavMessage::STATUSTEXT(_)
                                | MavMessage::COMMAND_ACK(_)
                                | MavMessage::HEARTBEAT(_)
                        ) {
                            on_line(line);
                        }
                    }
                }
                Err(MessageReadError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(MessageReadError::Io(e)) => return Err(GcsError::Io(e)),
                Err(_) => {}
            }

            if last_state.elapsed() >= state_every {
                on_line(self.snapshot().summary_line());
                last_state = Instant::now();
            }
        }
    }

    fn next_header(&self) -> mavlink::MavHeader {
        gcs_header(self.seq.fetch_add(1, Ordering::Relaxed))
    }

    fn send_raw(&self, msg: &MavMessage) -> Result<(), GcsError> {
        self.conn.send(&self.next_header(), msg)?;
        Ok(())
    }

    fn target(&self) -> Result<(u8, u8), GcsError> {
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

    pub fn arm(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::arm_disarm(sys, comp, true))
    }

    pub fn disarm(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::arm_disarm(sys, comp, false))
    }

    pub fn set_mode(&self, mode: CopterMode) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        let msg = commands::set_mode(sys, comp, mode)
            .ok_or_else(|| GcsError::UnknownMode(format!("{mode}")))?;
        self.send_raw(&msg)
    }

    pub fn takeoff(&self, altitude_m: f32) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::takeoff(sys, comp, altitude_m))
    }

    pub fn rtl(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::rtl(sys, comp))
    }

    pub fn land(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::land(sys, comp))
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
