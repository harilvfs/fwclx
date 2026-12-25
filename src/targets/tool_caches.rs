use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target, has, run_capture};
use crate::targets::browser;

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).filter(|value| !value.is_empty()).map(PathBuf::from)
}

fn env_path_list(key: &str) -> Vec<PathBuf> {
    std::env::var_os(key)
        .filter(|value| !value.is_empty())
        .map(|value| std::env::split_paths(&value).collect())
        .unwrap_or_default()
}

fn conda_caches(ctx: &Ctx) -> Vec<PathBuf> {
    let mut paths = env_path_list("CONDA_PKGS_DIRS");
    for name in ["miniconda3", "anaconda3", "miniforge3", "mambaforge", "micromamba"] {
        paths.push(ctx.home.join(name).join("pkgs"));
    }
    paths.push(ctx.home.join(".conda/pkgs"));
    if let Some(exe) = env_path("CONDA_EXE")
        && let Some(base) = exe.parent().and_then(Path::parent)
    {
        paths.push(base.join("pkgs"));
    }
    paths
}

fn ruby_caches(ctx: &Ctx) -> Vec<PathBuf> {
    let mut paths = vec![ctx.home.join(".bundle/cache"), ctx.home.join(".gem/specs")];
    for root in [ctx.home.join(".gem/ruby"), ctx.home.join(".local/share/gem/ruby")] {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let cache = entry.path().join("cache");
            if cache.is_dir() {
                paths.push(cache);
            }
        }
    }
    paths
}

fn go_env(key: &str) -> Option<PathBuf> {
    run_capture("go", &["env", key])
        .map(|value| PathBuf::from(value.trim()))
        .filter(|path| !path.as_os_str().is_empty())
}

fn parse_ccache_config(output: &str) -> Option<PathBuf> {
    for line in output.lines() {
        let line = line.trim().trim_start_matches("(default)").trim();
        let Some(value) = line.strip_prefix("cache_dir") else {
            continue;
        };
        let Some(value) = value.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim();
        if !value.is_empty() {
            return Some(PathBuf::from(value));
        }
    }
    None
}

fn ccache_dir() -> Option<PathBuf> {
    env_path("CCACHE_DIR").or_else(|| {
        if !has("ccache") {
            return None;
        }
        run_capture("ccache", &["-p"]).and_then(|output| parse_ccache_config(&output))
    })
}

fn candidates(ctx: &Ctx) -> Vec<PathBuf> {
    let mut paths = Vec::new();

    for path in [
        env_path("GOCACHE"),
        go_env("GOCACHE"),
        env_path("GOMODCACHE"),
        go_env("GOMODCACHE"),
        Some(ctx.home.join("go/pkg/mod")),
    ]
    .into_iter()
    .flatten()
    {
        paths.push(path);
    }

    if let Some(root) = env_path("GRADLE_USER_HOME") {
        paths.push(root.join("caches"));
    } else {
        paths.push(ctx.home.join(".gradle/caches"));
    }

    paths.push(ctx.home.join(".m2/repository"));

    if let Some(root) = env_path("NUGET_PACKAGES") {
        paths.push(root);
    } else {
        paths.push(ctx.home.join(".nuget/packages"));
    }

    if let Some(dir) = env_path("COMPOSER_CACHE_DIR") {
        paths.push(dir);
    } else if let Some(home) = env_path("COMPOSER_HOME") {
        paths.push(home.join("cache"));
    } else {
        paths.push(ctx.home.join(".composer/cache"));
    }

    for key in ["BAZEL_OUTPUT_USER_ROOT", "BAZELISK_HOME"] {
        if let Some(path) = env_path(key) {
            paths.push(path);
        }
    }

    if let Some(path) = ccache_dir() {
        paths.push(path);
    }
    if let Some(path) = env_path("SCCACHE_DIR") {
        paths.push(path);
    }

    paths.extend(conda_caches(ctx));
    paths.extend(ruby_caches(ctx));

    for path in [
        env_path("PNPM_STORE_DIR"),
        Some(ctx.data.join("pnpm/store")),
        Some(ctx.home.join(".pnpm-store")),
        Some(ctx.home.join(".cabal/packages")),
        Some(ctx.home.join(".stack/snapshots")),
        Some(ctx.home.join(".stack/indices")),
        Some(ctx.home.join(".opam/download-cache")),
        Some(ctx.home.join(".ivy2/cache")),
        Some(ctx.home.join(".pub-cache")),
        Some(ctx.home.join(".ollama/models")),
    ]
    .into_iter()
    .flatten()
    {
        paths.push(path);
    }

    paths
}

