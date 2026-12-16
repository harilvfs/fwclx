use anyhow::Result;

use crate::target::{Clean, Ctx, Scan, Target, run_capture};

// report only, storage holds distrobox boxes
pub struct Containers;

impl Target for Containers {
    fn id(&self) -> &'static str {
        "containers"
    }

    fn name(&self) -> &'static str {
        "Distrobox / Podman (report only)"
    }

    fn description(&self) -> &'static str {
        "Container storage is never pruned: it holds your distrobox boxes"
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn scan(&self, _ctx: &Ctx) -> Result<Scan> {
        let mut details = Vec::new();

        if let Some(output) = run_capture("podman", &["system", "df"]) {
            details.extend(output.lines().map(str::to_string));
        } else {
            details.push("podman not found".into());
        }

        if let Some(output) = run_capture("distrobox", &["list"]) {
            details.push(String::new());
            details.extend(output.lines().map(str::to_string));
        }

        Ok(Scan { bytes: 0, details })
    }

    fn clean(&self, _ctx: &Ctx, _apply: bool) -> Result<Clean> {
        Ok(Clean {
            freed:   0,
            actions: vec![
                "report-only: distrobox/podman storage is intentionally never pruned".into(),
            ],
        })
    }
}
