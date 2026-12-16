# fwclx

Cross-distribution Linux cleanup CLI with a mouse-driven TUI and a built-in
popup terminal.

fwclx scans common locations where reclaimable space builds up and reports how
much each area uses. **Nothing is deleted unless you pass `--apply`** or confirm
inside the TUI, and destructive actions ask for confirmation first.

It is designed for Linux distributions, Termux, and BSD systems. Cleanup paths
are discovered from the current user, installed tools, and detected
distribution instead of assuming a fixed setup.

## Usage

```sh
fwclx targets                 # list available targets
fwclx scan                    # dry scan of all safe targets
fwclx scan builds --json      # scan one target as JSON
fwclx clean                   # dry run: show what would be removed
fwclx clean --apply           # delete after confirmation
fwclx clean caches builds -y --apply
fwclx tui                     # open the interactive browser
fwclx --set-theme dracula     # save a default TUI theme
fwclx --set-theme default     # reset to Catppuccin Mocha
fwclx setup                   # install shell completions and desktop entry
fwclx setup --dry-run         # preview setup paths
fwclx completions bash        # print completion script to stdout
```

Add extra project roots when scanning for build artifacts:

```sh
fwclx scan builds --root ~/code --root ~/work
```

Default project roots are the current directory plus common existing project
folders such as `~/Projects`, `~/src`, `~/dev`, `~/code`, and `~/repos`.

## Targets

| id | What it cleans | Notes |
|---|---|---|
| `pkgcache` | Distribution package cache or unused store paths | Arch also runs `paccache -ruk0` and removes stale `download-*` entries |
| `journal` | systemd journal | Keeps the most recent 200 MiB |
| `logs` | Rotated `/var/log` files and coredumps | Requires root |
| `caches` | User cache entries under `XDG_CACHE_HOME` | Detected browser caches stay behind the opt-in `browser` target |
| `dev-caches` | Developer caches outside `XDG_CACHE_HOME` | Discovered from cache environment variables and hidden tool directories |
| `cargo` | Cargo registry cache and sources | Re-fetched on the next build |
| `rustup-tmp` | rustup temporary files and downloads | |
| `builds` | Rust `target/` and JavaScript `node_modules/` directories | Skips the directory containing the running binary |
| `toolchains` | Unused rustup toolchains | Keeps the default and project-pinned toolchains |
| `flatpak` | Unused Flatpak runtimes | User and system installations |
| `trash` | User trash | Freedesktop trash and `~/.Trash` |
| `root-caches` | Root user's XDG cache directory | Requires root |
| `browser` | Installed browser caches detected from desktop entries | Opt-in; run it explicitly when needed |
| `containers` | Podman and Distrobox reports | Report only |
| `leftovers` | Downloaded package and installer files in Downloads | Report only |

## Safety

- fwclx never touches `/boot`, `/usr`, `/opt`, `/etc`, GRUB, the kernel, or system packages.
- It never prunes Podman or Distrobox storage, so existing containers remain untouched.
- `builds` only removes `target/` next to a `Cargo.toml` and `node_modules/` next to a `package.json`, and never the directory the running binary lives in.
- `caches` removes top-level entries under `XDG_CACHE_HOME` and skips browser caches.
- `dev-caches` only removes discovered hidden tool cache directories and directories declared by cache environment variables.
- `browser` detects installed browsers from desktop entries and clears their caches only when selected.
- `toolchains` keeps the default toolchain and any toolchain pinned by a `rust-toolchain.toml` in the scanned project roots.
- `containers` and `leftovers` are report-only.

## Supported distributions

