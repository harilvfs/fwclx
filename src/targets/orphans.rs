use std::process::Command;

use anyhow::Result;

use crate::distro::Family;
use crate::target::{Clean, Ctx, Scan, Target, has};

fn run_any(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    if text.trim().is_empty() {
        text = String::from_utf8_lossy(&output.stderr).into_owned();
    }
    (!text.trim().is_empty()).then_some(text)
}

fn append_output(details: &mut Vec<String>, label: &str, output: Option<String>) {
    match output {
        Some(output) => {
            details.push(format!("{label}:"));
            details.extend(
                output
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .take(20)
                    .map(str::to_string),
            );
        }
        None => details.push(format!("{label}: none reported")),
    }
}

fn report(ctx: &Ctx) -> Vec<String> {
    let mut details = vec!["report-only: fwclx never removes packages or kernels".into()];
    match ctx.distro.family {
        Family::Debian | Family::Termux if has("apt-get") => {
            append_output(
                &mut details,
                "apt-get autoremove",
                run_any("apt-get", &["-s", "autoremove"]),
            );
        }
        Family::Arch if has("pacman") => {
            append_output(&mut details, "pacman orphan packages", run_any("pacman", &["-Qtdq"]));
        }
        Family::Fedora if has("dnf") => {
            append_output(
                &mut details,
                "dnf autoremove",
                run_any("dnf", &["autoremove", "--assumeno"]),
            );
        }
        Family::Fedora if has("yum") => {
            append_output(
                &mut details,
                "yum autoremove",
                run_any("yum", &["autoremove", "--assumeno"]),
            );
        }
        Family::Suse if has("zypper") => {
            append_output(
                &mut details,
                "zypper unneeded packages",
                run_any("zypper", &["--non-interactive", "packages", "--unneeded"]),
            );
        }
        Family::Gentoo if has("emerge") => {
            append_output(
                &mut details,
                "emerge depclean",
                run_any("emerge", &["--pretend", "--depclean"]),
            );
        }
        Family::Gentoo if has("eclean") => {
            append_output(&mut details, "eclean", run_any("eclean", &["--pretend", "packages"]));
        }
        _ => details.push("no orphan package query available for this distribution".into()),
    }
    details
}

pub struct Orphans;

impl Target for Orphans {
    fn id(&self) -> &'static str {
        "orphans"
    }

    fn name(&self) -> &'static str {
        "Orphaned packages (report only)"
    }

    fn description(&self) -> &'static str {
        "Review orphaned packages and unneeded deps (apt, pacman, dnf, zypper, emerge); never removes packages"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Packages
    }

    fn tags(&self) -> &'static [&'static str] {
        &["report"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some("Report only. Review the list and remove packages yourself with your package manager.")
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        Ok(Scan { bytes: 0, details: report(ctx) })
    }

    fn clean(&self, _ctx: &Ctx, _apply: bool) -> Result<Clean> {
        Ok(Clean {
            freed:   0,
            actions: vec!["report-only: no packages or kernels are removed by fwclx".into()],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_limits_output_lines() {
        let mut details = Vec::new();
        let output = (1..=30).map(|i| format!("  package-{i}  ")).collect::<Vec<_>>().join("\n");
        append_output(&mut details, "test", Some(output));
        assert_eq!(details[0], "test:");
        assert_eq!(details.len(), 21);
        assert_eq!(details[1], "package-1");
    }
}
