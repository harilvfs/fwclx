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

Cross-distribution cleanup CLI with a mouse-driven TUI and a built-in popup
terminal for Linux distributions and Termux.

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
fwclx scan
fwclx clean
fwclx tui
fwclx check-update
```

The [website](https://harilvfs.github.io/fwclx/) covers the
[install options](https://harilvfs.github.io/fwclx/#install),
[command reference and TUI keys](https://harilvfs.github.io/fwclx/#usage),
[custom paths](https://harilvfs.github.io/fwclx/#custom),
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
