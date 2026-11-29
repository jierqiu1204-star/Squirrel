mod app;
mod files;
mod gitskills;
mod inventory;
mod lookup;
mod origin;
mod platform;
mod proxy;
mod remote;
mod store;
mod terminal;
#[cfg(windows)]
mod windows_git;

use anyhow::{Context, Result, bail, ensure};
use std::{
    env,
    io::{self, IsTerminal},
    path::PathBuf,
    process::ExitCode,
};

const TAGLINE: &str = "Manage skills for your local agents.";

fn run() -> Result<()> {
    match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => (),
        [flag] if flag == "--version" || flag == "-V" => {
            println!("squ {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!(
                "Squirrel · {TAGLINE}\n\nUsage\n  squ            Open the interactive menu\n  squ --version  Show the version\n\nUse ↑↓ or 1–5 to select, then press Enter. In List, press / to search.\nOn Home or List, press F to review origin issues and R to retry unresolved skills.\nPress C then O and enter a URL to change a skill's origin, or type local\nto stop tracking it. In skill details, press L to mark an unknown skill\nas local or clear its local mark.\nIn Update, Consolidate, and Remove, use Space to mark skills.\nPress A in Update to update all directories."
            );
            return Ok(());
        }
        _ => bail!("Run squ to open the menu or squ --help for usage"),
    }
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "Run squ in an interactive terminal"
    );
    let home = env::var_os("SQUIRREL_HOME")
        .map(PathBuf::from)
        .or_else(env::home_dir)
        .context("Could not find your home directory")?;
    terminal::run(app::App::open(&home, remote::Forge::default())?)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("squ · {e:#}");
            ExitCode::FAILURE
        }
    }
}
