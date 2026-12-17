use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use sha2::{Digest, Sha256};
use ureq::Agent;

use crate::distro::{Distro, Family};
use crate::target::{has, privilege_command};

const REPO: &str = "harilvfs/fwclx";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Cargo,
    CargoBinstall,
    InstallScript,
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn cargo_home() -> Option<PathBuf> {
    if let Some(value) = std::env::var_os("CARGO_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(value));
    }
    home_dir().map(|home| home.join(".cargo"))
}

fn is_under(path: &Path, dir: &Path) -> bool {
    let normalize = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    normalize(path).starts_with(normalize(dir))
}

fn cargo_tracks_fwclx() -> bool {
    let Some(home) = cargo_home() else {
        return false;
    };
    [".crates.toml", ".crates2.json"].iter().any(|name| {
        std::fs::read_to_string(home.join(name)).is_ok_and(|content| content.contains("\"fwclx "))
    })
}

fn choose_method(in_cargo_bin: bool, has_cargo: bool, has_binstall: bool) -> Method {
    if !in_cargo_bin {
        return Method::InstallScript;
    }
    if has_cargo && has_binstall {
        Method::CargoBinstall
    } else if has_cargo {
        Method::Cargo
    } else {
        Method::InstallScript
    }
}

fn detect_method() -> Method {
    let exe = std::env::current_exe().ok();
    let cargo_bin = cargo_home().map(|home| home.join("bin"));
    let in_cargo_bin =
        exe.as_deref().zip(cargo_bin.as_deref()).is_some_and(|(exe, dir)| is_under(exe, dir))
            || cargo_tracks_fwclx();
    choose_method(in_cargo_bin, has("cargo"), has("cargo-binstall"))
}

fn run_command(command: &mut Command) -> Result<()> {
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command.status().with_context(|| format!("failed to run {program}"))?;
    if !status.success() {
        bail!("{program} failed with {status}");
    }
    Ok(())
}

fn http_client() -> Agent {
    Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(120)))
        .user_agent(concat!("fwclx/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn ureq_error(url: &str, error: ureq::Error) -> anyhow::Error {
    match error {
        ureq::Error::StatusCode(code) => anyhow!("HTTP {code} for {url}"),
        other => anyhow!("network error for {url}: {other}"),
    }
}

fn download_once(agent: &Agent, url: &str) -> Result<Vec<u8>> {
    let response = agent.get(url).call().map_err(|error| ureq_error(url, error))?;
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .read_to_end(&mut bytes)
        .with_context(|| format!("failed to read {url}"))?;
    if bytes.is_empty() {
        bail!("download from {url} was empty");
    }
    Ok(bytes)
}

fn download(agent: &Agent, url: &str) -> Result<Vec<u8>> {
    let mut last_error = None;
    for attempt in 1..=3 {
        match download_once(agent, url) {
            Ok(bytes) => return Ok(bytes),
            Err(error) => {
                last_error = Some(error);
                if attempt < 3 {
                    eprintln!("download failed (attempt {attempt} of 3), retrying...");
                    std::thread::sleep(Duration::from_secs(attempt));
                }
            }
        }
    }
    Err(last_error.unwrap_or_else(|| anyhow!("failed to download {url}")))
}

fn download_text(agent: &Agent, url: &str) -> Result<String> {
    let bytes = download(agent, url)?;
    String::from_utf8(bytes).with_context(|| format!("response from {url} was not valid UTF-8"))
}

fn latest_tag(agent: &Agent) -> Result<String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = download_text(agent, &url)?;
    let data: serde_json::Value =
        serde_json::from_str(&body).with_context(|| format!("failed to parse {url}"))?;
    let tag = data
        .get("tag_name")
        .and_then(|value| value.as_str())
        .filter(|tag| tag.starts_with('v'))
        .context("latest release did not include a version tag")?;
    Ok(tag.to_string())
}

fn release_target_for(os: &str, arch: &str, termux: bool) -> Option<&'static str> {
    if termux || os == "android" {
        match arch {
            "aarch64" => Some("aarch64-linux-android"),
            "arm" => Some("armv7-linux-androideabi"),
            _ => None,
        }
    } else if os == "linux" {
        match arch {
            "x86_64" => Some("x86_64-unknown-linux-musl"),
            "aarch64" => Some("aarch64-unknown-linux-musl"),
            _ => None,
        }
    } else {
        None
    }
}

fn release_target() -> Result<&'static str> {
    let termux = Distro::detect().family == Family::Termux;
    release_target_for(std::env::consts::OS, std::env::consts::ARCH, termux).with_context(|| {
        format!(
            "no prebuilt fwclx binary for {} {}; update with cargo instead",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })
}

