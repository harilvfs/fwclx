use std::process::Command;

use anyhow::Result;

use crate::target::{Clean, Ctx, Scan, Target, has, run_capture};

fn commands() -> Vec<Vec<&'static str>> {
    let mut commands = Vec::new();
    if has("docker") {
        commands.push(vec!["docker", "builder", "prune", "-f"]);
        commands.push(vec!["docker", "image", "prune", "-f"]);
    }
    if has("podman") {
        commands.push(vec!["podman", "image", "prune", "-f"]);
        commands.push(vec!["podman", "image", "prune", "--build-cache", "-f"]);
    }
    commands
}

fn append_report(details: &mut Vec<String>, label: &str, output: Option<String>) {
    match output {
        Some(output) => {
            details.push(format!("{label}:"));
            details.extend(output.lines().take(20).map(str::to_string));
        }
        None => details.push(format!("{label}: not available")),
    }
}

pub struct ContainerCache;

impl Target for ContainerCache {
    fn id(&self) -> &'static str {
        "container-cache"
    }

    fn name(&self) -> &'static str {
        "Container build cache (opt-in)"
    }

    fn description(&self) -> &'static str {
        "Prunes dangling Docker/Podman images and build cache only; containers, networks, and volumes stay untouched"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Containers
    }

    fn tags(&self) -> &'static [&'static str] {
        &["docker", "podman"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Opt-in. Prunes Docker/Podman build cache and dangling images only; containers, networks, and volumes stay untouched.",
        )
    }

    fn scan(&self, _ctx: &Ctx) -> Result<Scan> {
        let mut details = Vec::new();
        if has("docker") {
            append_report(&mut details, "docker", run_capture("docker", &["system", "df"]));
        } else {
            details.push("docker not found".into());
        }
        if has("podman") {
            append_report(&mut details, "podman", run_capture("podman", &["system", "df"]));
        } else {
            details.push("podman not found".into());
        }
        details.push(
            "prune commands only touch dangling images and build cache; volumes and containers are left alone"
                .into(),
        );
        Ok(Scan { bytes: 0, details })
    }

    fn clean(&self, _ctx: &Ctx, apply: bool) -> Result<Clean> {
        let commands = commands();
        if commands.is_empty() {
            return Ok(Clean { freed: 0, actions: vec!["docker/podman not found".into()] });
        }

        if !apply {
            let actions = commands
                .iter()
                .map(|command| format!("would run: {}", command.join(" ")))
                .collect();
            return Ok(Clean { freed: 0, actions });
        }

        let mut actions = Vec::new();
        for command in commands {
            match Command::new(command[0]).args(&command[1..]).status() {
                Ok(status) => {
                    actions.push(format!("ran: {} ({status})", command.join(" ")));
                }
                Err(error) => {
                    actions.push(format!("failed: {} ({error})", command.join(" ")));
                }
            }
        }
        Ok(Clean { freed: 0, actions })
    }
}
