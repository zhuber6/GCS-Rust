//! MAVLink FTP (v1) payload encode/decode — pure, no I/O.
//!
//! Spec: <https://mavlink.io/en/services/ftp.html>
//! Used by ArduPilot for `@APM/scripts/` (and other) filesystem access.

use std::fmt;

/// Max bytes in the FTP `data[]` field (251 payload − 12-byte header).
pub const MAX_DATA: usize = 239;

/// Recommended write/read chunk size (conservative for ArduPilot).
pub const CHUNK_SIZE: usize = 180;

/// Default onboard Lua scripts directory (ArduPilot SD / SITL).
pub const SCRIPTS_DIR: &str = "APM/scripts";

/// SITL working-directory scripts folder (used when `APM/scripts` is absent).
pub const SCRIPTS_DIR_SITL: &str = "scripts";

/// Directories to try when listing / placing scripts.
pub fn scripts_dir_candidates() -> &'static [&'static str] {
    &[SCRIPTS_DIR, SCRIPTS_DIR_SITL]
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opcode {
    None = 0,
    TerminateSession = 1,
    ResetSessions = 2,
    ListDirectory = 3,
    OpenFileRo = 4,
    ReadFile = 5,
    CreateFile = 6,
    WriteFile = 7,
    RemoveFile = 8,
    CreateDirectory = 9,
    RemoveDirectory = 10,
    OpenFileWo = 11,
    TruncateFile = 12,
    Rename = 13,
    CalcFileCrc32 = 14,
    BurstReadFile = 15,
    Ack = 128,
    Nak = 129,
}

impl Opcode {
    pub fn from_u8(v: u8) -> Option<Self> {
        Some(match v {
            0 => Self::None,
            1 => Self::TerminateSession,
            2 => Self::ResetSessions,
            3 => Self::ListDirectory,
            4 => Self::OpenFileRo,
            5 => Self::ReadFile,
            6 => Self::CreateFile,
            7 => Self::WriteFile,
            8 => Self::RemoveFile,
            9 => Self::CreateDirectory,
            10 => Self::RemoveDirectory,
            11 => Self::OpenFileWo,
            12 => Self::TruncateFile,
            13 => Self::Rename,
            14 => Self::CalcFileCrc32,
            15 => Self::BurstReadFile,
            128 => Self::Ack,
            129 => Self::Nak,
            _ => return None,
        })
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FtpErrorCode {
    None = 0,
    Fail = 1,
    FailErrno = 2,
    InvalidDataSize = 3,
    InvalidSession = 4,
    NoSessionsAvailable = 5,
    Eof = 6,
    UnknownCommand = 7,
    FileExists = 8,
    FileProtected = 9,
    FileNotFound = 10,
}

impl FtpErrorCode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::None,
            2 => Self::FailErrno,
            3 => Self::InvalidDataSize,
            4 => Self::InvalidSession,
            5 => Self::NoSessionsAvailable,
            6 => Self::Eof,
            7 => Self::UnknownCommand,
            8 => Self::FileExists,
            9 => Self::FileProtected,
            10 => Self::FileNotFound,
            _ => Self::Fail,
        }
    }
}

impl fmt::Display for FtpErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FtpPacket {
    pub seq: u16,
    pub session: u8,
    pub opcode: Opcode,
    pub size: u8,
    pub req_opcode: Opcode,
    pub burst_complete: u8,
    pub offset: u32,
    pub data: Vec<u8>,
}

impl FtpPacket {
    pub fn new(seq: u16, session: u8, opcode: Opcode, offset: u32, data: Vec<u8>) -> Self {
        let size = data.len().min(255) as u8;
        Self {
            seq,
            session,
            opcode,
            size,
            req_opcode: Opcode::None,
            burst_complete: 0,
            offset,
            data,
        }
    }

    pub fn encode(&self) -> [u8; 251] {
        let mut payload = [0u8; 251];
        payload[0..2].copy_from_slice(&self.seq.to_le_bytes());
        payload[2] = self.session;
        payload[3] = self.opcode as u8;
        payload[4] = self.size;
        payload[5] = self.req_opcode as u8;
        payload[6] = self.burst_complete;
        payload[7] = 0;
        payload[8..12].copy_from_slice(&self.offset.to_le_bytes());
        let n = (self.size as usize).min(MAX_DATA).min(self.data.len());
        payload[12..12 + n].copy_from_slice(&self.data[..n]);
        payload
    }

