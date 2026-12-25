use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::CommandFactory;
use clap_complete::Shell;

use crate::cli::Cli;
use crate::distro::{Distro, Family};
use crate::target::{has, privilege_command};

const DESKTOP_FILE: &str = "[Desktop Entry]
Name=fwclx
Comment=Cross-distribution cleanup CLI and TUI
Exec=fwclx tui
Icon=fwclx
Type=Application
Terminal=true
Categories=Utility;System;
Keywords=linux;cleanup;cache;disk;storage;tui;
";

const ICON_SVG: &[u8] = include_bytes!("../docs/icon.svg");
const ICON_PNG: &[u8] = include_bytes!("../docs/icon.png");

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

fn man_dir() -> PathBuf {
    if is_termux() { termux_prefix().join("share/man/man1") } else { share_dir().join("man/man1") }
}

pub fn render_man_page() -> Result<String> {
    let cmd = Cli::command().name("fwclx");
    let date = std::process::Command::new("date")
        .arg("+%B %d, %Y")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unknown".to_string());

    let man = clap_mangen::Man::new(cmd.clone())
        .title("fwclx")
        .section("1")
        .date(date)
        .source("fwclx")
        .manual("fwclx");

    let mut buf = Vec::new();
    man.render(&mut buf)?;
    let mut content =
        String::from_utf8(buf).map_err(|error| anyhow::anyhow!("man page UTF-8 error: {error}"))?;

    for sub in cmd.get_subcommands() {
        let name = sub.get_name();
        let escaped = name.replace('-', "\\-");
        let old = format!("fwclx\\-{escaped}(1)");
        let new = format!("\\fB{name}\\fR");
        content = content.replace(&old, &new);
    }
    content = content.replace("fwclx\\-help(1)", "\\fBhelp\\fR");

    content.push_str(
        r#".SH DOCUMENTATION
Documentation and source code are available at:
.br
https://github.com/harilvfs/fwclx

.SH REPORTING BUGS
Report issues at:
.br
https://github.com/harilvfs/fwclx/issues
"#,
    );

    Ok(content)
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

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn xdg_config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn config_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = home_dir() {
        dirs.push(home.join(".config/fwclx"));
    }
    if let Some(config) = xdg_config_dir() {
        let dir = config.join("fwclx");
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn share_dirs() -> Vec<PathBuf> {
    if is_termux() {
        return vec![termux_prefix().join("share")];
    }
    let mut dirs = vec![PathBuf::from("/usr/share")];
    let data = data_dir();
    if !dirs.contains(&data) {
        dirs.push(data);
    }
    dirs
}

fn cargo_home() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("CARGO_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(value));
    }
    home_dir().map(|home| home.join(".cargo"))
}

fn binary_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if is_termux() {
        paths.push(termux_prefix().join("bin/fwclx"));
    } else {
        paths.push(PathBuf::from("/usr/local/bin/fwclx"));
    }
    if let Some(cargo_home) = cargo_home() {
        paths.push(cargo_home.join("bin/fwclx"));
    }
    if let Some(home) = home_dir() {
        paths.push(home.join(".local/bin/fwclx"));
    }
    paths
}

struct Removal {
    label: &'static str,
    path:  PathBuf,
}

fn add_existing(entries: &mut Vec<Removal>, label: &'static str, path: PathBuf) {
    if fs::symlink_metadata(&path).is_ok() && !entries.iter().any(|entry| entry.path == path) {
        entries.push(Removal { label, path });
    }
}

fn systemd_user_dir() -> Option<PathBuf> {
    let base = xdg_config_dir().or_else(|| home_dir().map(|home| home.join(".config")))?;
    Some(base.join("systemd/user"))
}

fn timer_paths() -> Option<(PathBuf, PathBuf)> {
    let dir = systemd_user_dir()?;
    Some((dir.join("fwclx-clean.service"), dir.join("fwclx-clean.timer")))
}

fn timer_units(schedule: &str) -> Result<(String, String)> {
    let schedule = schedule.trim();
    if schedule.is_empty()
        || schedule.contains('\n')
        || schedule.contains('\r')
        || schedule.chars().any(char::is_control)
    {
        bail!("invalid timer schedule: must be a single OnCalendar expression");
    }
    let exe = std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "fwclx".to_string());
    let escaped = exe.replace('\\', "\\\\").replace('"', "\\\"");
    let service = format!(
        "[Unit]\nDescription=Clean safe fwclx targets\n\n[Service]\nType=oneshot\nExecStart=\"{escaped}\" clean --apply --yes\n"
    );
    let timer = format!(
        "[Unit]\nDescription=Run fwclx cleanup\n\n[Timer]\nOnCalendar={schedule}\nPersistent=true\n\n[Install]\nWantedBy=timers.target\n"
    );
    Ok((service, timer))
}

