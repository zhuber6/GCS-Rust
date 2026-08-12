//! Local HTTP bridge so the React UI can run in a normal browser during development.

use gcs_core::{CopterMode, Vehicle, VehicleState, DEFAULT_SITL_CONNECTION};
use serde::{Deserialize, Serialize};
use std::io::{self, Cursor};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

struct BridgeState {
    vehicle: Mutex<Option<Arc<Vehicle>>>,
    connection: Mutex<String>,
}

impl Default for BridgeState {
    fn default() -> Self {
        Self {
            vehicle: Mutex::new(None),
            connection: Mutex::new(DEFAULT_SITL_CONNECTION.to_string()),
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

#[derive(Debug, Deserialize, Default)]
struct ConnectArgs {
    connection: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct ModeArgs {
    mode: Option<String>,
}

fn cors_headers() -> Vec<Header> {
    vec![
        Header::from_bytes("Access-Control-Allow-Origin", "*").unwrap(),
        Header::from_bytes("Access-Control-Allow-Methods", "GET, POST, OPTIONS").unwrap(),
        Header::from_bytes("Access-Control-Allow-Headers", "Content-Type").unwrap(),
        Header::from_bytes("Content-Type", "application/json").unwrap(),
    ]
}

fn json_response<T: Serialize>(value: &T) -> Response<Cursor<Vec<u8>>> {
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
                    let _ = v.poll();
                    json_response(&TelemetryDto::from_state(&connection, &v.snapshot()))
                }
                None => json_response(&TelemetryDto::disconnected(&connection)),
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
                    json_response(&TelemetryDto::from_state(&connection, &snap))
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
        _ => text_error(404, format!("unknown route {path}")),
    }
}

fn with_vehicle(
    state: &BridgeState,
    f: impl FnOnce(&Vehicle) -> Result<(), gcs_core::GcsError>,
) -> Response<Cursor<Vec<u8>>> {
    let guard = state.vehicle.lock().unwrap();
    let Some(v) = guard.as_ref() else {
        return text_error(400, "not connected");
    };
    match f(v) {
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

/// Blocking HTTP server for browser UI development.
pub fn run_bridge(bind: &str) -> Result<(), String> {
    let server = Server::http(bind).map_err(|e| e.to_string())?;
    let state = Arc::new(BridgeState::default());
    println!("gcs HTTP bridge listening on http://{bind}");
    println!("Open the Vite UI (http://localhost:1420) in a browser.");

    for mut request in server.incoming_requests() {
        let response = handle(&state, &mut request);
        let _ = request.respond(response);
    }
    Ok(())
}
