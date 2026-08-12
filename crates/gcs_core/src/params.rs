//! Onboard parameter store, MAVLink builders, and `.param` file I/O.

use mavlink::dialects::ardupilotmega::{
    MavMessage, MavParamType, PARAM_REQUEST_LIST_DATA, PARAM_REQUEST_READ_DATA, PARAM_SET_DATA,
    PARAM_VALUE_DATA,
};
use mavlink::types::CharArray;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// Single onboard parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub value: f32,
    pub param_type: MavParamType,
    pub index: u16,
}

/// In-memory parameter set keyed by name.
#[derive(Debug, Clone, Default)]
pub struct ParamStore {
    by_name: BTreeMap<String, Param>,
    /// Last advertised total count from the vehicle (`PARAM_VALUE.param_count`).
    expected_count: Option<u16>,
}

impl ParamStore {
    pub fn clear(&mut self) {
        self.by_name.clear();
        self.expected_count = None;
    }

    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    pub fn expected_count(&self) -> Option<u16> {
        self.expected_count
    }

    pub fn is_complete(&self) -> bool {
        match self.expected_count {
            Some(n) if n > 0 => self.by_name.len() >= n as usize,
            _ => false,
        }
    }

    pub fn get(&self, name: &str) -> Option<&Param> {
        self.by_name.get(&normalize_param_name(name))
    }

