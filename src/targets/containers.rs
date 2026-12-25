use std::path::Path;

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target, has, run_capture};

pub struct Containers;

fn append_report(details: &mut Vec<String>, label: &str, output: Option<String>) {
    match output {
        Some(output) => {
            details.push(String::new());
            details.push(format!("{label}:"));
            details.extend(output.lines().map(str::to_string));
        }
        None => details.push(format!("{label}: not available")),
    }
}

impl Target for Containers {
    fn id(&self) -> &'static str {
        "containers"
    }

    fn name(&self) -> &'static str {
        "Podman / Docker / Distrobox (report only)"
    }

    fn description(&self) -> &'static str {
        "Container storage is never pruned: it may hold distrobox boxes, images, and volumes"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Containers
    }

    fn tags(&self) -> &'static [&'static str] {
        &["docker", "podman", "distrobox"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Report only. Container storage is never pruned, so distrobox boxes, images, and volumes stay untouched.",
        )
    }

    fn scan(&self, _ctx: &Ctx) -> Result<Scan> {
        let mut details = Vec::new();

        if has("podman") {
            append_report(&mut details, "podman", run_capture("podman", &["system", "df"]));
        } else {
            details.push("podman not found".into());
        }

        if has("docker") {
            append_report(&mut details, "docker", run_capture("docker", &["system", "df"]));
        } else {
            details.push("docker not found".into());
        }

        if has("distrobox") {
            append_report(&mut details, "distrobox", run_capture("distrobox", &["list"]));
        } else {
            details.push("distrobox not found".into());
        }

        for (label, path) in [
            ("containerd storage", "/var/lib/containerd"),
            ("docker storage", "/var/lib/docker"),
            ("podman storage", "/var/lib/containers"),
        ] {
            let path = Path::new(path);
            if path.is_dir() {
                details.push(format!("{label}: {} (report only)", human(dir_size(path))));
            }
        }

        if has("ctr") {
            append_report(
                &mut details,
                "containerd namespaces",
                run_capture("ctr", &["namespaces", "ls"]),
            );
        }

        Ok(Scan { bytes: 0, details })
    }

    fn clean(&self, _ctx: &Ctx, _apply: bool) -> Result<Clean> {
        Ok(Clean {
            freed:   0,
            actions: vec![
                "report-only: podman, docker, containerd, and distrobox storage are never pruned"
                    .into(),
            ],
        })
    }
}
