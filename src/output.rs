use std::io::IsTerminal;

use clap::ValueEnum;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy)]
pub struct Output {
    pub color:   bool,
    pub quiet:   bool,
    pub verbose: bool,
}

impl Output {
    pub fn new(choice: ColorChoice, quiet: bool, verbose: bool) -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
        let color = match choice {
            ColorChoice::Always => true,
            ColorChoice::Never => false,
            ColorChoice::Auto => {
                !no_color
                    && std::io::stdout().is_terminal()
                    && std::env::var_os("TERM").is_none_or(|term| term != "dumb")
            }
        };
        Self { color, quiet, verbose }
    }

    pub fn paint(&self, code: &str, text: impl AsRef<str>) -> String {
        if self.color {
            format!("\x1b[{code}m{}\x1b[0m", text.as_ref())
        } else {
            text.as_ref().to_string()
        }
    }

    pub fn bold(&self, text: impl AsRef<str>) -> String {
        self.paint("1", text)
    }

    pub fn dim(&self, text: impl AsRef<str>) -> String {
        self.paint("2", text)
    }

    pub fn success(&self, text: impl AsRef<str>) -> String {
        self.paint("32", text)
    }

    pub fn warning(&self, text: impl AsRef<str>) -> String {
        self.paint("33", text)
    }

    pub fn accent(&self, text: impl AsRef<str>) -> String {
        self.paint("36", text)
    }
}
