# fwclx

Cross-distribution Linux cleanup CLI with a mouse-driven TUI and a built-in
popup terminal.

`fwclx` scans common garbage locations and reports how much space they use.
**Nothing is deleted unless you pass `--apply`** (or confirm inside the TUI),
and destructive targets ask for confirmation first.

## Targets

| id | What it cleans | Notes |
|---|---|---|
| `pkgcache` | Distro package cache or store garbage | Arch also runs `paccache -ruk0` and drops `download-*` |
| `journal` | systemd journal | Keeps the most recent 200 MiB |
| `logs` | Rotated `/var/log` files + coredumps | root |
| `caches` | yay, npm, bun, gradle, pip, playwright, thumbnails, mesa | fixed allow-list |
| `dev-caches` | tracker, nim, libdnf5, nix, wine, sccache, codex tmp, pnpm store | Ladybird excluded |
| `cargo` | `~/.cargo/registry/cache` + `src` | re-fetched on next build |
| `rustup-tmp` | `~/.rustup/tmp` + `downloads` | |
| `builds` | `target/` + `node_modules/` | skips fwclx's own build output |
| `toolchains` | unused rustup toolchains | keeps default + project-pinned |
| `flatpak` | unused runtimes | user + system |
| `trash` | user trash | freedesktop spec and `~/.Trash` |
| `root-caches` | `/root/.cargo`, `/root/.npm`, `/root/.cache` | root |
| `browser` | Helium, Firefox, Floorp, qutebrowser caches | opt-in; **Brave is never touched** |
| `containers` | distrobox/podman report | **report only** |
| `leftovers` | duplicate installs / leftovers | **report only** |

## Safety rules

- Never touches `/boot`, `/usr`, `/opt`, `/etc`, GRUB or the kernel.
- Never prunes podman/distrobox storage, which holds your distrobox boxes.
- `builds` only removes `target/` next to a `Cargo.toml` and `node_modules/`
  next to a `package.json`, and never the directory the running binary is in.
- `caches` / `dev-caches` only remove a fixed allow-list.
- `browser` never touches Brave.
- `toolchains` keeps the default toolchain and any toolchain pinned by a
  `rust-toolchain.toml` in the scanned project roots.
- `containers` and `leftovers` are report-only.

## Supported distros (package cache)

| Family | Package manager | Cache or store |
|---|---|---|
| Arch / Manjaro / EndeavourOS / CachyOS / Garuda / Artix / SteamOS | pacman (+ paccache) | `/var/cache/pacman/pkg` |
| Debian / Ubuntu / Mint / Pop!_OS / Kali / elementary / Zorin | apt | `/var/cache/apt/archives` |
| Fedora / RHEL / CentOS / Rocky / AlmaLinux / Amazon Linux / Nobara / Bazzite | dnf | `/var/cache/dnf`, `/var/cache/libdnf5` |
| openSUSE / SUSE | zypper | `/var/cache/zypp` |
| Alpine / postmarketOS / Chimera | apk | `/var/cache/apk` |
| Void | xbps | `/var/cache/xbps` |
| Gentoo / Funtoo | eclean or find | `/var/cache/distfiles`, `/var/cache/binpkgs` |
| NixOS | `nix-store --gc` | `/nix/store` dead paths only; generations and boot are never touched |
| Guix | `guix gc` | `/gnu/store` dead paths only |
| Solus | eopkg | `/var/cache/eopkg` |
| Slackware | slackpkg | `/var/cache/packages` |
| Mageia / PCLinuxOS / ROSA / OpenMandriva | urpmi | `/var/cache/urpmi/rpms` |
| Termux | `pkg clean` | `$PREFIX/var/cache/apt/archives` |
| FreeBSD / DragonFly / GhostBSD | pkg | `/var/cache/pkg` |
| NetBSD | pkgin | `/var/db/pkgin/cache` |
| OpenBSD | none | OpenBSD does not keep a persistent package cache |

Privileged actions run as root, or through `sudo` or `doas` when available.
Termux commands run directly as the user without root.

Every distro also gets journal (when systemd is present), logs, caches,
dev-caches, cargo, rustup-tmp, builds, toolchains, flatpak, trash, browser
(opt-in), and the read-only containers and leftovers reports.

## Usage

```sh
cargo run -- targets                 # list targets
cargo run -- scan                    # dry scan of all safe targets
cargo run -- scan builds --json      # scan one target as JSON
cargo run -- clean                   # dry run: show what would be removed
cargo run -- clean --apply           # actually delete (asks for confirmation)
cargo run -- clean caches builds -y --apply
cargo run -- tui                     # interactive browser
cargo run -- --set-theme dracula     # persist a theme for the TUI
cargo run -- --set-theme default     # reset to Catppuccin Mocha
```

Add extra project roots for build-artifact scanning:

```sh
cargo run -- scan builds --root ~/code --root ~/work
```

Default roots are `~/Documents/GitHub`, `~/Projects`, `~/src`, `~/dev`.

## TUI

```sh
fwclx tui
```

The list scans in the background, so the UI opens immediately.

| Input | Action |
|---|---|
| `j` / `k`, arrows, wheel | move selection |
| click a row | select it |
| double-click a row | open the run confirmation |
| `Enter` / `c` | confirm and run the selected cleanup |
| `y` | run it live in the popup terminal |
| `/` | filter; matches are highlighted |
| `r` | rescan |
| `t` | open the theme selector |
| `PgUp` / `PgDn`, wheel in popup | scroll command output |
| `Ctrl+C` in popup | interrupt the command |
| `Enter` in popup | close it when finished |
| `q` / `Esc` | quit |

## Themes

The TUI ships with all nine carch themes:

`Catppuccin Mocha`, `Dracula`, `Everforest`, `Gruvbox`, `Light`, `Nord`,
`Plain dark`, `Rose Pine`, and `Warm reading`.

Press `t`, choose a theme with `j`/`k`, and press `Enter` to apply it. The
choice is saved to `~/.config/fwclx/state.toml` and restored on the next
launch. You can also set it from the CLI:

```sh
fwclx --set-theme nord
fwclx --set-theme default
```

The selected row uses the theme primary color as a full-width bar with square
accent caps. Status tags sit inline with each row in parentheses: `(root)` in
the warning color, `(safe)` in the success color, and `(opt-in)` in the accent
color.

Cleanups run as `fwclx clean <id> --apply --yes` inside a real PTY shown in
a centered popup over the list (not a separate terminal window), rendered with
`tui-term`, so `sudo` or `doas` prompts and colored output work exactly as
they do in a normal terminal. When the popup closes, the list rescans
automatically.

## Development

```sh
cargo xtask ci       # fmt check, clippy, tests, cargo deny, taplo
cargo xtask fmt      # format the code
cargo xtask clippy   # clippy with warnings denied
cargo xtask test     # run tests
cargo xtask typos    # spellcheck
```

The repository includes carch-style tooling: `.cargo/config.toml`,
`rustfmt.toml`, `rust-toolchain.toml`, `deny.toml`, `taplo.toml`,
`typos.toml`, `.editorconfig`, `Cross.toml`, `xtask`, GitHub Actions
workflows, Dependabot, and issue and pull request templates.
