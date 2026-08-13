//! Low-level connection helpers and message utilities.

use mavlink::dialects::ardupilotmega::{
    MavAutopilot, MavMessage, MavModeFlag, MavState, MavType, HEARTBEAT_DATA,
};
use mavlink::{Connection, MavConnection, MavHeader, MavlinkVersion};

use crate::error::GcsError;

/// Default Mission Planner–compatible UDP listen address.
pub const DEFAULT_CONNECTION: &str = "udpin:0.0.0.0:14550";

/// Typical Docker SITL connection used by this repo.
pub const DEFAULT_SITL_CONNECTION: &str = "tcpout:127.0.0.1:5760";

/// Typical GCS system id (Mission Planner / QGC convention).
pub const GCS_SYSTEM_ID: u8 = 255;

/// Typical GCS component id.
pub const GCS_COMPONENT_ID: u8 = 190;

/// Open a MAVLink connection string (`udpin:…`, `tcpout:…`, `serial:…`, etc.).
///
/// Examples:
/// - `tcpout:127.0.0.1:5760` — Docker SITL (default)
/// - `udpin:0.0.0.0:14550` — UDP listen (Mission Planner–style)
/// - `serial:/dev/ttyUSB0:57600` — USB serial radio (Linux)
/// - `serial:COM3:57600` — USB serial radio (Windows)
pub fn connect(connection: &str) -> Result<Connection<MavMessage>, GcsError> {
    let mut conn =
        mavlink::connect::<MavMessage>(connection).map_err(|source| GcsError::Connect {
            connection: connection.to_string(),
            source,
        })?;
    conn.set_protocol_version(MavlinkVersion::V2);
    Ok(conn)
}

/// GCS heartbeat (identifies us as a ground station, not a vehicle).
pub fn gcs_heartbeat() -> MavMessage {
    MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        custom_mode: 0,
        mavtype: MavType::MAV_TYPE_GCS,
        autopilot: MavAutopilot::MAV_AUTOPILOT_INVALID,
        base_mode: MavModeFlag::empty(),
        system_status: MavState::MAV_STATE_ACTIVE,
        mavlink_version: 3,
    })
}

/// Header used when sending from this GCS.
pub fn gcs_header(sequence: u8) -> MavHeader {
    MavHeader {
        system_id: GCS_SYSTEM_ID,
        component_id: GCS_COMPONENT_ID,
        sequence,
    }
}

/// True if this heartbeat looks like an autopilot vehicle (not another GCS).
pub fn is_vehicle_heartbeat(header: &MavHeader, msg: &MavMessage) -> bool {
    match msg {
        MavMessage::HEARTBEAT(hb) => {
            header.system_id != GCS_SYSTEM_ID
                && !matches!(
                    hb.mavtype,
                    MavType::MAV_TYPE_GCS | MavType::MAV_TYPE_ONBOARD_CONTROLLER
                )
                && !matches!(hb.autopilot, MavAutopilot::MAV_AUTOPILOT_INVALID)
        }
        _ => false,
    }
}

/// Short human-readable summary of interesting messages.
pub fn summarize_message(header: &MavHeader, msg: &MavMessage) -> Option<String> {
    match msg {
        MavMessage::HEARTBEAT(hb) => Some(format!(
            "HEARTBEAT sys={} comp={} type={:?} autopilot={:?} base_mode={:?} custom_mode={} status={:?}",
            header.system_id,
            header.component_id,
            hb.mavtype,
            hb.autopilot,
            hb.base_mode,
            hb.custom_mode,
            hb.system_status
        )),
        MavMessage::GLOBAL_POSITION_INT(gp) => Some(format!(
            "GLOBAL_POSITION_INT sys={} lat={:.7} lon={:.7} alt_msl_m={:.1} rel_alt_m={:.1}",
            header.system_id,
            gp.lat as f64 / 1e7,
            gp.lon as f64 / 1e7,
            gp.alt as f64 / 1000.0,
            gp.relative_alt as f64 / 1000.0
        )),
        MavMessage::ATTITUDE(att) => Some(format!(
            "ATTITUDE sys={} roll_deg={:.1} pitch_deg={:.1} yaw_deg={:.1}",
            header.system_id,
            att.roll.to_degrees(),
            att.pitch.to_degrees(),
            att.yaw.to_degrees()
        )),
        MavMessage::SYS_STATUS(sys) => Some(format!(
            "SYS_STATUS sys={} voltage_v={:.2} current_cA={} battery_remaining=%{}",
            header.system_id,
            sys.voltage_battery as f64 / 1000.0,
            sys.current_battery,
            sys.battery_remaining
        )),
        MavMessage::GPS_RAW_INT(gps) => Some(format!(
            "GPS_RAW_INT sys={} fix={:?} sats={} lat={:.7} lon={:.7}",
            header.system_id,
            gps.fix_type,
            gps.satellites_visible,
            gps.lat as f64 / 1e7,
            gps.lon as f64 / 1e7
        )),
        MavMessage::STATUSTEXT(st) => {
            let text = st.text.to_str().unwrap_or("").trim();
            Some(format!(
                "STATUSTEXT sys={} severity={:?}: {}",
                header.system_id, st.severity, text
            ))
        }
        MavMessage::COMMAND_ACK(ack) => Some(format!(
            "COMMAND_ACK sys={} command={:?} result={:?}",
            header.system_id, ack.command, ack.result
        )),
        MavMessage::PARAM_VALUE(p) => {
            let name = crate::params::param_id_to_string(&p.param_id);
            Some(format!(
                "PARAM_VALUE sys={} {name}={} idx={}/{} type={:?}",
                header.system_id, p.param_value, p.param_index, p.param_count, p.param_type
            ))
        }
        MavMessage::MISSION_COUNT(c) => Some(format!(
            "MISSION_COUNT sys={} count={}",
            header.system_id, c.count
        )),
        MavMessage::MISSION_ITEM_INT(i) => Some(format!(
            "MISSION_ITEM_INT sys={} seq={} cmd={:?} lat={:.7} lon={:.7} alt={:.1}",
            header.system_id,
            i.seq,
            i.command,
            i.x as f64 / 1e7,
            i.y as f64 / 1e7,
            i.z
        )),
        MavMessage::MISSION_ACK(a) => Some(format!(
            "MISSION_ACK sys={} result={:?}",
            header.system_id, a.mavtype
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gcs_heartbeat_is_not_vehicle() {
        let header = gcs_header(0);
        let msg = gcs_heartbeat();
        assert!(!is_vehicle_heartbeat(&header, &msg));
    }
}
