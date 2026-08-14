//! MAVLink FTP orchestration on [`Vehicle`] (list / get / put / remove).

use super::Vehicle;
use crate::mavftp::{
    parse_directory_entries, script_path_candidates, script_path_in, scripts_dir_candidates,
    DirEntry, FtpError, FtpErrorCode, FtpPacket, Opcode, CHUNK_SIZE, MAX_DATA,
};
use crate::GcsError;
use mavlink::dialects::ardupilotmega::{MavMessage, FILE_TRANSFER_PROTOCOL_DATA};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const ATTEMPTS: u32 = 6;
const ATTEMPT_WAIT: Duration = Duration::from_millis(400);

impl Vehicle {
    /// List directory entries via MAVFTP.
    pub fn ftp_list_dir(&self, path: &str, timeout: Duration) -> Result<Vec<DirEntry>, GcsError> {
        let _protocol = self.lock_protocol();
        let deadline = Instant::now() + timeout;
        let mut seq = 0u16;
        self.ftp_reset_sessions(&mut seq, remaining(deadline))?;

        let path_bytes = path_bytes(path)?;
        let mut entries = Vec::new();
        let mut offset = 0u32;
        loop {
            let resp = self.ftp_exchange(
                &mut seq,
                0,
                Opcode::ListDirectory,
                offset,
                path_bytes.clone(),
                remaining(deadline),
            )?;
            match resp.opcode {
                Opcode::Ack => {
                    let batch = parse_directory_entries(&resp.data);
                    if batch.is_empty() {
                        break;
                    }
                    offset += batch.len() as u32;
                    entries.extend(batch);
                }
                Opcode::Nak => {
                    let (code, errno) = resp.nak_error().unwrap_or((FtpErrorCode::Fail, None));
                    if code == FtpErrorCode::Eof {
                        break;
                    }
                    return Err(FtpError::Nak(code, errno).into());
                }
                _ => return Err(FtpError::BadOpcode(resp.opcode as u8).into()),
            }
        }
        Ok(entries)
    }

    /// Download a remote file into memory.
    pub fn ftp_download(&self, remote_path: &str, timeout: Duration) -> Result<Vec<u8>, GcsError> {
        let _protocol = self.lock_protocol();
        let deadline = Instant::now() + timeout;
        let mut seq = 0u16;
        self.ftp_reset_sessions(&mut seq, remaining(deadline))?;

        let path_bytes = path_bytes(remote_path)?;
        let open = self.ftp_exchange(
            &mut seq,
            0,
            Opcode::OpenFileRo,
            0,
            path_bytes,
            remaining(deadline),
        )?;
        expect_ack(&open, Opcode::OpenFileRo)?;
        let session = open.session;
        // OpenFileRO ACK may put file size in `size` (1–4 bytes) or leave size=0.
        // We just read until EOF.

        let mut out = Vec::new();
        let mut offset = 0u32;
        let result: Result<Vec<u8>, GcsError> = loop {
            // ArduPilot reads up to `size` bytes; data[] is unused on ReadFile.
            let mut req = FtpPacket::new(seq, session, Opcode::ReadFile, offset, Vec::new());
            req.size = CHUNK_SIZE as u8;
            let resp = match self.ftp_exchange_packet(&mut seq, req, remaining(deadline)) {
                Ok(r) => r,
                Err(e) => break Err(e),
            };
            match resp.opcode {
                Opcode::Ack => {
                    if resp.data.is_empty() {
                        break Ok(out);
                    }
                    out.extend_from_slice(&resp.data);
                    offset = offset.saturating_add(resp.data.len() as u32);
                }
                Opcode::Nak => {
                    let (code, errno) = resp.nak_error().unwrap_or((FtpErrorCode::Fail, None));
                    if code == FtpErrorCode::Eof {
                        break Ok(out);
                    }
                    break Err(FtpError::Nak(code, errno).into());
                }
                _ => break Err(FtpError::BadOpcode(resp.opcode as u8).into()),
            }
        };

        let _ = self.ftp_terminate(&mut seq, session, remaining(deadline));
        result
    }

