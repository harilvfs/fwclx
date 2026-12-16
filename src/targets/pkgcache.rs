use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;
use walkdir::WalkDir;

use crate::distro::{Distro, Family};
use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target, has, privilege_command, root_prefix, run_capture};

pub struct PkgCache;

const ARCH_CACHE: &str = "/var/cache/pacman/pkg";

fn termux_prefix() -> PathBuf {
    std::env::var_os("PREFIX")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data/data/com.termux/files/usr"))
}

fn cache_paths(distro: &Distro) -> Vec<PathBuf> {
    match distro.family {
        Family::Arch => vec![PathBuf::from(ARCH_CACHE)],
        Family::Debian => vec![PathBuf::from("/var/cache/apt/archives")],
        Family::Fedora => vec![
            PathBuf::from("/var/cache/dnf"),
            PathBuf::from("/var/cache/libdnf5"),
            PathBuf::from("/var/cache/yum"),
        ],
        Family::Suse => vec![PathBuf::from("/var/cache/zypp")],
        Family::Alpine => vec![PathBuf::from("/var/cache/apk")],
        Family::Void => vec![PathBuf::from("/var/cache/xbps")],
        Family::Gentoo => {
            vec![PathBuf::from("/var/cache/distfiles"), PathBuf::from("/var/cache/binpkgs")]
        }
        Family::Solus => vec![PathBuf::from("/var/cache/eopkg")],
        Family::Slackware => vec![PathBuf::from("/var/cache/packages")],
        Family::Mageia => vec![PathBuf::from("/var/cache/urpmi/rpms")],
        Family::Termux => vec![termux_prefix().join("var/cache/apt/archives")],
        Family::FreeBsd => vec![PathBuf::from("/var/cache/pkg")],
        Family::NetBsd => vec![PathBuf::from("/var/db/pkgin/cache")],
        Family::Nix | Family::Guix | Family::OpenBsd | Family::Other => Vec::new(),
    }
}

fn scan_extra() -> (u64, Vec<String>) {
    let mut bytes = 0;
    let mut details = Vec::new();

    if let Ok(entries) = std::fs::read_dir(ARCH_CACHE) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("download-") && entry.path().is_dir() {
                let size = dir_size(&entry.path());
                bytes += size;
                details.push(format!("{ARCH_CACHE}/{name}: {}", human(size)));
            }
        }
    }

    (bytes, details)
}

fn arch_reclaimable() -> u64 {
    let installed = run_capture("pacman", &["-Q"]).unwrap_or_default();
    let prefixes: Vec<String> = installed
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(2, ' ');
            let name = parts.next()?.trim();
            let version = parts.next()?.split_whitespace().next()?.trim();
            if name.is_empty() || version.is_empty() {
                None
            } else {
                Some(format!("{name}-{version}-"))
            }
        })
        .collect();

    if prefixes.is_empty() {
        return 0;
    }

    WalkDir::new(ARCH_CACHE)
        .max_depth(1)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy();
            !prefixes.iter().any(|prefix| name.starts_with(prefix.as_str()))
        })
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}

fn dead_store_paths(bin: &str, args: &[&str], store: &str) -> Option<Vec<PathBuf>> {
    let output = run_capture(bin, args)?;
    Some(
        output
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with(store))
            .map(PathBuf::from)
            .collect(),
    )
}

fn dead_scan(bin: &str, args: &[&str], store: &str, label: &str) -> Scan {
    let Some(paths) = dead_store_paths(bin, args, store) else {
        return Scan { bytes: 0, details: vec![format!("could not list dead {label} paths")] };
    };
    let bytes: u64 = paths.iter().map(|path| dir_size(path)).sum();
    let details = if paths.is_empty() {
        vec![format!("no dead {label} paths")]
    } else {
        vec![format!("dead {label} paths: {} ({})", paths.len(), human(bytes))]
    };
    Scan { bytes, details }
}

fn clean_commands(distro: &Distro) -> Vec<Vec<&'static str>> {
    match distro.family {
        Family::Arch if has("paccache") => {
            vec![vec!["paccache", "-rk1"], vec!["paccache", "-ruk0"]]
        }
        Family::Arch if has("pacman") => vec![vec!["pacman", "-Sc", "--noconfirm"]],
        Family::Debian if has("apt-get") => vec![vec!["apt-get", "clean"]],
        Family::Debian if has("apt") => vec![vec!["apt", "clean"]],
        Family::Fedora if has("dnf") => vec![vec!["dnf", "clean", "all"]],
        Family::Fedora if has("yum") => vec![vec!["yum", "clean", "all"]],
        Family::Suse if has("zypper") => vec![vec!["zypper", "clean", "-a"]],
        Family::Alpine if has("apk") => vec![vec!["apk", "cache", "clean"]],
        Family::Void if has("xbps-remove") => vec![vec!["xbps-remove", "-O"]],
        Family::Gentoo => {
            let mut commands = Vec::new();
            if has("eclean-dist") {
                commands.push(vec!["eclean-dist", "-d"]);
            } else if has("find") && Path::new("/var/cache/distfiles").is_dir() {
                commands.push(vec!["find", "/var/cache/distfiles", "-mindepth", "1", "-delete"]);
            }
            if has("eclean-pkg") {
                commands.push(vec!["eclean-pkg", "-d"]);
            } else if has("find") && Path::new("/var/cache/binpkgs").is_dir() {
                commands.push(vec!["find", "/var/cache/binpkgs", "-mindepth", "1", "-delete"]);
            }
            commands
        }
        Family::Solus if has("eopkg") => vec![vec!["eopkg", "delete-cache"]],
        Family::Slackware if has("slackpkg") => vec![vec!["slackpkg", "clean"]],
        Family::Mageia if has("urpmi") => vec![vec!["urpmi", "--clean"]],
        Family::Termux if has("pkg") => vec![vec!["pkg", "clean"]],
        Family::Termux if has("apt-get") => vec![vec!["apt-get", "clean"]],
        Family::FreeBsd if has("pkg") => vec![vec!["pkg", "clean", "-a", "-y"]],
        Family::NetBsd if has("pkgin") => vec![vec!["pkgin", "clean"]],
        Family::Nix if has("nix-store") => vec![vec!["nix-store", "--gc"]],
        Family::Guix if has("guix") => vec![vec!["guix", "gc"]],
        _ => Vec::new(),
    }
}

