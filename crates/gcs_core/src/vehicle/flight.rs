//! High-level flight commands on [`Vehicle`].

use super::Vehicle;
use crate::commands;
use crate::mode::CopterMode;
use crate::GcsError;

impl Vehicle {
    pub fn arm(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::arm_disarm(sys, comp, true))
    }

    pub fn disarm(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::arm_disarm(sys, comp, false))
    }

    pub fn set_mode(&self, mode: CopterMode) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        let msg = commands::set_mode(sys, comp, mode)
            .ok_or_else(|| GcsError::UnknownMode(format!("{mode}")))?;
        self.send_raw(&msg)
    }

    pub fn takeoff(&self, altitude_m: f32) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::takeoff(sys, comp, altitude_m))
    }

    pub fn rtl(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::rtl(sys, comp))
    }

    pub fn land(&self) -> Result<(), GcsError> {
        let (sys, comp) = self.target()?;
        self.send_raw(&commands::land(sys, comp))
    }
}