    /// Upload bytes to a remote path (creates/truncates via CreateFile).
    pub fn ftp_upload(
        &self,
        remote_path: &str,
        data: &[u8],
        timeout: Duration,
    ) -> Result<(), GcsError> {
        let _protocol = self.lock_protocol();
        let deadline = Instant::now() + timeout;
        let mut seq = 0u16;
        self.ftp_reset_sessions(&mut seq, remaining(deadline))?;

        let path_bytes = path_bytes(remote_path)?;
        let open = self.ftp_exchange(
            &mut seq,
            0,
            Opcode::CreateFile,
            0,
            path_bytes,
            remaining(deadline),
        )?;
        expect_ack(&open, Opcode::CreateFile)?;
        let session = open.session;

        let result = (|| {
            let mut offset = 0usize;
            while offset < data.len() {
                let end = (offset + CHUNK_SIZE).min(data.len());
                let chunk = data[offset..end].to_vec();
                let resp = self.ftp_exchange(
                    &mut seq,
                    session,
                    Opcode::WriteFile,
                    offset as u32,
                    chunk,
                    remaining(deadline),
                )?;
                expect_ack(&resp, Opcode::WriteFile)?;
                offset = end;
            }
            Ok(())
        })();

        let _ = self.ftp_terminate(&mut seq, session, remaining(deadline));
        result
    }

    /// Remove a remote file.
    pub fn ftp_remove(&self, remote_path: &str, timeout: Duration) -> Result<(), GcsError> {
        let _protocol = self.lock_protocol();
        let deadline = Instant::now() + timeout;
        let mut seq = 0u16;
        self.ftp_reset_sessions(&mut seq, remaining(deadline))?;

        let path_bytes = path_bytes(remote_path)?;
        let resp = self.ftp_exchange(
            &mut seq,
            0,
            Opcode::RemoveFile,
            0,
            path_bytes,
            remaining(deadline),
        )?;
        expect_ack(&resp, Opcode::RemoveFile)
    }

    /// List files under `APM/scripts/` and/or SITL `scripts/`.
    ///
    /// A missing directory is treated as empty (SITL often has neither until the
    /// first upload creates it).
    pub fn list_scripts(&self, timeout: Duration) -> Result<Vec<(String, DirEntry)>, GcsError> {
        let mut out = Vec::new();
        let mut last_hard_err = None;
        let mut saw_dir = false;
        for dir in scripts_dir_candidates() {
            match self.ftp_list_dir(dir, timeout) {
                Ok(entries) => {
                    saw_dir = true;
                    for e in entries {
                        if e.name == "." || e.name == ".." {
                            continue;
                        }
                        out.push(((*dir).to_string(), e));
                    }
                }
                Err(e) if ftp_is_not_found(&e) => {}
                Err(e) => last_hard_err = Some(e),
            }
        }
        if out.is_empty() && !saw_dir {
            if let Some(e) = last_hard_err {
                return Err(e);
            }
        }
        Ok(out)
    }

    /// Upload a local file into the onboard scripts directory.
    ///
    /// Creates `APM/scripts/` and/or SITL `scripts/` as needed and writes the
    /// file to every directory that can be created (SITL loads `scripts/`,
    /// hardware loads `APM/scripts/`).
    pub fn upload_script(
        &self,
        local: &Path,
        remote_name: Option<&str>,
        timeout: Duration,
    ) -> Result<Vec<String>, GcsError> {
        let data = fs::read(local).map_err(|e| FtpError::Io(e.to_string()))?;
        let name = remote_name.map(str::to_string).unwrap_or_else(|| {
            local
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("script.lua")
                .to_string()
        });

        let mut uploaded = Vec::new();
        let mut last_err = None;
        for dir in scripts_dir_candidates() {
            if let Err(e) = self.ftp_mkdir_p(dir, timeout / 4) {
                last_err = Some(e);
                continue;
            }
            let remote = script_path_in(dir, &name);
            match self.ftp_upload(&remote, &data, timeout) {
                Ok(()) => uploaded.push(remote),
                Err(e) => last_err = Some(e),
            }
        }
        if uploaded.is_empty() {
            return Err(
                last_err.unwrap_or_else(|| FtpError::Io("no scripts directory".into()).into())
            );
        }
        Ok(uploaded)
    }

