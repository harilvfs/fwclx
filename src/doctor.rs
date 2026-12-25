use anyhow::Result;
use serde_json::json;

use crate::output::Output;
use crate::target::{self, Ctx};
use crate::{config, targets};

const TOOLS: &[&str] = &[
    "sudo",
    "doas",
    "journalctl",
    "flatpak",
    "snap",
    "docker",
    "podman",
    "distrobox",
    "rpm-ostree",
    "nix-store",
    "guix",
    "pkg",
    "apt-get",
    "pacman",
    "dnf",
    "zypper",
    "apk",
    "xbps-remove",
    "emerge",
    "cargo",
    "rustup",
];

pub fn run(ctx: &Ctx, json: bool, output: Output) -> Result<()> {
    let privileged_tool = if target::is_root() {
        "root".to_string()
    } else {
        target::root_prefix().unwrap_or("none").to_string()
    };
    let config_base = &ctx.config;
    let tools: Vec<(String, bool)> =
        TOOLS.iter().map(|tool| ((*tool).to_string(), target::has(tool))).collect();
    let target_rows: Vec<_> = targets::all()
        .into_iter()
        .map(|target| {
            let id = target.id().to_string();
            let disabled = ctx.disabled_targets.contains(&id);
            json!({
                "id": id,
                "name": target.name(),
                "category": target.category().as_str(),
                "tags": target.tags(),
                "safe_default": target.safe_default(),
                "privileged": target.privileged(ctx),
                "disabled": disabled,
                "default_enabled": target.safe_default() && !disabled,
                "warning": target.warning(),
            })
        })
        .collect();

    if json {
        let payload = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "distro": {
                "id": ctx.distro.id,
                "pretty": ctx.distro.pretty,
                "family": format!("{:?}", ctx.distro.family),
            },
            "paths": {
                "home": ctx.home,
                "cache": ctx.cache,
                "state": ctx.state,
                "config": ctx.config,
                "data": ctx.data,
                "cargo": ctx.cargo,
                "rustup": ctx.rustup,
                "config_file": config::config_file(config_base),
                "paths_file": config::paths_file(config_base),
                "history_file": crate::history::history_file(&ctx.state),
            },
            "privilege_tool": privileged_tool,
            "config": {
                "exclude": ctx.excludes,
                "roots": ctx.roots,
                "disabled_targets": ctx.disabled_targets,
                "trash": ctx.trash,
            },
            "tools": tools.iter().map(|(tool, available)| json!({
                "name": tool,
                "available": available,
            })).collect::<Vec<_>>(),
            "targets": target_rows,
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    println!("{} {}", output.bold("fwclx"), env!("CARGO_PKG_VERSION"));
    println!("Distro: {} ({}) [{:?}]", ctx.distro.pretty, ctx.distro.id, ctx.distro.family);
    println!("Privilege tool: {privileged_tool}");
    println!();
    println!("{}", output.bold("Paths"));
    println!("  home:     {}", ctx.home.display());
    println!("  cache:    {}", ctx.cache.display());
    println!("  state:    {}", ctx.state.display());
    println!("  config:   {}", ctx.config.display());
    println!("  data:     {}", ctx.data.display());
    println!("  cargo:    {}", ctx.cargo.display());
    println!("  rustup:   {}", ctx.rustup.display());
    println!(
        "  cfg file: {} ({})",
        config::config_file(config_base).display(),
        if config::config_file(config_base).is_file() { "present" } else { "missing" }
    );
    println!(
        "  paths file: {} ({})",
        config::paths_file(config_base).display(),
        if config::paths_file(config_base).is_file() { "present" } else { "missing" }
    );
    println!("  history:  {}", crate::history::history_file(&ctx.state).display());
    println!();
    println!("{}", output.bold("Tools"));
    for (tool, available) in &tools {
        let status = if *available { output.success("yes") } else { output.dim("no") };
        println!("  {:<12} {status}", tool);
    }
    if !ctx.excludes.is_empty() {
        println!();
        println!("{}", output.bold("Excludes"));
        for exclude in &ctx.excludes {
            println!("  {exclude}");
        }
    }
    if !ctx.disabled_targets.is_empty() {
        println!();
        println!("{}: {}", output.bold("Disabled targets"), ctx.disabled_targets.join(", "));
    }
    println!("  trash mode: {}", if ctx.trash { "enabled" } else { "disabled" });
    println!();
    println!("{}", output.bold("Targets"));
    for row in &target_rows {
        let id = row["id"].as_str().unwrap_or("");
        let category = row["category"].as_str().unwrap_or("");
        let privileged = row["privileged"].as_bool().unwrap_or(false);
        let default_enabled = row["default_enabled"].as_bool().unwrap_or(false);
        let disabled = row["disabled"].as_bool().unwrap_or(false);
        let status = if disabled {
            output.dim("disabled")
        } else if default_enabled {
            output.success("default")
        } else {
            output.accent("opt-in")
        };
        let access = if privileged { "root" } else { "user" };
        println!(
            "  {:<16} {:<11} {:<7} {:<6} {}",
            id,
            category,
            access,
            status,
            row["name"].as_str().unwrap_or("")
        );
    }
    Ok(())
}
