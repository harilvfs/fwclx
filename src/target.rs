use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use anyhow::Result;

use crate::distro::Distro;

#[derive(Clone)]
pub struct Ctx {
    pub distro: Distro,
    pub home:   PathBuf,
    pub cache:  PathBuf,
    pub state:  PathBuf,
    pub config: PathBuf,
    pub data:   PathBuf,
    pub cargo:  PathBuf,
    pub rustup: PathBuf,
    pub roots:  Vec<PathBuf>,
}

impl Ctx {
    pub fn display_path(&self, path: &Path) -> String {
        path.strip_prefix(&self.home).unwrap_or(path).display().to_string()
    }
}

#[derive(Debug, Default)]
pub struct Scan {
    pub bytes:   u64,
    pub details: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Clean {
    pub freed:   u64,
    pub actions: Vec<String>,
}

pub trait Target: Send {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;

    fn safe_default(&self) -> bool {
        true
    }

    fn warning(&self) -> Option<&'static str> {
        None
    }

    fn privileged(&self, _ctx: &Ctx) -> bool {
        false
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan>;
    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean>;
}

pub fn has(bin: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(bin).is_file()))
        .unwrap_or(false)
}

pub fn run_capture(bin: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(bin).args(args).output().ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        None
    }
}

pub fn is_root() -> bool {
    run_capture("id", &["-u"]).is_some_and(|uid| uid.trim() == "0")
}

pub fn root_prefix() -> Option<&'static str> {
    static PREFIX: OnceLock<Option<&'static str>> = OnceLock::new();
    *PREFIX.get_or_init(|| {
        if is_root() {
            Some("")
        } else if has("sudo") {
            Some("sudo")
        } else if has("doas") {
            Some("doas")
        } else {
            None
        }
    })
}

pub fn privilege_command(program: &str) -> Option<Command> {
    let prefix = root_prefix()?;
    let mut command = if prefix.is_empty() {
        Command::new(program)
    } else {
        let mut command = Command::new(prefix);
        command.arg(program);
        command
    };
    command.env("LC_ALL", "C");
    Some(command)
}
