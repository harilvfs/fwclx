<p align="center">
  <img src="docs/icon.png" alt="fwclx app icon" width="120">
</p>

<p align="center">
  <a href="https://github.com/harilvfs/fwclx"><img src="https://img.shields.io/badge/Built%20with-Rust%20%2B%20Ratatui-89B4FA?style=flat&labelColor=1B2440&logo=rust&logoColor=white" alt="Built with Rust and Ratatui"></a>
  <a href="https://github.com/harilvfs/fwclx/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/harilvfs/fwclx/ci.yml?branch=main&style=flat&label=CI&color=ADD8BE&labelColor=1B2440&logo=githubactions&logoColor=white" alt="CI status"></a>
  <a href="https://crates.io/crates/fwclx"><img src="https://img.shields.io/crates/v/fwclx?style=flat&label=crates.io&color=CBA6F7&labelColor=1B2440&logo=rust&logoColor=white" alt="crates.io"></a>
  <a href="https://github.com/harilvfs/fwclx/blob/main/LICENSE"><img src="https://img.shields.io/github/license/harilvfs/fwclx?style=flat&color=FAB387&labelColor=1B2440&logo=opensourceinitiative&logoColor=white" alt="MIT license"></a>
  <a href="https://github.com/harilvfs/fwclx/releases/latest"><img src="https://img.shields.io/github/v/release/harilvfs/fwclx?style=flat&label=latest%20release&color=F38BA8&labelColor=1B2440&logo=github&logoColor=white" alt="Latest release"></a>
</p>

# fwclx

Cross-distribution cleanup CLI with a keyboard-first TUI, mouse support, and a
built-in popup terminal for Linux distributions and Termux.

fwclx scans package caches, build artifacts, logs, app and game caches, and
developer caches, then reports every target and its reclaimable size. Nothing is
deleted unless you pass `--apply` or confirm inside the TUI. Opt-in and risky
targets print a warning before running, and destructive actions ask for
confirmation first.