    pub fn remove(&mut self, name: &str) -> Option<Param> {
        self.by_name.remove(&normalize_param_name(name))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Param> {
        self.by_name.values()
    }

    /// Apply a `PARAM_VALUE` message. Returns true if the store changed.
    pub fn apply_param_value(&mut self, data: &PARAM_VALUE_DATA) -> bool {
        let name = param_id_to_string(&data.param_id);
        if name.is_empty() {
            return false;
        }
        if data.param_count > 0 {
            self.expected_count = Some(data.param_count);
        }
        let param = Param {
            name: name.clone(),
            value: data.param_value,
            param_type: data.param_type,
            index: data.param_index,
        };
        let changed = match self.by_name.get(&name) {
            Some(existing) => existing != &param,
            None => true,
        };
        self.by_name.insert(name, param);
        changed
    }

    /// Mission Planner–style `.param` export (`NAME,value` lines).
    pub fn to_param_file(&self) -> String {
        let mut out = String::from("# gcs_rust parameter export\n");
        for p in self.by_name.values() {
            out.push_str(&format!("{},{}\n", p.name, format_param_value(p.value)));
        }
        out
    }

    pub fn write_param_file(&self, path: &Path) -> io::Result<()> {
        let mut f = fs::File::create(path)?;
        f.write_all(self.to_param_file().as_bytes())
    }

    /// Parse Mission Planner–style `.param` text into name/value pairs.
    pub fn parse_param_file(text: &str) -> Result<Vec<(String, f32)>, ParamFileError> {
        let mut out = Vec::new();
        for (lineno, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // Allow comma or whitespace separation.
            let (name, value_str) = if let Some((n, v)) = line.split_once(',') {
                (n.trim(), v.trim())
            } else if let Some((n, v)) = line.split_once(char::is_whitespace) {
                (n.trim(), v.trim())
            } else {
                return Err(ParamFileError::BadLine {
                    line: lineno + 1,
                    content: line.to_string(),
                });
            };
            if name.is_empty() || name.len() > 16 {
                return Err(ParamFileError::BadName {
                    line: lineno + 1,
                    name: name.to_string(),
                });
            }
            let value: f32 = value_str.parse().map_err(|_| ParamFileError::BadValue {
                line: lineno + 1,
                value: value_str.to_string(),
            })?;
            out.push((normalize_param_name(name), value));
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamFileError {
    BadLine { line: usize, content: String },
    BadName { line: usize, name: String },
    BadValue { line: usize, value: String },
}

impl fmt::Display for ParamFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadLine { line, content } => {
                write!(
                    f,
                    "param file line {line}: expected NAME,value (got `{content}`)"
                )
            }
            Self::BadName { line, name } => {
                write!(f, "param file line {line}: invalid name `{name}`")
            }
            Self::BadValue { line, value } => {
                write!(f, "param file line {line}: invalid value `{value}`")
            }
        }
    }
}

impl std::error::Error for ParamFileError {}

pub fn normalize_param_name(name: &str) -> String {
    name.trim().to_ascii_uppercase()
}

pub fn param_id_to_string(id: &CharArray<16>) -> String {
    id.to_str()
        .unwrap_or("")
        .trim_end_matches('\0')
        .trim()
        .to_ascii_uppercase()
}

pub fn param_id_from_name(name: &str) -> CharArray<16> {
    CharArray::from(normalize_param_name(name).as_str())
}

fn format_param_value(v: f32) -> String {
    // Trim noisy float tails while keeping enough precision for ArduPilot params.
    let s = format!("{v:.6}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

pub fn request_list(target_system: u8, target_component: u8) -> MavMessage {
    MavMessage::PARAM_REQUEST_LIST(PARAM_REQUEST_LIST_DATA {
        target_system,
        target_component,
    })
}

pub fn request_read(target_system: u8, target_component: u8, name: &str) -> MavMessage {
    MavMessage::PARAM_REQUEST_READ(PARAM_REQUEST_READ_DATA {
        target_system,
        target_component,
        param_id: param_id_from_name(name),
        param_index: -1,
    })
}

pub fn param_set(
    target_system: u8,
    target_component: u8,
    name: &str,
    value: f32,
    param_type: MavParamType,
) -> MavMessage {
    MavMessage::PARAM_SET(PARAM_SET_DATA {
        target_system,
        target_component,
        param_id: param_id_from_name(name),
        param_value: value,
        param_type,
    })
}

/// Convenience: decode PARAM_VALUE from any message.
pub fn as_param_value(msg: &MavMessage) -> Option<&PARAM_VALUE_DATA> {
    match msg {
        MavMessage::PARAM_VALUE(d) => Some(d),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pv(name: &str, value: f32, index: u16, count: u16) -> PARAM_VALUE_DATA {
        PARAM_VALUE_DATA {
            param_value: value,
            param_count: count,
            param_index: index,
            param_id: param_id_from_name(name),
            param_type: MavParamType::MAV_PARAM_TYPE_REAL32,
        }
    }

    #[test]
    fn store_completes_when_count_reached() {
        let mut store = ParamStore::default();
        assert!(!store.is_complete());
        store.apply_param_value(&pv("FOO", 1.0, 0, 2));
        assert!(!store.is_complete());
        store.apply_param_value(&pv("BAR", 2.0, 1, 2));
        assert!(store.is_complete());
        assert_eq!(store.len(), 2);
        assert_eq!(store.get("foo").unwrap().value, 1.0);
    }

    #[test]
    fn param_file_round_trip() {
        let mut store = ParamStore::default();
        store.apply_param_value(&pv("WPNAV_SPEED", 500.0, 0, 1));
        store.apply_param_value(&pv("FRAME_CLASS", 1.0, 1, 2));
        let text = store.to_param_file();
        let parsed = ParamStore::parse_param_file(&text).unwrap();
        assert!(parsed
            .iter()
            .any(|(n, v)| n == "WPNAV_SPEED" && (*v - 500.0).abs() < 1e-3));
        assert!(parsed
            .iter()
            .any(|(n, v)| n == "FRAME_CLASS" && (*v - 1.0).abs() < 1e-3));
    }

    #[test]
    fn parse_skips_comments_and_accepts_whitespace() {
        let text = "# note\n\nABC,1.5\nDEF 2.25\n";
        let parsed = ParamStore::parse_param_file(text).unwrap();
        assert_eq!(parsed, vec![("ABC".into(), 1.5), ("DEF".into(), 2.25)]);
    }

    #[test]
    fn request_read_uses_name_index() {
        let msg = request_read(1, 1, "RTL_ALT");
        match msg {
            MavMessage::PARAM_REQUEST_READ(d) => {
                assert_eq!(d.param_index, -1);
                assert_eq!(param_id_to_string(&d.param_id), "RTL_ALT");
            }
            other => panic!("{other:?}"),
        }
    }
}