fn uninstall_entries(keep_config: bool) -> Vec<Removal> {
    let mut entries = Vec::new();

    for path in binary_candidates() {
        add_existing(&mut entries, "binary", path);
    }
    for share in share_dirs() {
        add_existing(
            &mut entries,
            "bash completions",
            share.join("bash-completion/completions/fwclx"),
        );
        add_existing(&mut entries, "zsh completions", share.join("zsh/site-functions/_fwclx"));
        add_existing(
            &mut entries,
            "fish completions",
            share.join("fish/vendor_completions.d/fwclx.fish"),
        );
        add_existing(&mut entries, "desktop entry", share.join("applications/fwclx.desktop"));
        add_existing(&mut entries, "app icon", share.join("icons/hicolor/scalable/apps/fwclx.svg"));
        add_existing(&mut entries, "app icon", share.join("icons/hicolor/512x512/apps/fwclx.png"));
        add_existing(&mut entries, "man page", share.join("man/man1/fwclx.1"));
    }
    if !keep_config {
        for dir in config_dirs() {
            add_existing(&mut entries, "config directory", dir);
        }
    }
    if let Some((service, timer)) = timer_paths() {
        add_existing(&mut entries, "systemd user service", service);
        add_existing(&mut entries, "systemd user timer", timer);
    }

    entries
}

fn remove_with_privilege(path: &Path, is_dir: bool) -> Result<()> {
    let mut command =
        privilege_command("rm").context("permission denied and no sudo or doas is available")?;
    command.arg(if is_dir { "-rf" } else { "-f" }).arg(path);
    let status = command.status().context("failed to run rm")?;
    if !status.success() {
        bail!("failed to remove {} ({status})", path.display());
    }
    Ok(())
}

fn remove_entry(path: &Path) -> Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(error).with_context(|| format!("failed to inspect {}", path.display()));
        }
    };
    let is_dir = meta.is_dir();
    let result = if is_dir { fs::remove_dir_all(path) } else { fs::remove_file(path) };
    match result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            remove_with_privilege(path, is_dir)
        }
        Err(error) => Err(error).with_context(|| format!("failed to remove {}", path.display())),
    }
}

fn package_matches_key(package: &str, key: &str) -> bool {
    key.split_whitespace().next() == Some(package)
}

fn prune_crates_toml(contents: &str, package: &str) -> Result<Option<String>> {
    let mut table: toml::Table =
        contents.parse().context("failed to parse Cargo install metadata")?;
    let Some(v1) = table.get_mut("v1").and_then(toml::Value::as_table_mut) else {
        return Ok(None);
    };
    let before = v1.len();
    v1.retain(|key, _| !package_matches_key(package, key));
    if v1.len() == before {
        return Ok(None);
    }
    let mut rendered =
        toml::to_string(&table).context("failed to serialize Cargo install metadata")?;
    if !contents.ends_with('\n') {
        rendered = rendered.trim_end_matches('\n').to_string();
    }
    Ok(Some(rendered))
}

fn prune_crates2_json(contents: &str, package: &str) -> Result<Option<String>> {
    let mut value: serde_json::Value =
        serde_json::from_str(contents).context("failed to parse Cargo install metadata")?;
    let Some(installs) = value.get_mut("installs").and_then(serde_json::Value::as_object_mut)
    else {
        return Ok(None);
    };
    let before = installs.len();
    installs.retain(|key, _| !package_matches_key(package, key));
    if installs.len() == before {
        return Ok(None);
    }
    let mut rendered =
        serde_json::to_string(&value).context("failed to serialize Cargo install metadata")?;
    if contents.ends_with('\n') {
        rendered.push('\n');
    }
    Ok(Some(rendered))
}

fn push_metadata_update(
    updates: &mut Vec<(PathBuf, String)>,
    path: PathBuf,
    package: &str,
    prune: fn(&str, &str) -> Result<Option<String>>,
) -> Result<()> {
    let contents = match fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(error).with_context(|| format!("failed to read {}", path.display()));
        }
    };
    if let Some(updated) =
        prune(&contents, package).with_context(|| format!("failed to parse {}", path.display()))?
    {
        updates.push((path, updated));
    }
    Ok(())
}

