use anyhow::Result;
use pico_args::Arguments;
use xshell::{Shell, cmd};

const HELP: &str = r"
Usage: cargo xtask <COMMAND>

Commands:
  ci       Run all CI checks
  fmt      Format the code
  clippy    Run clippy with warnings denied
  manpages  Generate the man page under man/
  test      Run tests
  typos     Check for spelling mistakes
";

fn main() -> Result<()> {
    let mut args = Arguments::from_env();
    if args.contains(["-h", "--help"]) {
        print!("{HELP}");
        return Ok(());
    }

    let sh = Shell::new()?;
    let command = args.subcommand()?.unwrap_or_else(|| "ci".to_string());

    match command.as_str() {
        "ci" => {
            cmd!(sh, "cargo fmt --all --check").run()?;
            cmd!(sh, "cargo clippy --workspace --all-targets --locked -- -D warnings").run()?;
            cmd!(sh, "cargo test --workspace --locked").run()?;
            cmd!(sh, "cargo deny check").run()?;
            cmd!(sh, "taplo fmt --check").run()?;
            Ok(())
        }
        "fmt" => {
            cmd!(sh, "cargo fmt --all").run()?;
            Ok(())
        }
        "clippy" => {
            cmd!(sh, "cargo clippy --workspace --all-targets --locked -- -D warnings").run()?;
            Ok(())
        }
        "manpages" | "man" => {
            sh.create_dir("man")?;
            let path = sh.current_dir().join("man/fwclx.1");
            let content = fwclx::setup::render_man_page()?;
            std::fs::write(&path, content)?;
            println!("man page generated at {}", path.display());
            Ok(())
        }
        "test" => {
            cmd!(sh, "cargo test --workspace --locked").run()?;
            Ok(())
        }
        "typos" => {
            cmd!(sh, "typos").run()?;
            Ok(())
        }
        _ => {
            eprintln!("Invalid command: {command}");
            print!("{HELP}");
            anyhow::bail!("Invalid command")
        }
    }
}
