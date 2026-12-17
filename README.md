# fwclx

Cross-distribution cleanup CLI with a mouse-driven TUI and a built-in
popup terminal.

fwclx scans common locations where reclaimable space builds up and reports how
much each area uses. **Nothing is deleted unless you pass `--apply`** or confirm
inside the TUI, and destructive actions ask for confirmation first.

It is designed for Linux distributions and Termux. Cleanup paths are discovered
from the current user, installed tools, and detected distribution instead of
assuming a fixed setup.

> [!WARNING]
> fwclx is at a very early stage and has not been tested on every distribution.
> Take early releases with a pinch of salt, and open an issue if anything
> breaks or fails.

## Installation

Linux and Termux release binaries are published with SHA-256 checksums:

```sh
curl -fsSL https://raw.githubusercontent.com/harilvfs/fwclx/main/install.sh | sh
fwclx setup
```

Set `FWCLX_VERSION` to install a specific release tag, for example
`FWCLX_VERSION=v1.0.0`. The script installs to `/usr/local/bin` using `sudo` or
`doas`, falls back to `~/.local/bin` when neither is available, and uses
`$PREFIX/bin` on Termux.

On other systems, install with Cargo:

```sh
cargo install fwclx
```

The crate also supports cargo-binstall:

```sh
cargo binstall fwclx
```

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
fwclx setup                   # install shell completions, man page, and desktop entry
fwclx setup --dry-run         # preview setup paths
fwclx completions bash        # print completion script to stdout
fwclx update                  # update using the detected install method
fwclx uninstall               # remove installed fwclx files after confirmation
fwclx uninstall --dry-run     # preview what uninstall would remove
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
| `journal` | System systemd journal | Keeps the most recent 200 MiB |
| `user-journal` | User systemd journal | Keeps the most recent 200 MiB |
| `logs` | Rotated `/var/log` files, coredumps, and crash reports | Requires root |
| `user-logs` | Rotated logs and crash files under `XDG_STATE_HOME` | |
| `caches` | User cache entries under `XDG_CACHE_HOME` | Detected browser caches stay behind the opt-in `browser` target |
| `dev-caches` | Developer caches outside `XDG_CACHE_HOME` | Discovered from cache environment variables and hidden tool directories |
| `tool-caches` | Language toolchain caches outside `XDG_CACHE_HOME` | Opt-in; Go, Gradle, Maven, NuGet, Composer, Bazel, ccache, and sccache |
| `cargo` | Cargo registry cache and sources | Re-fetched on the next build |
| `rustup-tmp` | rustup temporary files and downloads | |
| `builds` | Rust `target/` and JavaScript `node_modules/` directories | Skips the directory containing the running binary |
| `test-caches` | Python, JavaScript, and coverage caches in project roots | Opt-in |
| `toolchains` | Unused rustup toolchains | Keeps the default and project-pinned toolchains |
| `flatpak` | Unused Flatpak runtimes | User and system installations |
| `flatpak-apps` | Flatpak app cache directories under `~/.var/app` | Opt-in; app data and config stay untouched |
| `snap` | Disabled Snap revisions and cached Snap packages | Detected when Snap is present |
| `trash` | User trash | Freedesktop trash, `~/.Trash`, and `.Trash-uid` on mounted drives |
| `tmp` | Current user's unused files in `/tmp` and `/var/tmp` | Older than 10 days; skips active files, sockets, and symlinks |
| `root-caches` | Root user's XDG cache directory | Requires root |
| `browser` | Installed browser caches detected from desktop entries | Opt-in; run it explicitly when needed |
| `containers` | Podman, Docker, containerd, and Distrobox reports | Report only |
| `leftovers` | Downloaded package, disk image, and installer files in Downloads | Report only |
| `ostree` | rpm-ostree repository metadata | Cleanup `-m` only; deployments, kernels, and boot are never touched |
| `custom` | Paths listed in `~/.config/fwclx/paths.toml` | Opt-in; protected paths are refused |

## Safety

