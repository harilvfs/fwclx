use std::cmp::Ordering;
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

fn api_client() -> Agent {
    Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(120)))
        .user_agent(concat!("fwclx/", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(false)
        .build()
        .into()
}

fn github_token() -> Option<String> {
    ["GITHUB_TOKEN", "GH_TOKEN"].iter().find_map(|name| {
        std::env::var(name)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

fn header_u64(response: &ureq::http::Response<ureq::Body>, name: &str) -> Option<u64> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
}

fn rate_limit_wait(retry_after: Option<u64>, reset: Option<u64>) -> Option<Duration> {
    if let Some(seconds) = retry_after {
        return Some(Duration::from_secs(seconds));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    reset.and_then(|timestamp| timestamp.checked_sub(now)).map(Duration::from_secs)
}

fn rate_limit_message(wait: Option<Duration>, has_token: bool) -> String {
    let mut message = String::from("GitHub API rate limit reached");
    match wait {
        Some(wait) if wait.as_secs() > 0 => {
            let minutes = wait.as_secs().div_ceil(60);
            if minutes == 1 {
                message.push_str("; try again in about 1 minute");
            } else {
                message.push_str(&format!("; try again in about {minutes} minutes"));
            }
        }
        _ => message.push_str("; try again later"),
    }
    if !has_token {
        message.push_str(" (set GITHUB_TOKEN or GH_TOKEN to raise the limit)");
    }
    message
}

fn api_error_message(body: &[u8]) -> Option<String> {
    let data: serde_json::Value = serde_json::from_slice(body).ok()?;
    data.get("message").and_then(|value| value.as_str()).map(str::to_string)
}

fn latest_tag(agent: &Agent) -> Result<String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut request = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    let token = github_token();
    if let Some(token) = &token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }

    let response = request.call().map_err(|error| anyhow!("failed to reach {url}: {error}"))?;
    let status = response.status().as_u16();
    let remaining = header_u64(&response, "x-ratelimit-remaining");
    let reset = header_u64(&response, "x-ratelimit-reset");
    let retry_after = header_u64(&response, "retry-after");
    let mut body = Vec::new();
    response
        .into_body()
        .into_reader()
        .read_to_end(&mut body)
        .with_context(|| format!("failed to read {url}"))?;

    if status == 200 {
        let data: serde_json::Value =
            serde_json::from_slice(&body).with_context(|| format!("failed to parse {url}"))?;
        let tag = data
            .get("tag_name")
            .and_then(|value| value.as_str())
            .filter(|tag| tag.starts_with('v'))
            .context("latest release did not include a version tag")?;
        return Ok(tag.to_string());
    }
    if status == 404 {
        bail!("no published fwclx release was found");
    }
    if status == 429 || (status == 403 && (remaining == Some(0) || retry_after.is_some())) {
        bail!("{}", rate_limit_message(rate_limit_wait(retry_after, reset), token.is_some()));
    }
    if let Some(message) = api_error_message(&body) {
        bail!("GitHub API returned HTTP {status}: {message}");
    }
    bail!("GitHub API returned HTTP {status} for {url}");
}

fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = match parts.next() {
        Some(value) => value.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn compare_versions(latest: &str, current: &str) -> Option<Ordering> {
    if latest == current {
        return Some(Ordering::Equal);
    }
    Some(parse_version(latest)?.cmp(&parse_version(current)?))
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
    let current = format!("v{}", env!("CARGO_PKG_VERSION"));
    let tag = latest_tag(&api_client())?;
    if tag == current {
        println!("fwclx is already up to date ({current})");
        return Ok(());
    }

    let agent = http_client();
    println!("Updating fwclx {current} to {tag} ({target})");
    let base = format!("https://github.com/{REPO}/releases/download/{tag}/fwclx-{target}");
    let binary = download(&agent, &base)?;
    let checksum = download_text(&agent, &format!("{base}.sha256"))?;
    let expected = checksum.split_whitespace().next().context("checksum file is empty")?;
    verify_checksum(&binary, expected)?;
    install_binary(&binary)?;
    Ok(())
}

fn parse_version_output(output: &str) -> Option<String> {
    let version = output.split_whitespace().last()?.trim_start_matches('v');
    (!version.is_empty()).then(|| version.to_string())
}

fn installed_version(binary: &str) -> Option<String> {
    let running = env!("CARGO_PKG_VERSION");
    let candidate = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).map(|dir| dir.join(binary)).find(|path| path.is_file())
    })?;
    let same_exe = candidate
        .canonicalize()
        .ok()
        .zip(std::env::current_exe().ok().and_then(|exe| exe.canonicalize().ok()))
        .is_some_and(|(candidate, current)| candidate == current);
    if same_exe {
        return Some(running.to_string());
    }
    Command::new(&candidate)
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| parse_version_output(&String::from_utf8_lossy(&output.stdout)))
}

pub fn run_check_update() -> Result<()> {
    println!("Checking for updates...");
    let tag = latest_tag(&api_client()).context("failed to check for updates")?;
    let latest = tag.trim_start_matches('v');

    let Some(current) = installed_version("fwclx") else {
        println!("Current version: not installed");
        println!("Latest version: {latest}");
        println!("\nfwclx is not installed.");
        return Ok(());
    };

    println!("Current version: {current}");
    println!("Latest version: {latest}");

    match compare_versions(latest, &current) {
        Some(Ordering::Greater) | None => {
            println!("\nUpdate available!");
            println!("Run 'fwclx update' to update to the latest version.");
        }
        Some(Ordering::Equal) => {
            println!("\nYou are using the latest version of fwclx.");
        }
        Some(Ordering::Less) => {
            println!("\nYou are running a newer version than the latest release.");
        }
    }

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

    #[test]
    fn parses_installed_version_output() {
        assert_eq!(parse_version_output("fwclx 1.3.0\n").as_deref(), Some("1.3.0"));
        assert_eq!(parse_version_output("v1.3.0\n").as_deref(), Some("1.3.0"));
        assert_eq!(parse_version_output(""), None);
    }

    #[test]
    fn compares_release_versions() {
        assert_eq!(compare_versions("1.0.0", "1.0.0"), Some(Ordering::Equal));
        assert_eq!(compare_versions("1.1.0", "1.0.0"), Some(Ordering::Greater));
        assert_eq!(compare_versions("v1.0.1", "1.0.0"), Some(Ordering::Greater));
        assert_eq!(compare_versions("0.9.9", "1.0.0"), Some(Ordering::Less));
        assert_eq!(compare_versions("1.0.0-rc.1", "1.0.0"), Some(Ordering::Equal));
        assert_eq!(compare_versions("not-a-version", "1.0.0"), None);
    }

    #[test]
    fn explains_rate_limits() {
        let message = rate_limit_message(Some(Duration::from_secs(125)), false);
        assert!(message.contains("about 3 minutes"));
        assert!(message.contains("GITHUB_TOKEN"));
        assert!(!rate_limit_message(Some(Duration::from_secs(30)), true).contains("GITHUB_TOKEN"));
    }
}
