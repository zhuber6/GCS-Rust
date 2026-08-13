//! High-level flight commands on [`Vehicle`].

use super::{Vehicle, COMMAND_ACK_TIMEOUT};
use crate::commands;
use crate::mode::CopterMode;
use crate::GcsError;

impl Vehicle {
    pub fn arm(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_command_expect_ack(&commands::arm_disarm(sys, comp, true), COMMAND_ACK_TIMEOUT)
    }

    pub fn disarm(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_command_expect_ack(&commands::arm_disarm(sys, comp, false), COMMAND_ACK_TIMEOUT)
    }

    pub fn set_mode(&self, mode: CopterMode) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        let msg = commands::set_mode(sys, comp, mode)
            .ok_or_else(|| GcsError::UnknownMode(format!("{mode}")))?;
        self.send_command_expect_ack(&msg, COMMAND_ACK_TIMEOUT)
    }

    pub fn takeoff(&self, altitude_m: f32) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_command_expect_ack(
            &commands::takeoff(sys, comp, altitude_m),
            COMMAND_ACK_TIMEOUT,
        )
    }

    pub fn rtl(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_command_expect_ack(&commands::rtl(sys, comp), COMMAND_ACK_TIMEOUT)
    }

    pub fn land(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_command_expect_ack(&commands::land(sys, comp), COMMAND_ACK_TIMEOUT)
    }
}
