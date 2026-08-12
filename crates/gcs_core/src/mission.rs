//! Mission items and validation (ArduPilot single-drone WP missions).
//!
//! Domain types and MAVLink builders live here. Session orchestration stays in [`crate::vehicle`].

use mavlink::dialects::ardupilotmega::{
    MavCmd, MavFrame, MavMessage, MavMissionResult, MISSION_ACK_DATA, MISSION_CLEAR_ALL_DATA,
    MISSION_COUNT_DATA, MISSION_ITEM_INT_DATA, MISSION_REQUEST_INT_DATA, MISSION_REQUEST_LIST_DATA,
};
use std::fmt;

/// One mission item (`MISSION_ITEM_INT` fields we care about).
#[derive(Debug, Clone, PartialEq)]
pub struct MissionItem {
    pub seq: u16,
    pub frame: MavFrame,
    pub command: MavCmd,
    pub current: u8,
    pub autocontinue: u8,
    pub param1: f32,
    pub param2: f32,
    pub param3: f32,
    pub param4: f32,
    /// Latitude deg × 1e7 (global frames) or local X × 1e4.
    pub x: i32,
    /// Longitude deg × 1e7 (global frames) or local Y × 1e4.
    pub y: i32,
    /// Altitude (m) for global frames.
    pub z: f32,
}

impl MissionItem {
    pub fn lat_deg(&self) -> f64 {
        self.x as f64 / 1e7
    }

    pub fn lon_deg(&self) -> f64 {
        self.y as f64 / 1e7
    }

    pub fn is_home_slot(&self) -> bool {
        self.seq == 0
    }

    /// ArduPilot home / WP helper in `GLOBAL_RELATIVE_ALT`.
    pub fn nav_waypoint(seq: u16, lat_deg: f64, lon_deg: f64, alt_m: f32) -> Self {
        Self {
            seq,
            frame: MavFrame::MAV_FRAME_GLOBAL_RELATIVE_ALT,
            command: MavCmd::MAV_CMD_NAV_WAYPOINT,
            current: if seq == 0 { 1 } else { 0 },
            autocontinue: 1,
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat_deg * 1e7).round() as i32,
            y: (lon_deg * 1e7).round() as i32,
            z: alt_m,
        }
    }

    pub fn from_mavlink(data: &MISSION_ITEM_INT_DATA) -> Self {
        Self {
            seq: data.seq,
            frame: data.frame,
            command: data.command,
            current: data.current,
            autocontinue: data.autocontinue,
            param1: data.param1,
            param2: data.param2,
            param3: data.param3,
            param4: data.param4,
            x: data.x,
            y: data.y,
            z: data.z,
        }
    }

    pub fn to_mavlink(&self, target_system: u8, target_component: u8) -> MISSION_ITEM_INT_DATA {
        MISSION_ITEM_INT_DATA {
            param1: self.param1,
            param2: self.param2,
            param3: self.param3,
            param4: self.param4,
            x: self.x,
            y: self.y,
            z: self.z,
            seq: self.seq,
            command: self.command,
            target_system,
            target_component,
            frame: self.frame,
            current: self.current,
            autocontinue: self.autocontinue,
        }
    }

    pub fn summary(&self) -> String {
        format!(
            "seq={} cmd={:?} frame={:?} lat={:.7} lon={:.7} alt={:.1}",
            self.seq,
            self.command,
            self.frame,
            self.lat_deg(),
            self.lon_deg(),
            self.z
        )
    }
}

/// Ordered mission (seq 0 = ArduPilot home by convention).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mission {
    items: Vec<MissionItem>,
}

impl Mission {
    pub fn new(items: Vec<MissionItem>) -> Result<Self, MissionError> {
        let m = Self { items };
        m.validate()?;
        Ok(m)
    }

