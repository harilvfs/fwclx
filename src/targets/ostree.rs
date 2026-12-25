use anyhow::Result;

use crate::target::{Clean, Ctx, Scan, Target, has, privilege_command, root_prefix};

pub struct Ostree;

impl Target for Ostree {
    fn id(&self) -> &'static str {
        "ostree"
    }

    fn name(&self) -> &'static str {
        "rpm-ostree metadata"
    }

    fn description(&self) -> &'static str {
        "Repository metadata cleanup only; deployments, kernels, and boot entries are never touched"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::System
    }

    fn tags(&self) -> &'static [&'static str] {
        &["fedora", "ostree"]
    }

    fn safe_default(&self) -> bool {
        has("rpm-ostree")
    }

    fn privileged(&self, ctx: &Ctx) -> bool {
        ctx.distro.family != crate::distro::Family::Termux
    }

    fn scan(&self, _ctx: &Ctx) -> Result<Scan> {
        if !has("rpm-ostree") {
            return Ok(Scan::default());
        }
        Ok(Scan {
            bytes:   0,
            details: vec![
                "rpm-ostree detected: metadata cleanup uses rpm-ostree cleanup -m".into(),
                "deployments, kernels, and boot entries are left untouched".into(),
            ],
        })
    }

    fn clean(&self, _ctx: &Ctx, apply: bool) -> Result<Clean> {
        if !has("rpm-ostree") {
            return Ok(Clean { freed: 0, actions: vec!["rpm-ostree not found".into()] });
        }
        if !apply {
            if root_prefix().is_none() {
                return Ok(Clean {
                    freed:   0,
                    actions: vec!["skipped: no sudo or doas available".into()],
                });
            }
            let prefix = match root_prefix() {
                Some("") => "",
                Some("sudo") => "sudo ",
                Some("doas") => "doas ",
                _ => "",
            };
            return Ok(Clean {
                freed:   0,
                actions: vec![format!("would run: {prefix}rpm-ostree cleanup -m")],
            });
        }
        let Some(mut command) = privilege_command("rpm-ostree") else {
            return Ok(Clean {
                freed:   0,
                actions: vec!["skipped: no sudo or doas available".into()],
            });
        };
        let status = command.args(["cleanup", "-m"]).status()?;
        Ok(Clean { freed: 0, actions: vec![format!("ran: rpm-ostree cleanup -m ({status})")] })
    }
}
