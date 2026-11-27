#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! X-Hair: tray daemon and on-demand crosshair studio.

mod autostart;
mod daemon;
mod icon;
mod library;
mod studio;
mod tray;

use std::fs::OpenOptions;
use std::process::ExitCode;

use fs2::FileExt;

const USAGE: &str = "\
X-Hair — anti-cheat-safe crosshair overlay

USAGE:
    x-hair              Start the tray daemon
    x-hair --studio     Open the Studio window (spawned on demand by the tray)
    x-hair --help       Show this help
    x-hair --version    Print the version

The daemon needs no elevation. Global weapon-slot switching on Linux requires
membership of the `input` group (see the README).";

fn main() -> ExitCode {
    xhair_platform::configure_process();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("x-hair {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--studio") {
        studio::run(args.iter().any(|arg| arg == "--community"));
        return ExitCode::SUCCESS;
    }

    let _lock = match acquire_lock() {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("x-hair: {error}");
            return ExitCode::SUCCESS;
        }
    };

    match tray::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("x-hair: {error}");
            ExitCode::FAILURE
        }
    }
}

fn acquire_lock() -> Result<std::fs::File, String> {
    let directory = xhair_core::config_dir();
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let path = directory.join("xhair.lock");
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    file.try_lock_exclusive()
        .map_err(|_| "X-Hair is already running".to_string())?;
    Ok(file)
}
