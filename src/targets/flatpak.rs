use std::path::PathBuf;

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target, has, privilege_command, root_prefix};

pub struct Flatpak;

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn dirs(ctx: &Ctx) -> Vec<PathBuf> {
    let system =
        env_path("FLATPAK_SYSTEM_DIR").unwrap_or_else(|| PathBuf::from("/var/lib/flatpak"));
    let user = env_path("FLATPAK_USER_DIR").unwrap_or_else(|| ctx.data.join("flatpak"));
    let mut dirs = vec![system, user];
    let legacy = ctx.home.join(".local/share/flatpak");
    if legacy.is_dir() && !dirs.iter().any(|dir| dir == &legacy) {
        dirs.push(legacy);
    }
    dirs
}

impl Target for Flatpak {
    fn id(&self) -> &'static str {
        "flatpak"
    }

    fn name(&self) -> &'static str {
        "Flatpak runtimes"
    }

    fn description(&self) -> &'static str {
        "Unused Flatpak runtimes (system and user)"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::System
    }

    fn tags(&self) -> &'static [&'static str] {
        &["flatpak"]
    }

    fn privileged(&self, _ctx: &Ctx) -> bool {
        true
    }

    fn safe_default(&self) -> bool {
        has("flatpak")
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut details = Vec::new();
        let mut total = 0;

        for dir in dirs(ctx) {
            if dir.is_dir() {
                let size = dir_size(&dir);
                total += size;
                details.push(format!("{}: {}", dir.display(), human(size)));
            }
        }

        details.push(format!("total storage: {} (only unused runtimes are removed)", human(total)));

        Ok(Scan { bytes: 0, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before =
            dirs(ctx).iter().filter(|dir| dir.is_dir()).map(|dir| dir_size(dir)).sum::<u64>();

        let prefix = match root_prefix() {
            Some(tool) if !tool.is_empty() => format!("{tool} "),
            _ => String::new(),
        };

        if !apply {
            return Ok(Clean {
                freed:   0,
                actions: vec![
                    "would run: flatpak uninstall --unused -y".into(),
                    format!("would run: {prefix}flatpak uninstall --unused -y"),
                ],
            });
        }

        let mut actions = Vec::new();
        if has("flatpak") {
            let _ = std::process::Command::new("flatpak")
                .args(["uninstall", "--unused", "-y"])
                .status();
            actions.push("ran: flatpak uninstall --unused -y".into());

            if let Some(mut command) = privilege_command("flatpak") {
                let _ = command.args(["uninstall", "--unused", "-y"]).status();
                actions.push(format!("ran: {prefix}flatpak uninstall --unused -y (system)"));
            }
        }

        let after =
            dirs(ctx).iter().filter(|dir| dir.is_dir()).map(|dir| dir_size(dir)).sum::<u64>();
        Ok(Clean { freed: before.saturating_sub(after), actions })
    }
}
