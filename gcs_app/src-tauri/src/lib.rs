//! Tauri shell over `gcs_core::Vehicle`.
//!
//! Assumption (PLAN open decision #1): keep blocking `Vehicle` behind a mutex and a
//! background poll thread that emits `telemetry` events. Revisit async if this starves UI.
//! Mission/param exchanges take `Vehicle`'s protocol lock so this poller skips recv.

use gcs_core::{CopterMode, MissionDto, TelemetrySnapshot, Vehicle, DEFAULT_SITL_CONNECTION};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

struct GcsState {
    vehicle: Mutex<Option<Arc<Vehicle>>>,
    connection: Mutex<String>,
    poll_started: AtomicBool,
}

impl Default for GcsState {
    fn default() -> Self {
        Self {
            vehicle: Mutex::new(None),
            connection: Mutex::new(DEFAULT_SITL_CONNECTION.to_string()),
            poll_started: AtomicBool::new(false),
        }
    }
}

fn ensure_poller(app: AppHandle, state: Arc<GcsState>) {
    if state
        .poll_started
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    thread::spawn(move || loop {
        let connection = state.connection.lock().expect("connection lock").clone();
        let vehicle = state.vehicle.lock().expect("vehicle lock").clone();
        if let Some(v) = vehicle {
            let _ = v.poll();
            let dto = TelemetrySnapshot::from_state(&connection, &v.snapshot());
            let _ = app.emit("telemetry", dto);
        } else {
            let _ = app.emit("telemetry", TelemetrySnapshot::disconnected(&connection));
        }
        thread::sleep(Duration::from_millis(250));
    });
}

#[tauri::command]
fn default_connection() -> String {
    DEFAULT_SITL_CONNECTION.to_string()
}

#[tauri::command]
fn connect(
    app: AppHandle,
    state: State<Arc<GcsState>>,
    connection: String,
) -> Result<TelemetrySnapshot, String> {
    {
        let mut slot = state.vehicle.lock().map_err(|e| e.to_string())?;
        *slot = None;
    }

    let vehicle = Vehicle::connect(&connection).map_err(|e| e.to_string())?;
    vehicle
        .wait_for_heartbeat(Duration::from_secs(30))
        .map_err(|e| e.to_string())?;
    vehicle.request_streams(4).map_err(|e| e.to_string())?;

    let snap = vehicle.snapshot();
    let arc = Arc::new(vehicle);
    {
        *state.connection.lock().map_err(|e| e.to_string())? = connection.clone();
        *state.vehicle.lock().map_err(|e| e.to_string())? = Some(Arc::clone(&arc));
    }
    ensure_poller(app, Arc::clone(&state));
    Ok(TelemetrySnapshot::from_state(&connection, &snap))
}

#[tauri::command]
fn disconnect(state: State<Arc<GcsState>>) -> Result<(), String> {
    let mut slot = state.vehicle.lock().map_err(|e| e.to_string())?;
    *slot = None;
    Ok(())
}

#[tauri::command]
fn telemetry(state: State<Arc<GcsState>>) -> Result<TelemetrySnapshot, String> {
    let connection = state.connection.lock().map_err(|e| e.to_string())?.clone();
    let vehicle = state.vehicle.lock().map_err(|e| e.to_string())?.clone();
    match vehicle {
        Some(v) => {
            let _ = v.poll();
            Ok(TelemetrySnapshot::from_state(&connection, &v.snapshot()))
        }
        None => Ok(TelemetrySnapshot::disconnected(&connection)),
    }
}

fn with_vehicle<T>(
    state: &GcsState,
    f: impl FnOnce(&Vehicle) -> Result<T, gcs_core::GcsError>,
) -> Result<T, String> {
    // Clone Arc and drop the session mutex before long protocol work so the
    // telemetry poller can keep calling Vehicle::poll (protocol lock skips recv).
    let vehicle = {
        let guard = state.vehicle.lock().map_err(|e| e.to_string())?;
        guard
            .as_ref()
            .cloned()
            .ok_or_else(|| "not connected".to_string())?
    };
    f(&vehicle).map_err(|e| e.to_string())
}

#[tauri::command]
fn arm(state: State<Arc<GcsState>>) -> Result<(), String> {
    with_vehicle(&state, |v| v.arm())
}

#[tauri::command]
fn disarm(state: State<Arc<GcsState>>) -> Result<(), String> {
    with_vehicle(&state, |v| v.disarm())
}

#[tauri::command]
fn set_mode(state: State<Arc<GcsState>>, mode: String) -> Result<(), String> {
    let mode: CopterMode = mode
        .parse()
        .map_err(|e: gcs_core::GcsError| e.to_string())?;
    with_vehicle(&state, |v| v.set_mode(mode))
}

#[tauri::command]
fn rtl(state: State<Arc<GcsState>>) -> Result<(), String> {
    with_vehicle(&state, |v| v.rtl())
}

#[tauri::command]
fn land(state: State<Arc<GcsState>>) -> Result<(), String> {
    with_vehicle(&state, |v| v.land())
}

#[tauri::command]
fn takeoff(state: State<Arc<GcsState>>, altitude_m: Option<f32>) -> Result<(), String> {
    let alt = altitude_m.unwrap_or(10.0);
    with_vehicle(&state, |v| v.takeoff(alt))
}

#[tauri::command]
fn mission(state: State<Arc<GcsState>>) -> Result<MissionDto, String> {
    with_vehicle(&state, |v| {
        Ok(MissionDto::from_mission(&v.mission_snapshot()))
    })
}

#[tauri::command]
fn mission_download(state: State<Arc<GcsState>>) -> Result<MissionDto, String> {
    with_vehicle(&state, |v| {
        let m = v.download_mission(Duration::from_secs(30), |_, _| {})?;
        Ok(MissionDto::from_mission(&m))
    })
}

#[tauri::command]
fn mission_upload(
    state: State<Arc<GcsState>>,
    items: Vec<gcs_core::MissionItemDto>,
) -> Result<MissionDto, String> {
    let dto = MissionDto { items };
    let mission = dto.to_mission().map_err(|e| e.to_string())?;
    with_vehicle(&state, |v| {
        v.upload_mission(&mission, Duration::from_secs(30), |_, _| {})?;
        Ok(MissionDto::from_mission(&v.mission_snapshot()))
    })
}

#[tauri::command]
fn mission_clear(state: State<Arc<GcsState>>) -> Result<MissionDto, String> {
    with_vehicle(&state, |v| {
        v.clear_mission(Duration::from_secs(10))?;
        Ok(MissionDto::default())
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = Arc::new(GcsState::default());
    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            default_connection,
            connect,
            disconnect,
            telemetry,
            arm,
            disarm,
            set_mode,
            rtl,
            land,
            takeoff,
            mission,
            mission_download,
            mission_upload,
            mission_clear,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
