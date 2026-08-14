mod serve;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use gcs_core::{open_log, CopterMode, Mission, Vehicle, DEFAULT_SITL_CONNECTION};

#[derive(Debug, Parser)]
#[command(
    name = "gcs_cli",
    about = "Single-drone ArduPilot GCS: telemetry, commands, params, missions, Lua/MAVFTP"
)]
struct Args {
    /// MAVLink connection string (udpin / udpout / tcpout / …)
    #[arg(long, global = true, default_value = DEFAULT_SITL_CONNECTION)]
    connection: String,

    /// How often to print aggregated vehicle state while monitoring
    #[arg(long, global = true, default_value_t = 1)]
    state_hz: u64,

    /// Append MAVLink session log(s): `.tlog` = Mission Planner binary, otherwise JSONL
    #[arg(long, global = true, value_name = "PATH")]
    log: Vec<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Connect and print live state / key messages (default)
    Monitor,
    /// Arm motors (SITL / real vehicle — use carefully)
    Arm,
    /// Disarm motors
    Disarm,
    /// Set ArduCopter mode (e.g. GUIDED, LOITER, RTL, LAND)
    Mode {
        #[arg(value_name = "MODE")]
        mode: String,
    },
    /// Guided takeoff to altitude (meters). Typically: mode GUIDED, arm, takeoff.
    Takeoff {
        #[arg(default_value_t = 10.0)]
        altitude_m: f32,
    },
    /// Return to launch
    Rtl,
    /// Land in place
    Land,
    /// Dump raw-ish telemetry for a few seconds (iteration-0 style)
    Dump {
        #[arg(long, default_value_t = 10)]
        seconds: u64,
    },
    /// Parameter download / get / set / export
    #[command(subcommand)]
    Params(ParamsCmd),
    /// Mission download / upload / clear / demo
    #[command(subcommand)]
    Mission(MissionCmd),
    /// Onboard Lua scripts via MAVFTP (`APM/scripts/`)
    #[command(subcommand)]
    Scripts(ScriptsCmd),
    /// HTTP bridge for browser UI development
    Serve {
        #[arg(long, default_value = "127.0.0.1:8787")]
        bind: String,
    },
}

#[derive(Debug, Subcommand)]
enum ParamsCmd {
    /// Download the full parameter list from the vehicle
    Download {
        #[arg(long, default_value_t = 60)]
        timeout_secs: u64,
    },
    /// Fetch and print one parameter by name
    Get { name: String },
    /// Set one parameter (reads type from vehicle when possible)
    Set { name: String, value: f32 },
    /// List locally known params (download first), optional substring filter
    List {
        #[arg(long)]
        filter: Option<String>,
    },
    /// Export local store to a Mission Planner–style `.param` file
    Export { path: PathBuf },
    /// Apply a `.param` file to the vehicle (sets each value)
    Apply { path: PathBuf },
}

#[derive(Debug, Subcommand)]
enum MissionCmd {
    /// Download mission items from the vehicle
    Download {
        #[arg(long, default_value_t = 30)]
        timeout_secs: u64,
    },
    /// Clear all mission items
    Clear {
        #[arg(long, default_value_t = 10)]
        timeout_secs: u64,
    },
    /// Upload a small demo mission around current/home location (SITL-friendly)
    UploadDemo {
        #[arg(long, default_value_t = 20.0)]
        alt_m: f32,
        #[arg(long, default_value_t = 30)]
        timeout_secs: u64,
    },
    /// Show last mission held in the local Vehicle session
    Show,
}

#[derive(Debug, Subcommand)]
enum ScriptsCmd {
    /// List files under `APM/scripts/`
    List {
        #[arg(long, default_value_t = 30)]
        timeout_secs: u64,
    },
    /// Upload a local `.lua` file to `APM/scripts/`
    Upload {
        /// Local path to the script
        path: PathBuf,
        /// Remote file name (defaults to local basename)
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value_t = 60)]
        timeout_secs: u64,
    },
    /// Download a script from `APM/scripts/` to a local path
    Download {
        /// Remote file name (or full path under APM/scripts)
        name: String,
        /// Local destination path
        path: PathBuf,
        #[arg(long, default_value_t = 60)]
        timeout_secs: u64,
    },
    /// Delete a script from `APM/scripts/`
    Delete {
        name: String,
        #[arg(long, default_value_t = 30)]
        timeout_secs: u64,
    },
    /// Set `SCR_ENABLE=1` (reboot the vehicle afterwards for scripting to start)
    Enable {
        #[arg(long, default_value_t = 10)]
        timeout_secs: u64,
    },
}

