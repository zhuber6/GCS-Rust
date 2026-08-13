//! UI-facing mission DTO (Tauri commands + HTTP bridge).

use crate::mission::{Mission, MissionError, MissionItem};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MissionItemDto {
    pub seq: u16,
    pub command: String,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_m: f32,
    pub is_home: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MissionDto {
    pub items: Vec<MissionItemDto>,
}

impl MissionItemDto {
    pub fn from_item(item: &MissionItem) -> Self {
        let raw = format!("{:?}", item.command);
        let command = raw.strip_prefix("MAV_CMD_").unwrap_or(&raw).to_string();
        Self {
            seq: item.seq,
            command,
            lat_deg: item.lat_deg(),
            lon_deg: item.lon_deg(),
            alt_m: item.z,
            is_home: item.is_home_slot(),
        }
    }
}

impl MissionDto {
    pub fn from_mission(mission: &Mission) -> Self {
        Self {
            items: mission
                .items()
                .iter()
                .map(MissionItemDto::from_item)
                .collect(),
        }
    }

    /// Rebuild a WP mission. Seq is reassigned 0..n; items become `NAV_WAYPOINT`.
    pub fn to_mission(&self) -> Result<Mission, MissionError> {
        if self.items.is_empty() {
            return Ok(Mission::empty());
        }
        let items = self
            .items
            .iter()
            .enumerate()
            .map(|(i, d)| MissionItem::nav_waypoint(i as u16, d.lat_deg, d.lon_deg, d.alt_m))
            .collect();
        Mission::new(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_round_trips_through_dto() {
        let mission = Mission::demo_around(42.3898, -71.1476, 20.0);
        let dto = MissionDto::from_mission(&mission);
        assert_eq!(dto.items.len(), 4);
        assert!(dto.items[0].is_home);
        assert_eq!(dto.items[1].command, "NAV_WAYPOINT");

        let back = dto.to_mission().unwrap();
        assert_eq!(back.len(), 4);
        assert!((back.items()[1].lat_deg() - mission.items()[1].lat_deg()).abs() < 1e-6);
    }

    #[test]
    fn empty_dto_is_empty_mission() {
        let m = MissionDto::default().to_mission().unwrap();
        assert!(m.is_empty());
    }
}
