<p align="center">
  <img src="docs/icon.png" alt="fwclx app icon" width="120">
</p>

<p align="center">
  <a href="https://github.com/harilvfs/fwclx"><img src="https://img.shields.io/badge/Built%20with-Rust%20%2B%20Ratatui-89B4FA?style=flat&labelColor=1B2440&logo=rust&logoColor=white" alt="Built with Rust and Ratatui"></a>
  <a href="https://github.com/harilvfs/fwclx/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/harilvfs/fwclx/ci.yml?branch=main&style=flat&label=CI&color=ADD8BE&labelColor=1B2440&logo=githubactions&logoColor=white" alt="CI status"></a>
  <a href="https://github.com/harilvfs/fwclx/blob/main/LICENSE"><img src="https://img.shields.io/github/license/harilvfs/fwclx?style=flat&color=FAB387&labelColor=1B2440&logo=opensourceinitiative&logoColor=white" alt="MIT license"></a>
  <a href="https://github.com/harilvfs/fwclx/releases/latest"><img src="https://img.shields.io/github/v/release/harilvfs/fwclx?style=flat&label=latest%20release&color=F38BA8&labelColor=1B2440&logo=github&logoColor=white" alt="Latest release"></a>
</p>

# fwclx

Cross-distribution cleanup CLI with a mouse-driven TUI and a built-in popup
terminal for Linux distributions and Termux.

fwclx scans package caches, build artifacts, logs, and developer caches, then
reports every target and its reclaimable size. **Nothing is deleted unless you
pass `--apply`** or confirm inside the TUI, and destructive actions ask for
confirmation first.

Cleanup paths are discovered from the current user, installed tools, and the
detected distribution instead of assuming a fixed setup.

