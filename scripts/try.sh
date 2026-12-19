#!/bin/sh
set -eu

REPO="harilvfs/fwclx"
BINARY="fwclx"

if [ -n "${TERMUX_VERSION:-}" ] || [ -d /data/data/com.termux ]; then
    IS_TERMUX=true
else
    IS_TERMUX=false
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

command -v curl > /dev/null 2>&1 || {
    echo "error: curl is required to try fwclx" >&2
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

tmp=$(mktemp -d "${TMPDIR:-/tmp}/fwclx-try.XXXXXX") || {
    echo "error: could not create a temporary directory" >&2
    exit 1
}
cleanup() {
    rm -rf "$tmp"
}
trap cleanup 0
trap 'exit 1' 1 2 15

asset="$BINARY-$TARGET"
base="https://github.com/$REPO/releases/download/$VERSION"
curl -fsSL --retry 3 --retry-delay 2 "$base/$asset" -o "$tmp/$asset"
curl -fsSL --retry 3 --retry-delay 2 "$base/$asset.sha256" -o "$tmp/$asset.sha256"
(cd "$tmp" && sha256sum -c "$asset.sha256")
chmod 755 "$tmp/$asset"

if [ "$#" -eq 0 ]; then
    set -- tui
fi

echo "Running $BINARY $VERSION ($TARGET) from a temporary directory."
echo "Nothing is installed and temporary files are removed when it exits."
if (: < /dev/tty) 2> /dev/null; then
    "$tmp/$asset" "$@" < /dev/tty
else
    "$tmp/$asset" "$@"
fi
