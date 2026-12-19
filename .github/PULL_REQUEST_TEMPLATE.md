### Description

<!-- Describe the change and why it is needed. -->

### Type of change

<!-- Add matching labels such as bug, enhancement, documentation, or refactor. -->

- [ ] Bug fix
- [ ] New feature
- [ ] New distro or package manager support
- [ ] TUI or theme improvement
- [ ] Documentation, tooling, or CI
- [ ] Refactor

### Checklist

- [ ] `cargo xtask ci` passes locally
- [ ] Tested on the affected distro(s), or explained why that was not possible
- [ ] Safety rules respected (no `/boot`, `/usr`, `/opt`, `/etc`, GRUB, kernel, system packages, podman/docker/containerd/distrobox storage)
- [ ] Shell scripts pass ShellCheck and shfmt when changed
- [ ] `sh site/build.sh` succeeds when site files change
- [ ] No em dashes added

### Screenshots

<!-- Add screenshots for TUI changes. -->

### Related issues

<!-- e.g. Fixes #123 -->
