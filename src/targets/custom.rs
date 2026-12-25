use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

pub struct Custom;

const SAMPLE_CONFIG: &str = "# dummy paths.toml created on first run\n\
# uncomment and edit paths you no longer need\n\
# paths must be absolute or start with ~ $HOME or ${HOME}\n\
# paths = [\"~/Downloads/example-old-archives\", \"/var/tmp/example-old-build\"]\n\
#\n\
# move custom paths to the xdg trash instead of deleting them\n\
# trash = false\n\
# trash_paths = [\"~/Downloads/example-old-archives\"]\n";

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

#[derive(Debug, Default)]
struct PathsConfig {
    paths:       Vec<String>,
    trash:       bool,
    trash_paths: Vec<String>,
}

fn parse_string_array(table: &toml::Table, key: &str) -> Result<Vec<String>> {
    let Some(value) = table.get(key) else {
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        bail!("{key} must be an array of strings");
    };
    let mut paths = Vec::new();
    for item in items {
        let Some(path) = item.as_str() else {
            bail!("{key} must contain only strings");
        };
        if !path.trim().is_empty() {
            paths.push(path.trim().to_string());
        }
    }
    Ok(paths)
}

fn parse_config(content: &str) -> Result<PathsConfig> {
    let table: toml::Table = content.parse().context("invalid paths.toml")?;
    let trash = match table.get("trash") {
        None => false,
        Some(value) => {
            value.as_bool().ok_or_else(|| anyhow::anyhow!("trash must be true or false"))?
        }
    };
    Ok(PathsConfig {
        paths: parse_string_array(&table, "paths")?,
        trash,
        trash_paths: parse_string_array(&table, "trash_paths")?,
    })
}

#[derive(Clone, Debug)]
struct Entry {
    path:  PathBuf,
    trash: bool,
}

fn move_to_trash(ctx: &Ctx, path: &Path) -> Result<PathBuf> {
    let root = ctx.data.join("Trash");
    let files = root.join("files");
    let info = root.join("info");
    fs::create_dir_all(&files).with_context(|| format!("failed to create {}", files.display()))?;
    fs::create_dir_all(&info).with_context(|| format!("failed to create {}", info.display()))?;

    let original_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "item".to_string());
    let mut candidate = original_name.clone();
    let mut counter = 1usize;
    while files.join(&candidate).exists() || info.join(format!("{candidate}.trashinfo")).exists() {
        candidate = format!("{original_name}.{counter}");
        counter += 1;
    }

    let dest = files.join(&candidate);
    let info_path = info.join(format!("{candidate}.trashinfo"));
    let info_contents = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        crate::util::percent_encode_path(&path.display().to_string()),
        crate::util::format_utc(crate::util::now_secs())
    );
    fs::write(&info_path, info_contents)
        .with_context(|| format!("failed to write {}", info_path.display()))?;

    let result = match fs::rename(path, &dest) {
        Ok(()) => Ok(()),
        Err(_) => copy_path(path, &dest).and_then(|_| {
            if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
                .with_context(|| format!("failed to remove {}", path.display()))
        }),
    };
    if let Err(error) = result {
        let _ = fs::remove_file(&info_path);
        return Err(error);
    }
    Ok(dest)
}

