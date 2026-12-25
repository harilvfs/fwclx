use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use walkdir::WalkDir;

use crate::size::{dir_size, human};
use crate::target::{Clean, Ctx, Scan, Target};

pub struct Browser;

fn normalized(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

const GENERIC_TOKENS: &[&str] = &[
    "app",
    "application",
    "apps",
    "beta",
    "bin",
    "browser",
    "com",
    "desktop",
    "esr",
    "internet",
    "internetbrowser",
    "linux",
    "net",
    "network",
    "nightly",
    "org",
    "software",
    "stable",
    "unstable",
    "web",
    "webbrowser",
    "www",
];

pub(crate) fn is_browser_path(base: &Path, path: &Path, tokens: &BTreeSet<String>) -> bool {
    let relative = path.strip_prefix(base).unwrap_or(path);
    relative
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .any(|component| matches_name(component, tokens))
}

pub(crate) fn browser_tokens(ctx: &Ctx) -> BTreeSet<String> {
    tokens(ctx)
}

fn add_token(tokens: &mut BTreeSet<String>, value: &str) {
    let token = normalized(value);
    if token.len() >= 3 && !GENERIC_TOKENS.contains(&token.as_str()) {
        tokens.insert(token);
    }
}

fn add_parts(tokens: &mut BTreeSet<String>, value: &str) {
    let mut current = String::new();
    let mut previous_lower = false;
    let flush = |tokens: &mut BTreeSet<String>, current: &mut String| {
        if !current.is_empty() {
            add_token(tokens, &std::mem::take(current));
        }
    };

    for ch in value.chars() {
        if !ch.is_ascii_alphanumeric() {
            flush(tokens, &mut current);
            previous_lower = false;
            continue;
        }
        if ch.is_ascii_uppercase() && previous_lower {
            flush(tokens, &mut current);
        }
        current.push(ch.to_ascii_lowercase());
        previous_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
    }
    flush(tokens, &mut current);
}

fn add_exec_token(tokens: &mut BTreeSet<String>, binary: &str) {
    add_token(tokens, binary);
    add_parts(tokens, binary);
}

fn parse_exec(exec: &str, tokens: &mut BTreeSet<String>) {
    let words: Vec<&str> = exec.split_whitespace().collect();
    let Some(&first) = words.first() else {
        return;
    };
    let base = Path::new(first).file_name().and_then(|name| name.to_str()).unwrap_or(first);

    if base == "env" {
        if let Some(word) =
            words.iter().skip(1).find(|word| !word.starts_with('-') && !word.contains('='))
        {
            let base = Path::new(word).file_name().and_then(|name| name.to_str()).unwrap_or(word);
            add_exec_token(tokens, base);
        }
    } else if base == "flatpak" {
        let mut after_run = false;
        for word in words.iter().skip(1) {
            if !after_run {
                if *word == "run" {
                    after_run = true;
                }
                continue;
            }
            if word.starts_with('-') {
                continue;
            }
            add_token(tokens, word);
            add_parts(tokens, word);
            break;
        }
    } else if base == "snap" {
        if let Some(word) =
            words.iter().skip(1).find(|word| **word != "run" && !word.starts_with('-'))
        {
            add_token(tokens, word);
            add_parts(tokens, word);
        }
    } else {
        add_exec_token(tokens, base);
    }
}

fn parse_desktop(content: &str, file_stem: &str, tokens: &mut BTreeSet<String>) {
    let mut in_entry = false;
    let mut categories = String::new();
    let mut exec = String::new();
    let mut startup = String::new();
    let mut name = String::new();
    let mut hidden = false;

    for raw in content.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            if in_entry {
                break;
            }
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "Categories" => categories = value.trim().to_string(),
            "Exec" => exec = value.trim().to_string(),
            "StartupWMClass" => startup = value.trim().to_string(),
            "Name" => name = value.trim().to_string(),
            "Hidden" => hidden = value.trim().eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if hidden || !categories.split(';').any(|item| item.eq_ignore_ascii_case("WebBrowser")) {
        return;
    }

    add_token(tokens, file_stem);
    add_parts(tokens, file_stem);
    if let Some((_, last)) = file_stem.rsplit_once('.') {
        add_token(tokens, last);
    }
    if !startup.is_empty() {
        add_token(tokens, &startup);
        add_parts(tokens, &startup);
    }
    add_token(tokens, &name);
    add_parts(tokens, &name);
    parse_exec(&exec, tokens);
}

fn desktop_dirs(ctx: &Ctx) -> Vec<PathBuf> {
    let mut dirs = vec![ctx.data.join("applications")];
    let system: Vec<PathBuf> = match std::env::var_os("XDG_DATA_DIRS").filter(|v| !v.is_empty()) {
        Some(value) => std::env::split_paths(&value).collect(),
        None => vec![PathBuf::from("/usr/local/share"), PathBuf::from("/usr/share")],
    };
    dirs.extend(system.into_iter().map(|path| path.join("applications")));
    dirs.push(ctx.data.join("flatpak/exports/share/applications"));
    dirs.push(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs
}

fn tokens(ctx: &Ctx) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    for directory in desktop_dirs(ctx) {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let file_name = file_name.to_string_lossy();
            let Some(stem) = file_name.strip_suffix(".desktop") else {
                continue;
            };
            if let Ok(content) = fs::read_to_string(entry.path()) {
                parse_desktop(&content, stem, &mut tokens);
            }
        }
    }
    tokens
}

