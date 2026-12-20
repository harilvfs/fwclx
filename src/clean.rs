use std::io::{self, Write};

use anyhow::Result;

use crate::size::human;
use crate::target::{Ctx, Target};

pub fn run(ctx: &Ctx, targets: &[Box<dyn Target>], apply: bool, yes: bool) -> Result<()> {
    for target in targets {
        if let Some(warning) = target.warning() {
            println!("warning: {}: {warning}", target.id());
        }
    }

    if apply && !yes {
        print!("About to delete data for {} target(s). Type 'yes' to continue: ", targets.len());
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if answer.trim() != "yes" {
            println!("aborted");
            return Ok(());
        }
    }

    let mut total = 0u64;

    for target in targets {
        let clean = target.clean(ctx, apply)?;
        total += clean.freed;

        println!("\n== {} ({}) ==", target.name(), target.id());
        if target.privileged(ctx) {
            println!("  (requires root)");
        }
        if let Some(warning) = target.warning() {
            println!("  warning: {warning}");
        }
        for action in &clean.actions {
            println!("  {action}");
        }
        if apply {
            println!("  freed: {}", human(clean.freed));
        }
    }

    if apply {
        println!("\nTotal freed: {}", human(total));
    } else {
        println!("\nDry run - nothing was deleted.");
        println!("Planned reclaim: {}", human(total));
        println!("Re-run with --apply to delete.");
    }

    Ok(())
}
