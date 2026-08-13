//! UI-facing telemetry snapshot (Tauri events + HTTP bridge).

use crate::state::VehicleState;
use serde::Serialize;
use std::time::Duration;

/// Heartbeats older than this are treated as a lost link for UI / preflight.
pub const LINK_STALE_AFTER: Duration = Duration::from_secs(3);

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
    pub gps_sats: Option<u8>,
    pub gps_fix: Option<String>,
    pub home_lat_deg: Option<f64>,
    pub home_lon_deg: Option<f64>,
    pub airspeed_m_s: Option<f32>,
    pub groundspeed_m_s: Option<f32>,
    pub climb_m_s: Option<f32>,
    /// Age of last vehicle HEARTBEAT in milliseconds, if any.
    pub heartbeat_age_ms: Option<u64>,
    pub rx_count: u64,
    /// True when locked and last heartbeat is fresher than [`LINK_STALE_AFTER`].
    pub link_ok: bool,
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
            gps_sats: None,
            gps_fix: None,
            home_lat_deg: None,
            home_lon_deg: None,
            airspeed_m_s: None,
            groundspeed_m_s: None,
            climb_m_s: None,
            heartbeat_age_ms: None,
            rx_count: 0,
            link_ok: false,
            summary: "disconnected".into(),
        }
    }

    pub fn from_state(connection: &str, state: &VehicleState) -> Self {
        let heartbeat_age_ms = state.last_heartbeat.map(|t| t.elapsed().as_millis() as u64);
        let link_ok = state.is_locked()
            && state
                .last_heartbeat
                .is_some_and(|t| t.elapsed() <= LINK_STALE_AFTER);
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
            gps_sats: state.gps.map(|g| g.satellites),
            gps_fix: state.gps.map(|g| g.fix_label()),
            home_lat_deg: state.home.map(|p| p.lat_deg),
            home_lon_deg: state.home.map(|p| p.lon_deg),
            airspeed_m_s: state.vfr.map(|v| v.airspeed_m_s),
            groundspeed_m_s: state
                .vfr
                .map(|v| v.groundspeed_m_s)
                .or_else(|| state.velocity.map(|v| v.groundspeed_m_s)),
            climb_m_s: state
                .vfr
                .map(|v| v.climb_m_s)
                .or_else(|| state.velocity.map(|v| v.climb_m_s)),
            heartbeat_age_ms,
            rx_count: state.rx_count,
            link_ok,
            summary: state.summary_line(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::VehicleState;
    use std::time::{Duration, Instant};

    #[test]
    fn link_ok_requires_fresh_heartbeat() {
        let mut state = VehicleState {
            system_id: Some(1),
            component_id: Some(1),
            last_heartbeat: Some(Instant::now()),
            ..Default::default()
        };
        let ok = TelemetrySnapshot::from_state("tcpout:127.0.0.1:5760", &state);
        assert!(ok.link_ok);
        assert!(ok.heartbeat_age_ms.is_some());

        state.last_heartbeat = Some(Instant::now() - Duration::from_secs(5));
        let stale = TelemetrySnapshot::from_state("tcpout:127.0.0.1:5760", &state);
        assert!(!stale.link_ok);
        assert!(stale.heartbeat_age_ms.unwrap() >= 5000);
    }
}
