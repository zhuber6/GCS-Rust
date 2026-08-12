//! Tauri shell over `gcs_core::Vehicle`.
//!
//! Assumption (PLAN open decision #1): keep blocking `Vehicle` behind a mutex and a
//! background poll thread that emits `telemetry` events. Revisit async if this starves UI.

use gcs_core::{CopterMode, Vehicle, VehicleState, DEFAULT_SITL_CONNECTION};
use serde::Serialize;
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TelemetryDto {
    connected: bool,
    connection: String,
    system_id: Option<u8>,
    component_id: Option<u8>,
    mode: String,
    armed: bool,
    lat_deg: Option<f64>,
    lon_deg: Option<f64>,
    alt_rel_m: Option<f32>,
    voltage_v: Option<f32>,
    summary: String,
}

impl TelemetryDto {
    fn disconnected(connection: &str) -> Self {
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
            voltage_v: None,
            summary: "disconnected".into(),
        }
    }

    fn from_state(connection: &str, state: &VehicleState) -> Self {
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
            voltage_v: state.battery.map(|b| b.voltage_v),
            summary: state.summary_line(),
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
        let connection = state
            .connection
            .lock()
            .expect("connection lock")
            .clone();
        let vehicle = state.vehicle.lock().expect("vehicle lock").clone();
        if let Some(v) = vehicle {
            let _ = v.poll();
            let dto = TelemetryDto::from_state(&connection, &v.snapshot());
            let _ = app.emit("telemetry", dto);
        } else {
            let _ = app.emit("telemetry", TelemetryDto::disconnected(&connection));
        }
        thread::sleep(Duration::from_millis(250));
    });
}

#[tauri::command]
fn default_connection() -> String {
    DEFAULT_SITL_CONNECTION.to_string()
}

#[tauri::command]
fn connect(app: AppHandle, state: State<Arc<GcsState>>, connection: String) -> Result<TelemetryDto, String> {
    // Drop any previous vehicle first.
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
    Ok(TelemetryDto::from_state(&connection, &snap))
}

#[tauri::command]
fn disconnect(state: State<Arc<GcsState>>) -> Result<(), String> {
    let mut slot = state.vehicle.lock().map_err(|e| e.to_string())?;
    *slot = None;
    Ok(())
}

#[tauri::command]
fn telemetry(state: State<Arc<GcsState>>) -> Result<TelemetryDto, String> {
    let connection = state
        .connection
        .lock()
        .map_err(|e| e.to_string())?
        .clone();
    let vehicle = state.vehicle.lock().map_err(|e| e.to_string())?.clone();
    match vehicle {
        Some(v) => {
            let _ = v.poll();
            Ok(TelemetryDto::from_state(&connection, &v.snapshot()))
        }
        None => Ok(TelemetryDto::disconnected(&connection)),
    }
}

fn with_vehicle<T>(
    state: &GcsState,
    f: impl FnOnce(&Vehicle) -> Result<T, gcs_core::GcsError>,
) -> Result<T, String> {
    let guard = state.vehicle.lock().map_err(|e| e.to_string())?;
    let v = guard.as_ref().ok_or_else(|| "not connected".to_string())?;
    f(v).map_err(|e| e.to_string())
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
    let mode: CopterMode = mode.parse().map_err(|e: gcs_core::GcsError| e.to_string())?;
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = Arc::new(GcsState::default());
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