    pub fn empty() -> Self {
        Self { items: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn items(&self) -> &[MissionItem] {
        &self.items
    }

    pub fn home(&self) -> Option<&MissionItem> {
        self.items.first().filter(|i| i.seq == 0)
    }

    pub fn waypoints(&self) -> impl Iterator<Item = &MissionItem> {
        self.items.iter().filter(|i| i.seq > 0)
    }

    pub fn validate(&self) -> Result<(), MissionError> {
        if self.items.is_empty() {
            return Ok(());
        }
        for (i, item) in self.items.iter().enumerate() {
            if item.seq as usize != i {
                return Err(MissionError::NonContiguous {
                    index: i,
                    seq: item.seq,
                });
            }
        }
        // ArduPilot: seq0 is home; warn-level as hard error for uploads with WPs.
        if self.items.len() > 1 && self.items[0].seq != 0 {
            return Err(MissionError::MissingHome);
        }
        Ok(())
    }

    /// Simple single-drone demo mission around a home lat/lon (home + 2 WPs).
    pub fn demo_around(lat_deg: f64, lon_deg: f64, alt_m: f32) -> Self {
        // ~11m / 1e-4 deg latitude; small square offset for SITL.
        let d = 0.00015;
        Self {
            items: vec![
                MissionItem::nav_waypoint(0, lat_deg, lon_deg, 0.0),
                MissionItem::nav_waypoint(1, lat_deg + d, lon_deg, alt_m),
                MissionItem::nav_waypoint(2, lat_deg + d, lon_deg + d, alt_m),
                MissionItem::nav_waypoint(3, lat_deg, lon_deg + d, alt_m),
            ],
        }
    }
}

impl fmt::Display for Mission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Mission ({} items)", self.items.len())?;
        for item in &self.items {
            write!(f, "\n  {}", item.summary())?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MissionError {
    NonContiguous { index: usize, seq: u16 },
    MissingHome,
    Rejected(String),
}

impl fmt::Display for MissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonContiguous { index, seq } => {
                write!(
                    f,
                    "mission item at index {index} has seq {seq} (expected contiguous 0..n)"
                )
            }
            Self::MissingHome => write!(f, "mission with waypoints must include seq=0 home item"),
            Self::Rejected(msg) => write!(f, "mission rejected by vehicle: {msg}"),
        }
    }
}

impl std::error::Error for MissionError {}

pub fn request_list(target_system: u8, target_component: u8) -> MavMessage {
    MavMessage::MISSION_REQUEST_LIST(MISSION_REQUEST_LIST_DATA {
        target_system,
        target_component,
    })
}

pub fn request_int(target_system: u8, target_component: u8, seq: u16) -> MavMessage {
    MavMessage::MISSION_REQUEST_INT(MISSION_REQUEST_INT_DATA {
        target_system,
        target_component,
        seq,
    })
}

pub fn count(target_system: u8, target_component: u8, count: u16) -> MavMessage {
    MavMessage::MISSION_COUNT(MISSION_COUNT_DATA {
        target_system,
        target_component,
        count,
    })
}

pub fn clear_all(target_system: u8, target_component: u8) -> MavMessage {
    MavMessage::MISSION_CLEAR_ALL(MISSION_CLEAR_ALL_DATA {
        target_system,
        target_component,
    })
}

pub fn ack(target_system: u8, target_component: u8, result: MavMissionResult) -> MavMessage {
    MavMessage::MISSION_ACK(MISSION_ACK_DATA {
        target_system,
        target_component,
        mavtype: result,
    })
}

pub fn item_int(target_system: u8, target_component: u8, item: &MissionItem) -> MavMessage {
    MavMessage::MISSION_ITEM_INT(item.to_mavlink(target_system, target_component))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_mission_validates() {
        let m = Mission::demo_around(42.3898, -71.1476, 20.0);
        assert_eq!(m.len(), 4);
        assert!(m.home().is_some());
        assert_eq!(m.waypoints().count(), 3);
        m.validate().unwrap();
    }

    #[test]
    fn rejects_non_contiguous() {
        let err = Mission::new(vec![
            MissionItem::nav_waypoint(0, 0.0, 0.0, 0.0),
            MissionItem::nav_waypoint(2, 0.0, 0.0, 10.0),
        ])
        .unwrap_err();
        assert!(matches!(err, MissionError::NonContiguous { .. }));
    }

    #[test]
    fn lat_lon_scaling() {
        let wp = MissionItem::nav_waypoint(1, 42.3898, -71.1476, 15.0);
        assert!((wp.lat_deg() - 42.3898).abs() < 1e-6);
        assert!((wp.lon_deg() - (-71.1476)).abs() < 1e-6);
        assert_eq!(wp.command, MavCmd::MAV_CMD_NAV_WAYPOINT);
    }
}
