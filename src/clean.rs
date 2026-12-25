use std::io::{self, Write};

use anyhow::{Result, bail};
use serde_json::json;

use crate::history::{self, HistoryTarget};
use crate::output::Output;
use crate::size::human;
use crate::target::{Ctx, Target};

pub struct Options {
    pub apply:          bool,
    pub yes:            bool,
    pub json:           bool,
    pub record_history: bool,
    pub output:         Output,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            apply:          false,
            yes:            false,
            json:           false,
            record_history: true,
            output:         Output { color: false, quiet: false, verbose: false },
        }
    }
}

struct TargetResult {
    id:         String,
    name:       String,
    bytes:      u64,
    freed:      u64,
    actions:    Vec<String>,
    warning:    Option<String>,
    privileged: bool,
}

pub fn run(ctx: &Ctx, targets: &[Box<dyn Target>], options: &Options) -> Result<()> {
    let output = options.output;
    if !options.json && !output.quiet {
        for target in targets {
            if let Some(warning) = target.warning() {
                println!("{}: {}: {warning}", output.warning("warning"), target.id());
            }
        }
    }

    if options.apply && !options.yes {
        if options.json {
            bail!("`--json` with `--apply` requires `--yes`");
        }
        print!("About to delete data for {} target(s). Type 'yes' to continue: ", targets.len());
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if answer.trim() != "yes" {
            println!("aborted");
            return Ok(());
        }
    }

    let mut results = Vec::new();
    let mut total = 0u64;

    for target in targets {
        let clean = target.clean(ctx, options.apply)?;
        total += clean.freed;
        results.push(TargetResult {
            id:         target.id().to_string(),
            name:       target.name().to_string(),
            bytes:      clean.freed,
            freed:      clean.freed,
            actions:    clean.actions,
            warning:    target.warning().map(str::to_string),
            privileged: target.privileged(ctx),
        });
    }

    if options.record_history {
        let records: Vec<HistoryTarget> = results
            .iter()
            .map(|result| HistoryTarget {
                id:      result.id.clone(),
                name:    result.name.clone(),
                freed:   result.freed,
                actions: result.actions.clone(),
            })
            .collect();
        if let Err(error) = history::record(&ctx.state, options.apply, total, &records) {
            eprintln!("warning: could not write cleanup history: {error}");
        }
    }

    if options.json {
        let payload = json!({
            "apply": options.apply,
            "dry_run": !options.apply,
            "total_freed": total,
            "targets": results.iter().map(|result| json!({
                "id": result.id,
                "name": result.name,
                "bytes": result.bytes,
                "freed": result.freed,
                "actions": result.actions,
                "warning": result.warning,
                "privileged": result.privileged,
            })).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    if output.quiet {
        if options.apply {
            println!("Total freed: {}", human(total));
        } else {
            println!("Planned reclaim: {}", human(total));
            println!("Dry run - nothing was deleted.");
        }
        return Ok(());
    }

    if output.verbose {
        println!("{}", output.dim(format!("distro: {} ({})", ctx.distro.pretty, ctx.distro.id)));
        println!("{}", output.dim(format!("config: {}", ctx.config.join("fwclx").display())));
    }

    for result in &results {
        println!("\n== {} ({}) ==", result.name, result.id);
        if result.privileged {
            println!("  {}", output.warning("(requires root)"));
        }
        if let Some(warning) = &result.warning {
            println!("  {}: {warning}", output.warning("warning"));
        }
        for action in &result.actions {
            println!("  {action}");
        }
        if options.apply {
            println!("  {}: {}", output.success("freed"), human(result.freed));
        }
    }

    if options.apply {
        println!("\n{}: {}", output.bold("Total freed"), output.success(human(total)));
    } else {
        println!("\nDry run - nothing was deleted.");
        println!("{}: {}", output.bold("Planned reclaim"), output.warning(human(total)));
        println!("Re-run with --apply to delete.");
    }

    Ok(())
}
