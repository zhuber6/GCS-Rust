//! HTTP bridge for the browser UI (`gcs_cli serve` / `./scripts/ui_browser.sh`).
//!
//! Same `Vehicle` session as the CLI. Long mission/param/FTP ops clone `Arc<Vehicle>`
//! and drop the session mutex so the poller can keep draining telemetry.

use gcs_core::{CopterMode, MissionDto, TelemetrySnapshot, Vehicle, DEFAULT_SITL_CONNECTION};
use serde::Deserialize;
use std::io::{self, Cursor};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

struct BridgeState {
    vehicle: Mutex<Option<Arc<Vehicle>>>,
    connection: Mutex<String>,
    poll_started: AtomicBool,
}

impl Default for BridgeState {
    fn default() -> Self {
        Self {
            vehicle: Mutex::new(None),
            connection: Mutex::new(DEFAULT_SITL_CONNECTION.to_string()),
            poll_started: AtomicBool::new(false),
        }
    }
}

fn ensure_poller(state: Arc<BridgeState>) {
    if state
        .poll_started
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    thread::spawn(move || loop {
        let vehicle = state.vehicle.lock().unwrap().clone();
        if let Some(v) = vehicle {
            let _ = v.poll();
        }
        thread::sleep(Duration::from_millis(50));
    });
}

