use std::path::PathBuf;

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

pub struct Trash;

fn dirs(ctx: &Ctx) -> Vec<PathBuf> {
    vec![ctx.data.join("Trash/files"), ctx.data.join("Trash/info"), ctx.home.join(".Trash")]
}

impl Target for Trash {
    fn id(&self) -> &'static str {
        "trash"
    }

    fn name(&self) -> &'static str {
        "Trash"
    }

    fn description(&self) -> &'static str {
        "Files in the user's trash (freedesktop spec and ~/.Trash)"
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();

        for dir in dirs(ctx) {
            if dir.is_dir() {
                let size = dir_size(&dir);
                bytes += size;
                details.push(format!("{}: {}", ctx.display_path(&dir), human(size)));
            }
        }

        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;

        if !apply {
            return Ok(Clean {
                freed:   before,
                actions: vec!["would empty the user's trash".into()],
            });
        }

        for dir in dirs(ctx) {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let _ = std::fs::remove_dir_all(&path);
                    } else {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }

        let freed = before.saturating_sub(self.scan(ctx)?.bytes);
        Ok(Clean { freed, actions: vec!["emptied trash".into()] })
    }
}
