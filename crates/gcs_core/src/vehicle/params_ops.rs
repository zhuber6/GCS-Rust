//! Parameter protocol orchestration on [`Vehicle`].

use super::Vehicle;
use crate::params::{self, Param, ParamStore};
use crate::GcsError;
use mavlink::dialects::ardupilotmega::MavParamType;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

impl Vehicle {
    /// Download the full parameter list into the local store.
    pub fn download_params(
        &self,
        timeout: Duration,
        mut on_progress: impl FnMut(usize, Option<u16>),
    ) -> Result<ParamStore, GcsError> {
        let _protocol = self.lock_protocol();
        let (sys, comp) = self.target()?;
        {
            let mut store = self.params.lock().expect("params lock");
            store.clear();
        }
        self.send_raw(&params::request_list(sys, comp))?;

        let deadline = Instant::now() + timeout;
        let mut last_report = Instant::now();
        while Instant::now() < deadline {
            self.poll_unlocked()?;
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
        let _protocol = self.lock_protocol();
        self.fetch_param_inner(name, timeout)
    }

    fn fetch_param_inner(&self, name: &str, timeout: Duration) -> Result<Param, GcsError> {
        let (sys, comp) = self.target()?;
        let key = params::normalize_param_name(name);
        self.send_raw(&params::request_read(sys, comp, &key))?;

        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.poll_unlocked()?;
            if let Some(p) = self.params.lock().expect("params lock").get(&key).cloned() {
                return Ok(p);
            }
            thread::sleep(Duration::from_millis(20));
        }
        Err(GcsError::ParamTimeout(key))
    }

    /// Set a parameter. Uses known type from the store when available; otherwise REAL32.
    pub fn set_param(&self, name: &str, value: f32, timeout: Duration) -> Result<Param, GcsError> {
        let _protocol = self.lock_protocol();
        let (sys, comp) = self.target()?;
        let key = params::normalize_param_name(name);

        if self.params.lock().expect("params lock").get(&key).is_none() {
            let _ = self.fetch_param_inner(&key, Duration::from_secs(2));
        }
        let param_type = self
            .params
            .lock()
            .expect("params lock")
            .get(&key)
            .map(|p| p.param_type)
            .unwrap_or(MavParamType::MAV_PARAM_TYPE_REAL32);

        self.params.lock().expect("params lock").remove(&key);
        self.send_raw(&params::param_set(sys, comp, &key, value, param_type))?;

        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.poll_unlocked()?;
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
