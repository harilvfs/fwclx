#!/bin/sh
set -eu

ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
SITE="$ROOT/site"
OUT="$SITE/dist"

rm -rf "$OUT"
mkdir -p "$OUT/fonts"
XDG_CONFIG_HOME="$OUT/config" cargo run --quiet --locked -- targets --json > "$OUT/targets.json"
cp "$OUT/targets.json" "$SITE/targets.json"
cp "$SITE/index.html" "$SITE/styles.css" "$SITE/app.js" "$SITE/icon.svg" "$SITE/icon.png" "$OUT/"
cp "$SITE/fonts/inter-regular.ttf" "$SITE/fonts/inter-medium.ttf" "$SITE/fonts/inter-bold.ttf" "$SITE/fonts/OFL.txt" "$OUT/fonts/"
cp "$ROOT/install.sh" "$OUT/install"
cp "$ROOT/install.sh" "$OUT/install.sh"
cp "$ROOT/scripts/try.sh" "$OUT/try"
cp "$ROOT/scripts/try.sh" "$OUT/try.sh"
printf 'Static site ready in %s\n' "$OUT"