| Family | Package manager | Cache or store |
|---|---|---|
| Arch / Manjaro / EndeavourOS / CachyOS / Garuda / Artix / SteamOS | pacman and paccache | `/var/cache/pacman/pkg` |
| Debian / Ubuntu / Mint / Pop!_OS / Kali / elementary / Zorin | apt | `/var/cache/apt/archives` |
| Fedora / RHEL / CentOS / Rocky / AlmaLinux / Amazon Linux / Nobara / Bazzite | dnf | `/var/cache/dnf`, `/var/cache/libdnf5` |
| openSUSE / SUSE | zypper | `/var/cache/zypp` |
| Alpine / postmarketOS / Chimera | apk | `/var/cache/apk` |
| Void | xbps | `/var/cache/xbps` |
| Gentoo / Funtoo | eclean or find | `/var/cache/distfiles`, `/var/cache/binpkgs` |
| NixOS | nix-store | Dead paths in `/nix/store`; generations and boot are never touched |
| Guix | guix | Dead paths in `/gnu/store` |
| Solus | eopkg | `/var/cache/eopkg` |
| Slackware | slackpkg | `/var/cache/packages` |
| Mageia / PCLinuxOS / ROSA / OpenMandriva | urpmi | `/var/cache/urpmi/rpms` |
| Termux | pkg or apt-get | `$PREFIX/var/cache/apt/archives` |
| FreeBSD / DragonFly / GhostBSD | pkg | `/var/cache/pkg` |
| NetBSD | pkgin | `/var/db/pkgin/cache` |
| OpenBSD | none | OpenBSD does not keep a persistent package cache |

Privileged actions run directly as root, or through `sudo` or `doas` when
available. Termux commands run as the user without root.

The remaining targets are available on supported systems when the relevant
tools or paths exist: journal, logs, caches, dev-caches, cargo, rustup-tmp,
builds, toolchains, flatpak, trash, browser, containers, and leftovers.

## TUI

```sh
fwclx tui
```

The list scans in the background, so the interface opens immediately.

| Input | Action |
|---|---|
| `j` / `k`, arrows, wheel | Move selection |
| Click a row | Select it |
| Double-click a row | Open the run confirmation |
| `Enter` / `c` | Confirm and run the selected cleanup |
| `y` | Run the cleanup live in the popup terminal |
| `/` | Filter targets; matches are highlighted |
| `r` | Rescan |
| `t` | Open the theme selector |
| `PgUp` / `PgDn`, wheel in popup | Scroll command output |
| `Ctrl+C` in popup | Interrupt the running command |
| `Enter` in popup | Close it when finished |
| `q` / `Esc` | Quit |

The selected row uses the theme primary color as a full-width bar with square
accent caps. Status tags appear inline with each row: `(root)` in the warning
color, `(safe)` in the success color, and `(opt-in)` in the accent color.

Cleanups run in a real PTY inside a centered popup over the list, not in a
separate terminal window. This allows `sudo` or `doas` prompts and colored
output to work normally. When the popup closes, the list rescans automatically.

## Themes

fwclx includes nine built-in themes:

`Catppuccin Mocha`, `Dracula`, `Everforest`, `Gruvbox`, `Light`, `Nord`,
`Plain dark`, `Rose Pine`, and `Warm reading`.

Press `t` inside the TUI, choose a theme with `j` / `k`, and press `Enter` to
apply it. The choice is saved to `~/.config/fwclx/state.toml` and restored on
the next launch. You can also set it from the CLI:

```sh
fwclx --set-theme nord
fwclx --set-theme default
```

## Shell completions and desktop entry

Run `fwclx setup` to install bash, zsh, and fish completions plus a desktop
entry for the TUI. Use `fwclx setup --dry-run` to preview the paths without
writing files, or `fwclx completions <shell>` to print a completion script to
stdout.

As root, setup writes under `/usr/share`. Otherwise it uses `XDG_DATA_HOME`
or `~/.local/share`. On Termux, completions go under `$PREFIX` and the desktop
entry is skipped.

## Development

fwclx is written in Rust. To build and install it from source:

```sh
cargo install --path .
fwclx setup
```

Or run it directly from the repository:

```sh
cargo run --release -- --help
```

Run the project checks with:

```sh
cargo xtask ci       # fmt check, clippy, tests, cargo deny, taplo
cargo xtask fmt      # format the code
cargo xtask clippy   # clippy with warnings denied
cargo xtask test     # run tests
cargo xtask typos    # spellcheck
```

CI also validates formatting, dependencies, TOML files, and spelling.

## Contributing

Contributions are welcome. Before making a large change or adding a new
target, open an issue to discuss it first.

- Follow the existing project structure and safety rules.
- Add tests for new cleanup behavior and update these docs when behavior changes.
- Run `cargo xtask ci` and `cargo xtask typos` before opening a pull request.
- Use the issue and pull request templates in `.github` and explain clearly what changed and why.

## License

fwclx is released under the MIT License. See [LICENSE](LICENSE) for the full text.
