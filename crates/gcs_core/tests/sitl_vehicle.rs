//! Optional live SITL checks. Ignored by default; run with:
//!   GCS_SITL_TEST=1 cargo test -p gcs_core --test sitl_vehicle -- --ignored --nocapture

use gcs_core::{CopterMode, Vehicle};
use std::time::Duration;

fn sitl_enabled() -> bool {
    std::env::var("GCS_SITL_TEST").ok().as_deref() == Some("1")
}

#[test]
#[ignore = "requires Docker SITL on tcpout:127.0.0.1:5760; enable with GCS_SITL_TEST=1"]
fn sitl_lock_and_set_guided() {
    if !sitl_enabled() {
        eprintln!("skipping: set GCS_SITL_TEST=1");
        return;
    }

    let v = Vehicle::connect("tcpout:127.0.0.1:5760").expect("connect SITL");
    v.wait_for_heartbeat(Duration::from_secs(30))
        .expect("heartbeat");
    assert!(v.snapshot().is_locked());

    v.request_streams(4).expect("streams");
    v.set_mode(CopterMode::Guided).expect("set guided");

    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        let _ = v.poll();
        if v.snapshot().mode == CopterMode::Guided {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!(
        "mode did not become GUIDED; last state: {}",
        v.snapshot().summary_line()
    );
}

#[test]
#[ignore = "requires Docker SITL on tcpout:127.0.0.1:5760; enable with GCS_SITL_TEST=1"]
fn sitl_param_get_and_set_rtl_alt() {
    if !sitl_enabled() {
        eprintln!("skipping: set GCS_SITL_TEST=1");
        return;
    }

    let v = Vehicle::connect("tcpout:127.0.0.1:5760").expect("connect SITL");
    v.wait_for_heartbeat(Duration::from_secs(30))
        .expect("heartbeat");

    let original = v
        .fetch_param("RTL_ALT", Duration::from_secs(5))
        .expect("fetch RTL_ALT");
    assert!(original.value >= 0.0);

    let new_val = if (original.value - 1500.0).abs() < 1.0 {
        1600.0
    } else {
        1500.0
    };
    let set = v
        .set_param("RTL_ALT", new_val, Duration::from_secs(5))
        .expect("set RTL_ALT");
    assert!(
        (set.value - new_val).abs() < 1.0,
        "expected ~{new_val}, got {}",
        set.value
    );

    // Restore original value so repeated runs stay stable.
    let _ = v
        .set_param("RTL_ALT", original.value, Duration::from_secs(5))
        .expect("restore RTL_ALT");
}

#[test]
#[ignore = "requires Docker SITL on tcpout:127.0.0.1:5760; enable with GCS_SITL_TEST=1"]
fn sitl_mission_clear_upload_download() {
    if !sitl_enabled() {
        eprintln!("skipping: set GCS_SITL_TEST=1");
        return;
    }

    use gcs_core::Mission;

    let v = Vehicle::connect("tcpout:127.0.0.1:5760").expect("connect SITL");
    v.wait_for_heartbeat(Duration::from_secs(30))
        .expect("heartbeat");
    // Warm position/telemetry briefly.
    let _ = v.poll();
    std::thread::sleep(Duration::from_millis(500));
    let _ = v.poll();

    v.clear_mission(Duration::from_secs(10))
        .expect("clear mission");

    let (lat, lon) = v
        .snapshot()
        .position
        .map(|p| (p.lat_deg, p.lon_deg))
        .unwrap_or((42.3898, -71.1476));
    let demo = Mission::demo_around(lat, lon, 25.0);
    v.upload_mission(&demo, Duration::from_secs(30), |_, _| {})
        .expect("upload demo");

    let downloaded = v
        .download_mission(Duration::from_secs(30), |_, _| {})
        .expect("download mission");
    assert_eq!(downloaded.len(), demo.len());
    assert!(downloaded.home().is_some());
    assert_eq!(downloaded.waypoints().count(), 3);
}
