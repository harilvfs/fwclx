use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;

use crate::config;
use crate::distro::Distro;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    Packages,
    Logs,
    Caches,
    Browsers,
    Build,
    Containers,
    System,
    Custom,
}

impl Category {
    pub const ALL: &'static [Category] = &[
        Category::Packages,
        Category::Logs,
        Category::Caches,
        Category::Browsers,
        Category::Build,
        Category::Containers,
        Category::System,
        Category::Custom,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Packages => "packages",
            Category::Logs => "logs",
            Category::Caches => "caches",
            Category::Browsers => "browsers",
            Category::Build => "build",
            Category::Containers => "containers",
            Category::System => "system",
            Category::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Category::Packages => "Packages",
            Category::Logs => "Logs",
            Category::Caches => "Caches",
            Category::Browsers => "Browsers",
            Category::Build => "Build",
            Category::Containers => "Containers",
            Category::System => "System",
            Category::Custom => "Custom",
        }
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Category {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "packages" | "package" => Ok(Category::Packages),
            "logs" | "log" => Ok(Category::Logs),
            "caches" | "cache" => Ok(Category::Caches),
            "browsers" | "browser" => Ok(Category::Browsers),
            "build" | "builds" => Ok(Category::Build),
            "containers" | "container" => Ok(Category::Containers),
            "system" => Ok(Category::System),
            "custom" => Ok(Category::Custom),
            other => Err(format!("unknown category '{other}'")),
        }
    }
}

#[derive(Clone)]
pub struct Ctx {
    pub distro:           Distro,
    pub home:             PathBuf,
    pub cache:            PathBuf,
    pub state:            PathBuf,
    pub config:           PathBuf,
    pub data:             PathBuf,
    pub cargo:            PathBuf,
    pub rustup:           PathBuf,
    pub roots:            Vec<PathBuf>,
    pub excludes:         Vec<String>,
    pub disabled_targets: Vec<String>,
    pub older_than:       Option<Duration>,
    pub keep:             Option<usize>,
    pub trash:            bool,
}

impl Ctx {
    pub fn display_path(&self, path: &Path) -> String {
        path.strip_prefix(&self.home).unwrap_or(path).display().to_string()
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        config::is_excluded(&self.excludes, path, &self.home)
    }

    /// apply exclusions then `--keep` and `--older-than` filtering
    /// targets call this on their discovered paths
    pub fn filter_paths(&self, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> =
            paths.into_iter().filter(|path| !self.is_excluded(path)).collect();

        if let Some(keep) = self.keep {
            paths.sort_by_key(|path| std::cmp::Reverse(modified(path)));
            if keep >= paths.len() {
                paths.clear();
            } else {
                paths.drain(..keep);
            }
        }

        if let Some(older_than) = self.older_than {
            let cutoff = SystemTime::now().checked_sub(older_than);
            if let Some(cutoff) = cutoff {
                paths.retain(|path| modified(path) <= cutoff);
            }
        }

        paths
    }
}

fn modified(path: &Path) -> SystemTime {
    std::fs::metadata(path).and_then(|meta| meta.modified()).unwrap_or(UNIX_EPOCH)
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

    fn category(&self) -> Category {
        Category::System
    }

    fn tags(&self) -> &'static [&'static str] {
        &[]
    }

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