    /// Download a script from `APM/scripts/` or SITL `scripts/` to a local path.
    pub fn download_script(
        &self,
        remote_name: &str,
        local: &Path,
        timeout: Duration,
    ) -> Result<(), GcsError> {
        let mut last_err = None;
        let data = {
            let mut found = None;
            for remote in script_path_candidates(remote_name) {
                match self.ftp_download(&remote, timeout) {
                    Ok(bytes) => {
                        found = Some(bytes);
                        break;
                    }
                    Err(e) if ftp_is_not_found(&e) => last_err = Some(e),
                    Err(e) => return Err(e),
                }
            }
            found.ok_or_else(|| {
                last_err.unwrap_or_else(|| FtpError::Nak(FtpErrorCode::FileNotFound, None).into())
            })?
        };
        if let Some(parent) = local.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| FtpError::Io(e.to_string()))?;
            }
        }
        fs::write(local, data).map_err(|e| FtpError::Io(e.to_string()))?;
        Ok(())
    }

    /// Delete a script from `APM/scripts/` and/or SITL `scripts/`.
    pub fn delete_script(&self, remote_name: &str, timeout: Duration) -> Result<(), GcsError> {
        let mut deleted = 0usize;
        let mut last_err = None;
        for remote in script_path_candidates(remote_name) {
            match self.ftp_remove(&remote, timeout) {
                Ok(()) => deleted += 1,
                Err(e) if ftp_is_not_found(&e) => last_err = Some(e),
                Err(e) => last_err = Some(e),
            }
        }
        if deleted == 0 {
            return Err(
                last_err.unwrap_or_else(|| FtpError::Nak(FtpErrorCode::FileNotFound, None).into())
            );
        }
        Ok(())
    }

    /// Set `SCR_ENABLE=1`. Vehicle reboot is still required for scripting to start.
    pub fn enable_scripting(&self, timeout: Duration) -> Result<(), GcsError> {
        let p = self.set_param("SCR_ENABLE", 1.0, timeout)?;
        if (p.value - 1.0).abs() > f32::EPSILON {
            return Err(
                FtpError::Io(format!("SCR_ENABLE confirmed as {} (wanted 1)", p.value)).into(),
            );
        }
        Ok(())
    }

    fn ftp_mkdir_p(&self, path: &str, timeout: Duration) -> Result<(), GcsError> {
        let mut acc = String::new();
        for part in path.split('/') {
            if part.is_empty() || part == "." {
                continue;
            }
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(part);
            self.ftp_mkdir(&acc, timeout)?;
        }
        Ok(())
    }

    fn ftp_mkdir(&self, path: &str, timeout: Duration) -> Result<(), GcsError> {
        let _protocol = self.lock_protocol();
        let deadline = Instant::now() + timeout;
        let mut seq = 0u16;
        self.ftp_reset_sessions(&mut seq, remaining(deadline))?;
        let path_bytes = path_bytes(path)?;
        let resp = self.ftp_exchange(
            &mut seq,
            0,
            Opcode::CreateDirectory,
            0,
            path_bytes,
            remaining(deadline),
        )?;
        match resp.opcode {
            Opcode::Ack => Ok(()),
            Opcode::Nak => {
                let (code, _) = resp.nak_error().unwrap_or((FtpErrorCode::Fail, None));
                // Exists / fail are fine — directory may already be there.
                if matches!(
                    code,
                    FtpErrorCode::FileExists
                        | FtpErrorCode::Fail
                        | FtpErrorCode::FailErrno
                        | FtpErrorCode::FileProtected
                ) {
                    Ok(())
                } else {
                    Err(FtpError::Nak(code, None).into())
                }
            }
            _ => Err(FtpError::BadOpcode(resp.opcode as u8).into()),
        }
    }

    fn ftp_reset_sessions(&self, seq: &mut u16, timeout: Duration) -> Result<(), GcsError> {
        let resp = self.ftp_exchange(seq, 0, Opcode::ResetSessions, 0, Vec::new(), timeout)?;
        // Some firmwares NAK if nothing to reset — ignore.
        if resp.opcode == Opcode::Nak {
            return Ok(());
        }
        expect_ack(&resp, Opcode::ResetSessions)
    }

    fn ftp_terminate(&self, seq: &mut u16, session: u8, timeout: Duration) -> Result<(), GcsError> {
        if timeout.is_zero() {
            return Ok(());
        }
        let resp = self.ftp_exchange(
            seq,
            session,
            Opcode::TerminateSession,
            0,
            Vec::new(),
            timeout,
        );
        match resp {
            Ok(r) if r.opcode == Opcode::Ack || r.opcode == Opcode::Nak => Ok(()),
            Ok(_) => Ok(()),
            Err(_) => Ok(()), // terminate is best-effort
        }
    }

    fn ftp_exchange(
        &self,
        seq: &mut u16,
        session: u8,
        opcode: Opcode,
        offset: u32,
        data: Vec<u8>,
        timeout: Duration,
    ) -> Result<FtpPacket, GcsError> {
        let req_seq = *seq;
        let packet = FtpPacket::new(req_seq, session, opcode, offset, data);
        self.ftp_exchange_packet(seq, packet, timeout)
    }

    fn ftp_exchange_packet(
        &self,
        seq: &mut u16,
        packet: FtpPacket,
        timeout: Duration,
    ) -> Result<FtpPacket, GcsError> {
        if timeout.is_zero() {
            return Err(FtpError::Timeout.into());
        }
        let (sys, comp) = self.target()?;
        let req_seq = packet.seq;
        let opcode = packet.opcode;
        let msg = ftp_message(sys, comp, &packet);

        let overall = Instant::now() + timeout;
        let mut last_err = FtpError::Timeout;
        for _ in 0..ATTEMPTS {
            if Instant::now() >= overall {
                break;
            }
            self.send_raw(&msg)?;
            let attempt_end = Instant::now()
                .checked_add(ATTEMPT_WAIT)
                .unwrap_or_else(Instant::now)
                .min(overall);
            while Instant::now() < attempt_end {
                match self.recv_next()? {
                    Some((_, MavMessage::FILE_TRANSFER_PROTOCOL(ftp))) => {
                        let resp = match FtpPacket::decode(&ftp.payload) {
                            Ok(p) => p,
                            Err(_) => continue,
                        };
                        if !matches!(resp.opcode, Opcode::Ack | Opcode::Nak) {
                            continue;
                        }
                        if resp.req_opcode != Opcode::None && resp.req_opcode != opcode {
                            continue;
                        }
                        // Prefer seq = request+1; accept req_opcode match if seq differs.
                        if resp.seq != req_seq.wrapping_add(1) && resp.req_opcode != opcode {
                            continue;
                        }
                        *seq = resp.seq.wrapping_add(1);
                        return Ok(resp);
                    }
                    Some(_) => {}
                    None => thread::sleep(Duration::from_millis(15)),
                }
            }
            last_err = FtpError::Timeout;
        }
        Err(last_err.into())
    }
}

