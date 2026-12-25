use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::util::{format_utc, now_secs};

pub struct HistoryTarget {
    pub id:      String,
    pub name:    String,
    pub freed:   u64,
    pub actions: Vec<String>,
}

pub fn history_file(state: &Path) -> PathBuf {
    state.join("fwclx/history.jsonl")
}

pub fn record(
    state: &Path,
    applied: bool,
    total_freed: u64,
    targets: &[HistoryTarget],
) -> Result<()> {
    let path = history_file(state);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let entry = json!({
        "timestamp": now_secs(),
        "mode": if applied { "apply" } else { "dry-run" },
        "total_freed": total_freed,
        "targets": targets.iter().map(|target| json!({
            "id": target.id,
            "name": target.name,
            "freed": target.freed,
            "actions": target.actions,
        })).collect::<Vec<_>>(),
    });
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("failed to open {}", path.display()))?;
    writeln!(file, "{entry}").with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

pub fn read(state: &Path, limit: Option<usize>) -> Result<Vec<Value>> {
    let path = history_file(state);
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(error).with_context(|| format!("failed to read {}", path.display()));
        }
    };
    let mut entries: Vec<Value> = content
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    entries.reverse();
    if let Some(limit) = limit {
        entries.truncate(limit);
    }
    Ok(entries)
}

pub fn run(state: &Path, json: bool, limit: Option<usize>) -> Result<()> {
    let entries = read(state, limit)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&entries)?);
        return Ok(());
    }
    if entries.is_empty() {
        println!("no cleanup history found");
        return Ok(());
    }
    for entry in entries {
        let timestamp = entry["timestamp"].as_u64().unwrap_or(0);
        let mode = entry["mode"].as_str().unwrap_or("unknown");
        let total = entry["total_freed"].as_u64().unwrap_or(0);
        let targets: Vec<String> = entry["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|target| target["id"].as_str().map(str::to_string))
            .collect();
        println!(
            "{}  {:<7}  {:>10}  {}",
            format_utc(timestamp),
            mode,
            crate::size::human(total),
            targets.join(", ")
        );
    }
    Ok(())
}