fn cargo_metadata_updates(package: &str) -> Result<Vec<(PathBuf, String)>> {
    let Some(cargo_home) = cargo_home() else {
        return Ok(Vec::new());
    };
    let mut updates = Vec::new();
    push_metadata_update(
        &mut updates,
        cargo_home.join(".crates.toml"),
        package,
        prune_crates_toml,
    )?;
    push_metadata_update(
        &mut updates,
        cargo_home.join(".crates2.json"),
        package,
        prune_crates2_json,
    )?;
    Ok(updates)
}

fn write_metadata(path: &Path, contents: &str) -> Result<()> {
    match fs::write(path, contents) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let temp =
                std::env::temp_dir().join(format!(".cargo-metadata-{}.tmp", std::process::id()));
            fs::write(&temp, contents)
                .with_context(|| format!("failed to write {}", temp.display()))?;
            let result = (|| -> Result<()> {
                let mut command = privilege_command("cp")
                    .context("permission denied and no sudo or doas is available")?;
                command.arg(&temp).arg(path);
                let status = command.status().context("failed to run cp")?;
                if !status.success() {
                    bail!("failed to update {} ({status})", path.display());
                }
                Ok(())
            })();
            let _ = fs::remove_file(&temp);
            result
        }
        Err(error) => Err(error).with_context(|| format!("failed to write {}", path.display())),
    }
}

pub fn run_uninstall(dry_run: bool, yes: bool, keep_config: bool) -> Result<()> {
    let entries = uninstall_entries(keep_config);
    let metadata_updates = cargo_metadata_updates(env!("CARGO_PKG_NAME"))?;
    if entries.is_empty() && metadata_updates.is_empty() {
        println!("no installed fwclx files found in known locations");
        return Ok(());
    }

    if dry_run {
        println!("dry run: no files removed");
    }
    for entry in &entries {
        let verb = if dry_run { "would remove" } else { "will remove" };
        println!("{verb} {}: {}", entry.label, entry.path.display());
    }
    for (path, _) in &metadata_updates {
        let verb = if dry_run { "would clean" } else { "will clean" };
        println!("{verb} cargo metadata: {}", path.display());
    }
    let timer_installed =
        timer_paths().is_some_and(|(service, timer)| service.exists() || timer.exists());
    if timer_installed && dry_run {
        println!("would run: systemctl --user disable --now fwclx-clean.timer");
    }
    if dry_run {
        return Ok(());
    }

    if !yes {
        print!("Type 'yes' to uninstall fwclx: ");
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if answer.trim() != "yes" {
            println!("aborted");
            return Ok(());
        }
    }

    if timer_installed && has("systemctl") {
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "disable", "--now", "fwclx-clean.timer"])
            .status();
    }

    for entry in &entries {
        remove_entry(&entry.path)?;
        println!("removed {}: {}", entry.label, entry.path.display());
    }
    for (path, contents) in &metadata_updates {
        write_metadata(path, contents)?;
        println!("cleaned cargo metadata: {}", path.display());
    }
    println!("fwclx uninstalled");
    Ok(())
}