fn verify_checksum(bytes: &[u8], expected: &str) -> Result<()> {
    use std::fmt::Write as _;

    let mut actual = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        let _ = write!(actual, "{byte:02x}");
    }
    let expected = expected.trim();
    if !actual.eq_ignore_ascii_case(expected) {
        bail!("checksum mismatch: expected {expected}, got {actual}");
    }
    Ok(())
}

fn privileged_install(source: &Path, target: &Path) -> Result<()> {
    let mut command = privilege_command("install")
        .context("permission denied and no sudo or doas is available")?;
    command.arg("-m755").arg(source).arg(target);
    let status = command.status().context("failed to run install")?;
    if !status.success() {
        bail!("failed to install {} ({status})", target.display());
    }
    Ok(())
}

fn install_binary(bytes: &[u8]) -> Result<()> {
    let target = std::env::current_exe().context("failed to locate the running fwclx binary")?;
    let parent = target.parent().context("running fwclx binary has no parent directory")?;
    let staged = parent.join(format!(".fwclx-update-{}", std::process::id()));

    let staged_result = fs::write(&staged, bytes)
        .and_then(|()| fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)))
        .and_then(|()| fs::rename(&staged, &target));
    if staged_result.is_ok() {
        return Ok(());
    }
    let direct_error = staged_result.unwrap_err();
    let _ = fs::remove_file(&staged);
    if !matches!(
        direct_error.kind(),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
    ) {
        return Err(direct_error)
            .with_context(|| format!("failed to replace {}", target.display()));
    }

    let temp = std::env::temp_dir().join(format!("fwclx-update-{}.tmp", std::process::id()));
    fs::write(&temp, bytes).with_context(|| format!("failed to write {}", temp.display()))?;
    let result = privileged_install(&temp, &target);
    let _ = fs::remove_file(&temp);
    result
}

fn run_builtin_update() -> Result<()> {
    let target = release_target()?;
    let agent = http_client();
    let tag = latest_tag(&agent)?;
    let current = format!("v{}", env!("CARGO_PKG_VERSION"));
    if tag == current {
        println!("fwclx is already up to date ({current})");
        return Ok(());
    }

    println!("Updating fwclx {current} to {tag} ({target})");
    let base = format!("https://github.com/{REPO}/releases/download/{tag}/fwclx-{target}");
    let binary = download(&agent, &base)?;
    let checksum = download_text(&agent, &format!("{base}.sha256"))?;
    let expected = checksum.split_whitespace().next().context("checksum file is empty")?;
    verify_checksum(&binary, expected)?;
    install_binary(&binary)?;
    Ok(())
}

pub fn run_update() -> Result<()> {
    match detect_method() {
        Method::Cargo => {
            println!("Updating fwclx with cargo");
            run_command(Command::new("cargo").args(["install", "fwclx", "--force"]))?;
        }
        Method::CargoBinstall => {
            println!("Updating fwclx with cargo-binstall");
            run_command(Command::new("cargo").args(["binstall", "fwclx", "--force"]))?;
        }
        Method::InstallScript => {
            println!("Updating fwclx with the built-in updater");
            run_builtin_update()?;
        }
    }
    println!("fwclx updated");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_update_method() {
        assert_eq!(choose_method(true, true, true), Method::CargoBinstall);
        assert_eq!(choose_method(true, true, false), Method::Cargo);
        assert_eq!(choose_method(true, false, true), Method::InstallScript);
        assert_eq!(choose_method(false, true, true), Method::InstallScript);
    }

    #[test]
    fn maps_release_targets() {
        assert_eq!(release_target_for("linux", "x86_64", false), Some("x86_64-unknown-linux-musl"));
        assert_eq!(
            release_target_for("linux", "aarch64", false),
            Some("aarch64-unknown-linux-musl")
        );
        assert_eq!(release_target_for("android", "aarch64", true), Some("aarch64-linux-android"));
        assert_eq!(release_target_for("android", "arm", true), Some("armv7-linux-androideabi"));
        assert_eq!(release_target_for("darwin", "x86_64", false), None);
    }

    #[test]
    fn verifies_checksums() {
        let bytes = b"fwclx";
        verify_checksum(bytes, "8f7d121b9d4b8e8fcf93b1e0b2a1b2c8b2e4f5a6d7c8e9f0a1b2c3d4e5f60718")
            .unwrap_err();
        let digest = Sha256::digest(bytes);
        let expected = digest.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        verify_checksum(bytes, &expected).unwrap();
    }
}
