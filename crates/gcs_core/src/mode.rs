//! ArduCopter custom flight modes (single-drone focus).

use crate::error::GcsError;
use std::fmt;
use std::str::FromStr;

/// ArduCopter `custom_mode` values used with `HEARTBEAT.custom_mode` / `DO_SET_MODE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CopterMode {
    Stabilize,
    Acro,
    AltHold,
    Auto,
    Guided,
    Loiter,
    Rtl,
    Circle,
    Land,
    Drift,
    Sport,
    Flip,
    Autotune,
    PosHold,
    Brake,
    Throw,
    SmartRtl,
    FlowHold,
    Follow,
    Unknown(u32),
}

impl CopterMode {
    pub fn from_custom_mode(custom_mode: u32) -> Self {
        match custom_mode {
            0 => Self::Stabilize,
            1 => Self::Acro,
            2 => Self::AltHold,
            3 => Self::Auto,
            4 => Self::Guided,
            5 => Self::Loiter,
            6 => Self::Rtl,
            7 => Self::Circle,
            9 => Self::Land,
            11 => Self::Drift,
            13 => Self::Sport,
            14 => Self::Flip,
            15 => Self::Autotune,
            16 => Self::PosHold,
            17 => Self::Brake,
            18 => Self::Throw,
            21 => Self::SmartRtl,
            22 => Self::FlowHold,
            23 => Self::Follow,
            other => Self::Unknown(other),
        }
    }

    pub fn custom_mode(self) -> Option<u32> {
        Some(match self {
            Self::Stabilize => 0,
            Self::Acro => 1,
            Self::AltHold => 2,
            Self::Auto => 3,
            Self::Guided => 4,
            Self::Loiter => 5,
            Self::Rtl => 6,
            Self::Circle => 7,
            Self::Land => 9,
            Self::Drift => 11,
            Self::Sport => 13,
            Self::Flip => 14,
            Self::Autotune => 15,
            Self::PosHold => 16,
            Self::Brake => 17,
            Self::Throw => 18,
            Self::SmartRtl => 21,
            Self::FlowHold => 22,
            Self::Follow => 23,
            Self::Unknown(v) => return Some(v),
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stabilize => "STABILIZE",
            Self::Acro => "ACRO",
            Self::AltHold => "ALT_HOLD",
            Self::Auto => "AUTO",
            Self::Guided => "GUIDED",
            Self::Loiter => "LOITER",
            Self::Rtl => "RTL",
            Self::Circle => "CIRCLE",
            Self::Land => "LAND",
            Self::Drift => "DRIFT",
            Self::Sport => "SPORT",
            Self::Flip => "FLIP",
            Self::Autotune => "AUTOTUNE",
            Self::PosHold => "POSHOLD",
            Self::Brake => "BRAKE",
            Self::Throw => "THROW",
            Self::SmartRtl => "SMART_RTL",
            Self::FlowHold => "FLOWHOLD",
            Self::Follow => "FOLLOW",
            Self::Unknown(_) => "UNKNOWN",
        }
    }
}

impl fmt::Display for CopterMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(v) => write!(f, "UNKNOWN({v})"),
            other => f.write_str(other.as_str()),
        }
    }
}

impl FromStr for CopterMode {
    type Err = GcsError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let key = s.trim().to_ascii_uppercase().replace('-', "_");
        let mode = match key.as_str() {
            "STABILIZE" | "STAB" => Self::Stabilize,
            "ACRO" => Self::Acro,
            "ALT_HOLD" | "ALTHOLD" | "ALT" => Self::AltHold,
            "AUTO" => Self::Auto,
            "GUIDED" => Self::Guided,
            "LOITER" => Self::Loiter,
            "RTL" => Self::Rtl,
            "CIRCLE" => Self::Circle,
            "LAND" => Self::Land,
            "DRIFT" => Self::Drift,
            "SPORT" => Self::Sport,
            "FLIP" => Self::Flip,
            "AUTOTUNE" => Self::Autotune,
            "POSHOLD" | "POS_HOLD" => Self::PosHold,
            "BRAKE" => Self::Brake,
            "THROW" => Self::Throw,
            "SMART_RTL" | "SMARTRTL" => Self::SmartRtl,
            "FLOWHOLD" | "FLOW_HOLD" => Self::FlowHold,
            "FOLLOW" => Self::Follow,
            other => return Err(GcsError::UnknownMode(other.to_string())),
        };
        Ok(mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_known_modes() {
        for mode in [
            CopterMode::Stabilize,
            CopterMode::Guided,
            CopterMode::Rtl,
            CopterMode::Land,
            CopterMode::Loiter,
        ] {
            let n = mode.custom_mode().unwrap();
            assert_eq!(CopterMode::from_custom_mode(n), mode);
            assert_eq!(mode.as_str().parse::<CopterMode>().unwrap(), mode);
        }
    }

    #[test]
    fn parse_aliases() {
        assert_eq!("guided".parse::<CopterMode>().unwrap(), CopterMode::Guided);
        assert_eq!(
            "ALT-HOLD".parse::<CopterMode>().unwrap(),
            CopterMode::AltHold
        );
        assert!("nope".parse::<CopterMode>().is_err());
    }

    #[test]
    fn unknown_custom_mode() {
        assert_eq!(CopterMode::from_custom_mode(99), CopterMode::Unknown(99));
        assert_eq!(CopterMode::Unknown(99).to_string(), "UNKNOWN(99)");
    }
}
