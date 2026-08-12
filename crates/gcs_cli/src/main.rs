use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use gcs_core::{CopterMode, Vehicle, DEFAULT_SITL_CONNECTION};

#[derive(Debug, Parser)]
#[command(
    name = "gcs_cli",
    about = "Rust GCS CLI: monitor ArduPilot telemetry and send high-level commands"
)]
struct Args {
    /// MAVLink connection string (udpin / udpout / tcpout / …)
    #[arg(long, global = true, default_value = DEFAULT_SITL_CONNECTION)]
    connection: String,

    /// How often to print aggregated vehicle state while monitoring
    #[arg(long, global = true, default_value_t = 1)]
    state_hz: u64,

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
}

fn main() -> ExitCode {
    let args = Args::parse();
    let cmd = args.command.unwrap_or(Command::Monitor);

    if let Err(e) = run(&args.connection, args.state_hz, cmd) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run(connection: &str, state_hz: u64, cmd: Command) -> Result<(), gcs_core::GcsError> {
    println!("gcs_cli — connection={connection}");
    let vehicle = Vehicle::connect(connection)?;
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
            println!("sent ARM");
            vehicle.spin_for(
                Duration::from_secs(3),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Disarm => {
            vehicle.disarm()?;
            println!("sent DISARM");
            vehicle.spin_for(
                Duration::from_secs(3),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Mode { mode } => {
            let mode: CopterMode = mode.parse()?;
            vehicle.set_mode(mode)?;
            println!("sent SET_MODE {mode}");
            vehicle.spin_for(
                Duration::from_secs(3),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Takeoff { altitude_m } => {
            vehicle.set_mode(CopterMode::Guided)?;
            println!("sent SET_MODE GUIDED");
            thread_sleep(500);
            vehicle.arm()?;
            println!("sent ARM");
            thread_sleep(500);
            vehicle.takeoff(altitude_m)?;
            println!("sent TAKEOFF alt={altitude_m}m");
            vehicle.spin_for(
                Duration::from_secs(8),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Rtl => {
            vehicle.rtl()?;
            println!("sent RTL");
            vehicle.spin_for(
                Duration::from_secs(5),
                |l| println!("{l}"),
                Some(state_every),
            )?;
        }
        Command::Land => {
            vehicle.land()?;
            println!("sent LAND");
            vehicle.spin_for(
                Duration::from_secs(5),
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
    }

    Ok(())
}

fn thread_sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}
