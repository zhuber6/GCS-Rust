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
}