pub fn run_setup(dry_run: bool, timer: bool, timer_schedule: Option<String>) -> Result<()> {
    if timer && is_termux() {
        bail!(
            "systemd user timers are not available on Termux; use cron or termux-job-scheduler instead"
        );
    }
    if timer && !dry_run && !has("systemctl") {
        bail!("`--timer` needs a systemd user session (systemctl not found)");
    }
    let schedule = timer_schedule.unwrap_or_else(|| "daily".to_string());
    let timer_contents = if timer { Some(timer_units(&schedule)?) } else { None };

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

    let man_path = man_dir().join("fwclx.1");
    let man = render_man_page()?;
    write_file(&man_path, man.as_bytes(), dry_run)?;
    installed.push(("man page", man_path));

    if !is_termux() {
        let desktop_path = applications_dir().join("fwclx.desktop");
        write_file(&desktop_path, DESKTOP_FILE.as_bytes(), dry_run)?;
        installed.push(("desktop entry", desktop_path));

        let icon_svg_path = share_dir().join("icons/hicolor/scalable/apps/fwclx.svg");
        write_file(&icon_svg_path, ICON_SVG, dry_run)?;
        installed.push(("app icon", icon_svg_path));

        let icon_png_path = share_dir().join("icons/hicolor/512x512/apps/fwclx.png");
        write_file(&icon_png_path, ICON_PNG, dry_run)?;
        installed.push(("app icon", icon_png_path));
    }

    if let Some((service, timer_unit)) = timer_contents
        && let Some((service_path, timer_path)) = timer_paths()
    {
        write_file(&service_path, service.as_bytes(), dry_run)?;
        installed.push(("systemd user service", service_path));
        write_file(&timer_path, timer_unit.as_bytes(), dry_run)?;
        installed.push(("systemd user timer", timer_path));
    }

    for (label, path) in installed {
        if dry_run {
            println!("would install {label}: {}", path.display());
        } else {
            println!("installed {label}: {}", path.display());
        }
    }

    if timer {
        if dry_run {
            println!("would run: systemctl --user daemon-reload");
            println!("would run: systemctl --user enable --now fwclx-clean.timer");
        } else {
            let reload = std::process::Command::new("systemctl")
                .args(["--user", "daemon-reload"])
                .status()
                .context("failed to run systemctl --user daemon-reload")?;
            let enable = std::process::Command::new("systemctl")
                .args(["--user", "enable", "--now", "fwclx-clean.timer"])
                .status()
                .context("failed to run systemctl --user enable --now fwclx-clean.timer")?;
            if !reload.success() || !enable.success() {
                bail!(
                    "systemd units were installed but could not be enabled (daemon-reload: {reload}, enable: {enable})"
                );
            }
            println!("enabled systemd user timer: fwclx-clean.timer ({schedule})");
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
        assert!(DESKTOP_FILE.contains("Icon=fwclx"));
        assert!(DESKTOP_FILE.contains("Terminal=true"));
    }

    #[test]
    fn icons_are_embedded() {
        assert!(ICON_SVG.starts_with(b"<svg"));
        assert!(ICON_PNG.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn removes_files_and_directories() {
        let base =
            std::env::temp_dir().join(format!("fwclx-uninstall-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("nested")).unwrap();
        fs::write(base.join("file"), b"x").unwrap();
        fs::write(base.join("nested/file"), b"y").unwrap();

        remove_entry(&base.join("file")).unwrap();
        assert!(!base.join("file").exists());
        remove_entry(&base).unwrap();
        assert!(!base.exists());
        remove_entry(&base).unwrap();
    }

    #[test]
    fn generates_shell_completions() {
        let mut output = Vec::new();
        generate(Shell::Bash, &mut output);
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("fwclx"));
        assert!(output.contains("setup"));
    }

    #[test]
    fn renders_man_page() {
        let page = render_man_page().unwrap();
        assert!(page.contains(".TH fwclx 1"));
        assert!(page.contains("\\fBsetup\\fR"));
        assert!(page.contains("\\fBupdate\\fR"));
        assert!(page.contains("https://github.com/harilvfs/fwclx"));
    }

    #[test]
    fn prunes_cargo_install_metadata() {
        let toml = concat!(
            "[v1]\n",
            "\"fwclx 1.0.0 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"fwclx\"]\n",
            "\"other 0.1.0 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"other\"]\n",
        );
        let updated = prune_crates_toml(toml, "fwclx").unwrap().unwrap();
        assert!(!updated.contains("fwclx 1.0.0"));
        assert!(updated.contains("other 0.1.0"));
        assert!(prune_crates_toml(&updated, "fwclx").unwrap().is_none());

        let json = concat!(
            "{\"installs\":{",
            "\"fwclx 1.0.0 (registry+https://github.com/rust-lang/crates.io-index)\":{\"bins\":[\"fwclx\"]},",
            "\"other 0.1.0 (registry+https://github.com/rust-lang/crates.io-index)\":{\"bins\":[\"other\"]}",
            "}}",
        );
        let updated = prune_crates2_json(json, "fwclx").unwrap().unwrap();
        let value: serde_json::Value = serde_json::from_str(&updated).unwrap();
        let installs = value["installs"].as_object().unwrap();
        assert_eq!(installs.len(), 1);
        assert!(
            installs.contains_key(
                "other 0.1.0 (registry+https://github.com/rust-lang/crates.io-index)"
            )
        );
        assert!(prune_crates2_json(&updated, "fwclx").unwrap().is_none());
    }

    #[test]
    fn only_matches_exact_cargo_package_names() {
        assert!(package_matches_key(
            "fwclx",
            "fwclx 1.0.0 (registry+https://github.com/rust-lang/crates.io-index)"
        ));
        assert!(!package_matches_key(
            "fwclx-extra",
            "fwclx 1.0.0 (registry+https://github.com/rust-lang/crates.io-index)"
        ));
    }
}