fn copy_path(src: &Path, dest: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(src)
        .with_context(|| format!("failed to inspect {}", src.display()))?;
    if meta.file_type().is_symlink() {
        #[cfg(unix)]
        {
            let target = fs::read_link(src)?;
            std::os::unix::fs::symlink(target, dest)?;
            return Ok(());
        }
        #[cfg(not(unix))]
        {
            bail!("symlinks are not supported on this platform");
        }
    }
    if meta.is_dir() {
        fs::create_dir_all(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_path(&entry.path(), &dest.join(entry.file_name()))?;
        }
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(src, dest)
        .with_context(|| format!("failed to copy {} to {}", src.display(), dest.display()))?;
    Ok(())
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

fn resolve(ctx: &Ctx) -> Result<(Vec<Entry>, Vec<String>)> {
    let config = config_path(ctx);
    if !config.is_file() {
        return Ok((Vec::new(), Vec::new()));
    }
    let content = fs::read_to_string(&config)
        .with_context(|| format!("failed to read {}", config.display()))?;
    let raw = parse_config(&content)?;

    let mut valid: Vec<Entry> = Vec::new();
    let mut ignored = Vec::new();
    for entry in raw.paths {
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
        if ctx.is_excluded(&expanded) || ctx.is_excluded(&path) {
            ignored.push(format!("skipped excluded path: {}", path.display()));
            continue;
        }
        if path.is_dir() && is_mount_point(&path) {
            ignored.push(format!("skipped mount point: {}", path.display()));
            continue;
        }
        let wants_trash = raw.trash
            || raw.trash_paths.iter().any(|item| {
                item == &entry
                    || expand_home(item, &ctx.home).is_some_and(|candidate| {
                        candidate == expanded
                            || fs::canonicalize(&candidate).is_ok_and(|canonical| canonical == path)
                    })
            });
        if let Some(existing) = valid.iter_mut().find(|existing| existing.path == path) {
            existing.trash |= wants_trash;
        } else {
            valid.push(Entry { path, trash: wants_trash });
        }
    }

    valid.sort_by(|left, right| left.path.cmp(&right.path));
    let mut paths: Vec<Entry> = Vec::new();
    for entry in valid {
        if paths.iter().any(|parent| entry.path.starts_with(&parent.path)) {
            continue;
        }
        paths.push(entry);
    }
    Ok((paths, ignored))
}

pub(crate) fn inspect(ctx: &Ctx) -> Result<(Vec<String>, Vec<String>)> {
    let (entries, ignored) = resolve(ctx)?;
    let valid = entries.iter().map(|entry| entry.path.display().to_string()).collect();
    Ok((valid, ignored))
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

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Custom
    }

    fn tags(&self) -> &'static [&'static str] {
        &["config"]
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
        let filtered = ctx.filter_paths(paths.iter().map(|entry| entry.path.clone()).collect());
        let mut bytes = 0;
        let mut details = Vec::new();

        for path in &filtered {
            let size = path_size(path);
            let trash = ctx.trash
                || paths.iter().find(|entry| &entry.path == path).is_some_and(|entry| entry.trash);
            bytes += size;
            details.push(format!(
                "{}: {}{}",
                path.display(),
                human(size),
                if trash { " (trash)" } else { "" }
            ));
        }
        if filtered.is_empty() && config_path(ctx).is_file() {
            details.push("no valid cleanup paths configured".into());
        }
        details.extend(ignored);

        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let (raw_entries, _) = resolve(ctx)?;
        let entries: Vec<Entry> = ctx
            .filter_paths(raw_entries.iter().map(|entry| entry.path.clone()).collect())
            .into_iter()
            .filter_map(|path| raw_entries.iter().find(|entry| entry.path == path).cloned())
            .collect();
        let mut actions = Vec::new();

        for entry in entries {
            let use_trash = ctx.trash || entry.trash;
            if !apply {
                if use_trash {
                    actions.push(format!("would move to trash {}", entry.path.display()));
                } else {
                    actions.push(format!("would remove {}", entry.path.display()));
                }
                continue;
            }
            if use_trash {
                match move_to_trash(ctx, &entry.path) {
                    Ok(destination) => actions.push(format!(
                        "moved to trash {} -> {}",
                        entry.path.display(),
                        destination.display()
                    )),
                    Err(error) => {
                        actions.push(format!("failed to trash {}: {error}", entry.path.display()))
                    }
                }
            } else {
                let result = if entry.path.is_dir() {
                    fs::remove_dir_all(&entry.path)
                } else {
                    fs::remove_file(&entry.path)
                };
                match result {
                    Ok(()) => actions.push(format!("removed {}", entry.path.display())),
                    Err(error) => {
                        actions.push(format!("failed to remove {}: {error}", entry.path.display()))
                    }
                }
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
        let parsed = parse_config(&content).unwrap();
        assert!(parsed.paths.is_empty());
        assert!(!parsed.trash);

        fs::write(&path, "paths = [\"~/keep\"]\n").unwrap();
        ensure_config(&base).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "paths = [\"~/keep\"]\n");

        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn parses_paths_config() {
        let content = "paths = [\n  \"~/old\",\n  \"/var/tmp/example\",\n]\n";
        let parsed = parse_config(content).unwrap();
        assert_eq!(parsed.paths, vec!["~/old".to_string(), "/var/tmp/example".to_string()]);
        assert!(!parsed.trash);
        assert!(parsed.trash_paths.is_empty());
        let parsed =
            parse_config("paths = [\"~/old\"]\ntrash = true\ntrash_paths = [\"~/old\"]\n").unwrap();
        assert!(parsed.trash);
        assert_eq!(parsed.trash_paths, vec!["~/old".to_string()]);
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
