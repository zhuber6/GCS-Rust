//! UI-facing telemetry snapshot (Tauri events + HTTP bridge).

use crate::state::VehicleState;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub connected: bool,
    pub connection: String,
    pub system_id: Option<u8>,
    pub component_id: Option<u8>,
    pub mode: String,
    pub armed: bool,
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    pub alt_rel_m: Option<f32>,
    pub alt_msl_m: Option<f32>,
    pub roll_deg: Option<f32>,
    pub pitch_deg: Option<f32>,
    pub yaw_deg: Option<f32>,
    pub voltage_v: Option<f32>,
    pub summary: String,
}

impl TelemetrySnapshot {
    pub fn disconnected(connection: &str) -> Self {
        Self {
            connected: false,
            connection: connection.to_string(),
            system_id: None,
            component_id: None,
            mode: "—".into(),
            armed: false,
            lat_deg: None,
            lon_deg: None,
            alt_rel_m: None,
            alt_msl_m: None,
            roll_deg: None,
            pitch_deg: None,
            yaw_deg: None,
            voltage_v: None,
            summary: "disconnected".into(),
        }
    }

    pub fn from_state(connection: &str, state: &VehicleState) -> Self {
        Self {
            connected: state.is_locked(),
            connection: connection.to_string(),
            system_id: state.system_id,
            component_id: state.component_id,
            mode: state.mode.to_string(),
            armed: state.armed,
            lat_deg: state.position.map(|p| p.lat_deg),
            lon_deg: state.position.map(|p| p.lon_deg),
            alt_rel_m: state.position.map(|p| p.relative_alt_m),
            alt_msl_m: state.position.map(|p| p.alt_msl_m),
            roll_deg: state.attitude.map(|a| a.roll_deg),
            pitch_deg: state.attitude.map(|a| a.pitch_deg),
            yaw_deg: state.attitude.map(|a| a.yaw_deg),
            voltage_v: state.battery.map(|b| b.voltage_v),
            summary: state.summary_line(),
        }
    }
}
