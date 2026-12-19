#!/bin/sh
set -eu

REPO="harilvfs/fwclx"
BINARY="fwclx"

if [ -n "${TERMUX_VERSION:-}" ] || [ -d /data/data/com.termux ]; then
    IS_TERMUX=true
else
    IS_TERMUX=false
fi

if [ "$IS_TERMUX" = "true" ] && [ -z "${PREFIX:-}" ]; then
    PREFIX="/data/data/com.termux/files/usr"
fi

detect_target() {
    arch=$(uname -m)
    os=$(uname -s)
    if [ "$IS_TERMUX" = "true" ]; then
        case "$arch" in
            aarch64 | arm64) echo "aarch64-linux-android" ;;
            armv7* | armv8l | arm) echo "armv7-linux-androideabi" ;;
            *)
                echo "error: unsupported architecture: $arch" >&2
                exit 1
                ;;
        esac
        return
    fi
    case "$os" in
        Linux) ;;
        *)
            echo "error: unsupported OS: $os" >&2
            exit 1
            ;;
    esac
    case "$arch" in
        x86_64 | amd64) echo "x86_64-unknown-linux-musl" ;;
        aarch64 | arm64) echo "aarch64-unknown-linux-musl" ;;
        *)
            echo "error: unsupported architecture: $arch" >&2
            exit 1
            ;;
    esac
}

latest_version() {
    response=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest") || return 1
    tag=$(printf '%s\n' "$response" | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1)
    case "$tag" in
        v[0-9]*) printf '%s\n' "$tag" ;;
        *) return 1 ;;
    esac
}

run_root() {
    if [ "$(id -u)" = "0" ]; then
        "$@"
    elif command -v sudo > /dev/null 2>&1; then
        sudo "$@"
    elif command -v doas > /dev/null 2>&1; then
        doas "$@"
    else
        return 1
    fi
}

command -v curl > /dev/null 2>&1 || {
    echo "error: curl is required to download fwclx" >&2
    exit 1
}

TARGET=$(detect_target)
VERSION="${FWCLX_VERSION:-latest}"

if [ "$VERSION" = "latest" ]; then
    VERSION=$(latest_version) || {
        echo "error: could not determine the latest release version" >&2
        exit 1
    }
fi

case "$VERSION" in
    v[0-9]*) ;;
    [0-9]*) VERSION="v$VERSION" ;;
    *)
        echo "error: invalid release version: $VERSION" >&2
        exit 1
        ;;
esac

echo "Installing $BINARY $VERSION ($TARGET)"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' 0 1 2 15

asset="$BINARY-$TARGET"
base="https://github.com/$REPO/releases/download/$VERSION"
curl -fsSL --retry 3 --retry-delay 2 "$base/$asset" -o "$tmp/$asset"
curl -fsSL --retry 3 --retry-delay 2 "$base/$asset.sha256" -o "$tmp/$asset.sha256"

(cd "$tmp" && sha256sum -c "$asset.sha256")
chmod 755 "$tmp/$asset"

if [ "$IS_TERMUX" = "true" ]; then
    install -Dm755 "$tmp/$asset" "$PREFIX/bin/$BINARY"
elif run_root mkdir -p /usr/local/bin &&
    run_root install -m755 "$tmp/$asset" "/usr/local/bin/$BINARY"; then
    :
else
    mkdir -p "$HOME/.local/bin"
    install -m755 "$tmp/$asset" "$HOME/.local/bin/$BINARY"
    echo "installed to $HOME/.local/bin; make sure it is on your PATH"
fi

echo "$BINARY $VERSION installed successfully"
echo "Run '$BINARY setup' to install shell completions, the man page, and the desktop entry."
