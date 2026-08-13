//! Session logging (structured JSONL). Binary `.tlog` can come later.

use crate::messages::summarize_message;
use mavlink::dialects::ardupilotmega::MavMessage;
use mavlink::MavHeader;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Append-only JSONL MAVLink session log (one object per line).
pub struct SessionLog {
    path: PathBuf,
    writer: Mutex<BufWriter<File>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogDir {
    Rx,
    Tx,
}

impl SessionLog {
    pub fn create(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            path,
            writer: Mutex::new(BufWriter::new(file)),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn log(&self, dir: LogDir, header: &MavHeader, msg: &MavMessage) {
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let dir = match dir {
            LogDir::Rx => "rx",
            LogDir::Tx => "tx",
        };
        let name = message_name(msg);
        let summary = summarize_message(header, msg).unwrap_or_default();
        // Escape summary for JSON string (minimal).
        let summary = escape_json(&summary);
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
}
