use anyhow::Result;
use clap::Parser;

fn main() -> Result<()> {
    fwclx::cli::run(fwclx::cli::Cli::parse())
}
