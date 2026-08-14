//! Error types for gcs_core.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum GcsError {
    #[error("failed to connect to `{connection}`: {source}")]
    Connect {
        connection: String,
        #[source]
        source: std::io::Error,
    },
    #[error("MAVLink I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("MAVLink write error: {0}")]
    Write(#[from] mavlink::error::MessageWriteError),
    #[error("no vehicle locked yet (waiting for HEARTBEAT)")]
    NoVehicle,
    #[error("timed out waiting for vehicle HEARTBEAT")]
    HeartbeatTimeout,
    #[error("unknown flight mode: {0}")]
    UnknownMode(String),
    #[error("timed out waiting for parameters ({have}/{expected:?})")]
    ParamDownloadTimeout { have: usize, expected: Option<u16> },
    #[error("timed out waiting for parameter `{0}`")]
    ParamTimeout(String),
    #[error("parameter `{0}` not found in local store (download or fetch first)")]
    ParamNotFound(String),
    #[error("parameter file error: {0}")]
    ParamFile(#[from] crate::params::ParamFileError),
    #[error("mission error: {0}")]
    Mission(#[from] crate::mission::MissionError),
    #[error("timed out during mission {phase} ({have}/{expected:?})")]
    MissionTimeout {
        phase: &'static str,
        have: usize,
        expected: Option<u16>,
    },
    #[error("timed out waiting for COMMAND_ACK for {0:?}")]
    CommandTimeout(String),
    #[error("command {command} rejected: {result}")]
    CommandRejected { command: String, result: String },
    #[error("MAVLink FTP: {0}")]
    Ftp(#[from] crate::mavftp::FtpError),
}
