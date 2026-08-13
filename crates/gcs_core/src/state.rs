//! Typed single-vehicle telemetry state.

use crate::mode::CopterMode;
use mavlink::dialects::ardupilotmega::{
    GpsFixType, MavAutopilot, MavMessage, MavModeFlag, MavState, MavType,
};
use mavlink::MavHeader;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_msl_m: f32,
    pub relative_alt_m: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attitude {
    pub roll_deg: f32,
    pub pitch_deg: f32,
    pub yaw_deg: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Battery {
    pub voltage_v: f32,
    pub current_a: Option<f32>,
    pub remaining_pct: Option<i8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gps {
    pub fix: GpsFixType,
    pub satellites: u8,
    pub lat_deg: f64,
    pub lon_deg: f64,
}

impl Gps {
    pub fn fix_label(self) -> String {
        let raw = format!("{:?}", self.fix);
        raw.strip_prefix("GPS_FIX_TYPE_")
            .unwrap_or(&raw)
            .to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Velocity {
    /// Horizontal ground speed (m/s).
    pub groundspeed_m_s: f32,
    /// Climb rate, positive up (m/s).
    pub climb_m_s: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VfrHud {
    pub airspeed_m_s: f32,
    pub groundspeed_m_s: f32,
    pub climb_m_s: f32,
}

/// Aggregated view of the locked vehicle.
#[derive(Debug, Clone, PartialEq)]
pub struct VehicleState {
    pub system_id: Option<u8>,
    pub component_id: Option<u8>,
    pub armed: bool,
    pub mode: CopterMode,
    pub custom_mode: u32,
    pub base_mode: MavModeFlag,
    pub system_status: Option<MavState>,
    pub mavtype: Option<MavType>,
    pub autopilot: Option<MavAutopilot>,
    pub position: Option<Position>,
    pub attitude: Option<Attitude>,
    pub battery: Option<Battery>,
    pub gps: Option<Gps>,
    pub home: Option<Position>,
    pub velocity: Option<Velocity>,
    pub vfr: Option<VfrHud>,
    pub last_heartbeat: Option<Instant>,
    pub last_update: Option<Instant>,
    pub rx_count: u64,
}

impl Default for VehicleState {
    fn default() -> Self {
        Self {
            system_id: None,
            component_id: None,
            armed: false,
            mode: CopterMode::Unknown(0),
            custom_mode: 0,
            base_mode: MavModeFlag::empty(),
            system_status: None,
            mavtype: None,
            autopilot: None,
            position: None,
            attitude: None,
            battery: None,
            gps: None,
            home: None,
            velocity: None,
            vfr: None,
            last_heartbeat: None,
            last_update: None,
            rx_count: 0,
        }
    }
}

impl VehicleState {
    pub fn is_locked(&self) -> bool {
        self.system_id.is_some()
    }

    pub fn summary_line(&self) -> String {
        let id = match (self.system_id, self.component_id) {
            (Some(s), Some(c)) => format!("sys={s} comp={c}"),
            _ => "unlocked".into(),
        };
        let pos = self
            .position
            .map(|p| {
                format!(
                    " lat={:.6} lon={:.6} alt_rel={:.1}m",
                    p.lat_deg, p.lon_deg, p.relative_alt_m
                )
            })
            .unwrap_or_default();
        let batt = self
            .battery
            .map(|b| format!(" batt={:.1}V", b.voltage_v))
            .unwrap_or_default();
        let gps = self
            .gps
            .map(|g| format!(" gps={:?}/{}", g.fix, g.satellites))
            .unwrap_or_default();
        format!(
            "[{id}] mode={} armed={}{pos}{batt}{gps} rx={}",
            self.mode, self.armed, self.rx_count
        )
    }

    /// Apply an inbound MAVLink message. Returns true if something meaningful changed.
    pub fn apply(&mut self, header: &MavHeader, msg: &MavMessage) -> bool {
        self.rx_count = self.rx_count.saturating_add(1);
        self.last_update = Some(Instant::now());

        match msg {
            MavMessage::HEARTBEAT(hb) => {
                if !is_vehicle_autopilot(header, hb.mavtype, hb.autopilot) {
                    return false;
                }
                let first = self.system_id.is_none();
                if first {
                    self.system_id = Some(header.system_id);
                    self.component_id = Some(header.component_id);
                } else if self.system_id != Some(header.system_id) {
                    return false;
                }
                self.armed = hb
                    .base_mode
                    .contains(MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED);
                self.base_mode = hb.base_mode;
                self.custom_mode = hb.custom_mode;
                self.mode = CopterMode::from_custom_mode(hb.custom_mode);
                self.system_status = Some(hb.system_status);
                self.mavtype = Some(hb.mavtype);
                self.autopilot = Some(hb.autopilot);
                self.last_heartbeat = Some(Instant::now());
                true
            }
            MavMessage::GLOBAL_POSITION_INT(gp) if self.accepts(header) => {
                self.position = Some(Position {
                    lat_deg: gp.lat as f64 / 1e7,
                    lon_deg: gp.lon as f64 / 1e7,
                    alt_msl_m: gp.alt as f32 / 1000.0,
                    relative_alt_m: gp.relative_alt as f32 / 1000.0,
                });
                let vx = gp.vx as f32 / 100.0;
                let vy = gp.vy as f32 / 100.0;
                let vz = gp.vz as f32 / 100.0; // MAVLink: positive down
                self.velocity = Some(Velocity {
                    groundspeed_m_s: (vx * vx + vy * vy).sqrt(),
                    climb_m_s: -vz,
                });
                true
            }
            MavMessage::VFR_HUD(hud) if self.accepts(header) => {
                self.vfr = Some(VfrHud {
                    airspeed_m_s: hud.airspeed,
                    groundspeed_m_s: hud.groundspeed,
                    climb_m_s: hud.climb,
                });
                true
            }
            MavMessage::HOME_POSITION(hp) if self.accepts(header) => {
                self.home = Some(Position {
                    lat_deg: hp.latitude as f64 / 1e7,
                    lon_deg: hp.longitude as f64 / 1e7,
                    alt_msl_m: hp.altitude as f32 / 1000.0,
                    relative_alt_m: 0.0,
                });
                true
            }
            MavMessage::ATTITUDE(att) if self.accepts(header) => {
                self.attitude = Some(Attitude {
                    roll_deg: att.roll.to_degrees(),
                    pitch_deg: att.pitch.to_degrees(),
                    yaw_deg: att.yaw.to_degrees(),
                });
                true
            }
            MavMessage::SYS_STATUS(sys) if self.accepts(header) => {
                let current = if sys.current_battery < 0 {
                    None
                } else {
                    Some(sys.current_battery as f32 / 100.0)
                };
                let remaining = if sys.battery_remaining < 0 {
                    None
                } else {
                    Some(sys.battery_remaining)
                };
                self.battery = Some(Battery {
                    voltage_v: sys.voltage_battery as f32 / 1000.0,
                    current_a: current,
                    remaining_pct: remaining,
                });
                true
            }
            MavMessage::GPS_RAW_INT(gps) if self.accepts(header) => {
                self.gps = Some(Gps {
                    fix: gps.fix_type,
                    satellites: gps.satellites_visible,
                    lat_deg: gps.lat as f64 / 1e7,
                    lon_deg: gps.lon as f64 / 1e7,
                });
                true
            }
            _ => false,
        }
    }

    fn accepts(&self, header: &MavHeader) -> bool {
        match self.system_id {
            Some(sys) => header.system_id == sys,
            None => false,
        }
    }
}

fn is_vehicle_autopilot(header: &MavHeader, mavtype: MavType, autopilot: MavAutopilot) -> bool {
    use crate::messages::GCS_SYSTEM_ID;
    header.system_id != GCS_SYSTEM_ID
        && !matches!(
            mavtype,
            MavType::MAV_TYPE_GCS | MavType::MAV_TYPE_ONBOARD_CONTROLLER
        )
        && !matches!(autopilot, MavAutopilot::MAV_AUTOPILOT_INVALID)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mavlink::dialects::ardupilotmega::{
        MavAutopilot, MavState, MavType, ATTITUDE_DATA, GLOBAL_POSITION_INT_DATA, HEARTBEAT_DATA,
        SYS_STATUS_DATA,
    };

    fn vehicle_hb(custom_mode: u32, armed: bool) -> (MavHeader, MavMessage) {
        let mut base = MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED
            | MavModeFlag::MAV_MODE_FLAG_STABILIZE_ENABLED;
        if armed {
            base |= MavModeFlag::MAV_MODE_FLAG_SAFETY_ARMED;
        }
        let header = MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 0,
        };
        let msg = MavMessage::HEARTBEAT(HEARTBEAT_DATA {
            custom_mode,
            mavtype: MavType::MAV_TYPE_QUADROTOR,
            autopilot: MavAutopilot::MAV_AUTOPILOT_ARDUPILOTMEGA,
            base_mode: base,
            system_status: MavState::MAV_STATE_ACTIVE,
            mavlink_version: 3,
        });
        (header, msg)
    }

    #[test]
    fn locks_on_heartbeat_and_tracks_mode() {
        let mut state = VehicleState::default();
        let (h, m) = vehicle_hb(4, false);
        assert!(state.apply(&h, &m));
        assert_eq!(state.system_id, Some(1));
        assert_eq!(state.mode, CopterMode::Guided);
        assert!(!state.armed);

        let (h2, m2) = vehicle_hb(4, true);
        assert!(state.apply(&h2, &m2));
        assert!(state.armed);
    }

    #[test]
    fn ignores_other_system_telemetry_until_locked() {
        let mut state = VehicleState::default();
        let header = MavHeader {
            system_id: 1,
            component_id: 1,
            sequence: 0,
        };
        let gp = MavMessage::GLOBAL_POSITION_INT(GLOBAL_POSITION_INT_DATA {
            time_boot_ms: 0,
            lat: 423_898_000,
            lon: -711_476_000,
            alt: 14_000,
            relative_alt: 0,
            vx: 0,
            vy: 0,
            vz: 0,
            hdg: 0,
        });
        assert!(!state.apply(&header, &gp));
        assert!(state.position.is_none());
    }

    #[test]
    fn applies_position_attitude_battery_after_lock() {
        let mut state = VehicleState::default();
        let (h, m) = vehicle_hb(0, false);
        state.apply(&h, &m);

        let gp = MavMessage::GLOBAL_POSITION_INT(GLOBAL_POSITION_INT_DATA {
            time_boot_ms: 0,
            lat: 423_898_000,
            lon: -711_476_000,
            alt: 14_000,
            relative_alt: 2500,
            vx: 0,
            vy: 0,
            vz: 0,
            hdg: 0,
        });
        assert!(state.apply(&h, &gp));
        let pos = state.position.unwrap();
        assert!((pos.lat_deg - 42.3898).abs() < 1e-6);
        assert!((pos.relative_alt_m - 2.5).abs() < 1e-3);

        let att = MavMessage::ATTITUDE(ATTITUDE_DATA {
            time_boot_ms: 0,
            roll: 0.1,
            pitch: -0.2,
            yaw: 1.0,
            rollspeed: 0.0,
            pitchspeed: 0.0,
            yawspeed: 0.0,
        });
        assert!(state.apply(&h, &att));
        assert!(state.attitude.is_some());

        let sys = MavMessage::SYS_STATUS(SYS_STATUS_DATA {
            onboard_control_sensors_present: Default::default(),
            onboard_control_sensors_enabled: Default::default(),
            onboard_control_sensors_health: Default::default(),
            load: 0,
            voltage_battery: 12_600,
            current_battery: 150,
            battery_remaining: 80,
            drop_rate_comm: 0,
            errors_comm: 0,
            errors_count1: 0,
            errors_count2: 0,
            errors_count3: 0,
            errors_count4: 0,
        });
        assert!(state.apply(&h, &sys));
        let batt = state.battery.unwrap();
        assert!((batt.voltage_v - 12.6).abs() < 1e-3);
        assert_eq!(batt.current_a, Some(1.5));
        assert_eq!(batt.remaining_pct, Some(80));
    }

    #[test]
    fn applies_vfr_hud_and_home() {
        use mavlink::dialects::ardupilotmega::{HOME_POSITION_DATA, VFR_HUD_DATA};

        let mut state = VehicleState::default();
        let (h, m) = vehicle_hb(0, false);
        state.apply(&h, &m);

        let hud = MavMessage::VFR_HUD(VFR_HUD_DATA {
            airspeed: 0.5,
            groundspeed: 3.2,
            heading: 90,
            throttle: 40,
            alt: 12.0,
            climb: 0.4,
        });
        assert!(state.apply(&h, &hud));
        let vfr = state.vfr.unwrap();
        assert!((vfr.groundspeed_m_s - 3.2).abs() < 1e-3);
        assert!((vfr.climb_m_s - 0.4).abs() < 1e-3);

        let home = MavMessage::HOME_POSITION(HOME_POSITION_DATA {
            latitude: 423_898_000,
            longitude: -711_476_000,
            altitude: 14_000,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            q: [1.0, 0.0, 0.0, 0.0],
            approach_x: 0.0,
            approach_y: 0.0,
            approach_z: 0.0,
        });
        assert!(state.apply(&h, &home));
        let pos = state.home.unwrap();
        assert!((pos.lat_deg - 42.3898).abs() < 1e-6);
    }

    #[test]
    fn summary_includes_mode() {
        let mut state = VehicleState::default();
        let (h, m) = vehicle_hb(5, true);
        state.apply(&h, &m);
        let line = state.summary_line();
        assert!(line.contains("LOITER"));
        assert!(line.contains("armed=true"));
    }
}
