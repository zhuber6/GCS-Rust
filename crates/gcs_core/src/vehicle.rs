//! Connected single-vehicle session: link lifecycle, state, commands, parameters.

use crate::commands;
use crate::error::GcsError;
use crate::messages::{connect, gcs_header, gcs_heartbeat, summarize_message};
use crate::mode::CopterMode;
use crate::params::{self, Param, ParamStore};
use crate::state::VehicleState;
use mavlink::dialects::ardupilotmega::{MavMessage, MavParamType};
use mavlink::error::MessageReadError;
use mavlink::{Connection, MavConnection};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Live MAVLink session with one ArduPilot vehicle.
pub struct Vehicle {
    conn: Arc<Connection<MavMessage>>,
    state: Arc<Mutex<VehicleState>>,
    params: Arc<Mutex<ParamStore>>,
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
        let params = Arc::new(Mutex::new(ParamStore::default()));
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
                    // Short sleep slices so Drop can join quickly.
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

    pub fn params_snapshot(&self) -> ParamStore {
        self.params.lock().expect("params lock").clone()
    }

    fn ingest(&self, header: &mavlink::MavHeader, msg: &MavMessage) {
        {
            let mut state = self.state.lock().expect("state lock");
            let _ = state.apply(header, msg);
        }
        if let Some(pv) = params::as_param_value(msg) {
            let mut store = self.params.lock().expect("params lock");
            let _ = store.apply_param_value(pv);
        }
    }

    fn maybe_request_streams(&self) -> Result<(), GcsError> {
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

    /// Process available inbound messages (non-blocking-ish). Returns count received.
    pub fn poll(&self) -> Result<usize, GcsError> {
        let mut received = 0usize;
        for _ in 0..128 {
            match self.conn.recv() {
                Ok((header, msg)) => {
                    received += 1;
                    self.ingest(&header, &msg);
                    self.maybe_request_streams()?;
                }
                Err(MessageReadError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    break;
                }
                Err(MessageReadError::Io(e)) => return Err(GcsError::Io(e)),
                Err(_) => {}
            }
        }
        Ok(received)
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
                    self.ingest(&header, &msg);
                    if !self.streams_requested.load(Ordering::Relaxed)
                        && self.snapshot().is_locked()
                    {
                        self.maybe_request_streams()?;
                        on_line("requested DATA_STREAM_ALL @ 4 Hz".into());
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
        self.maybe_request_streams()?;

        let mut last_state = Instant::now();
        loop {
            match self.conn.recv() {
                Ok((header, msg)) => {
                    self.ingest(&header, &msg);
                    if let Some(line) = summarize_message(&header, &msg) {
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

    /// Download the full parameter list into the local store.
    pub fn download_params(
        &self,
        timeout: Duration,
        mut on_progress: impl FnMut(usize, Option<u16>),
    ) -> Result<ParamStore, GcsError> {
        let (sys, comp) = self.target()?;
        {
            let mut store = self.params.lock().expect("params lock");
            store.clear();
        }
        self.send_raw(&params::request_list(sys, comp))?;

        let deadline = Instant::now() + timeout;
        let mut last_report = Instant::now();
        while Instant::now() < deadline {
            self.poll()?;
            let store = self.params.lock().expect("params lock");
            let have = store.len();
            let expected = store.expected_count();
            if last_report.elapsed() >= Duration::from_millis(500) {
                on_progress(have, expected);
                last_report = Instant::now();
            }
            if store.is_complete() {
                on_progress(have, expected);
                return Ok(store.clone());
            }
            drop(store);
            thread::sleep(Duration::from_millis(20));
        }

        let store = self.params.lock().expect("params lock");
        Err(GcsError::ParamDownloadTimeout {
            have: store.len(),
            expected: store.expected_count(),
        })
    }

    /// Fetch a single parameter by name (updates local store).
    pub fn fetch_param(&self, name: &str, timeout: Duration) -> Result<Param, GcsError> {
        let (sys, comp) = self.target()?;
        let key = params::normalize_param_name(name);
        self.send_raw(&params::request_read(sys, comp, &key))?;

        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.poll()?;
            if let Some(p) = self.params.lock().expect("params lock").get(&key).cloned() {
                return Ok(p);
            }
            thread::sleep(Duration::from_millis(20));
        }
        Err(GcsError::ParamTimeout(key))
    }

    /// Set a parameter. Uses known type from the store when available; otherwise REAL32.
    pub fn set_param(&self, name: &str, value: f32, timeout: Duration) -> Result<Param, GcsError> {
        let (sys, comp) = self.target()?;
        let key = params::normalize_param_name(name);

        // Prefer the vehicle's declared type when we already know it.
        if self.params.lock().expect("params lock").get(&key).is_none() {
            let _ = self.fetch_param(&key, Duration::from_secs(2));
        }
        let param_type = self
            .params
            .lock()
            .expect("params lock")
            .get(&key)
            .map(|p| p.param_type)
            .unwrap_or(MavParamType::MAV_PARAM_TYPE_REAL32);

        // Invalidate so the next PARAM_VALUE for this name is treated as the set echo.
        self.params.lock().expect("params lock").remove(&key);
        self.send_raw(&params::param_set(sys, comp, &key, value, param_type))?;

        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.poll()?;
            if let Some(p) = self.params.lock().expect("params lock").get(&key).cloned() {
                return Ok(p);
            }
            thread::sleep(Duration::from_millis(20));
        }
        Err(GcsError::ParamTimeout(key))
    }

    /// Export current local store to a Mission Planner–style `.param` file.
    pub fn export_params(&self, path: &Path) -> Result<(), GcsError> {
        let store = self.params.lock().expect("params lock");
        if store.is_empty() {
            return Err(GcsError::ParamNotFound(
                "(empty store — run params download first)".into(),
            ));
        }
        store.write_param_file(path)?;
        Ok(())
    }

    /// Apply values from a `.param` file (sets each param on the vehicle).
    pub fn apply_param_file(
        &self,
        path: &Path,
        timeout_each: Duration,
        mut on_each: impl FnMut(&str, f32, &Param),
    ) -> Result<usize, GcsError> {
        let text = std::fs::read_to_string(path)?;
        let pairs = ParamStore::parse_param_file(&text)?;
        let mut n = 0usize;
        for (name, value) in pairs {
            let p = self.set_param(&name, value, timeout_each)?;
            on_each(&name, value, &p);
            n += 1;
        }
        Ok(n)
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
