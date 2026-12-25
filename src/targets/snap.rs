use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::size::human;
use crate::target::{Clean, Ctx, Scan, Target, has, privilege_command, root_prefix, run_capture};

pub struct Snap;

const SNAP_DIR: &str = "/var/lib/snapd/snaps";
const SNAP_CACHE: &str = "/var/lib/snapd/cache";

fn parse_disabled(output: &str) -> Vec<(String, String)> {
    output
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.len() < 5 {
                return None;
            }
            let disabled = fields.iter().skip(4).any(|field| field.contains("disabled"));
            if !disabled {
                return None;
            }
            Some((fields[0].to_string(), fields[2].to_string()))
        })
        .collect()
}

fn disabled_revisions() -> Vec<(String, String)> {
    run_capture("snap", &["list", "--all"])
        .map(|output| parse_disabled(&output))
        .unwrap_or_default()
}

fn revision_path(name: &str, revision: &str) -> PathBuf {
    Path::new(SNAP_DIR).join(format!("{name}_{revision}.snap"))
}

fn cache_files(ctx: &Ctx) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(SNAP_CACHE) else {
        return Vec::new();
    };
    let files: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .collect();
    ctx.filter_paths(files)
}

fn total(paths: &[PathBuf]) -> u64 {
    paths.iter().filter_map(|path| fs::metadata(path).ok()).map(|meta| meta.len()).sum()
}

impl Target for Snap {
    fn id(&self) -> &'static str {
        "snap"
    }

    fn name(&self) -> &'static str {
        "Snap revisions and cache"
    }

    fn description(&self) -> &'static str {
        "Disabled Snap revisions and cached Snap package files"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::System
    }

    fn tags(&self) -> &'static [&'static str] {
        &["snap"]
    }

    fn safe_default(&self) -> bool {
        has("snap") || Path::new(SNAP_CACHE).is_dir()
    }

    fn privileged(&self, ctx: &Ctx) -> bool {
        ctx.distro.family != crate::distro::Family::Termux
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();

        for (name, revision) in disabled_revisions() {
            let path = revision_path(&name, &revision);
            let size = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
            bytes += size;
            details.push(format!("disabled snap: {name} (rev {revision}): {}", human(size)));
        }

        let cache = cache_files(ctx);
        let cache_bytes = total(&cache);
        if !cache.is_empty() {
            bytes += cache_bytes;
            details.push(format!(
                "cached snap packages: {} file(s), {}",
                cache.len(),
                human(cache_bytes)
            ));
        }

        if details.is_empty() && has("snap") {
            details.push("no disabled Snap revisions or cached packages".into());
        }

        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let disabled = disabled_revisions();
        let cache = cache_files(ctx);

        if disabled.is_empty() && cache.is_empty() {
            return Ok(Clean { freed: 0, actions: vec!["nothing to remove".into()] });
        }

        if !apply {
            let mut actions = Vec::new();
            if ctx.distro.family != crate::distro::Family::Termux && root_prefix().is_none() {
                actions.push("skipped: no sudo or doas available".into());
            } else {
                let prefix = match root_prefix() {
                    Some("") => "",
                    Some("sudo") => "sudo ",
                    Some("doas") => "doas ",
                    _ => "",
                };
                for (name, revision) in &disabled {
                    actions.push(format!(
                        "would run: {prefix}snap remove {name} --revision={revision}"
                    ));
                }
                if !cache.is_empty() {
                    actions
                        .push(format!("would delete {} cached snap package file(s)", cache.len()));
                }
            }
            return Ok(Clean { freed: before, actions });
        }

        let mut actions = Vec::new();
        for (name, revision) in &disabled {
            let Some(mut command) = privilege_command("snap") else {
                actions.push("skipped: no sudo or doas available".into());
                break;
            };
            match command
                .args(["remove", name.as_str(), &format!("--revision={revision}")])
                .status()
            {
                Ok(status) => actions
                    .push(format!("ran: snap remove {name} --revision={revision} ({status})")),
                Err(error) => actions
                    .push(format!("failed: snap remove {name} --revision={revision}: {error}")),
            }
        }

        if !cache.is_empty() {
            if let Some(mut command) = privilege_command("rm") {
                command.arg("-f").args(&cache);
                match command.status() {
                    Ok(status) => actions.push(format!("deleted cached snap packages ({status})")),
                    Err(error) => actions.push(format!("failed to delete snap cache: {error}")),
                }
            } else {
                actions.push("skipped snap cache: no sudo or doas available".into());
            }
        }

        let after = self.scan(ctx)?.bytes;
        Ok(Clean { freed: before.saturating_sub(after), actions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_disabled_snap_revisions() {
        let output = "Name Version Rev Tracking Publisher Notes\ncore20 20240416 2318 latest/stable canonical base\ncore20 20240228 2261 latest/stable canonical base,disabled\nexample 1.0 5000 latest/stable vendor disabled\n";
        let parsed = parse_disabled(output);
        assert_eq!(
            parsed,
            vec![("core20".into(), "2261".into()), ("example".into(), "5000".into())]
        );
    }
}
