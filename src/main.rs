mod clean;
mod cli;
mod distro;
mod pty;
mod setup;
mod size;
mod target;
mod targets;
mod theme;
mod tui;

use anyhow::Result;
use clap::Parser;

fn main() -> Result<()> {
    cli::run(cli::Cli::parse())
}
