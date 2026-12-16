use std::path::{Path, PathBuf};
use std::{fs, io};

use anyhow::{Context, Result};
use clap::CommandFactory;
use clap_complete::Shell;

use crate::cli::Cli;
use crate::distro::{Distro, Family};

const DESKTOP_FILE: &str = "[Desktop Entry]
Name=fwclx
Comment=Cross-distribution cleanup CLI and TUI
Exec=fwclx tui
Icon=utilities-terminal
Type=Application
Terminal=true
Categories=Utility;System;
Keywords=linux;cleanup;cache;disk;storage;tui;
";

fn is_termux() -> bool {
    Distro::detect().family == Family::Termux
}

fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

fn termux_prefix() -> PathBuf {
    std::env::var_os("PREFIX")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data/data/com.termux/files/usr"))
}

fn data_dir() -> PathBuf {
    if let Some(value) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            return path;
        }
    }
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
        .join(".local/share")
}

fn share_dir() -> PathBuf {
    if is_root() { PathBuf::from("/usr/share") } else { data_dir() }
}

fn bash_completion_dir() -> PathBuf {
    if is_termux() {
        termux_prefix().join("share/bash-completion/completions")
    } else {
        share_dir().join("bash-completion/completions")
    }
}

fn zsh_completion_dir() -> PathBuf {
    if is_termux() {
        termux_prefix().join("share/zsh/site-functions")
    } else {
        share_dir().join("zsh/site-functions")
    }
}

fn fish_completion_dir() -> PathBuf {
    if is_termux() {
        termux_prefix().join("share/fish/vendor_completions.d")
    } else {
        share_dir().join("fish/vendor_completions.d")
    }
}

fn applications_dir() -> PathBuf {
    share_dir().join("applications")
}

fn write_file(path: &Path, content: &[u8], dry_run: bool) -> Result<()> {
    if dry_run {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(path, content).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

fn generate(shell: Shell, content: &mut Vec<u8>) {
    let mut command = Cli::command();
    clap_complete::generate(shell, &mut command, "fwclx", content);
}

pub fn run_setup(dry_run: bool) -> Result<()> {
    if dry_run {
        println!("dry run: no files written");
    }

    let mut installed = Vec::new();

    let bash_path = bash_completion_dir().join("fwclx");
    let mut bash = Vec::new();
    generate(Shell::Bash, &mut bash);
    write_file(&bash_path, &bash, dry_run)?;
    installed.push(("bash completions", bash_path));

    let zsh_path = zsh_completion_dir().join("_fwclx");
    let mut zsh = Vec::new();
    generate(Shell::Zsh, &mut zsh);
    write_file(&zsh_path, &zsh, dry_run)?;
    installed.push(("zsh completions", zsh_path));

    let fish_path = fish_completion_dir().join("fwclx.fish");
    let mut fish = Vec::new();
    generate(Shell::Fish, &mut fish);
    write_file(&fish_path, &fish, dry_run)?;
    installed.push(("fish completions", fish_path));

    if !is_termux() {
        let desktop_path = applications_dir().join("fwclx.desktop");
        write_file(&desktop_path, DESKTOP_FILE.as_bytes(), dry_run)?;
        installed.push(("desktop entry", desktop_path));
    }

    for (label, path) in installed {
        if dry_run {
            println!("would install {label}: {}", path.display());
        } else {
            println!("installed {label}: {}", path.display());
        }
    }

    Ok(())
}

pub fn run_completions(shell: Shell) -> Result<()> {
    let mut command = Cli::command();
    clap_complete::generate(shell, &mut command, "fwclx", &mut io::stdout());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_launches_tui() {
        assert!(DESKTOP_FILE.contains("Exec=fwclx tui"));
        assert!(DESKTOP_FILE.contains("Terminal=true"));
    }

    #[test]
    fn generates_shell_completions() {
        let mut output = Vec::new();
        generate(Shell::Bash, &mut output);
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("fwclx"));
        assert!(output.contains("setup"));
    }
}
