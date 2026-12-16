use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

// report only, never auto delete
const CANDIDATES: &[&str] = &["helium", ".cache/Ladybird"];

pub struct Leftovers;

impl Target for Leftovers {
    fn id(&self) -> &'static str {
        "leftovers"
    }

    fn name(&self) -> &'static str {
        "Leftovers (review)"
    }

    fn description(&self) -> &'static str {
        "Possible duplicate installs / leftovers; never auto-deleted"
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut details = Vec::new();
        for relative in CANDIDATES {
            let path = ctx.home.join(relative);
            if path.exists() {
                details.push(format!("{relative}: {} (review manually)", human(dir_size(&path))));
            }
        }
        Ok(Scan { bytes: 0, details })
    }

    fn clean(&self, _ctx: &Ctx, _apply: bool) -> Result<Clean> {
        Ok(Clean { freed: 0, actions: vec!["report-only: review leftovers manually".into()] })
    }
}
