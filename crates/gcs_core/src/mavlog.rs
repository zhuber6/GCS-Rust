//! Session logging: structured JSONL and Mission Planner–compatible `.tlog`.

use crate::messages::summarize_message;
use mavlink::dialects::ardupilotmega::MavMessage;
use mavlink::{MAVLinkV2MessageRaw, MavHeader};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogDir {
    Rx,
    Tx,
}

/// Anything Vehicle can attach for RX/TX capture.
pub trait MavLogger: Send + Sync {
    fn log(&self, dir: LogDir, header: &MavHeader, msg: &MavMessage);
    fn path(&self) -> &Path;
}

/// Append-only JSONL MAVLink session log (one object per line).
pub struct SessionLog {
    path: PathBuf,
    writer: Mutex<BufWriter<File>>,
}

impl SessionLog {
    pub fn create(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        ensure_parent(&path)?;
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            path,
            writer: Mutex::new(BufWriter::new(file)),
        })
    }
}

impl MavLogger for SessionLog {
    fn path(&self) -> &Path {
        &self.path
    }

    fn log(&self, dir: LogDir, header: &MavHeader, msg: &MavMessage) {
        let ts_ms = unix_now_us() / 1000;
        let dir = match dir {
            LogDir::Rx => "rx",
            LogDir::Tx => "tx",
        };
        let name = message_name(msg);
        let summary = escape_json(&summarize_message(header, msg).unwrap_or_default());
        let line = format!(
            "{{\"ts_ms\":{ts_ms},\"dir\":\"{dir}\",\"sys\":{},\"comp\":{},\"seq\":{},\"msg\":\"{name}\",\"summary\":\"{summary}\"}}\n",
            header.system_id, header.component_id, header.sequence
        );
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(line.as_bytes());
            let _ = w.flush();
        }
    }
}

/// Mission Planner / ArduPilot binary telemetry log (`.tlog`).
///
/// Record layout (little-endian):
/// `u64 timestamp_us` + raw MAVLink v2 frame (including STX `0xFD`).
pub struct TlogWriter {
    path: PathBuf,
    writer: Mutex<BufWriter<File>>,
}

impl TlogWriter {
    pub fn create(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        ensure_parent(&path)?;
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            path,
            writer: Mutex::new(BufWriter::new(file)),
        })
    }

    /// Encode `header`/`msg` as a MAVLink v2 frame (for tests / callers).
    pub fn encode_v2_frame(header: &MavHeader, msg: &MavMessage) -> Vec<u8> {
        let mut raw = MAVLinkV2MessageRaw::new();
        raw.serialize_message(*header, msg);
        raw.raw_bytes().to_vec()
    }

    fn write_record(&self, frame: &[u8]) {
        let ts = unix_now_us().to_le_bytes();
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(&ts);
            let _ = w.write_all(frame);
            let _ = w.flush();
        }
    }
}

impl MavLogger for TlogWriter {
    fn path(&self) -> &Path {
        &self.path
    }

    fn log(&self, _dir: LogDir, header: &MavHeader, msg: &MavMessage) {
        let frame = Self::encode_v2_frame(header, msg);
        self.write_record(&frame);
    }
}

/// Open a logger from a path: `.tlog` → binary tlog, otherwise JSONL.
pub fn open_log(path: impl AsRef<Path>) -> std::io::Result<std::sync::Arc<dyn MavLogger>> {
    let path = path.as_ref();
    let is_tlog = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("tlog"));
    if is_tlog {
        Ok(std::sync::Arc::new(TlogWriter::create(path)?))
    } else {
        Ok(std::sync::Arc::new(SessionLog::create(path)?))
    }
}

fn ensure_parent(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

fn unix_now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

fn message_name(msg: &MavMessage) -> String {
    let raw = format!("{msg:?}");
    raw.split('(').next().unwrap_or("UNKNOWN").to_string()
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::{gcs_header, gcs_heartbeat};
    use std::io::Read;

    #[test]
    fn escape_quotes_and_newlines() {
        assert_eq!(escape_json("a\"b\nc"), "a\\\"b\\nc");
    }

    #[test]
    fn message_name_from_debug() {
        use mavlink::dialects::ardupilotmega::{
            MavAutopilot, MavModeFlag, MavState, MavType, HEARTBEAT_DATA,
        };
        let msg = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode: 0,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: MavModeFlag::empty(),
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        });
        assert_eq!(message_name(&msg), "HEARTBEAT");
    }

    #[test]
    fn tlog_record_starts_with_timestamp_and_v2_stx() {
        let dir = std::env::temp_dir().join(format!("gcs_tlog_test_{}.tlog", std::process::id()));
        let _ = std::fs::remove_file(&dir);
        let log = TlogWriter::create(&dir).expect("create tlog");
        let header = gcs_header(1);
        let msg = gcs_heartbeat();
        log.log(LogDir::Tx, &header, &msg);

        let mut bytes = Vec::new();
        File::open(&dir)
            .expect("open tlog")
            .read_to_end(&mut bytes)
            .expect("read tlog");
        let _ = std::fs::remove_file(&dir);

        assert!(bytes.len() > 8, "expected timestamp + frame");
        // STX for MAVLink v2
        assert_eq!(bytes[8], 0xFD);
        let frame = TlogWriter::encode_v2_frame(&header, &msg);
        assert_eq!(&bytes[8..], frame.as_slice());
    }

    #[test]
    fn open_log_picks_tlog_by_extension() {
        let dir = std::env::temp_dir().join(format!("gcs_open_log_{}.tlog", std::process::id()));
        let _ = std::fs::remove_file(&dir);
        let log = open_log(&dir).expect("open");
        assert!(log.path().extension().unwrap() == "tlog");
        let _ = std::fs::remove_file(&dir);
    }
}
