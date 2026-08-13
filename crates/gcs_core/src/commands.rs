//! High-level MAVLink command builders (COMMAND_LONG / streams).

use crate::mode::CopterMode;
#[allow(deprecated)]
use mavlink::dialects::ardupilotmega::{
    MavCmd, MavDataStream, MavMessage, MavModeFlag, COMMAND_LONG_DATA, REQUEST_DATA_STREAM_DATA,
};

/// Request all data streams at `rate_hz` from the vehicle.
///
/// Deprecated in MAVLink XML but still widely honored by ArduPilot (including SITL).
#[allow(deprecated)]
pub fn request_all_data_streams(
    target_system: u8,
    target_component: u8,
    rate_hz: u16,
) -> MavMessage {
    MavMessage::REQUEST_DATA_STREAM(REQUEST_DATA_STREAM_DATA {
        target_system,
        target_component,
        req_stream_id: MavDataStream::MAV_DATA_STREAM_ALL as u8,
        req_message_rate: rate_hz,
        start_stop: 1,
    })
}

fn command_long(
    target_system: u8,
    target_component: u8,
    command: MavCmd,
    params: [f32; 7],
) -> MavMessage {
    MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system,
        target_component,
        command,
        confirmation: 0,
        param1: params[0],
        param2: params[1],
        param3: params[2],
        param4: params[3],
        param5: params[4],
        param6: params[5],
        param7: params[6],
    })
}

/// Arm (`param1=1`) or disarm (`param1=0`) the vehicle.
pub fn arm_disarm(target_system: u8, target_component: u8, arm: bool) -> MavMessage {
    command_long(
        target_system,
        target_component,
        MavCmd::MAV_CMD_COMPONENT_ARM_DISARM,
        [if arm { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    )
}

/// Set ArduCopter custom mode via `MAV_CMD_DO_SET_MODE`.
pub fn set_mode(target_system: u8, target_component: u8, mode: CopterMode) -> Option<MavMessage> {
    let custom = mode.custom_mode()?;
    Some(command_long(
        target_system,
        target_component,
        MavCmd::MAV_CMD_DO_SET_MODE,
        [
            MavModeFlag::MAV_MODE_FLAG_CUSTOM_MODE_ENABLED.bits() as f32,
            custom as f32,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
    ))
}

/// `MAV_CMD_NAV_TAKEOFF` — altitude in meters (relative / guided takeoff).
pub fn takeoff(target_system: u8, target_component: u8, altitude_m: f32) -> MavMessage {
    command_long(
        target_system,
        target_component,
        MavCmd::MAV_CMD_NAV_TAKEOFF,
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, altitude_m],
    )
}

/// Return to launch.
pub fn rtl(target_system: u8, target_component: u8) -> MavMessage {
    command_long(
        target_system,
        target_component,
        MavCmd::MAV_CMD_NAV_RETURN_TO_LAUNCH,
        [0.0; 7],
    )
}

/// Land at current location.
pub fn land(target_system: u8, target_component: u8) -> MavMessage {
    command_long(
        target_system,
        target_component,
        MavCmd::MAV_CMD_NAV_LAND,
        [0.0; 7],
    )
}

/// Extract `MavCmd` from a `COMMAND_LONG` / `COMMAND_INT` message.
pub fn command_of(msg: &MavMessage) -> Option<MavCmd> {
    match msg {
        MavMessage::COMMAND_LONG(d) => Some(d.command),
        MavMessage::COMMAND_INT(d) => Some(d.command),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arm_message_params() {
        let msg = arm_disarm(1, 1, true);
        assert_eq!(command_of(&msg), Some(MavCmd::MAV_CMD_COMPONENT_ARM_DISARM));
        match msg {
            MavMessage::COMMAND_LONG(d) => {
                assert_eq!(d.command, MavCmd::MAV_CMD_COMPONENT_ARM_DISARM);
                assert_eq!(d.param1, 1.0);
                assert_eq!(d.target_system, 1);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn guided_mode_command() {
        let msg = set_mode(1, 1, CopterMode::Guided).unwrap();
        match msg {
            MavMessage::COMMAND_LONG(d) => {
                assert_eq!(d.command, MavCmd::MAV_CMD_DO_SET_MODE);
                assert_eq!(d.param2, 4.0);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn takeoff_altitude_in_param7() {
        let msg = takeoff(1, 1, 12.5);
        match msg {
            MavMessage::COMMAND_LONG(d) => {
                assert_eq!(d.command, MavCmd::MAV_CMD_NAV_TAKEOFF);
                assert_eq!(d.param7, 12.5);
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}
