use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::distro::Distro;
use crate::target::{self, Target};
use crate::{clean, size, targets, theme, tui};

#[derive(Parser)]
#[command(
    name = "fwclx",
    version,
    about = "Cross-distribution Linux cleanup tool",
    arg_required_else_help = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command:   Option<Command>,
    #[arg(
        long,
        global = true,
        value_name = "THEME",
        help = "Set and persist the TUI theme, or `default` to reset"
    )]
    pub set_theme: Option<String>,
}

#[derive(Subcommand)]
pub enum Command {
    /// List available cleanup targets
    Targets,
    /// Scan and show reclaimable space
    Scan {
        /// Only scan these target ids (default: all safe targets)
        targets: Vec<String>,
        /// Output JSON
        #[arg(long)]
        json:    bool,
        /// Extra project roots to scan for build artifacts
        #[arg(long = "root")]
        roots:   Vec<PathBuf>,
    },
    /// Clean selected targets (dry-run unless --apply)
    Clean {
        /// Target ids (default: all safe targets)
        targets: Vec<String>,
        /// Actually delete data
        #[arg(long)]
        apply:   bool,
        /// Skip the confirmation prompt
        #[arg(long, short = 'y')]
        yes:     bool,
        /// Extra project roots to scan for build artifacts
        #[arg(long = "root")]
        roots:   Vec<PathBuf>,
    },
    /// Browse targets in a TUI
    Tui {
        /// Extra project roots to scan for build artifacts
        #[arg(long = "root")]
        roots: Vec<PathBuf>,
    },
}

fn context(roots: Vec<PathBuf>) -> target::Ctx {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));

    let mut all_roots = roots;
    if all_roots.is_empty() {
        for candidate in ["Documents/GitHub", "Projects", "src", "dev"] {
            let path = home.join(candidate);
            if path.exists() {
                all_roots.push(path);
            }
        }
    }

    target::Ctx { distro: Distro::detect(), home, roots: all_roots }
}

fn select(ids: &[String]) -> Result<Vec<Box<dyn Target>>> {
    if ids.is_empty() {
        return Ok(targets::all().into_iter().filter(|target| target.safe_default()).collect());
    }

    let mut selected = Vec::new();
    for id in ids {
        match targets::get(id) {
            Some(target) => selected.push(target),
            None => anyhow::bail!("unknown target: {id}"),
        }
    }
    Ok(selected)
}

pub fn run(cli: Cli) -> Result<()> {
    if let Some(theme) = &cli.set_theme {
        if theme == "default" {
            theme::reset();
            println!("Default theme restored.");
        } else if theme::is_valid(theme) {
            theme::save(&theme::from_name(theme));
            println!("{theme} has been set as your default theme.");
        } else {
            anyhow::bail!("unknown theme: {theme}. valid themes: {}", theme::NAMES.join(", "));
        }
        return Ok(());
    }

    let Some(command) = cli.command else {
        anyhow::bail!("no command given");
    };

    match command {
        Command::Targets => {
            let ctx = context(Vec::new());
            for target in targets::all() {
                let default = if target.safe_default() { "default" } else { "opt-in" };
                let privilege = if target.privileged(&ctx) { "root" } else { "user" };
                println!(
                    "{:<12} {:<32} {:<8} {:<5} {}",
                    target.id(),
                    target.name(),
                    default,
                    privilege,
                    target.description()
                );
            }
            Ok(())
        }
        Command::Scan { targets: ids, json, roots } => {
            let ctx = context(roots);
            let selected = select(&ids)?;
            let mut rows = Vec::new();

            for target in &selected {
                let scan = target.scan(&ctx)?;
                rows.push((target.id().to_string(), target.name().to_string(), scan));
            }

            if json {
                let out: Vec<_> = rows
                    .iter()
                    .map(|(id, name, scan)| {
                        serde_json::json!({
                            "id": id,
                            "name": name,
                            "bytes": scan.bytes,
                            "details": scan.details,
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!("Distro: {} ({})\n", ctx.distro.pretty, ctx.distro.id);
                let mut total = 0u64;
                for (id, name, scan) in &rows {
                    println!("{:<12} {:>10}  {}", id, size::human(scan.bytes), name);
                    for detail in &scan.details {
                        println!("             {detail}");
                    }
                    total += scan.bytes;
                }
                println!("\nTotal reclaimable: {}", size::human(total));
            }
            Ok(())
        }
        Command::Clean { targets: ids, apply, yes, roots } => {
            let ctx = context(roots);
            let selected = select(&ids)?;
            clean::run(&ctx, &selected, apply, yes)
        }
        Command::Tui { roots } => {
            let ctx = context(roots);
            tui::run(&ctx)
        }
    }
}