fn ftp_message(sys: u8, _comp: u8, packet: &FtpPacket) -> MavMessage {
    // target_component 0 = broadcast to the autopilot (ArduPilot convention).
    MavMessage::FILE_TRANSFER_PROTOCOL(FILE_TRANSFER_PROTOCOL_DATA {
        target_network: 0,
        target_system: sys,
        target_component: 0,
        payload: packet.encode(),
    })
}

fn path_bytes(path: &str) -> Result<Vec<u8>, GcsError> {
    let b = path.as_bytes();
    if b.len() > MAX_DATA {
        return Err(FtpError::PathTooLong.into());
    }
    Ok(b.to_vec())
}

fn expect_ack(resp: &FtpPacket, req: Opcode) -> Result<(), GcsError> {
    match resp.opcode {
        Opcode::Ack => Ok(()),
        Opcode::Nak => {
            let (code, errno) = resp.nak_error().unwrap_or((FtpErrorCode::Fail, None));
            Err(FtpError::Nak(code, errno).into())
        }
        other => Err(FtpError::Io(format!("expected ACK for {req:?}, got {other:?}")).into()),
    }
}

fn remaining(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now())
}

fn ftp_is_not_found(err: &GcsError) -> bool {
    matches!(
        err,
        GcsError::Ftp(FtpError::Nak(FtpErrorCode::FileNotFound, _))
    )
}
