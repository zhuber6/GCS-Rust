//! Core types and helpers for a single-drone ArduPilot GCS.

pub mod commands;
pub mod error;
pub mod messages;
pub mod mode;
pub mod params;
pub mod state;
pub mod vehicle;

pub use commands::{arm_disarm, land, request_all_data_streams, rtl, set_mode, takeoff};
pub use error::GcsError;
pub use messages::{
    connect, gcs_header, gcs_heartbeat, is_vehicle_heartbeat, summarize_message,
    DEFAULT_CONNECTION, DEFAULT_SITL_CONNECTION, GCS_COMPONENT_ID, GCS_SYSTEM_ID,
};
pub use mode::CopterMode;
pub use params::{Param, ParamFileError, ParamStore};
pub use state::{Attitude, Battery, Gps, Position, VehicleState};
pub use vehicle::Vehicle;

pub use mavlink;

use mavlink::error::MessageReadError;
use mavlink::MavConnection;
use messages::connect as connect_msg;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Legacy iteration-0 receive loop (still used by smoke tests / simple dumps).
///
/// Prefer [`Vehicle`] for new code.
pub fn run_link_loop(
    connection: &str,
    stream_rate_hz: u16,
    mut on_line: impl FnMut(String),
) -> Result<(), GcsError> {
    on_line(format!("connecting to {connection} …"));
    let conn = Arc::new(connect_msg(connection)?);
    on_line("connected; waiting for vehicle HEARTBEAT (start SITL if needed)".into());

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
            Err(_) => {}
        }
    }
}