fn prefix_label(ctx: &Ctx) -> &'static str {
    if ctx.distro.family == Family::Termux {
        return "";
    }
    match root_prefix() {
        Some("sudo") => "sudo ",
        Some("doas") => "doas ",
        _ => "",
    }
}

fn command_for(ctx: &Ctx, program: &str) -> Option<Command> {
    if ctx.distro.family == Family::Termux {
        let mut command = Command::new(program);
        command.env("LC_ALL", "C");
        Some(command)
    } else {
        privilege_command(program)
    }
}

fn error_message(ctx: &Ctx) -> String {
    match ctx.distro.family {
        Family::OpenBsd => "OpenBSD does not keep a persistent package cache".into(),
        Family::Other => "no supported package manager found".into(),
        _ => "no supported package cache or cleanup command found".into(),
    }
}

impl Target for PkgCache {
    fn id(&self) -> &'static str {
        "pkgcache"
    }

    fn name(&self) -> &'static str {
        "Package cache"
    }

    fn description(&self) -> &'static str {
        "Old downloaded packages or unreachable store paths kept by the distro"
    }

    fn privileged(&self, ctx: &Ctx) -> bool {
        ctx.distro.family != Family::Termux
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        match ctx.distro.family {
            Family::Arch => {
                let total = dir_size(Path::new(ARCH_CACHE));
                let (extra_bytes, extra_details) = scan_extra();
                let reclaimable = arch_reclaimable() + extra_bytes;
                let mut details = vec![format!(
                    "{ARCH_CACHE}: {} total, ~{} reclaimable",
                    human(total.saturating_sub(extra_bytes)),
                    human(reclaimable)
                )];
                details.extend(extra_details);
                return Ok(Scan { bytes: reclaimable, details });
            }
            Family::Nix => {
                return Ok(dead_scan(
                    "nix-store",
                    &["--gc", "--print-dead"],
                    "/nix/store/",
                    "nix store",
                ));
            }
            Family::Guix => {
                return Ok(dead_scan("guix", &["gc", "--list-dead"], "/gnu/store/", "guix store"));
            }
            Family::OpenBsd => {
                return Ok(Scan {
                    bytes:   0,
                    details: vec!["OpenBSD does not keep a persistent package cache".into()],
                });
            }
            _ => {}
        }

        let mut bytes = 0;
        let mut details = Vec::new();
        for path in cache_paths(&ctx.distro) {
            if path.is_dir() {
                let size = dir_size(&path);
                bytes += size;
                details.push(format!("{}: {}", path.display(), human(size)));
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let commands = clean_commands(&ctx.distro);

        if commands.is_empty() {
            return Ok(Clean { freed: 0, actions: vec![error_message(ctx)] });
        }

        let mut actions = Vec::new();

        if !apply {
            if ctx.distro.family != Family::Termux && root_prefix().is_none() {
                actions.push("skipped: no sudo or doas available".into());
            } else {
                for command in &commands {
                    actions.push(format!("would run: {}{}", prefix_label(ctx), command.join(" ")));
                }
            }
            if ctx.distro.family == Family::Arch {
                actions.push(format!("would remove {ARCH_CACHE}/download-*"));
            }
            return Ok(Clean { freed: before, actions });
        }

        for command in &commands {
            let Some(mut process) = command_for(ctx, command[0]) else {
                actions.push("skipped: no sudo or doas available".into());
                continue;
            };
            process.args(&command[1..]);
            match process.status() {
                Ok(status) => actions.push(format!(
                    "ran: {}{} ({status})",
                    prefix_label(ctx),
                    command.join(" ")
                )),
                Err(error) => actions.push(format!(
                    "failed: {}{} ({error})",
                    prefix_label(ctx),
                    command.join(" ")
                )),
            }
        }

        if ctx.distro.family == Family::Arch {
            let stale: Vec<PathBuf> = std::fs::read_dir(ARCH_CACHE)
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|entry| {
                            entry.file_name().to_string_lossy().starts_with("download-")
                        })
                        .map(|entry| entry.path())
                        .filter(|path| path.is_dir())
                        .collect()
                })
                .unwrap_or_default();

            if !stale.is_empty() {
                if let Some(mut process) = command_for(ctx, "rm") {
                    process.arg("-rf");
                    process.args(&stale);
                    match process.status() {
                        Ok(status) => actions.push(format!(
                            "removed {} stale download director{} ({status})",
                            stale.len(),
                            if stale.len() == 1 { "y" } else { "ies" }
                        )),
                        Err(error) => {
                            actions.push(format!("failed to remove stale downloads ({error})"))
                        }
                    }
                } else {
                    actions.push("skipped stale downloads: no sudo or doas available".into());
                }
            }
        }

        let after = self.scan(ctx)?.bytes;
        Ok(Clean { freed: before.saturating_sub(after), actions })
    }
}