Website and complete documentation:
[harilvfs.github.io/fwclx](https://harilvfs.github.io/fwclx/)

<p align="center">
  <img src="https://raw.githubusercontent.com/harilvfs/fwclx/refs/heads/main/.github/preview.gif" alt="fwclx TUI preview">
</p>

> Preview by: [vhs](https://github.com/charmbracelet/vhs)

> [!WARNING]
> fwclx is at a very early stage and has not been tested on every distribution.
> Take early releases with a pinch of salt, and open an issue if anything
> breaks or fails.

## Install

```sh
curl -fsSL https://harilvfs.github.io/fwclx/install | sh
fwclx setup
```

Try the TUI from a temporary directory without installing anything:

```sh
curl -fsSL https://harilvfs.github.io/fwclx/try | sh -s -- tui
```

The try script removes its temporary files when fwclx exits.

## Quick start

```sh
fwclx doctor
fwclx scan
fwclx clean
fwclx tui
fwclx history
fwclx check-update
```

Useful variations:

```sh
fwclx scan --json
fwclx scan builds --older-than 14d --keep 2 --exclude '~/Projects/keep'
fwclx clean custom --apply --yes --trash
fwclx targets --category build --json
fwclx tui --ascii --no-mouse
fwclx config --check
fwclx setup --timer --timer-schedule daily
```

## Filters, output, and diagnostics

`scan`, `clean`, and `tui` accept `--root`, `--exclude`, `--older-than` (for
example `6h`, `14d`, or `4w`), `--keep N`, `--category`, and `--trash`. Use
`--category` on `targets` to focus listings. `--json` is available
on `targets`, `scan`, `clean`, `doctor`/`info`, and `history`. Global `--quiet`
suppresses non-essential output, `--verbose` adds context such as distro and
config paths, and `--color auto|always|never` controls color while honoring
`NO_COLOR`. `fwclx doctor` (alias `info`) reports distro, privilege tool, XDG
paths, config state, available tools, and target status.

## Configuration and custom paths

fwclx keeps persistent settings in `$XDG_CONFIG_HOME/fwclx/config.toml`
(usually `~/.config/fwclx/config.toml`). It supports:

```toml
exclude = ["~/.cache/keep-me"]
roots = ["~/Projects", "~/src"]
disabled_targets = ["game-caches"]
trash = false
```

Custom cleanup paths stay in `$XDG_CONFIG_HOME/fwclx/paths.toml`. Set `trash =
true` or list `trash_paths = ["~/Downloads/old.iso"]` to move eligible custom
paths to the XDG trash instead of deleting them. `fwclx config --check` validates
both files and reports why any custom path was ignored. `fwclx config --edit`
opens `config.toml` in `$EDITOR`.

## TUI keys

| Key | Action |
|---|---|
| `j`/`k`, arrows | move selection |
| `PgUp`/`PgDn`, `g`/`G`, Home/End | jump ten rows or to top/bottom |
| `Enter` or `c` | confirm current target, or selected targets in multi-select mode |
| `m` | toggle multi-select mode; it is off by default |
| `Space` | toggle the current target while multi-select is on |
| `A`, `x`/`X` | select all visible safe defaults, or clear selection |
| `Esc` | clear the active filter, exit multi-select mode, or quit |
| `q` | exit multi-select mode; otherwise quit |
| `y`, `p`, `n` | in confirmation: apply, open full dry-run popup, or cancel |
| `j`/`k`, `PgUp`/`PgDn`, Home/End, wheel | in confirmation: scroll details; `y`, `p`, `n` stay pinned |
| `/` | filter by id, name, description, category, or tag |
| `s`, `C` | cycle sort order or category filter |
| `o`, `R` | show or hide opt-in or root-required targets |
| `r`, `t`, `?` | rescan, choose theme, or open scrollable help |
| `j`/`k`, `PgUp`/`PgDn`, Home/End | in help: scroll or jump; `q`, `Esc`, or `?` closes |
| `click`/wheel, double-click | select or scroll; double-click runs outside multi-select |

Scrollbars appear only when content overflows: the target list, confirmation
details, popup terminal, theme selector, and help overlay use the same up/down
arrow bar with a proportional thumb that tracks the current scroll position.

Cleanup runs are appended to `$XDG_STATE_HOME/fwclx/history.jsonl` (usually
`~/.local/state/fwclx/history.jsonl`) and shown by `fwclx history [--json]
[--limit N]`. Dry-run and apply runs are recorded; TUI confirmation previews
are not.

`fwclx setup --timer` installs and enables `fwclx-clean.service` and
`fwclx-clean.timer` under the systemd user directory. The timer runs `fwclx
clean --apply --yes` for safe default targets using the provided OnCalendar
schedule (default `daily`). It is unavailable on Termux and `fwclx uninstall`
disables and removes the units.

The [website](https://harilvfs.github.io/fwclx/) covers the
[install options](https://harilvfs.github.io/fwclx/#install),
[command reference and TUI keys](https://harilvfs.github.io/fwclx/#usage),
[configuration and custom paths](https://harilvfs.github.io/fwclx/#custom),
[safety rules](https://harilvfs.github.io/fwclx/#safety),
[targets](https://harilvfs.github.io/fwclx/#targets),
[distributions](https://harilvfs.github.io/fwclx/#distros),
[themes](https://harilvfs.github.io/fwclx/#themes),
[updating and uninstall](https://harilvfs.github.io/fwclx/#upkeep), and
[development](https://harilvfs.github.io/fwclx/#development).

## Supported distributions

| Family | Package manager | Cache or store |
|---|---|---|
| Arch / Manjaro / EndeavourOS / CachyOS / Garuda / Artix / SteamOS | pacman and paccache | `/var/cache/pacman/pkg` |
| Debian / Ubuntu / Mint / Pop!_OS / Kali / elementary / Zorin | apt | `/var/cache/apt/archives` |
| Fedora / RHEL / CentOS / Rocky / AlmaLinux / Amazon Linux / Nobara / Bazzite | dnf | `/var/cache/dnf`, `/var/cache/libdnf5` |
| openSUSE / SUSE | zypper | `/var/cache/zypp` |
| Alpine / postmarketOS / Chimera **(not tested, assumed setup)** | apk | `/var/cache/apk` |
| Void **(not tested, assumed setup)** | xbps | `/var/cache/xbps` |
| Gentoo / Funtoo **(not tested, assumed setup)** | eclean or find | `/var/cache/distfiles`, `/var/cache/binpkgs` |
| NixOS **(not tested, assumed setup)** | nix-store | Dead paths in `/nix/store`; generations and boot are never touched |
| Guix **(not tested, assumed setup)** | guix | Dead paths in `/gnu/store` |
| Solus **(not tested, assumed setup)** | eopkg | `/var/cache/eopkg` |
| Slackware **(not tested, assumed setup)** | slackpkg | `/var/cache/packages` |
| Mageia / PCLinuxOS / ROSA / OpenMandriva **(not tested, assumed setup)** | urpmi | `/var/cache/urpmi/rpms` |
| Termux | pkg or apt-get | `$PREFIX/var/cache/apt/archives` |

## License

fwclx is released under the MIT License. See [LICENSE](LICENSE) for the full text.

Made with ❤️ in Rust for Linux 🐧
