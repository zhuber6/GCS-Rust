//! Smoke test: UDP MAVLink round-trip without ArduPilot SITL.

use gcs_core::{gcs_header, gcs_heartbeat, is_vehicle_heartbeat, summarize_message};
use mavlink::dialects::ardupilotmega::{
    MavAutopilot, MavMessage, MavModeFlag, MavState, MavType, HEARTBEAT_DATA,
};
use mavlink::{MavConnection, MavHeader};
use std::net::UdpSocket;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

fn free_udp_port() -> u16 {
    let sock = UdpSocket::bind("127.0.0.1:0").expect("bind ephemeral");
    sock.local_addr().unwrap().port()
}

#[test]
fn udp_round_trip_heartbeat() {
    let port = free_udp_port();
    let listen = format!("udpin:127.0.0.1:{port}");
    let send_addr = format!("udpout:127.0.0.1:{port}");

    let listener = Arc::new(gcs_core::connect(&listen).expect("udpin connect"));
    let listener2 = Arc::clone(&listener);

    let join = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match listener2.recv() {
                Ok((header, msg)) => {
                    let line = summarize_message(&header, &msg);
                    assert!(line.is_some(), "expected summarized HEARTBEAT");
                    assert_eq!(header.system_id, 1);
                    return;
                }
                Err(_) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => panic!("recv failed: {e}"),
            }
        }
    });

    // Give the listener a moment to bind.
    thread::sleep(Duration::from_millis(100));

    let sender = gcs_core::connect(&send_addr).expect("udpout connect");
    let vehicle_hb = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
        custom_mode: 0,
        mavtype: MavType::MAV_TYPE_QUADROTOR,
        autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
        base_mode: MavModeFlag::empty(),
        system_status: MavState::MAV_STATE_STANDBY,
        mavlink_version: 3,
    });
    let header = MavHeader {
        system_id: 1,
        component_id: 1,
        sequence: 0,
    };
    sender.send(&header, &vehicle_hb).expect("send heartbeat");

    // Also exercise GCS heartbeat builder.
    let _ = sender.send(&gcs_header(1), &gcs_heartbeat());

    assert!(is_vehicle_heartbeat(&header, &vehicle_hb));
    join.join().expect("listener thread");
}