#[derive(Debug, Deserialize, Default)]
struct ConnectArgs {
    connection: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct ModeArgs {
    mode: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct TakeoffArgs {
    #[serde(alias = "altitudeM")]
    altitude_m: Option<f32>,
}

fn cors_headers() -> Vec<Header> {
    vec![
        Header::from_bytes("Access-Control-Allow-Origin", "*").unwrap(),
        Header::from_bytes("Access-Control-Allow-Methods", "GET, POST, OPTIONS").unwrap(),
        Header::from_bytes("Access-Control-Allow-Headers", "Content-Type").unwrap(),
        Header::from_bytes("Content-Type", "application/json").unwrap(),
    ]
}

fn json_response<T: serde::Serialize>(value: &T) -> Response<Cursor<Vec<u8>>> {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    let len = body.len();
    Response::new(
        StatusCode(200),
        cors_headers(),
        Cursor::new(body),
        Some(len),
        None,
    )
}

fn text_error(status: u16, msg: impl Into<String>) -> Response<Cursor<Vec<u8>>> {
    let body = serde_json::json!({ "error": msg.into() })
        .to_string()
        .into_bytes();
    let len = body.len();
    let mut headers = cors_headers();
    Response::new(
        StatusCode(status),
        {
            headers.push(Header::from_bytes("Content-Type", "application/json").unwrap());
            headers
        },
        Cursor::new(body),
        Some(len),
        None,
    )
}

fn read_body(request: &mut Request) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    io::Read::read_to_end(request.as_reader(), &mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn handle(state: &BridgeState, request: &mut Request) -> Response<Cursor<Vec<u8>>> {
    if *request.method() == Method::Options {
        return Response::new(
            StatusCode(204),
            cors_headers(),
            Cursor::new(Vec::new()),
            Some(0),
            None,
        );
    }

    let path = request.url().split('?').next().unwrap_or("/");
    let path = path.trim_end_matches('/');
    let path = if path.is_empty() { "/" } else { path };

    match (request.method(), path) {
        (Method::Get, "/") | (Method::Get, "/health") => {
            json_response(&serde_json::json!({ "ok": true, "service": "gcs_bridge" }))
        }
        (Method::Post, "/default_connection") | (Method::Get, "/default_connection") => {
            json_response(&DEFAULT_SITL_CONNECTION)
        }
        (Method::Post, "/telemetry") | (Method::Get, "/telemetry") => {
            let connection = state.connection.lock().unwrap().clone();
            let vehicle = state.vehicle.lock().unwrap().clone();
            match vehicle {
                Some(v) => {
                    json_response(&TelemetrySnapshot::from_state(&connection, &v.snapshot()))
                }
                None => json_response(&TelemetrySnapshot::disconnected(&connection)),
            }
        }
        (Method::Post, "/connect") => {
            let body = match read_body(request) {
                Ok(b) => b,
                Err(e) => return text_error(400, e),
            };
            let args: ConnectArgs = serde_json::from_slice(&body).unwrap_or_default();
            let connection = args
                .connection
                .unwrap_or_else(|| DEFAULT_SITL_CONNECTION.to_string());

            {
                let mut slot = state.vehicle.lock().unwrap();
                *slot = None;
            }

            match Vehicle::connect(&connection).and_then(|v| {
                v.wait_for_heartbeat(Duration::from_secs(30))?;
                v.request_streams(4)?;
                Ok(v)
            }) {
                Ok(vehicle) => {
                    let snap = vehicle.snapshot();
                    let arc = Arc::new(vehicle);
                    *state.connection.lock().unwrap() = connection.clone();
                    *state.vehicle.lock().unwrap() = Some(Arc::clone(&arc));
                    json_response(&TelemetrySnapshot::from_state(&connection, &snap))
                }
                Err(e) => text_error(500, e.to_string()),
            }
        }
        (Method::Post, "/disconnect") => {
            *state.vehicle.lock().unwrap() = None;
            Response::new(
                StatusCode(204),
                cors_headers(),
                Cursor::new(Vec::new()),
                Some(0),
                None,
            )
        }
        (Method::Post, "/arm") => with_vehicle(state, |v| v.arm()),
        (Method::Post, "/disarm") => with_vehicle(state, |v| v.disarm()),
        (Method::Post, "/rtl") => with_vehicle(state, |v| v.rtl()),
        (Method::Post, "/land") => with_vehicle(state, |v| v.land()),
        (Method::Post, "/takeoff") => {
            let body = match read_body(request) {
                Ok(b) => b,
                Err(e) => return text_error(400, e),
            };
            let args: TakeoffArgs = serde_json::from_slice(&body).unwrap_or_default();
            let alt = args.altitude_m.unwrap_or(10.0);
            with_vehicle(state, |v| v.takeoff(alt))
        }
        (Method::Post, "/set_mode") => {
            let body = match read_body(request) {
                Ok(b) => b,
                Err(e) => return text_error(400, e),
            };
            let args: ModeArgs = match serde_json::from_slice(&body) {
                Ok(a) => a,
                Err(e) => return text_error(400, e.to_string()),
            };
            let Some(mode_str) = args.mode else {
                return text_error(400, "missing mode");
            };
            let mode: CopterMode = match mode_str.parse() {
                Ok(m) => m,
                Err(e) => return text_error(400, e.to_string()),
            };
            with_vehicle(state, |v| v.set_mode(mode))
        }
        (Method::Post, "/mission") | (Method::Get, "/mission") => with_vehicle_json(state, |v| {
            Ok(MissionDto::from_mission(&v.mission_snapshot()))
        }),
        (Method::Post, "/mission_download") => with_vehicle_json(state, |v| {
            let mission = v.download_mission(Duration::from_secs(30), |_, _| {})?;
            Ok(MissionDto::from_mission(&mission))
        }),
        (Method::Post, "/mission_upload") => {
            let body = match read_body(request) {
                Ok(b) => b,
                Err(e) => return text_error(400, e),
            };
            let dto: MissionDto = match serde_json::from_slice(&body) {
                Ok(d) => d,
                Err(e) => return text_error(400, e.to_string()),
            };
            let mission = match dto.to_mission() {
                Ok(m) => m,
                Err(e) => return text_error(400, e.to_string()),
            };
            with_vehicle_json(state, |v| {
                v.upload_mission(&mission, Duration::from_secs(30), |_, _| {})?;
                Ok(MissionDto::from_mission(&v.mission_snapshot()))
            })
        }
        (Method::Post, "/mission_clear") => with_vehicle_json(state, |v| {
            v.clear_mission(Duration::from_secs(10))?;
            Ok(MissionDto::default())
        }),
        _ => text_error(404, format!("unknown route {path}")),
    }
}

fn with_vehicle(
    state: &BridgeState,
    f: impl FnOnce(&Vehicle) -> Result<(), gcs_core::GcsError>,
) -> Response<Cursor<Vec<u8>>> {
    // Clone Arc and release the session mutex before protocol work so the
    // background poller can keep draining the link (see Vehicle::poll).
    let Some(vehicle) = state.vehicle.lock().unwrap().clone() else {
        return text_error(400, "not connected");
    };
    match f(&vehicle) {
        Ok(()) => Response::new(
            StatusCode(204),
            cors_headers(),
            Cursor::new(Vec::new()),
            Some(0),
            None,
        ),
        Err(e) => text_error(500, e.to_string()),
    }
}

fn with_vehicle_json<T: serde::Serialize>(
    state: &BridgeState,
    f: impl FnOnce(&Vehicle) -> Result<T, gcs_core::GcsError>,
) -> Response<Cursor<Vec<u8>>> {
    let Some(vehicle) = state.vehicle.lock().unwrap().clone() else {
        return text_error(400, "not connected");
    };
    match f(&vehicle) {
        Ok(value) => json_response(&value),
        Err(e) => text_error(500, e.to_string()),
    }
}

/// Blocking HTTP server for browser UI development.
pub fn run_bridge(bind: &str) -> Result<(), String> {
    let server = Server::http(bind).map_err(|e| e.to_string())?;
    let state = Arc::new(BridgeState::default());
    ensure_poller(Arc::clone(&state));
    println!("gcs HTTP bridge listening on http://{bind}");
    println!("Open the Vite UI (http://localhost:1420) in a browser.");

    for mut request in server.incoming_requests() {
        let response = handle(&state, &mut request);
        let _ = request.respond(response);
    }
    Ok(())
}
