use std::path::PathBuf;

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

fn paths(ctx: &Ctx) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for name in ["baloo", "tracker3", "tracker", "nepomuk"] {
        paths.push(ctx.data.join(name));
    }
    paths.retain(|path| path.is_dir());
    ctx.filter_paths(paths)
}

fn path_size(path: &std::path::Path) -> u64 {
    dir_size(path)
}

pub struct DesktopIndex;

impl Target for DesktopIndex {
    fn id(&self) -> &'static str {
        "desktop-index"
    }

    fn name(&self) -> &'static str {
        "Desktop file indexes (opt-in)"
    }

    fn description(&self) -> &'static str {
        "KDE Baloo and GNOME Tracker index databases; they rebuild automatically"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["kde", "gnome"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Opt-in. Deleting index databases forces a full desktop search re-index; personal files stay untouched.",
        )
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for path in paths(ctx) {
            let size = path_size(&path);
            if size > 0 {
                bytes += size;
                details.push(format!("{}: {}", ctx.display_path(&path), human(size)));
            }
        }
        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();
        for path in paths(ctx) {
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
