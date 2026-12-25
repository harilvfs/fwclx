use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target, run_capture};

pub struct Toolchains;

fn installed() -> Vec<(String, bool)> {
    let Some(output) = run_capture("rustup", &["toolchain", "list"]) else {
        return Vec::new();
    };

    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let name = line.split_whitespace().next()?.to_string();
            let is_default = line.contains("default");
            Some((name, is_default))
        })
        .collect()
}

fn pinned(ctx: &Ctx) -> Vec<String> {
    let mut channels = Vec::new();

    for root in &ctx.roots {
        for entry in walkdir::WalkDir::new(root)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_map(|entry| entry.ok())
        {
            let file_name = entry.file_name().to_string_lossy();
            if file_name != "rust-toolchain.toml" && file_name != "rust-toolchain" {
                continue;
            }
            let Ok(content) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((key, value)) = line.split_once('=') {
                    if key.trim() == "channel" {
                        channels.push(value.trim().trim_matches('"').to_string());
                    }
                } else if file_name == "rust-toolchain" && !line.starts_with('[') {
                    channels.push(line.trim_matches('"').to_string());
                }
            }
        }
    }

    channels
}

fn is_pinned(name: &str, channels: &[String]) -> bool {
    channels.iter().any(|channel| name == channel || name.starts_with(&format!("{channel}-")))
}

impl Target for Toolchains {
    fn id(&self) -> &'static str {
        "toolchains"
    }

    fn name(&self) -> &'static str {
        "Rust toolchains"
    }

    fn description(&self) -> &'static str {
        "Installed rustup toolchains that are neither default nor pinned by a project"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Build
    }

    fn tags(&self) -> &'static [&'static str] {
        &["rust"]
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let channels = pinned(ctx);
        let mut reclaimable = 0;
        let mut details = Vec::new();

        for (name, is_default) in installed() {
            let dir = ctx.rustup.join("toolchains").join(&name);
            let size = dir_size(&dir);
            let kept = is_default || is_pinned(&name, &channels);
            if kept {
                details.push(format!("{name}: {} (kept)", human(size)));
            } else {
                reclaimable += size;
                details.push(format!("{name}: {} (removable)", human(size)));
            }
        }

        Ok(Scan { bytes: reclaimable, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let channels = pinned(ctx);
        let mut actions = Vec::new();
        let mut freed = 0;

        for (name, is_default) in installed() {
            if is_default || is_pinned(&name, &channels) {
                continue;
            }

            let dir = ctx.rustup.join("toolchains").join(&name);
            let size = dir_size(&dir);

            if apply {
                let status = std::process::Command::new("rustup")
                    .args(["toolchain", "uninstall", &name])
                    .status()?;
                actions.push(format!("rustup toolchain uninstall {name} ({status})"));
                freed += size;
            } else {
                actions.push(format!("would uninstall {name} ({})", human(size)));
                freed += size;
            }
        }

        if actions.is_empty() {
            actions.push("nothing to remove".into());
        }

        Ok(Clean { freed, actions })
    }
}
