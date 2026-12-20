use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

pub struct Custom;

const SAMPLE_CONFIG: &str = "# dummy paths.toml created on first run\n\
# uncomment and edit paths you no longer need\n\
# paths must be absolute or use ~, $HOME, or ${HOME}\n\
# paths = [\"~/Downloads/example-old-archives\", \"/var/tmp/example-old-build\"]\n";

pub(crate) fn ensure_config(config_base: &Path) -> Result<()> {
    let path = config_base.join("fwclx/paths.toml");
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let mut file = match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(()),
        Err(error) => {
            return Err(error).with_context(|| format!("failed to create {}", path.display()));
        }
    };
    file.write_all(SAMPLE_CONFIG.as_bytes())
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

const SYSTEM_PROTECTED: &[&str] = &[
    "/bin",
    "/boot",
    "/dev",
    "/efi",
    "/etc",
    "/gnu/store",
    "/lib",
    "/lib32",
    "/lib64",
    "/libx32",
    "/nix/store",
    "/opt",
    "/ostree",
    "/proc",
    "/run",
    "/sbin",
    "/snap",
    "/sys",
    "/sysroot",
    "/usr",
    "/var/cache",
    "/var/lib/apt",
    "/var/lib/containerd",
    "/var/lib/containers",
    "/var/lib/dnf",
    "/var/lib/docker",
    "/var/lib/dpkg",
    "/var/lib/eopkg",
    "/var/lib/flatpak",
    "/var/lib/nix",
    "/var/lib/pacman",
    "/var/lib/pkgin",
    "/var/lib/portage",
    "/var/lib/rpm",
    "/var/lib/snapd",
    "/var/lib/systemd",
    "/var/lib/xbps",
    "/var/lib/zypp",
    "/var/log",
];

fn config_path(ctx: &Ctx) -> PathBuf {
    ctx.config.join("fwclx/paths.toml")
}

fn parse_config(content: &str) -> Result<Vec<String>> {
    let table: toml::Table = content.parse().context("invalid paths.toml")?;
    let Some(value) = table.get("paths") else {
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        bail!("paths must be an array of strings");
    };
    let mut paths = Vec::new();
    for item in items {
        let Some(path) = item.as_str() else {
            bail!("paths must contain only strings");
        };
        if !path.trim().is_empty() {
            paths.push(path.trim().to_string());
        }
    }
    Ok(paths)
}

fn expand_home(raw: &str, home: &Path) -> Option<PathBuf> {
    if raw == "~" || raw == "$HOME" || raw == "${HOME}" {
        return Some(home.to_path_buf());
    }
    for prefix in ["~/", "$HOME/", "${HOME}/"] {
        if let Some(relative) = raw.strip_prefix(prefix) {
            return Some(home.join(relative));
        }
    }
    let path = PathBuf::from(raw);
    path.is_absolute().then_some(path)
}

fn is_protected_system(path: &Path) -> bool {
    if path == Path::new("/") {
        return true;
    }
    SYSTEM_PROTECTED.iter().any(|protected| {
        let protected = Path::new(protected);
        path.starts_with(protected) || protected.starts_with(path)
    })
}

fn is_protected(ctx: &Ctx, path: &Path) -> bool {
    if is_protected_system(path) {
        return true;
    }

    let protected = [
        ctx.home.join(".ssh"),
        ctx.home.join(".gnupg"),
        ctx.home.join(".password-store"),
        ctx.home.join(".local/share/keyrings"),
        ctx.home.join(".local/share/containers"),
        ctx.home.join(".local/share/distrobox"),
        ctx.home.join(".local/share/podman"),
        ctx.home.join(".local/share/flatpak"),
        ctx.home.join(".config/fwclx"),
    ];
    for protected in &protected {
        if path.starts_with(protected) || protected.starts_with(path) {
            return true;
        }
    }

    let bases = [&ctx.home, &ctx.cache, &ctx.config, &ctx.data, &ctx.cargo, &ctx.rustup];
    bases.iter().any(|base| path == base.as_path() || base.starts_with(path))
}

#[cfg(unix)]
fn is_mount_point(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Some(parent) = path.parent() else {
        return true;
    };
    let Ok(parent_meta) = fs::metadata(parent) else {
        return false;
    };
    meta.dev() != parent_meta.dev()
}

