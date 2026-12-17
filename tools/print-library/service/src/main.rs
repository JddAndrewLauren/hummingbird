//! `print-library`: the service's command line. See `../README.md`.
//!
//! ```text
//! print-library gather [--copy] [--config <path>]
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use print_library::config::{self, Config};
use print_library::gather::{gather, Mode};

const USAGE: &str = "usage: print-library gather [--copy] [--config <path>]

  gather    copy model files from the notebook's checkouts into the synced
            model folder. A dry run unless --copy is given.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("print-library: {message}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let mut it = args.iter();
    match it.next().map(String::as_str) {
        Some("gather") => {}
        Some("-h" | "--help") => {
            println!("{USAGE}");
            return Ok(());
        }
        _ => return Err(USAGE.to_string()),
    }
    let mut mode = Mode::DryRun;
    let mut config_flag = None;
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--copy" => mode = Mode::Copy,
            "--config" => {
                let path = it.next().ok_or("--config needs a path")?;
                config_flag = Some(PathBuf::from(path));
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    let path = config::locate(config_flag).map_err(|e| e.to_string())?;
    let config = Config::load(&path).map_err(|e| e.to_string())?;
    let report = gather(&config, mode).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}