fn matches_name(name: &str, tokens: &BTreeSet<String>) -> bool {
    let name = normalized(name);
    !name.is_empty() && tokens.iter().any(|token| name.contains(token))
}

pub(crate) fn cache_paths(ctx: &Ctx) -> Vec<PathBuf> {
    let tokens = tokens(ctx);
    if tokens.is_empty() {
        return Vec::new();
    }

    let mut found = BTreeSet::new();

    if ctx.cache.is_dir() {
        for entry in WalkDir::new(&ctx.cache)
            .min_depth(1)
            .max_depth(2)
            .follow_links(false)
            .into_iter()
            .filter_map(|entry| entry.ok())
        {
            if !entry.file_type().is_dir() {
                continue;
            }
            let path = entry.path();
            if found.iter().any(|parent| path.starts_with(parent)) {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            if matches_name(&name, &tokens) {
                found.insert(path.to_path_buf());
            }
        }
    }

    if let Ok(entries) = fs::read_dir(ctx.home.join(".var/app")) {
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !matches_name(&name, &tokens) {
                continue;
            }
            let cache = entry.path().join("cache");
            if cache.is_dir() {
                found.insert(cache);
            }
        }
    }

    if let Ok(entries) = fs::read_dir(ctx.home.join("snap")) {
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !matches_name(&name, &tokens) {
                continue;
            }
            let cache = entry.path().join("common/.cache");
            if cache.is_dir() {
                found.insert(cache);
            }
        }
    }

    ctx.filter_paths(found.into_iter().collect())
}

impl Target for Browser {
    fn id(&self) -> &'static str {
        "browser"
    }

    fn name(&self) -> &'static str {
        "Browser caches (opt-in)"
    }

    fn description(&self) -> &'static str {
        "Installed browser caches detected from desktop entries"
    }

    fn category(&self) -> crate::target::Category {
        crate::target::Category::Browsers
    }

    fn tags(&self) -> &'static [&'static str] {
        &["cache"]
    }

    fn safe_default(&self) -> bool {
        false
    }

    fn warning(&self) -> Option<&'static str> {
        Some(
            "Opt-in. Removes browser cache directories; profiles, history, passwords, and bookmarks stay untouched.",
        )
    }

    fn scan(&self, ctx: &Ctx) -> Result<Scan> {
        let mut bytes = 0;
        let mut details = Vec::new();
        for path in cache_paths(ctx) {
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

        for path in cache_paths(ctx) {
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

        let freed = if apply { before.saturating_sub(self.scan(ctx)?.bytes) } else { before };
        Ok(Clean { freed, actions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_browser_tokens_from_desktop_entries() {
        let mut tokens = BTreeSet::new();
        parse_desktop(
            "[Desktop Entry]\nName=Example Browser\nExec=/usr/bin/example-browser %U\nCategories=Network;WebBrowser;\n",
            "example-browser.desktop",
            &mut tokens,
        );
        assert!(matches_name("example-browser", &tokens));
        assert!(!matches_name("text-editor", &tokens));

        let mut tokens = BTreeSet::new();
        parse_desktop(
            "[Desktop Entry]\nName=Example Chat\nExec=/usr/bin/example-chat\nCategories=Network;Chat;\n",
            "example-chat.desktop",
            &mut tokens,
        );
        assert!(tokens.is_empty());
    }

    #[test]
    fn detects_vendor_and_suffixed_browser_names() {
        let mut tokens = BTreeSet::new();
        parse_desktop(
            "[Desktop Entry]\nName=Example Web Browser\nExec=/usr/bin/example-browser-stable %U\nCategories=Network;WebBrowser;\n",
            "example-browser.desktop",
            &mut tokens,
        );
        assert!(matches_name("ExampleSoftware", &tokens));
        assert!(matches_name("example-browser", &tokens));
        assert!(!matches_name("text-editor", &tokens));
    }

    #[test]
    fn detects_browser_paths_below_a_base() {
        let mut tokens = BTreeSet::new();
        parse_desktop(
            "[Desktop Entry]\nName=Example Browser\nExec=/usr/bin/example-browser %U\nCategories=Network;WebBrowser;\n",
            "example-browser.desktop",
            &mut tokens,
        );
        assert!(is_browser_path(
            Path::new("/home/user"),
            Path::new("/home/user/.cache/example-browser"),
            &tokens
        ));
        assert!(is_browser_path(
            Path::new("/home/user"),
            Path::new("/home/user/.var/app/org.example.browser/cache"),
            &tokens
        ));
        assert!(is_browser_path(
            Path::new("/home/user"),
            Path::new("/home/user/.config/ExampleSoftware/cache"),
            &tokens
        ));
        assert!(!is_browser_path(
            Path::new("/home/user"),
            Path::new("/home/user/.cache/generic-tool"),
            &tokens
        ));
    }
}
