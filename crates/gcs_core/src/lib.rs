//! Core types and helpers for a single-drone ArduPilot GCS.
//!
//! # Module layout
//!
//! - **Domain / pure logic:** [`state`], [`mode`], [`params`], [`mission`], [`commands`]
//! - **Transport helpers:** [`messages`]
//! - **Session facade:** [`vehicle`] (owns the link; orchestrates protocol exchanges)
//! - **Errors:** [`error`]
//!
//! Prefer extending domain modules with unit-tested pure functions, then adding thin
//! `Vehicle` methods that only sequence send/recv. Keep Tauri/UI out of this crate.

pub mod commands;
pub mod error;
pub mod legacy;
pub mod messages;
pub mod mission;
pub mod mode;
pub mod params;
pub mod state;
pub mod telemetry_snapshot;
pub mod vehicle;

pub use commands::{arm_disarm, land, request_all_data_streams, rtl, set_mode, takeoff};
pub use error::GcsError;
pub use legacy::run_link_loop;
pub use messages::{
    connect, gcs_header, gcs_heartbeat, is_vehicle_heartbeat, summarize_message,
    DEFAULT_CONNECTION, DEFAULT_SITL_CONNECTION, GCS_COMPONENT_ID, GCS_SYSTEM_ID,
};
pub use mission::{Mission, MissionError, MissionItem};
pub use mode::CopterMode;
pub use params::{Param, ParamFileError, ParamStore};
pub use state::{Attitude, Battery, Gps, Position, VehicleState};
pub use telemetry_snapshot::TelemetrySnapshot;
pub use vehicle::Vehicle;

pub use mavlink;
