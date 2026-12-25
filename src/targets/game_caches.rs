use std::path::PathBuf;

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

fn paths(ctx: &Ctx) -> Vec<PathBuf> {
    let mut paths = Vec::new();

    let steam_roots = [
        ctx.home.join(".steam/steam/steamapps"),
        ctx.home.join(".local/share/Steam/steamapps"),
        ctx.home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps"),
        ctx.home.join(".var/app/com.valvesoftware.Steam/.steam/steam/steamapps"),
    ];
    for root in steam_roots {
        for child in ["shadercache", "downloading", "temp"] {
            paths.push(root.join(child));
        }
    }
    paths.push(ctx.cache.join("steam"));
    paths.sort();
    paths.dedup();
    ctx.filter_paths(paths)
}

pub struct GameCaches;

impl Target for GameCaches {
    fn id(&self) -> &'static str {
        "game-caches"
    }

    fn name(&self) -> &'static str {
        "Steam caches (opt-in)"
    }

    fn description(&self) -> &'static str {
        "Steam shader caches and partial download/temp directories (including Flatpak Steam)"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["steam", "games"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Opt-in. Close Steam first; shader caches and partial downloads regenerate automatically.",
        )
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for path in paths(ctx) {
            if path.is_dir() {
                let size = dir_size(&path);
                if size > 0 {
                    bytes += size;
                    details.push(format!("{}: {}", ctx.display_path(&path), human(size)));
                }
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for path in paths(ctx) {
            if !path.is_dir() {
                continue;
            }
            let label = ctx.display_path(&path);
            if !apply {
                actions.push(format!("would remove {label}"));
                continue;
            }
            match std::fs::remove_dir_all(&path) {
                Ok(()) => actions.push(format!("removed {label}")),
                Err(error) => actions.push(format!("failed to remove {label}: {error}")),
            }
        }

        if actions.is_empty() {
            actions.push("nothing to remove".into());
        }
        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}
