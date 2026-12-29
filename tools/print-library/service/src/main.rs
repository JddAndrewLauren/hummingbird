//! `print-library`: the service's command line. See `../README.md`.
//!
//! ```text
//! print-library gather [--copy] [--config <path>]
//! print-library serve  [--config <path>] [--port <n>] [--page <dir>]
//! print-library demo   [--port <n>] [--page <dir>]
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use print_library::autogather;
use print_library::commit;
use print_library::config::{self, Config};
use print_library::fixture;
use print_library::gather::{gather, Mode};
use print_library::server::{self, Site};

/// The page's port when neither `--port` nor the config names one.
const DEFAULT_PORT: u16 = 4925;
/// `demo`'s port when `--port` is not given: beside a real copy on 4925.
const DEMO_PORT: u16 = 4926;

const USAGE: &str = "usage:
  print-library gather [--copy] [--config <path>]
  print-library serve  [--config <path>] [--port <n>] [--page <dir>]
  print-library demo   [--port <n>] [--page <dir>]

  gather    copy model files from the notebook's checkouts into the synced
            model folder. A dry run unless --copy is given.
  serve     serve the page on http://127.0.0.1:<port>/ over the notebook the
            config names. The port is --port, else the config's, else 4925.
            While it runs it also gathers: once at start, then whenever a
            model file is made or changed in a checkout.
  demo      serve the page over a fresh copy of the invented fixture library
            (never the real notebook), on --port or 4926.";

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

#[derive(Default)]
struct Flags {
    copy: bool,
    config: Option<PathBuf>,
    port: Option<u16>,
    page: Option<PathBuf>,
}

fn run(args: &[String]) -> Result<(), String> {
    let mut it = args.iter();
    let command = match it.next().map(String::as_str) {
        Some(c @ ("gather" | "serve" | "demo")) => c,
        Some("-h" | "--help") => {
            println!("{USAGE}");
            return Ok(());
        }
        _ => return Err(USAGE.to_string()),
    };
    let allowed: &[&str] = match command {
        "gather" => &["--copy", "--config"],
        "serve" => &["--config", "--port", "--page"],
        _ => &["--port", "--page"],
    };
    let mut flags = Flags::default();
    while let Some(arg) = it.next() {
        if matches!(arg.as_str(), "-h" | "--help") {
            println!("{USAGE}");
            return Ok(());
        }
        if !allowed.contains(&arg.as_str()) {
            return Err(format!("unknown argument `{arg}` for {command}\n{USAGE}"));
        }
        let mut value = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--copy" => flags.copy = true,
            "--config" => flags.config = Some(PathBuf::from(value()?)),
            "--page" => flags.page = Some(PathBuf::from(value()?)),
            "--port" => {
                let v = value()?;
                flags.port = Some(v.parse().map_err(|_| format!("--port `{v}` is not a port"))?);
            }
            _ => unreachable!("checked against `allowed`"),
        }
    }
    let page = flags.page.unwrap_or_else(server::default_page);

    match command {
        "gather" => {
            let config = load(flags.config)?;
            let mode = if flags.copy { Mode::Copy } else { Mode::DryRun };
            let report = gather(&config, mode).map_err(|e| e.to_string())?;
            println!("{report}");
            match report.failed.len() {
                0 => Ok(()),
                n => Err(format!("{n} could not be copied; see \"Failed\" above")),
            }
        }
        "serve" => {
            let path = config::locate(flags.config).map_err(|e| e.to_string())?;
            let config = Config::load(&path).map_err(|e| e.to_string())?;
            let port = flags.port.or(config.port).unwrap_or(DEFAULT_PORT);
            // The commit's ledger (#934) sits beside the config, outside the notebook.
            let ledger = path.parent().unwrap_or(std::path::Path::new(".")).join(commit::LEDGER_FILE);
            // Held until the server ends; `demo` has no checkouts to gather.
            let _auto = autogather::start(config.clone()).map_err(|e| format!("watching the checkouts: {e}"))?;
            serve(Site { main_clone: config.main_clone, checkouts: config.checkouts, models: config.models, page, port, template: config.project_template, ledger, inbox: config.inbox })
        }
        _ => {
            // Kept, not cleaned up: the server runs until the process is
            // killed, so a drop guard would never run anyway. Each start
            // makes a new folder; the OS clears its temp folder.
            let dir = tempfile::Builder::new()
                .prefix("print-library-demo-")
                .tempdir()
                .map_err(|e| format!("creating the demo folder: {e}"))?
                .keep();
            let built = fixture::build(&fixture::shipped(), &dir).map_err(|e| e.to_string())?;
            println!("print-library: demo library built in {}", dir.display());
            let port = flags.port.unwrap_or(DEMO_PORT);
            serve(Site { main_clone: built.main_clone, checkouts: built.checkouts, models: built.models, page, port, template: built.project_template, ledger: built.ledger, inbox: Some(built.inbox) })
        }
    }
}

fn load(flag: Option<PathBuf>) -> Result<Config, String> {
    let path = config::locate(flag).map_err(|e| e.to_string())?;
    Config::load(&path).map_err(|e| e.to_string())
}

fn serve(site: Site) -> Result<(), String> {
    server::serve(site).map_err(|e| format!("serving: {e}"))
}
