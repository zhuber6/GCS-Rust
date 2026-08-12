use clap::Parser;
use gcs_core::{run_link_loop, DEFAULT_CONNECTION};

#[derive(Debug, Parser)]
#[command(
    name = "gcs_cli",
    about = "Minimal Rust GCS: connect to ArduPilot SITL, print telemetry, send GCS heartbeat + stream request"
)]
struct Args {
    /// MAVLink connection string (udpin / udpout / tcpout / tcpin / serial / …)
    #[arg(long, default_value = DEFAULT_CONNECTION)]
    connection: String,

    /// Rate (Hz) for REQUEST_DATA_STREAM ALL after first vehicle heartbeat
    #[arg(long, default_value_t = 4)]
    stream_rate: u16,
}

fn main() {
    let args = Args::parse();

    println!("gcs_cli — iteration 0 link test");
    println!("connection = {}", args.connection);
    println!("Ctrl-C to quit\n");

    if let Err(e) = run_link_loop(&args.connection, args.stream_rate, |line| {
        println!("{line}");
    }) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