Website and full target reference: [harilvfs.github.io/fwclx](https://harilvfs.github.io/fwclx/)

> [!WARNING]
> fwclx is at a very early stage and has not been tested on every distribution.
> Take early releases with a pinch of salt, and open an issue if anything
> breaks or fails.

## Installation

Linux and Termux release binaries are published with SHA-256 checksums:

```sh
curl -fsSL https://harilvfs.github.io/fwclx/install | sh
fwclx setup
```

Set `FWCLX_VERSION` to install a specific release tag, for example
`FWCLX_VERSION=v1.0.0`. The script verifies the checksum, installs to
`/usr/local/bin` using `sudo` or `doas`, falls back to `~/.local/bin`, and uses
`$PREFIX/bin` on Termux.

Prebuilt binaries are also available through cargo-binstall, and the crate can
be compiled from source anywhere a Rust toolchain is available:

```sh
cargo binstall fwclx
cargo install fwclx
```

Release binaries currently target Linux x86_64 and aarch64 musl, plus Termux
aarch64 and armv7. On other systems, build from source with Cargo.

## Usage

```sh
fwclx scan                    # dry scan of all safe targets
fwclx scan builds --json      # scan one target as JSON
fwclx scan builds --root ~/code
fwclx clean                   # dry run: show what would be removed
fwclx clean --apply           # delete after confirmation
fwclx clean caches builds -y --apply
fwclx tui                     # interactive target browser
fwclx targets                 # list available targets
fwclx --set-theme nord        # save a default TUI theme
fwclx --set-theme default     # reset to Catppuccin Mocha
fwclx setup                   # completions, man page, and desktop entry
fwclx setup --dry-run
fwclx completions bash
fwclx update                  # update using the detected install method
fwclx uninstall
fwclx uninstall --dry-run
```

Add extra project roots when scanning for build artifacts:

```sh
fwclx scan builds --root ~/code --root ~/work
```

Default project roots are the current directory plus common existing project
folders such as `~/Projects`, `~/src`, `~/dev`, `~/code`, and `~/repos`.
`fwclx clean` stays a dry run until you pass `--apply`.

## TUI

```sh
fwclx tui
```

The list scans in the background, so the interface opens immediately. Cleanups
run in a real PTY inside a centered popup over the list, so `sudo` or `doas`
prompts and colored output work normally. The selected row uses the theme
primary color as a full-width bar with square accent caps, and status tags
appear inline: `(root)` in the warning color, `(safe)` in the success color,
and `(opt-in)` in the accent color.

| Input | Action |
|---|---|
| `j` / `k`, arrows, wheel | Move selection |
| Click / double-click row | Select it / open run confirmation |
| `Enter` / `c` | Confirm and run the selected cleanup |
| `y` | Run the cleanup live in the popup terminal |
| `/` | Filter targets with highlighted matches |
| `r` | Rescan |
| `t` | Open or close the theme selector |
| `PgUp` / `PgDn`, wheel in popup | Scroll command output |
| `Ctrl+C` in popup | Interrupt the running command |
| `Enter` in popup | Close it when finished |
| `q` / `Esc` | Quit |

Themes: `Catppuccin Mocha`, `Dracula`, `Everforest`, `Gruvbox`, `Light`, `Nord`,
`Plain dark`, `Rose Pine`, and `Warm reading`. The choice is saved to
`~/.config/fwclx/state.toml`.

## Custom paths

The opt-in `custom` target reads extra cleanup paths from
`~/.config/fwclx/paths.toml` (or `$XDG_CONFIG_HOME/fwclx/paths.toml`). On first
run fwclx creates a commented sample and never overwrites an existing file.
Uncomment and edit paths, then preview with `fwclx scan custom` or remove with
`fwclx clean custom --apply`.

Paths must be absolute or start with `~`, `$HOME`, or `${HOME}`. Relative paths,
symlinks, mount points, credential directories, `/var/log`, `/var/cache`,
package databases, boot or kernel paths, container storage, and other protected
locations are refused.

## Safety

- fwclx never touches `/boot`, `/usr`, `/opt`, `/etc`, GRUB, the kernel, `/var/lib` package databases, or system packages.
- Podman, Docker, containerd, and Distrobox are report only; container storage is never pruned.
- `ostree` only runs `rpm-ostree cleanup -m`; deployments, kernels, and boot entries are never touched.
- `flatpak-apps` only removes cache directories under `~/.var/app`, leaving app data and config alone.
- `browser`, `tool-caches`, `test-caches`, `containers`, `leftovers`, and `custom` are opt-in; `containers` and `leftovers` are report only.
- `builds` only removes `target/` next to a `Cargo.toml` and `node_modules/` next to a `package.json`, and skips the directory containing the running binary.
- `journal` and `user-journal` keep the most recent 200 MiB. `tmp` only removes current-user files older than 10 days.

Privileged actions run directly as root, or through `sudo` or `doas` when
available. Termux commands run as the user without root.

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
| FreeBSD / DragonFly / GhostBSD (not tested) | pkg | `/var/cache/pkg` |
| NetBSD (not tested) | pkgin | `/var/db/pkgin/cache` |
| OpenBSD (not tested) | none | OpenBSD does not keep a persistent package cache |

## Updating and uninstall

`fwclx update` checks for `cargo-binstall` and `cargo`, uses them when available,
and otherwise downloads the latest Linux or Termux release directly over HTTPS,
verifies its SHA-256 checksum, and replaces the running binary using `sudo` or
`doas` when needed.

`fwclx uninstall` removes the binary from `/usr/local/bin`, `~/.cargo/bin`,
`~/.local/bin`, or `$PREFIX/bin` on Termux, along with shell completions, the
man page, the desktop entry, and the fwclx config directory. Use `--dry-run` to
preview, `--yes` to skip confirmation, or `--keep-config` to keep the config.

## Development

fwclx is written in Rust. Generated man pages stay untracked in `man/`; the
installed copy is written by `fwclx setup`.

```sh
cargo build --release
cargo xtask ci         # fmt check, clippy, tests, cargo deny, taplo
cargo xtask fmt        # format the code
cargo xtask clippy     # clippy with warnings denied
cargo xtask manpages   # generate man/fwclx.1 locally
cargo xtask test       # run tests
cargo xtask typos      # spellcheck
```

## Contributing

Contributions are welcome. Before making a large change or adding a new
target, open an issue to discuss it first. Add tests for new cleanup behavior,
update these docs when behavior changes, and run `cargo xtask ci` and
`cargo xtask typos` before opening a pull request.

## License

fwclx is released under the MIT License. See [LICENSE](LICENSE) for the full text.
