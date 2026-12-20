use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::distro::Distro;
use crate::target::{self, Target};
use crate::{clean, setup, size, targets, theme, tui, update};

#[derive(Parser)]
#[command(
    name = "fwclx",
    version,
    about = "Cross-distribution cleanup tool",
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
    /// list available cleanup targets
    Targets,
    /// scan and show reclaimable space
    Scan {
        /// only scan these target ids (default: all safe targets)
        targets: Vec<String>,
        /// output JSON
        #[arg(long)]
        json:    bool,
        /// extra project roots to scan for build artifacts
        #[arg(long = "root")]
        roots:   Vec<PathBuf>,
    },
    /// clean selected targets (dry-run unless --apply)
    Clean {
        /// target ids (default: all safe targets)
        targets: Vec<String>,
        /// actually delete data
        #[arg(long)]
        apply:   bool,
        /// skip the confirmation prompt
        #[arg(long, short = 'y')]
        yes:     bool,
        /// extra project roots to scan for build artifacts
        #[arg(long = "root")]
        roots:   Vec<PathBuf>,
    },
    /// browse targets in a TUI
    Tui {
        /// extra project roots to scan for build artifacts
        #[arg(long = "root")]
        roots: Vec<PathBuf>,
    },
    /// install shell completions, man page, and desktop entry
    Setup {
        /// preview what would be installed without writing files
        #[arg(long)]
        dry_run: bool,
    },
    /// generate shell completions
    Completions {
        /// shell to generate completions for
        shell: clap_complete::Shell,
    },
    /// check for a newer release
    CheckUpdate,
    /// update fwclx using its detected install method
    Update,
    /// remove installed fwclx files
    Uninstall {
        /// preview what would be removed without deleting files
        #[arg(long)]
        dry_run:     bool,
        /// skip the confirmation prompt
        #[arg(long, short = 'y')]
        yes:         bool,
        /// keep the fwclx config directory
        #[arg(long)]
        keep_config: bool,
    },
}

fn env_home(var: &str, home: &Path, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(fallback))
}

fn xdg_home(var: &str, home: &Path, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(fallback))
}

fn default_roots(home: &Path) -> Vec<PathBuf> {
    const CANDIDATES: &[&str] =
        &["Projects", "projects", "src", "dev", "code", "repos", "workspace", "git", "Development"];

    let mut roots: Vec<PathBuf> =
        CANDIDATES.iter().map(|name| home.join(name)).filter(|path| path.is_dir()).collect();

    if let Ok(cwd) = std::env::current_dir()
        && cwd != home
        && cwd != Path::new("/")
        && !roots.iter().any(|root| cwd.starts_with(root) || root.starts_with(&cwd))
    {
        roots.push(cwd);
    }

    roots
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn context(roots: Vec<PathBuf>) -> target::Ctx {
    let home = home_dir();

    let cache = xdg_home("XDG_CACHE_HOME", &home, ".cache");
    let config = xdg_home("XDG_CONFIG_HOME", &home, ".config");
    let state = xdg_home("XDG_STATE_HOME", &home, ".local/state");
    let data = xdg_home("XDG_DATA_HOME", &home, ".local/share");
    let cargo = env_home("CARGO_HOME", &home, ".cargo");
    let rustup = env_home("RUSTUP_HOME", &home, ".rustup");

    let mut all_roots = if roots.is_empty() { default_roots(&home) } else { roots };
    let mut seen = HashSet::new();
    all_roots.retain(|path| seen.insert(path.clone()));

    target::Ctx {
        distro: Distro::detect(),
        home,
        cache,
        state,
        config,
        data,
        cargo,
        rustup,
        roots: all_roots,
    }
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
    if !matches!(&cli.command, Some(Command::Uninstall { .. })) {
        let config = xdg_home("XDG_CONFIG_HOME", &home_dir(), ".config");
        if let Err(error) = targets::custom::ensure_config(&config) {
            eprintln!("warning: could not create default custom paths config: {error}");
        }
    }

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
                    "{:<16} {:<38} {:<8} {:<5} {}",
                    target.id(),
                    target.name(),
                    default,
                    privilege,
                    target.description()
                );
                if let Some(warning) = target.warning() {
                    println!("                 warning: {warning}");
                }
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
        Command::Setup { dry_run } => setup::run_setup(dry_run),
        Command::Completions { shell } => setup::run_completions(shell),
        Command::CheckUpdate => update::run_check_update(),
        Command::Update => update::run_update(),
        Command::Uninstall { dry_run, yes, keep_config } => {
            setup::run_uninstall(dry_run, yes, keep_config)
        }
    }
}
