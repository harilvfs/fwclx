use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::json;

use crate::clean::{self, Options as CleanOptions};
use crate::distro::Distro;
use crate::output::{ColorChoice, Output};
use crate::target::{self, Category, Target};
use crate::{config, doctor, history, setup, size, targets, theme, tui, update};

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
    #[arg(
        long,
        global = true,
        value_enum,
        default_value_t = ColorChoice::Auto,
        value_name = "WHEN",
        help = "Colorize output: auto, always, or never (also respects NO_COLOR)"
    )]
    pub color:     ColorChoice,
    #[arg(long, short = 'q', global = true, help = "Suppress non-essential output")]
    pub quiet:     bool,
    #[arg(long, global = true, help = "Show extra context such as distro and config paths")]
    pub verbose:   bool,
}

#[derive(Subcommand)]
pub enum Command {
    /// list available cleanup targets
    Targets {
        /// output json
        #[arg(long)]
        json:     bool,
        /// only show targets in this category
        #[arg(long, value_name = "CATEGORY")]
        category: Option<Category>,
    },
    /// scan and show reclaimable space
    Scan {
        /// only scan these target ids (default: all safe targets)
        targets:    Vec<String>,
        /// output json
        #[arg(long)]
        json:       bool,
        /// extra project roots to scan for build artifacts
        #[arg(long = "root")]
        roots:      Vec<PathBuf>,
        /// extra path or glob to exclude from scanning/cleaning
        #[arg(long = "exclude", value_name = "PATH")]
        excludes:   Vec<String>,
        /// only consider files or directories older than a duration like 6h 14d 4w
        #[arg(long = "older-than", value_name = "DURATION")]
        older_than: Option<String>,
        /// keep the n newest entries per file-based target
        #[arg(long, value_name = "N")]
        keep:       Option<usize>,
        /// only scan targets in this category
        #[arg(long, value_name = "CATEGORY")]
        category:   Option<Category>,
        /// mark eligible custom paths as moving to the xdg trash when cleaned
        #[arg(long)]
        trash:      bool,
    },
    /// clean selected targets (dry-run unless --apply)
    Clean {
        /// target ids (default: all safe targets)
        targets:    Vec<String>,
        /// actually delete data
        #[arg(long)]
        apply:      bool,
        /// skip the confirmation prompt
        #[arg(long, short = 'y')]
        yes:        bool,
        /// output json
        #[arg(long)]
        json:       bool,
        /// extra project roots to scan for build artifacts
        #[arg(long = "root")]
        roots:      Vec<PathBuf>,
        /// extra path or glob to exclude from scanning/cleaning
        #[arg(long = "exclude", value_name = "PATH")]
        excludes:   Vec<String>,
        /// only consider files or directories older than a duration like 6h 14d 4w
        #[arg(long = "older-than", value_name = "DURATION")]
        older_than: Option<String>,
        /// keep the n newest entries per file-based target
        #[arg(long, value_name = "N")]
        keep:       Option<usize>,
        /// only clean targets in this category
        #[arg(long, value_name = "CATEGORY")]
        category:   Option<Category>,
        /// move eligible custom paths to the xdg trash instead of deleting them
        #[arg(long)]
        trash:      bool,
        /// do not append this run to cleanup history
        #[arg(long, hide = true)]
        no_history: bool,
    },
    /// browse targets in a tui
    Tui {
        /// extra project roots to scan for build artifacts
        #[arg(long = "root")]
        roots:      Vec<PathBuf>,
        /// extra path or glob to exclude from scanning/cleaning
        #[arg(long = "exclude", value_name = "PATH")]
        excludes:   Vec<String>,
        /// only consider files or directories older than a duration like 6h 14d 4w
        #[arg(long = "older-than", value_name = "DURATION")]
        older_than: Option<String>,
        /// keep the n newest entries per file-based target
        #[arg(long, value_name = "N")]
        keep:       Option<usize>,
        /// only show targets in this category initially
        #[arg(long, value_name = "CATEGORY")]
        category:   Option<Category>,
        /// move eligible custom paths to the xdg trash instead of deleting them
        #[arg(long)]
        trash:      bool,
        /// disable mouse support in the tui
        #[arg(long)]
        no_mouse:   bool,
        /// use plain ascii glyphs for the tui
        #[arg(long)]
        ascii:      bool,
    },
    /// show environment diagnostics and target status
    #[command(alias = "info")]
    Doctor {
        /// output json
        #[arg(long)]
        json: bool,
    },
    /// show recent cleanup runs
    History {
        /// output json
        #[arg(long)]
        json:  bool,
        /// show at most this many entries (default: 20)
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
    },
    /// inspect or validate fwclx configuration files
    Config {
        /// print active config and custom-paths file locations
        #[arg(long)]
        path:  bool,
        /// validate config files and report custom path checks
        #[arg(long)]
        check: bool,
        /// open config.toml in the editor named by editor or visual
        #[arg(long)]
        edit:  bool,
    },
    /// install shell completions plus man page and desktop entry
    Setup {
        /// preview what would be installed without writing files
        #[arg(long)]
        dry_run:        bool,
        /// also install and enable a systemd user timer (systemd user session only)
        #[arg(long)]
        timer:          bool,
        /// systemd calendar expression for --timer (default daily)
        #[arg(long, value_name = "ON_CALENDAR", requires = "timer")]
        timer_schedule: Option<String>,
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

fn context(
    roots: Vec<PathBuf>,
    cli_excludes: Vec<String>,
    older_than: Option<String>,
    keep: Option<usize>,
    trash: bool,
) -> Result<target::Ctx> {
    let home = home_dir();

    let cache = xdg_home("XDG_CACHE_HOME", &home, ".cache");
    let config_base = xdg_home("XDG_CONFIG_HOME", &home, ".config");
    let state = xdg_home("XDG_STATE_HOME", &home, ".local/state");
    let data = xdg_home("XDG_DATA_HOME", &home, ".local/share");
    let cargo = env_home("CARGO_HOME", &home, ".cargo");
    let rustup = env_home("RUSTUP_HOME", &home, ".rustup");

    let loaded = config::load(&config_base)?;
    let config_roots: Vec<PathBuf> =
        loaded.roots.iter().filter_map(|raw| config::expand_path(raw, &home)).collect();

    let mut all_roots = if roots.is_empty() {
        if config_roots.is_empty() { default_roots(&home) } else { config_roots }
    } else {
        roots
    };
    let mut seen = HashSet::new();
    all_roots.retain(|path| seen.insert(path.clone()));

    let excludes = config::merge_values(loaded.exclude, cli_excludes);
    let older_than = older_than.as_deref().map(config::parse_older_than).transpose()?;

    Ok(target::Ctx {
        distro: Distro::detect(),
        home,
        cache,
        state,
        config: config_base,
        data,
        cargo,
        rustup,
        roots: all_roots,
        excludes,
        disabled_targets: loaded.disabled_targets,
        older_than,
        keep,
        trash: trash || loaded.trash,
    })
}

fn select(
    ids: &[String],
    category: Option<Category>,
    ctx: &target::Ctx,
) -> Result<Vec<Box<dyn Target>>> {
    let matches_category =
        |target: &dyn Target| category.is_none_or(|category| target.category() == category);

    if ids.is_empty() {
        return Ok(targets::all()
            .into_iter()
            .filter(|target| target.safe_default())
            .filter(|target| !ctx.disabled_targets.contains(&target.id().to_string()))
            .filter(|target| matches_category(target.as_ref()))
            .collect());
    }

    let mut selected = Vec::new();
    let mut seen = HashSet::new();
    for id in ids {
        match targets::get(id) {
            Some(target) if seen.insert(id.clone()) => {
                if matches_category(target.as_ref()) {
                    selected.push(target);
                }
            }
            Some(_) => {}
            None => bail!("unknown target: {id}"),
        }
    }
    Ok(selected)
}

fn run_config(ctx: &target::Ctx, path: bool, check: bool, edit: bool) -> Result<()> {
    let config_base = &ctx.config;
    let config_path = config::config_file(config_base);
    let paths_path = config::paths_file(config_base);

    if edit {
        config::ensure_config(config_base)?;
        let editor = std::env::var("EDITOR")
            .or_else(|_| std::env::var("VISUAL"))
            .unwrap_or_else(|_| "vi".to_string());
        let status = std::process::Command::new(&editor)
            .arg(&config_path)
            .status()
            .with_context(|| format!("failed to launch editor '{editor}'"))?;
        if !status.success() {
            bail!("editor exited with {status}");
        }
        return Ok(());
    }

    if path {
        println!("config: {}\npaths:  {}", config_path.display(), paths_path.display());
        return Ok(());
    }

    if check {
        let loaded = config::load(config_base)?;
        println!(
            "config: {} ({})",
            config_path.display(),
            if config_path.is_file() { "valid" } else { "missing, using defaults" }
        );
        println!(
            "paths:  {} ({})",
            paths_path.display(),
            if paths_path.is_file() { "present" } else { "missing" }
        );
        println!("exclude entries: {}", loaded.exclude.len());
        for entry in &loaded.exclude {
            println!("  exclude: {entry}");
        }
        println!("configured roots: {}", loaded.roots.len());
        for root in &loaded.roots {
            println!("  root: {root}");
        }
        println!("disabled targets: {}", loaded.disabled_targets.len());
        for id in &loaded.disabled_targets {
            match targets::get(id) {
                Some(_) => println!("  disabled: {id}"),
                None => println!("  disabled: {id} (unknown target id)"),
            }
        }
        println!("trash mode: {}", if loaded.trash { "enabled" } else { "disabled" });

        let (valid, ignored) = targets::custom::inspect(ctx)?;
        println!("custom paths: {} valid, {} ignored", valid.len(), ignored.len());
        for valid in valid {
            println!("  valid: {valid}");
        }
        for ignored in ignored {
            println!("  ignored: {ignored}");
        }
        return Ok(());
    }

    let loaded = config::load(config_base)?;
    println!(
        "config: {} ({})",
        config_path.display(),
        if config_path.is_file() { "present" } else { "missing" }
    );
    println!(
        "paths:  {} ({})",
        paths_path.display(),
        if paths_path.is_file() { "present" } else { "missing" }
    );
    println!(
        "exclude: {}",
        if loaded.exclude.is_empty() { "none".to_string() } else { loaded.exclude.join(", ") }
    );
    println!(
        "roots: {}",
        if loaded.roots.is_empty() { "(defaults)".to_string() } else { loaded.roots.join(", ") }
    );
    println!(
        "disabled_targets: {}",
        if loaded.disabled_targets.is_empty() {
            "none".to_string()
        } else {
            loaded.disabled_targets.join(", ")
        }
    );
    println!("trash: {}", if loaded.trash { "enabled" } else { "disabled" });
    Ok(())
}

pub fn run(cli: Cli) -> Result<()> {
    let output = Output::new(cli.color, cli.quiet, cli.verbose);

    if !matches!(&cli.command, Some(Command::Uninstall { .. })) {
        let config = xdg_home("XDG_CONFIG_HOME", &home_dir(), ".config");
        if let Err(error) = targets::custom::ensure_config(&config) {
            eprintln!("warning: could not create default custom paths config: {error}");
        }
        if let Err(error) = config::ensure_config(&config) {
            eprintln!("warning: could not create default config: {error}");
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
        Command::Targets { json, category } => {
            let ctx = context(Vec::new(), Vec::new(), None, None, false)?;
            let all = targets::all();
            if json {
                let rows: Vec<_> = all
                    .iter()
                    .filter(|target| category.is_none_or(|category| target.category() == category))
                    .map(|target| {
                        let id = target.id();
                        json!({
                            "id": id,
                            "name": target.name(),
                            "description": target.description(),
                            "category": target.category().as_str(),
                            "tags": target.tags(),
                            "default": target.safe_default() && !ctx.disabled_targets.contains(&id.to_string()),
                            "safe_default": target.safe_default(),
                            "disabled": ctx.disabled_targets.contains(&id.to_string()),
                            "privileged": target.privileged(&ctx),
                            "warning": target.warning(),
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&rows)?);
                return Ok(());
            }
            for target in all
                .iter()
                .filter(|target| category.is_none_or(|category| target.category() == category))
            {
                let disabled = ctx.disabled_targets.contains(&target.id().to_string());
                let default = if disabled {
                    "disabled"
                } else if target.safe_default() {
                    "default"
                } else {
                    "opt-in"
                };
                let privilege = if target.privileged(&ctx) { "root" } else { "user" };
                println!(
                    "{:<16} {:<10} {:<8} {:<5} {:<38} {}",
                    target.id(),
                    target.category().as_str(),
                    default,
                    privilege,
                    target.name(),
                    target.description()
                );
                if let Some(warning) = target.warning() {
                    println!("                 warning: {warning}");
                }
            }
            Ok(())
        }
        Command::Scan {
            targets: ids,
            json,
            roots,
            excludes,
            older_than,
            keep,
            category,
            trash,
        } => {
            let ctx = context(roots, excludes, older_than, keep, trash)?;
            let selected = select(&ids, category, &ctx)?;
            let mut rows = Vec::new();

            for target in &selected {
                let scan = target.scan(&ctx)?;
                rows.push((
                    target.id().to_string(),
                    target.name().to_string(),
                    target.category(),
                    target.tags(),
                    scan,
                ));
            }

            if json {
                let out: Vec<_> = rows
                    .iter()
                    .map(|(id, name, category, tags, scan)| {
                        json!({
                            "id": id,
                            "name": name,
                            "category": category.as_str(),
                            "tags": tags,
                            "bytes": scan.bytes,
                            "details": scan.details,
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                if output.verbose {
                    println!(
                        "{}",
                        output.dim(format!("config: {}", ctx.config.join("fwclx").display()))
                    );
                }
                if !output.quiet {
                    println!("Distro: {} ({})\n", ctx.distro.pretty, ctx.distro.id);
                } else if output.verbose {
                    println!("Distro: {} ({})", ctx.distro.pretty, ctx.distro.id);
                }
                let mut total = 0u64;
                for (id, name, _category, _tags, scan) in &rows {
                    if output.quiet {
                        println!("{:<12} {}", id, size::human(scan.bytes));
                    } else {
                        println!(
                            "{} {:>10}  {}",
                            output.accent(format!("{:<12}", id)),
                            size::human(scan.bytes),
                            name
                        );
                        for detail in &scan.details {
                            println!("             {detail}");
                        }
                    }
                    total += scan.bytes;
                }
                if !output.quiet {
                    println!(
                        "\n{} {}",
                        output.bold("Total reclaimable:"),
                        output.warning(size::human(total))
                    );
                }
            }
            Ok(())
        }
        Command::Clean {
            targets: ids,
            apply,
            yes,
            json,
            roots,
            excludes,
            older_than,
            keep,
            category,
            trash,
            no_history,
        } => {
            let ctx = context(roots, excludes, older_than, keep, trash)?;
            let selected = select(&ids, category, &ctx)?;
            let options = CleanOptions { apply, yes, json, record_history: !no_history, output };
            clean::run(&ctx, &selected, &options)
        }
        Command::Tui { roots, excludes, older_than, keep, category, trash, no_mouse, ascii } => {
            let ctx = context(roots, excludes, older_than, keep, trash)?;
            tui::run(&ctx, tui::Options { no_mouse, ascii, category })
        }
        Command::Doctor { json } => {
            let ctx = context(Vec::new(), Vec::new(), None, None, false)?;
            doctor::run(&ctx, json, output)
        }
        Command::History { json, limit } => {
            let ctx = context(Vec::new(), Vec::new(), None, None, false)?;
            history::run(&ctx.state, json, Some(limit.unwrap_or(20)))
        }
        Command::Config { path, check, edit } => {
            let ctx = context(Vec::new(), Vec::new(), None, None, false)?;
            run_config(&ctx, path, check, edit)
        }
        Command::Setup { dry_run, timer, timer_schedule } => {
            setup::run_setup(dry_run, timer, timer_schedule)
        }
        Command::Completions { shell } => setup::run_completions(shell),
        Command::CheckUpdate => update::run_check_update(),
        Command::Update => update::run_update(),
        Command::Uninstall { dry_run, yes, keep_config } => {
            setup::run_uninstall(dry_run, yes, keep_config)
        }
    }
}
