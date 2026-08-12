//! Core types and helpers for a single-drone ArduPilot GCS.

#[allow(deprecated)]
use mavlink::dialects::ardupilotmega::{
    MavAutopilot, MavDataStream, MavMessage, MavModeFlag, MavState, MavType, HEARTBEAT_DATA,
    REQUEST_DATA_STREAM_DATA,
};
use mavlink::error::MessageReadError;
use mavlink::{Connection, MavConnection, MavHeader, MavlinkVersion};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use thiserror::Error;

/// Default Mission Planner–compatible UDP listen address.
pub const DEFAULT_CONNECTION: &str = "udpin:0.0.0.0:14550";

/// Typical GCS system id (Mission Planner / QGC convention).
pub const GCS_SYSTEM_ID: u8 = 255;

/// Typical GCS component id.
pub const GCS_COMPONENT_ID: u8 = 190;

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
}

/// Open a MAVLink connection string (`udpin:…`, `tcpout:…`, etc.).
pub fn connect(connection: &str) -> Result<Connection<MavMessage>, GcsError> {
    let mut conn = mavlink::connect::<MavMessage>(connection).map_err(|source| GcsError::Connect {
        connection: connection.to_string(),
        source,
    })?;
    // ArduPilot SITL / modern vehicles use MAVLink 2 by default.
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

/// Request all data streams at `rate_hz` from the vehicle.
///
/// `REQUEST_DATA_STREAM` is deprecated in MAVLink but still widely honored by ArduPilot,
/// including SITL — fine for iteration 0.
#[allow(deprecated)]
pub fn request_all_data_streams(target_system: u8, target_component: u8, rate_hz: u16) -> MavMessage {
    MavMessage::REQUEST_DATA_STREAM(REQUEST_DATA_STREAM_DATA {
        target_system,
        target_component,
        req_stream_id: MavDataStream::MAV_DATA_STREAM_ALL as u8,
        req_message_rate: rate_hz,
        start_stop: 1,
    })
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
        _ => None,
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

/// Run the iteration-0 receive loop: GCS heartbeats, stream request, print telemetry.
///
/// Blocks until the connection fails or the process is interrupted.
pub fn run_link_loop(
    connection: &str,
    stream_rate_hz: u16,
    mut on_line: impl FnMut(String),
) -> Result<(), GcsError> {
    on_line(format!("connecting to {connection} …"));
    let conn = Arc::new(connect(connection)?);
    on_line("connected; waiting for vehicle HEARTBEAT (start SITL if needed)".into());

    // Periodic GCS heartbeat so the vehicle / MAVProxy knows we are alive.
    {
        let conn = Arc::clone(&conn);
        thread::spawn(move || {
            let mut seq: u8 = 0;
            loop {
                let header = gcs_header(seq);
                seq = seq.wrapping_add(1);
                if let Err(e) = conn.send(&header, &gcs_heartbeat()) {
                    eprintln!("GCS heartbeat send failed: {e}");
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
        });
    }

    let mut vehicle_sys: Option<u8> = None;
    let mut vehicle_comp: Option<u8> = None;
    let mut streams_requested = false;
    let mut last_status = Instant::now();
    let mut rx_count: u64 = 0;

    loop {
        match conn.recv() {
            Ok((header, msg)) => {
                rx_count += 1;

                if vehicle_sys.is_none() && is_vehicle_heartbeat(&header, &msg) {
                    vehicle_sys = Some(header.system_id);
                    vehicle_comp = Some(header.component_id);
                    on_line(format!(
                        "locked onto vehicle sys={} comp={}",
                        header.system_id, header.component_id
                    ));
                }

                if !streams_requested {
                    if let (Some(sys), Some(comp)) = (vehicle_sys, vehicle_comp) {
                        let header_tx = gcs_header(0);
                        conn.send(
                            &header_tx,
                            &request_all_data_streams(sys, comp, stream_rate_hz),
                        )?;
                        streams_requested = true;
                        on_line(format!(
                            "requested DATA_STREAM_ALL @ {stream_rate_hz} Hz from sys={sys} comp={comp}"
                        ));
                    }
                }

                if let Some(line) = summarize_message(&header, &msg) {
                    on_line(line);
                } else if last_status.elapsed() >= Duration::from_secs(5) {
                    on_line(format!(
                        "… received {rx_count} messages (showing HEARTBEAT/GPS/ATTITUDE/SYS_STATUS/STATUSTEXT)"
                    ));
                    last_status = Instant::now();
                }
            }
            Err(MessageReadError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(MessageReadError::Io(e)) => return Err(GcsError::Io(e)),
            Err(_) => {
                // Parse / CRC errors: ignore and keep reading (common on UDP).
            }
        }
    }
}

pub use mavlink;