fn resolve(ctx: &Ctx) -> Result<(Vec<PathBuf>, Vec<String>)> {
    let config = config_path(ctx);
    if !config.is_file() {
        return Ok((Vec::new(), Vec::new()));
    }
    let content = fs::read_to_string(&config)
        .with_context(|| format!("failed to read {}", config.display()))?;
    let raw = parse_config(&content)?;

    let mut valid = Vec::new();
    let mut ignored = Vec::new();
    for entry in raw {
        let Some(expanded) = expand_home(&entry, &ctx.home) else {
            ignored.push(format!("skipped relative path: {entry}"));
            continue;
        };
        let Ok(meta) = fs::symlink_metadata(&expanded) else {
            ignored.push(format!("skipped missing path: {}", expanded.display()));
            continue;
        };
        if meta.file_type().is_symlink() {
            ignored.push(format!("skipped symlink: {}", expanded.display()));
            continue;
        }
        let Ok(path) = fs::canonicalize(&expanded) else {
            ignored.push(format!("skipped unresolved path: {}", expanded.display()));
            continue;
        };
        if is_protected(ctx, &path) {
            ignored.push(format!("skipped protected path: {}", path.display()));
            continue;
        }
        if path.is_dir() && is_mount_point(&path) {
            ignored.push(format!("skipped mount point: {}", path.display()));
            continue;
        }
        if !valid.contains(&path) {
            valid.push(path);
        }
    }

    valid.sort();
    let mut paths = Vec::new();
    for path in valid {
        if paths.iter().any(|parent: &PathBuf| path.starts_with(parent)) {
            continue;
        }
        paths.push(path);
    }
    Ok((paths, ignored))
}

fn path_size(path: &Path) -> u64 {
    if path.is_dir() {
        dir_size(path)
    } else {
        fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    }
}

impl Target for Custom {
    fn id(&self) -> &'static str {
        "custom"
    }

    fn name(&self) -> &'static str {
        "Custom paths (opt-in)"
    }

    fn description(&self) -> &'static str {
        "Paths listed in ~/.config/fwclx/paths.toml; protected system locations are refused"
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Opt-in. Deletes only paths explicitly listed in ~/.config/fwclx/paths.toml; protected locations are refused.",
        )
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let (paths, ignored) = resolve(ctx)?;
        let mut bytes = 0;
        let mut details = Vec::new();

        for path in &paths {
            let size = path_size(path);
            bytes += size;
            details.push(format!("{}: {}", path.display(), human(size)));
        }
        if paths.is_empty() && config_path(ctx).is_file() {
            details.push("no valid cleanup paths configured".into());
        }
        details.extend(ignored);

        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let (paths, _) = resolve(ctx)?;
        let mut actions = Vec::new();

        for path in paths {
            if !apply {
                actions.push(format!("would remove {}", path.display()));
                continue;
            }
            let result =
                if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
            match result {
                Ok(()) => actions.push(format!("removed {}", path.display())),
                Err(error) => actions.push(format!("failed to remove {}: {error}", path.display())),
            }
        }

        if actions.is_empty() {
            actions.push("nothing to remove".into());
        }

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_dummy_config_once() {
        let base = std::env::temp_dir().join(format!(
            "fwclx-config-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&base);

        ensure_config(&base).unwrap();
        let path = base.join("fwclx/paths.toml");
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains('#'));
        assert!(content.contains("example-old-archives"));
        assert_eq!(parse_config(&content).unwrap(), Vec::<String>::new());

        fs::write(&path, "paths = [\"~/keep\"]\n").unwrap();
        ensure_config(&base).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "paths = [\"~/keep\"]\n");

        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn parses_paths_config() {
        let content = "paths = [\n  \"~/old\",\n  \"/var/tmp/example\",\n]\n";
        assert_eq!(
            parse_config(content).unwrap(),
            vec!["~/old".to_string(), "/var/tmp/example".to_string()]
        );
        assert!(parse_config("paths = \"/tmp\"").is_err());
        assert!(parse_config("paths = [1]").is_err());
    }

    #[test]
    fn expands_home_paths() {
        let home = Path::new("/home/user");
        assert_eq!(expand_home("~/old", home), Some(PathBuf::from("/home/user/old")));
        assert_eq!(expand_home("$HOME/old", home), Some(PathBuf::from("/home/user/old")));
        assert_eq!(expand_home("relative", home), None);
    }

    #[test]
    fn refuses_protected_system_paths() {
        assert!(is_protected_system(Path::new("/")));
        assert!(is_protected_system(Path::new("/etc/passwd")));
        assert!(is_protected_system(Path::new("/boot")));
        assert!(is_protected_system(Path::new("/var/lib/dpkg/info")));
        assert!(!is_protected_system(Path::new("/var/tmp/old-file")));
        assert!(!is_protected_system(Path::new("/home/user/old-file")));
    }
}
