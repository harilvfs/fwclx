use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::util::{glob_match, parse_duration};

const SAMPLE_CONFIG: &str = "# fwclx configuration\n\
# uncomment and edit as needed\n\
#\n\
# extra paths or globs to never scan or clean\n\
# exclude = [\"~/.cache/keep-me\", \"~/Projects/**/keep\"]\n\
#\n\
# persistent project roots scanned by build and cache targets\n\
# roots = [\"~/Projects\", \"~/src\"]\n\
#\n\
# targets skipped by default (still selectable explicitly by id)\n\
# disabled_targets = [\"game-caches\"]\n\
#\n\
# move eligible custom paths to the xdg trash instead of deleting them\n\
# trash = false\n";

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub exclude:          Vec<String>,
    pub roots:            Vec<String>,
    pub disabled_targets: Vec<String>,
    pub trash:            bool,
}

pub fn config_file(config_base: &Path) -> PathBuf {
    config_base.join("fwclx/config.toml")
}

pub fn paths_file(config_base: &Path) -> PathBuf {
    config_base.join("fwclx/paths.toml")
}

pub fn ensure_config(config_base: &Path) -> Result<()> {
    let path = config_file(config_base);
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

pub fn parse_config(content: &str) -> Result<Config> {
    let table: toml::Table = content.parse().context("invalid config.toml")?;
    let strings = |key: &str| -> Result<Vec<String>> {
        let Some(value) = table.get(key) else {
            return Ok(Vec::new());
        };
        let Some(items) = value.as_array() else {
            bail!("{key} must be an array of strings");
        };
        let mut out = Vec::new();
        for item in items {
            let Some(text) = item.as_str() else {
                bail!("{key} must contain only strings");
            };
            if !text.trim().is_empty() {
                out.push(text.trim().to_string());
            }
        }
        Ok(out)
    };

    let exclude = {
        let mut values = strings("exclude")?;
        for value in strings("excludes")? {
            if !values.contains(&value) {
                values.push(value);
            }
        }
        values
    };
    let trash = match table.get("trash") {
        None => false,
        Some(value) => {
            value.as_bool().ok_or_else(|| anyhow::anyhow!("trash must be true or false"))?
        }
    };

    Ok(Config {
        exclude,
        roots: strings("roots")?,
        disabled_targets: strings("disabled_targets")?,
        trash,
    })
}

pub fn load(config_base: &Path) -> Result<Config> {
    let path = config_file(config_base);
    match fs::read_to_string(&path) {
        Ok(content) => {
            parse_config(&content).with_context(|| format!("failed to parse {}", path.display()))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Config::default()),
        Err(error) => Err(error).with_context(|| format!("failed to read {}", path.display())),
    }
}

pub fn expand_path(raw: &str, home: &Path) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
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

fn expand_pattern(raw: &str, home: &Path) -> String {
    let raw = raw.trim();
    if raw == "~" || raw == "$HOME" || raw == "${HOME}" {
        return home.display().to_string();
    }
    for prefix in ["~/", "$HOME/", "${HOME}/"] {
        if let Some(relative) = raw.strip_prefix(prefix) {
            return home.join(relative).display().to_string();
        }
    }
    raw.to_string()
}

fn has_glob(pattern: &str) -> bool {
    pattern.contains('*') || pattern.contains('?')
}

pub fn is_excluded(excludes: &[String], path: &Path, home: &Path) -> bool {
    if excludes.is_empty() {
        return false;
    }
    let absolute = path.display().to_string();
    let relative =
        path.strip_prefix(home).ok().map(|rel| rel.display().to_string()).unwrap_or_default();
    let tilde = if relative.is_empty() { String::new() } else { format!("~/{relative}") };

    for raw in excludes {
        let pattern = expand_pattern(raw, home);
        if pattern.is_empty() {
            continue;
        }
        if has_glob(&pattern) {
            if glob_match(&pattern, &absolute) {
                return true;
            }
            if !relative.is_empty() && glob_match(&pattern, &relative) {
                return true;
            }
            if !tilde.is_empty() && glob_match(&pattern, &tilde) {
                return true;
            }
            if !pattern.contains('/') {
                for component in path.components() {
                    if glob_match(&pattern, &component.as_os_str().to_string_lossy()) {
                        return true;
                    }
                }
            }
            continue;
        }

        let literal = Path::new(&pattern);
        if literal.is_absolute() {
            if path == literal || path.starts_with(literal) {
                return true;
            }
        } else if !pattern.contains('/') {
            if path.components().any(|component| component.as_os_str() == pattern.as_str()) {
                return true;
            }
        } else if !relative.is_empty()
            && (relative == pattern
                || relative.starts_with(&format!("{pattern}/"))
                || path.ends_with(&pattern))
        {
            return true;
        }
    }
    false
}

/// merge config and cli values without duplicates
pub fn merge_values(mut config_values: Vec<String>, cli_values: Vec<String>) -> Vec<String> {
    for value in cli_values {
        if !config_values.contains(&value) {
            config_values.push(value);
        }
    }
    config_values
}

pub fn parse_older_than(raw: &str) -> Result<std::time::Duration> {
    parse_duration(raw).map_err(|error| anyhow::anyhow!(error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_config_values() {
        let config = parse_config(
            "exclude = [\"~/.cache/keep\", \"*.part\"]\nroots = [\"~/Projects\"]\ndisabled_targets = [\"snap\"]\ntrash = true\n",
        )
        .unwrap();
        assert_eq!(config.exclude, vec!["~/.cache/keep", "*.part"]);
        assert_eq!(config.roots, vec!["~/Projects"]);
        assert_eq!(config.disabled_targets, vec!["snap"]);
        assert!(config.trash);
        assert!(parse_config("trash = \"yes\"").is_err());
    }

    #[test]
    fn checks_exclusions() {
        let home = Path::new("/home/user");
        let excludes = vec![
            "~/.cache/keep".to_string(),
            "~/Projects/**/keep".to_string(),
            "node_modules".to_string(),
        ];
        assert!(is_excluded(&excludes, Path::new("/home/user/.cache/keep"), home));
        assert!(is_excluded(&excludes, Path::new("/home/user/.cache/keep/sub"), home));
        assert!(is_excluded(&excludes, Path::new("/home/user/Projects/a/keep"), home));
        assert!(is_excluded(&excludes, Path::new("/home/user/app/node_modules/x"), home));
        assert!(!is_excluded(&excludes, Path::new("/home/user/.cache/other"), home));
    }
}
