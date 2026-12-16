use std::path::PathBuf;

use ratatui::style::Color;

#[derive(Clone, Copy)]
pub struct Theme {
    pub key:        &'static str,
    pub name:       &'static str,
    pub background: Color,
    pub foreground: Color,
    pub primary:    Color,
    pub secondary:  Color,
    pub accent:     Color,
    pub success:    Color,
    pub warning:    Color,
    pub error:      Color,
}

pub const NAMES: &[&str] = &[
    "catppuccin-mocha",
    "dracula",
    "everforest",
    "gruvbox",
    "light",
    "nord",
    "plain-dark",
    "rose-pine",
    "warm-reading",
];

const DEFAULT: &str = "catppuccin-mocha";

pub fn display_name(key: &str) -> &'static str {
    match key {
        "catppuccin-mocha" => "Catppuccin Mocha",
        "dracula" => "Dracula",
        "everforest" => "Everforest",
        "gruvbox" => "Gruvbox",
        "light" => "Light",
        "nord" => "Nord",
        "plain-dark" => "Plain dark",
        "rose-pine" => "Rose Pine",
        "warm-reading" => "Warm reading",
        _ => "Catppuccin Mocha",
    }
}

pub fn from_name(name: &str) -> Theme {
    match name {
        "dracula" => Theme {
            key:        "dracula",
            name:       "Dracula",
            background: Color::Rgb(40, 42, 54),
            foreground: Color::Rgb(248, 248, 242),
            primary:    Color::Rgb(189, 147, 249),
            secondary:  Color::Rgb(139, 233, 253),
            accent:     Color::Rgb(255, 121, 198),
            success:    Color::Rgb(80, 250, 123),
            warning:    Color::Rgb(241, 250, 140),
            error:      Color::Rgb(255, 85, 85),
        },
        "everforest" => Theme {
            key:        "everforest",
            name:       "Everforest",
            background: Color::Rgb(45, 53, 59),
            foreground: Color::Rgb(211, 198, 170),
            primary:    Color::Rgb(167, 192, 128),
            secondary:  Color::Rgb(127, 187, 179),
            accent:     Color::Rgb(214, 153, 182),
            success:    Color::Rgb(167, 192, 128),
            warning:    Color::Rgb(230, 152, 117),
            error:      Color::Rgb(230, 126, 128),
        },
        "gruvbox" => Theme {
            key:        "gruvbox",
            name:       "Gruvbox",
            background: Color::Rgb(40, 40, 40),
            foreground: Color::Rgb(235, 219, 178),
            primary:    Color::Rgb(250, 189, 47),
            secondary:  Color::Rgb(184, 187, 38),
            accent:     Color::Rgb(211, 134, 155),
            success:    Color::Rgb(184, 187, 38),
            warning:    Color::Rgb(254, 128, 25),
            error:      Color::Rgb(204, 36, 29),
        },
        "light" => Theme {
            key:        "light",
            name:       "Light",
            background: Color::Rgb(246, 246, 244),
            foreground: Color::Rgb(27, 27, 31),
            primary:    Color::Rgb(63, 91, 158),
            secondary:  Color::Rgb(94, 110, 126),
            accent:     Color::Rgb(124, 82, 144),
            success:    Color::Rgb(46, 125, 79),
            warning:    Color::Rgb(138, 90, 0),
            error:      Color::Rgb(179, 38, 30),
        },
        "nord" => Theme {
            key:        "nord",
            name:       "Nord",
            background: Color::Rgb(46, 52, 64),
            foreground: Color::Rgb(236, 239, 244),
            primary:    Color::Rgb(136, 192, 208),
            secondary:  Color::Rgb(143, 188, 187),
            accent:     Color::Rgb(180, 142, 173),
            success:    Color::Rgb(163, 190, 140),
            warning:    Color::Rgb(235, 203, 139),
            error:      Color::Rgb(191, 97, 106),
        },
        "plain-dark" => Theme {
            key:        "plain-dark",
            name:       "Plain dark",
            background: Color::Rgb(0, 0, 0),
            foreground: Color::Rgb(230, 230, 230),
            primary:    Color::Rgb(90, 90, 90),
            secondary:  Color::Rgb(122, 122, 122),
            accent:     Color::Rgb(200, 200, 200),
            success:    Color::Rgb(95, 138, 95),
            warning:    Color::Rgb(176, 138, 64),
            error:      Color::Rgb(176, 90, 90),
        },
        "rose-pine" => Theme {
            key:        "rose-pine",
            name:       "Rose Pine",
            background: Color::Rgb(25, 23, 36),
            foreground: Color::Rgb(224, 222, 244),
            primary:    Color::Rgb(196, 167, 231),
            secondary:  Color::Rgb(156, 207, 216),
            accent:     Color::Rgb(235, 188, 186),
            success:    Color::Rgb(49, 116, 143),
            warning:    Color::Rgb(246, 193, 119),
            error:      Color::Rgb(235, 111, 146),
        },
        "warm-reading" => Theme {
            key:        "warm-reading",
            name:       "Warm reading",
            background: Color::Rgb(243, 233, 214),
            foreground: Color::Rgb(74, 58, 42),
            primary:    Color::Rgb(156, 90, 50),
            secondary:  Color::Rgb(131, 112, 90),
            accent:     Color::Rgb(142, 84, 106),
            success:    Color::Rgb(91, 122, 74),
            warning:    Color::Rgb(154, 106, 30),
            error:      Color::Rgb(176, 74, 58),
        },
        _ => Theme {
            key:        "catppuccin-mocha",
            name:       "Catppuccin Mocha",
            background: Color::Rgb(30, 30, 46),
            foreground: Color::Rgb(205, 214, 244),
            primary:    Color::Rgb(137, 180, 250),
            secondary:  Color::Rgb(173, 216, 190),
            accent:     Color::Rgb(243, 139, 168),
            success:    Color::Rgb(166, 227, 161),
            warning:    Color::Rgb(250, 179, 135),
            error:      Color::Rgb(243, 139, 168),
        },
    }
}

pub fn index_of(key: &str) -> usize {
    NAMES.iter().position(|name| *name == key).unwrap_or(0)
}

pub fn is_valid(key: &str) -> bool {
    NAMES.contains(&key)
}

fn state_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config/fwclx/state.toml"))
}

pub fn load() -> Theme {
    let Some(path) = state_path() else {
        return from_name(DEFAULT);
    };
    let Ok(content) = std::fs::read_to_string(path) else {
        return from_name(DEFAULT);
    };
    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "theme" {
            let name = value.trim().trim_matches('"');
            return from_name(name);
        }
    }
    from_name(DEFAULT)
}

pub fn save(theme: &Theme) {
    let Some(path) = state_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, format!("theme = \"{}\"\n", theme.key));
}

pub fn reset() {
    if let Some(path) = state_path() {
        let _ = std::fs::remove_file(path);
    }
}
