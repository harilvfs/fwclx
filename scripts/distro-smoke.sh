#!/bin/sh
set -eu

BINARY=${FWCLX_BIN:-fwclx}
TMP=$(mktemp -d "${TMPDIR:-/tmp}/fwclx-distro-smoke.XXXXXX")
trap 'rm -rf "$TMP"' EXIT HUP INT TERM

"$BINARY" doctor --json > "$TMP/doctor.json"
"$BINARY" targets --json > "$TMP/targets.json"
"$BINARY" scan pkgcache --json > "$TMP/scan.json"
"$BINARY" clean pkgcache --json --no-history > "$TMP/clean.json"

python3 - "$TMP" << 'PY'
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
doctor = json.loads((root / "doctor.json").read_text())
targets = json.loads((root / "targets.json").read_text())
scan = json.loads((root / "scan.json").read_text())
clean = json.loads((root / "clean.json").read_text())

assert doctor.get("distro", {}).get("id"), "doctor output has no distro id"
assert any(row.get("id") == "pkgcache" for row in targets), "pkgcache target is missing"
assert any(row.get("id") == "pkgcache" for row in scan), "pkgcache scan is missing"
assert clean.get("dry_run") is True, "clean preview did not remain a dry run"
assert any(row.get("id") == "pkgcache" for row in clean.get("targets", [])), "pkgcache preview is missing"
print(f"fwclx distro smoke check passed: {doctor['distro']['pretty']} ({doctor['distro']['id']})")
PY