    pub fn decode(payload: &[u8]) -> Result<Self, FtpError> {
        if payload.len() < 12 {
            return Err(FtpError::BadPayload);
        }
        let seq = u16::from_le_bytes([payload[0], payload[1]]);
        let session = payload[2];
        let opcode = Opcode::from_u8(payload[3]).ok_or(FtpError::BadOpcode(payload[3]))?;
        let size = payload[4];
        let req_opcode = Opcode::from_u8(payload[5]).unwrap_or(Opcode::None);
        let burst_complete = payload[6];
        let offset = u32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]);
        let n = (size as usize).min(payload.len().saturating_sub(12));
        let data = payload[12..12 + n].to_vec();
        Ok(Self {
            seq,
            session,
            opcode,
            size,
            req_opcode,
            burst_complete,
            offset,
            data,
        })
    }

    pub fn nak_error(&self) -> Option<(FtpErrorCode, Option<u8>)> {
        if self.opcode != Opcode::Nak || self.data.is_empty() {
            return None;
        }
        let code = FtpErrorCode::from_u8(self.data[0]);
        let errno = if code == FtpErrorCode::FailErrno && self.data.len() > 1 {
            Some(self.data[1])
        } else {
            None
        };
        Some((code, errno))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub kind: EntryKind,
    pub name: String,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Directory,
    Skip,
}

/// Parse ListDirectory ACK data (`Fname\tsize\0…`).
pub fn parse_directory_entries(data: &[u8]) -> Vec<DirEntry> {
    let mut out = Vec::new();
    for chunk in data.split(|&b| b == 0) {
        if chunk.is_empty() {
            continue;
        }
        let s = String::from_utf8_lossy(chunk);
        let Some(first) = s.chars().next() else {
            continue;
        };
        let rest = &s[first.len_utf8()..];
        match first {
            'F' => {
                let (name, size) = split_name_size(rest);
                out.push(DirEntry {
                    kind: EntryKind::File,
                    name,
                    size,
                });
            }
            'D' => {
                let (name, _) = split_name_size(rest);
                out.push(DirEntry {
                    kind: EntryKind::Directory,
                    name,
                    size: None,
                });
            }
            'S' => {
                out.push(DirEntry {
                    kind: EntryKind::Skip,
                    name: rest.to_string(),
                    size: None,
                });
            }
            _ => {}
        }
    }
    out
}

fn split_name_size(s: &str) -> (String, Option<u64>) {
    if let Some((name, size)) = s.split_once('\t') {
        (name.to_string(), size.parse().ok())
    } else {
        (s.to_string(), None)
    }
}

/// Join scripts dir + file name (`APM/scripts/foo.lua`).
pub fn script_path(name: &str) -> String {
    script_path_in(SCRIPTS_DIR, name)
}

/// Join `dir` + file name, or pass through a path that already contains `/`.
pub fn script_path_in(dir: &str, name: &str) -> String {
    let name = name.trim_start_matches('/');
    if name.contains('/') {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// Remote paths to try for a script name (hardware `APM/scripts/` then SITL `scripts/`).
pub fn script_path_candidates(name: &str) -> Vec<String> {
    let name = name.trim_start_matches('/');
    if name.contains('/') {
        vec![name.to_string()]
    } else {
        scripts_dir_candidates()
            .iter()
            .map(|dir| format!("{dir}/{name}"))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FtpError {
    BadPayload,
    BadOpcode(u8),
    Nak(FtpErrorCode, Option<u8>),
    Timeout,
    PathTooLong,
    Io(String),
}

impl fmt::Display for FtpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadPayload => write!(f, "FTP payload too short"),
            Self::BadOpcode(v) => write!(f, "unknown FTP opcode {v}"),
            Self::Nak(code, errno) => match errno {
                Some(e) => write!(f, "FTP NAK {code:?} errno={e}"),
                None => write!(f, "FTP NAK {code:?}"),
            },
            Self::Timeout => write!(f, "FTP timed out"),
            Self::PathTooLong => write!(f, "FTP path too long"),
            Self::Io(s) => write!(f, "FTP I/O: {s}"),
        }
    }
}

impl std::error::Error for FtpError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_packet() {
        let p = FtpPacket::new(7, 1, Opcode::ListDirectory, 2, b"APM/scripts".to_vec());
        let enc = p.encode();
        let dec = FtpPacket::decode(&enc).unwrap();
        assert_eq!(dec.seq, 7);
        assert_eq!(dec.session, 1);
        assert_eq!(dec.opcode, Opcode::ListDirectory);
        assert_eq!(dec.offset, 2);
        assert_eq!(dec.data, b"APM/scripts");
    }

    #[test]
    fn parse_dir_entries() {
        let raw = b"Fhello.lua\t42\0Dsubdir\t0\0Sbad\tname\0";
        let entries = parse_directory_entries(raw);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].kind, EntryKind::File);
        assert_eq!(entries[0].name, "hello.lua");
        assert_eq!(entries[0].size, Some(42));
        assert_eq!(entries[1].kind, EntryKind::Directory);
        assert_eq!(entries[2].kind, EntryKind::Skip);
    }

    #[test]
    fn script_path_joins() {
        assert_eq!(script_path("hi.lua"), "APM/scripts/hi.lua");
        assert_eq!(script_path("APM/scripts/hi.lua"), "APM/scripts/hi.lua");
        assert_eq!(
            script_path_candidates("hi.lua"),
            vec!["APM/scripts/hi.lua", "scripts/hi.lua"]
        );
    }
}