fn main() -> ExitCode {
    let args = Args::parse();
    let cmd = args.command.unwrap_or(Command::Monitor);

    if let Command::Serve { bind } = &cmd {
        if let Err(e) = serve::run_bridge(bind) {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    if let Err(e) = run(&args.connection, args.state_hz, &args.log, cmd) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run(
    connection: &str,
    state_hz: u64,
    log_paths: &[PathBuf],
    cmd: Command,
) -> Result<(), gcs_core::GcsError> {
    println!("gcs_cli — connection={connection}");
    let vehicle = Vehicle::connect(connection)?;
    for path in log_paths {
        let log = open_log(path)?;
        let kind = if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("tlog"))
        {
            "tlog"
        } else {
            "jsonl"
        };
        println!("logging {kind} to {}", log.path().display());
        vehicle.attach_logger(log);
    }
    vehicle.wait_for_heartbeat(Duration::from_secs(30))?;
    let snap = vehicle.snapshot();
    println!(
        "locked onto vehicle sys={} comp={} mode={}",
        snap.system_id.unwrap(),
        snap.component_id.unwrap(),
        snap.mode
    );
    vehicle.request_streams(4)?;

    let state_every = Duration::from_secs(state_hz.max(1));

    match cmd {
        Command::Monitor => {
            println!("monitoring (Ctrl-C to quit)\n");
            vehicle.monitor(|line| println!("{line}"), state_every)?;
        }
        Command::Arm => {
            vehicle.arm()?;
            println!("ARM accepted (COMMAND_ACK)");
            vehicle.spin_for(
                Duration::from_secs(2),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Disarm => {
            vehicle.disarm()?;
            println!("DISARM accepted (COMMAND_ACK)");
            vehicle.spin_for(
                Duration::from_secs(2),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Mode { mode } => {
            let mode: CopterMode = mode.parse()?;
            vehicle.set_mode(mode)?;
            println!("SET_MODE {mode} accepted (COMMAND_ACK)");
            vehicle.spin_for(
                Duration::from_secs(2),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Takeoff { altitude_m } => {
            vehicle.set_mode(CopterMode::Guided)?;
            println!("SET_MODE GUIDED accepted (COMMAND_ACK)");
            vehicle.arm()?;
            println!("ARM accepted (COMMAND_ACK)");
            vehicle.takeoff(altitude_m)?;
            println!("TAKEOFF alt={altitude_m}m accepted (COMMAND_ACK)");
            vehicle.spin_for(
                Duration::from_secs(5),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Rtl => {
            vehicle.rtl()?;
            println!("RTL accepted (COMMAND_ACK)");
            vehicle.spin_for(
                Duration::from_secs(3),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Land => {
            vehicle.land()?;
            println!("LAND accepted (COMMAND_ACK)");
            vehicle.spin_for(
                Duration::from_secs(3),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Dump { seconds } => {
            vehicle.spin_for(
                Duration::from_secs(seconds),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Params(p) => run_params(&vehicle, p)?,
        Command::Mission(m) => run_mission(&vehicle, m)?,
        Command::Scripts(s) => run_scripts(&vehicle, s)?,
        Command::Serve { .. } => unreachable!("serve handled in main"),
    }

    Ok(())
}

fn run_params(vehicle: &Vehicle, cmd: ParamsCmd) -> Result<(), gcs_core::GcsError> {
    match cmd {
        ParamsCmd::Download { timeout_secs } => {
            println!("downloading parameters…");
            let store = vehicle.download_params(
                Duration::from_secs(timeout_secs),
                |have, exp| match exp {
                    Some(n) => eprintln!("  … {have}/{n}"),
                    None => eprintln!("  … {have}/?"),
                },
            )?;
            println!("downloaded {} parameters", store.len());
        }
        ParamsCmd::Get { name } => {
            let p = vehicle.fetch_param(&name, Duration::from_secs(5))?;
            println!(
                "{} = {} ({:?}, idx={})",
                p.name, p.value, p.param_type, p.index
            );
        }
        ParamsCmd::Set { name, value } => {
            let p = vehicle.set_param(&name, value, Duration::from_secs(5))?;
            println!(
                "set {} = {} (confirmed {:?})",
                p.name, p.value, p.param_type
            );
        }
        ParamsCmd::List { filter } => {
            let store = vehicle.params_snapshot();
            if store.is_empty() {
                eprintln!("local store empty — run `params download` first (or `params get`)");
            }
            let filter = filter.map(|s| s.to_ascii_uppercase());
            let mut n = 0usize;
            for p in store.iter() {
                if let Some(f) = &filter {
                    if !p.name.contains(f) {
                        continue;
                    }
                }
                println!("{} = {}", p.name, p.value);
                n += 1;
            }
            println!("({n} shown, {} in store)", store.len());
        }
        ParamsCmd::Export { path } => {
            // Ensure we have params.
            if vehicle.params_snapshot().is_empty() {
                println!("store empty — downloading first…");
                let _ =
                    vehicle.download_params(Duration::from_secs(60), |have, exp| match exp {
                        Some(n) => eprintln!("  … {have}/{n}"),
                        None => eprintln!("  … {have}/?"),
                    })?;
            }
            vehicle.export_params(&path)?;
            println!("wrote {}", path.display());
        }
        ParamsCmd::Apply { path } => {
            let n =
                vehicle.apply_param_file(&path, Duration::from_secs(5), |name, want, got| {
                    println!("{name}: wrote {want} -> got {}", got.value);
                })?;
            println!("applied {n} parameters from {}", path.display());
        }
    }
    Ok(())
}

fn run_mission(vehicle: &Vehicle, cmd: MissionCmd) -> Result<(), gcs_core::GcsError> {
    match cmd {
        MissionCmd::Download { timeout_secs } => {
            println!("downloading mission…");
            let mission = vehicle
                .download_mission(Duration::from_secs(timeout_secs), |have, total| {
                    eprintln!("  … {have}/{total}")
                })?;
            println!("{mission}");
        }
        MissionCmd::Clear { timeout_secs } => {
            vehicle.clear_mission(Duration::from_secs(timeout_secs))?;
            println!("mission cleared");
        }
        MissionCmd::UploadDemo {
            alt_m,
            timeout_secs,
        } => {
            // Prefer vehicle position; fall back to SITL default home used in docker image.
            let snap = vehicle.snapshot();
            let (lat, lon) = snap
                .position
                .map(|p| (p.lat_deg, p.lon_deg))
                .unwrap_or((42.3898, -71.1476));
            let mission = Mission::demo_around(lat, lon, alt_m);
            println!("uploading demo mission around {lat:.6},{lon:.6} alt={alt_m}m");
            vehicle.upload_mission(
                &mission,
                Duration::from_secs(timeout_secs),
                |have, total| eprintln!("  … item {have}/{total}"),
            )?;
            println!("upload complete:\n{mission}");
        }
        MissionCmd::Show => {
            let mission = vehicle.mission_snapshot();
            if mission.is_empty() {
                println!("local mission empty — run `mission download` or `mission upload-demo`");
            } else {
                println!("{mission}");
            }
        }
    }
    Ok(())
}

fn run_scripts(vehicle: &Vehicle, cmd: ScriptsCmd) -> Result<(), gcs_core::GcsError> {
    use gcs_core::EntryKind;
    match cmd {
        ScriptsCmd::List { timeout_secs } => {
            println!("listing APM/scripts/ and scripts/ …");
            let entries = vehicle.list_scripts(Duration::from_secs(timeout_secs))?;
            if entries.is_empty() {
                println!("(empty — directories missing until first upload)");
            }
            for (dir, e) in &entries {
                match e.kind {
                    EntryKind::File => {
                        let size = e.size.map(|n| format!(" ({n} bytes)")).unwrap_or_default();
                        println!("  F  {dir}/{}{size}", e.name);
                    }
                    EntryKind::Directory => println!("  D  {dir}/{}/", e.name),
                    EntryKind::Skip => println!("  S  {dir}/{}", e.name),
                }
            }
            println!("({} entries)", entries.len());
        }
        ScriptsCmd::Upload {
            path,
            name,
            timeout_secs,
        } => {
            let remotes =
                vehicle.upload_script(&path, name.as_deref(), Duration::from_secs(timeout_secs))?;
            println!("uploaded {} → {}", path.display(), remotes.join(", "));
        }
        ScriptsCmd::Download {
            name,
            path,
            timeout_secs,
        } => {
            vehicle.download_script(&name, &path, Duration::from_secs(timeout_secs))?;
            println!("downloaded {name} → {}", path.display());
        }
        ScriptsCmd::Delete { name, timeout_secs } => {
            vehicle.delete_script(&name, Duration::from_secs(timeout_secs))?;
            println!("deleted {name}");
        }
        ScriptsCmd::Enable { timeout_secs } => {
            vehicle.enable_scripting(Duration::from_secs(timeout_secs))?;
            println!("SCR_ENABLE=1 set — reboot the vehicle for scripting to start");
        }
    }
    Ok(())
}
