//! Mission upload / download / clear orchestration on [`Vehicle`].

use super::Vehicle;
use crate::mission::{self, Mission, MissionError, MissionItem};
use crate::GcsError;
use mavlink::dialects::ardupilotmega::{MavMessage, MavMissionResult};
use std::collections::BTreeMap;
use std::thread;
use std::time::{Duration, Instant};

impl Vehicle {
    /// Download the vehicle mission (ArduPilot seq0 = home).
    pub fn download_mission(
        &self,
        timeout: Duration,
        mut on_progress: impl FnMut(usize, u16),
    ) -> Result<Mission, GcsError> {
        let _protocol = self.lock_protocol();
        let (sys, comp) = self.target()?;
        self.send_raw(&mission::request_list(sys, comp))?;

        let deadline = Instant::now() + timeout;
        let mut expected: Option<u16> = None;
        let mut items: BTreeMap<u16, MissionItem> = BTreeMap::new();

        while Instant::now() < deadline {
            match self.recv_next()? {
                Some((_, msg)) => match msg {
                    MavMessage::MISSION_COUNT(c) => {
                        expected = Some(c.count);
                        items.clear();
                        if c.count == 0 {
                            let mission = Mission::empty();
                            *self.mission.lock().expect("mission lock") = mission.clone();
                            on_progress(0, 0);
                            self.send_raw(&mission::ack(
                                sys,
                                comp,
                                MavMissionResult::MAV_MISSION_ACCEPTED,
                            ))?;
                            return Ok(mission);
                        }
                        self.send_raw(&mission::request_int(sys, comp, 0))?;
                    }
                    MavMessage::MISSION_ITEM_INT(item) => {
                        let parsed = MissionItem::from_mavlink(&item);
                        items.insert(parsed.seq, parsed);
                        let have = items.len();
                        if let Some(n) = expected {
                            on_progress(have, n);
                            if have as u16 >= n {
                                let mission = assemble_mission(items)?;
                                *self.mission.lock().expect("mission lock") = mission.clone();
                                self.send_raw(&mission::ack(
                                    sys,
                                    comp,
                                    MavMissionResult::MAV_MISSION_ACCEPTED,
                                ))?;
                                return Ok(mission);
                            }
                            let next = have as u16;
                            if next < n {
                                self.send_raw(&mission::request_int(sys, comp, next))?;
                            }
                        }
                    }
                    _ => {}
                },
                None => thread::sleep(Duration::from_millis(20)),
            }
        }

        Err(GcsError::MissionTimeout {
            phase: "download",
            have: items.len(),
            expected,
        })
    }

    /// Upload a validated mission. Vehicle requests each item; we respond with `MISSION_ITEM_INT`.
    pub fn upload_mission(
        &self,
        mission: &Mission,
        timeout: Duration,
        mut on_progress: impl FnMut(u16, u16),
    ) -> Result<(), GcsError> {
        mission.validate()?;
        let _protocol = self.lock_protocol();
        let (sys, comp) = self.target()?;
        let count = mission.len() as u16;
        self.send_raw(&mission::count(sys, comp, count))?;

        let deadline = Instant::now() + timeout;
        let mut sent = 0u16;

        while Instant::now() < deadline {
            match self.recv_next()? {
                Some((_, msg)) => match msg {
                    MavMessage::MISSION_REQUEST_INT(req) => {
                        let item = mission.items().get(req.seq as usize).ok_or(
                            MissionError::NonContiguous {
                                index: req.seq as usize,
                                seq: req.seq,
                            },
                        )?;
                        self.send_raw(&mission::item_int(sys, comp, item))?;
                        sent = sent.saturating_add(1).min(count);
                        on_progress(req.seq.saturating_add(1).min(count), count);
                    }
                    #[allow(deprecated)]
                    MavMessage::MISSION_REQUEST(req) => {
                        // Fallback if vehicle asks via deprecated MISSION_REQUEST.
                        let item = mission.items().get(req.seq as usize).ok_or(
                            MissionError::NonContiguous {
                                index: req.seq as usize,
                                seq: req.seq,
                            },
                        )?;
                        self.send_raw(&mission::item_int(sys, comp, item))?;
                        on_progress(req.seq.saturating_add(1).min(count), count);
                    }
                    MavMessage::MISSION_ACK(ack) => {
                        if ack.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED {
                            *self.mission.lock().expect("mission lock") = mission.clone();
                            on_progress(count, count);
                            return Ok(());
                        }
                        return Err(MissionError::Rejected(format!("{:?}", ack.mavtype)).into());
                    }
                    _ => {}
                },
                None => thread::sleep(Duration::from_millis(20)),
            }
        }

        Err(GcsError::MissionTimeout {
            phase: "upload",
            have: sent as usize,
            expected: Some(count),
        })
    }

    /// Clear all mission items on the vehicle.
    pub fn clear_mission(&self, timeout: Duration) -> Result<(), GcsError> {
        let _protocol = self.lock_protocol();
        let (sys, comp) = self.target()?;
        self.send_raw(&mission::clear_all(sys, comp))?;

        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            match self.recv_next()? {
                Some((_, MavMessage::MISSION_ACK(ack))) => {
                    if ack.mavtype == MavMissionResult::MAV_MISSION_ACCEPTED {
                        *self.mission.lock().expect("mission lock") = Mission::empty();
                        return Ok(());
                    }
                    return Err(MissionError::Rejected(format!("{:?}", ack.mavtype)).into());
                }
                Some(_) => {}
                None => thread::sleep(Duration::from_millis(20)),
            }
        }
        Err(GcsError::MissionTimeout {
            phase: "clear",
            have: 0,
            expected: Some(0),
        })
    }
}

fn assemble_mission(items: BTreeMap<u16, MissionItem>) -> Result<Mission, MissionError> {
    let list: Vec<MissionItem> = items.into_values().collect();
    Mission::new(list)
}