- fwclx never touches `/boot`, `/usr`, `/opt`, `/etc`, GRUB, the kernel, `/var/lib` package databases, or system packages.
- It never prunes Podman, Docker, containerd, or Distrobox storage, so existing containers remain untouched.
- `builds` only removes `target/` next to a `Cargo.toml` and `node_modules/` next to a `package.json`, and never the directory the running binary lives in.
- `test-caches` only removes known test and build cache names under project roots and skips `vendor/`, `dist/`, virtual environments, and `node_modules/`.
- `caches` removes top-level entries under `XDG_CACHE_HOME` and skips browser caches.
- `dev-caches` only removes discovered hidden tool cache directories and directories declared by cache environment variables.
- `tool-caches` only removes language toolchain cache directories inside the current user's home.
- `flatpak-apps` only removes cache directories under `~/.var/app` and leaves application data and config alone.
- `snap` removes only disabled revisions and cached Snap package files.
- `tmp` only deletes current-user entries older than 10 days, skips active paths, symlinks, sockets, special files, and protected temp names, and requires a full stale-tree check for directories.
- `journal` and `user-journal` keep the most recent 200 MiB. `user-logs` only removes rotated logs and crash files under `XDG_STATE_HOME`.
- `ostree` only runs `rpm-ostree cleanup -m` and never prunes deployments, kernels, or boot entries.
- `browser` detects installed browsers from desktop entries and clears their caches only when selected.
- `toolchains` keeps the default toolchain and any toolchain pinned by a `rust-toolchain.toml` in the scanned project roots.
- `containers` and `leftovers` are report-only.
- `custom` never runs by default and refuses relative paths, symlinks, mount points, and protected system or credential paths.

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

Privileged actions run directly as root, or through `sudo` or `doas` when
available. Termux commands run as the user without root.

The remaining targets are available on supported systems when the relevant
tools or paths exist: journal, user-journal, logs, user-logs, caches,
dev-caches, tool-caches, cargo, rustup-tmp, builds, test-caches, toolchains,
flatpak, flatpak-apps, snap, trash, tmp, browser, containers, leftovers,
ostree, and custom.

Release binaries currently target Linux (musl) and Termux. Other systems can
build from source with Cargo.

## Custom paths

The opt-in `custom` target reads extra cleanup paths from
`~/.config/fwclx/paths.toml` (or `$XDG_CONFIG_HOME/fwclx/paths.toml`). On the
first run, fwclx creates this file with a commented dummy sample:

```toml
# dummy paths.toml created on first run
# uncomment and edit paths you no longer need
# paths must be absolute or use ~, $HOME, or ${HOME}
# paths = ["~/Downloads/example-old-archives", "/var/tmp/example-old-build"]
```

Uncomment and replace the example paths to configure cleanup. An existing file
is never overwritten.

Use `fwclx scan custom` to preview what would be removed and
`fwclx clean custom --apply` to delete it after confirmation. Paths must be
absolute or start with `~`, `$HOME`, or `${HOME}`. Relative paths, symlinks,
filesystem mount points, package databases, boot or kernel paths, container
storage, credential directories, `/var/log`, `/var/cache`, and other
protected system locations are refused.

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
| `t` | Open or close the theme selector |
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

## Shell completions, man page, and desktop entry

Run `fwclx setup` to install bash, zsh, and fish completions, the `fwclx(1)`
man page, and a desktop entry for the TUI. Use `fwclx setup --dry-run` to
preview the paths without writing files, or `fwclx completions <shell>` to print
a completion script to stdout.

As root, setup writes under `/usr/share`. Otherwise it uses `XDG_DATA_HOME`
or `~/.local/share`. On Termux, files go under `$PREFIX` and the desktop entry
is skipped. Once installed, view the manual with `man fwclx`.

## Updating

Run `fwclx update` to update an existing installation. It checks where the
running binary is installed and uses `cargo binstall` when cargo-binstall is
available, falls back to `cargo install`, and otherwise downloads the latest
Linux or Termux release directly over HTTPS, verifies its SHA-256 checksum, and
replaces the running binary using `sudo` or `doas` when needed.

## Uninstall

Run `fwclx uninstall` to remove the binary from `/usr/local/bin`, `~/.cargo/bin`,
`~/.local/bin`, or `$PREFIX/bin` on Termux, along with shell completions, the
man page, and the desktop entry. It also removes the fwclx config directory.

Use `fwclx uninstall --dry-run` to preview without deleting anything, `--yes`
to skip confirmation, or `--keep-config` to keep `~/.config/fwclx`. Removal from
system directories uses `sudo` or `doas` when available.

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
cargo xtask ci         # fmt check, clippy, tests, cargo deny, taplo
cargo xtask fmt        # format the code
cargo xtask clippy     # clippy with warnings denied
cargo xtask manpages   # generate man/fwclx.1 locally
cargo xtask test       # run tests
cargo xtask typos      # spellcheck
```

Generated man pages stay untracked in `man/`. The installed copy is written by
`fwclx setup`.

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
