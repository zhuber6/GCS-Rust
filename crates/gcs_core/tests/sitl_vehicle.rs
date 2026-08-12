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