fn is_under(path: &Path, base: &Path) -> bool {
    if path.starts_with(base) {
        return true;
    }
    match (fs::canonicalize(path), fs::canonicalize(base)) {
        (Ok(path), Ok(base)) => path.starts_with(base),
        _ => false,
    }
}

fn valid(ctx: &Ctx, path: &Path, tokens: &BTreeSet<String>) -> Option<PathBuf> {
    if !path.is_absolute() || is_under(path, &ctx.cache) || is_under(path, &ctx.cargo) {
        return None;
    }
    if is_under(path, &ctx.rustup) || browser::is_browser_path(&ctx.home, path, tokens) {
        return None;
    }
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return None;
    }
    let home = fs::canonicalize(&ctx.home).ok()?;
    let canonical = fs::canonicalize(path).ok()?;
    if canonical == home || !canonical.starts_with(&home) {
        return None;
    }
    Some(canonical)
}

fn paths(ctx: &Ctx) -> Vec<PathBuf> {
    let tokens = browser::browser_tokens(ctx);
    let mut found = BTreeSet::new();
    for path in candidates(ctx) {
        if let Some(path) = valid(ctx, &path, &tokens) {
            found.insert(path);
        }
    }
    let mut paths = Vec::new();
    for path in found {
        if paths.iter().any(|parent: &PathBuf| path.starts_with(parent)) {
            continue;
        }
        paths.push(path);
    }
    ctx.filter_paths(paths)
}

pub struct ToolCaches;

impl Target for ToolCaches {
    fn id(&self) -> &'static str {
        "tool-caches"
    }

    fn name(&self) -> &'static str {
        "Language toolchain caches (opt-in)"
    }

    fn description(&self) -> &'static str {
        "Go, Conda, Gradle, Maven, NuGet, Composer, Bazel, pnpm, Ruby, Haskell, OCaml, Dart, ML model, ccache, and sccache caches outside XDG_CACHE_HOME"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Caches
    }

    fn tags(&self) -> &'static [&'static str] {
        &["development"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Opt-in. Removes dependency/model caches that will be re-downloaded or rebuilt on demand.",
        )
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();

        for path in paths(ctx) {
            let size = dir_size(&path);
            if size > 0 {
                bytes += size;
                details.push(format!("{}: {}", ctx.display_path(&path), human(size)));
            }
        }

        Ok(Scan { bytes, details })
    }

    fn clean(&self, ctx: &Ctx, apply: bool) -> Result<Clean> {
        let before = self.scan(ctx)?.bytes;
        let mut actions = Vec::new();

        for path in paths(ctx) {
            let label = ctx.display_path(&path);
            if !apply {
                actions.push(format!("would remove {label}"));
                continue;
            }
            match fs::remove_dir_all(&path) {
                Ok(()) => actions.push(format!("removed {label}")),
                Err(error) => actions.push(format!("failed to remove {label}: {error}")),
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
    fn parses_ccache_config_directory() {
        let output = "cache_dir = /home/user/.cache/ccache\n";
        assert_eq!(parse_ccache_config(output), Some(PathBuf::from("/home/user/.cache/ccache")));
        let output = "(default) cache_dir = /tmp/ccache\n";
        assert_eq!(parse_ccache_config(output), Some(PathBuf::from("/tmp/ccache")));
        assert_eq!(parse_ccache_config("max_size = 5.0 GiB\n"), None);
    }
}
