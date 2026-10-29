#!/usr/bin/env bash
set -euo pipefail

: "${NSIS_COPY_BUNDLER_VERSION:?}" "${NSIS_COPY_BUNDLER_SHA256:?}" "${TAURI_CLI_VERSION:?}"
: "${RUNNER_TEMP:?}" "${GITHUB_WORKSPACE:?}" "${WORKSPACE_DIR:?}"
py="${PYTHON:-python}"
ours="$GITHUB_WORKSPACE/$WORKSPACE_DIR/app/src-tauri/windows/PortugueseBR.nsh"

pinned="$(curl -fsS -A scvc-ci "https://crates.io/api/v1/crates/tauri-cli/$TAURI_CLI_VERSION/dependencies" \
  | "$py" -c 'import json,sys; print(next(d["req"] for d in json.load(sys.stdin)["dependencies"] if d["crate_id"] == "tauri-bundler"))')"
if [ "$pinned" != "=$NSIS_COPY_BUNDLER_VERSION" ]; then
  echo "::error::tauri-cli $TAURI_CLI_VERSION requires tauri-bundler $pinned, but windows/PortugueseBR.nsh is a copy of $NSIS_COPY_BUNDLER_VERSION. Refresh the copy from that bundler and update NSIS_COPY_BUNDLER_VERSION and NSIS_COPY_BUNDLER_SHA256."
  exit 1
fi

work="$RUNNER_TEMP/tauri-bundler-ref"
rm -rf "$work"
mkdir -p "$work"
cd "$work"
curl -fsSL "https://static.crates.io/crates/tauri-bundler/tauri-bundler-$NSIS_COPY_BUNDLER_VERSION.crate" -o bundler.crate
echo "$NSIS_COPY_BUNDLER_SHA256  bundler.crate" | sha256sum -c -
tar xzf bundler.crate

"$py" - "tauri-bundler-$NSIS_COPY_BUNDLER_VERSION/src/bundle/windows/nsis/languages/PortugueseBR.nsh" "$ours" <<'PY'
import sys

CHANGED = 27

def lines(path):
    return open(path, encoding="utf-8-sig").read().splitlines()

upstream, ours = lines(sys.argv[1]), lines(sys.argv[2])
if len(upstream) != len(ours):
    sys.exit(f"Line count differs: bundler {len(upstream)}, copy {len(ours)}.")
if not ours[CHANGED - 1].startswith("LangString deleteAppData "):
    sys.exit(f"Line {CHANGED} of the copy is not the deleteAppData string.")
bad = [n + 1 for n, (a, b) in enumerate(zip(upstream, ours)) if a != b and n + 1 != CHANGED]
if bad:
    sys.exit("The copy differs from the bundler's file at lines: " + ", ".join(map(str, bad)))
print(f"PortugueseBR.nsh matches tauri-bundler (only line {CHANGED} differs).")
PY
