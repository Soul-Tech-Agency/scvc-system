#!/usr/bin/env bash
# Chooses which backend crates a push tests, comparing HEAD with BASE (the head SHA of the last
# successful run of backend.yml on the branch, read by its dedupe job; empty for a called or
# dispatched run): "full" (cargo test --workspace), "crates" (the crates with files changed since
# BASE plus every workspace crate that depends on them, directly or not) or
# "none" (nothing that cargo test reads changed). Prints the choice, the reason and the crates, and
# writes mode, reason and packages (cargo -p arguments) to $GITHUB_OUTPUT when it is set.
# Needs cargo on PATH; runs from the repository root. Usage: select-crates.sh <base-sha-or-empty> [head, default HEAD]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

base="${1:-}"
head="${2:-HEAD}"
zero=0000000000000000000000000000000000000000

emit() {
  local mode="$1" reason="$2" packages="${3:-}"
  echo "Backend test selection: $mode"
  echo "Reason: $reason"
  [ -n "$packages" ] && echo "Crates: $packages"
  if [ -n "${GITHUB_OUTPUT:-}" ]; then
    {
      echo "mode=$mode"
      echo "reason=$reason"
      echo "packages=$(for p in $packages; do printf -- '-p %s ' "$p"; done)"
    } >> "$GITHUB_OUTPUT"
  fi
  if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
    echo "Backend test selection: **$mode**. $reason${packages:+ Crates: \`$packages\`.}" >> "$GITHUB_STEP_SUMMARY"
  fi
  exit 0
}

if [ -z "$base" ] || [ "$base" = "$zero" ]; then
  emit full "no base to compare with (no earlier successful run of backend.yml on this branch, a called run, or workflow_dispatch): the whole workspace is tested"
fi
if ! git cat-file -e "$base^{commit}" 2>/dev/null || ! git merge-base --is-ancestor "$base" "$head"; then
  emit full "the base $base is not an ancestor of this commit (force push or missing history): the whole workspace is tested"
fi

changed="$(git -c core.quotePath=false diff --name-only "$base" "$head")"
echo "Files changed since $base:"
if [ -n "$changed" ]; then printf '%s\n' "$changed" | sed 's/^/  /'; else echo "  (none)"; fi

backend="$(printf '%s\n' "$changed" | grep '^backend/' || true)"
workflow="$(printf '%s\n' "$changed" | grep -E '^\.github/(workflows/backend\.yml|scripts/(select-crates|start-postgres)\.sh)$' || true)"
if [ -n "$workflow" ]; then
  emit full "the backend workflow or its scripts changed, so the whole workspace is tested: $(echo "$workflow" | tr '\n' ' ')"
fi

ignored='^backend/(docs/.*|[^/]*\.md|Dockerfile|\.dockerignore|deny\.toml)$'
relevant="$(printf '%s\n' "$backend" | grep -Ev "$ignored" | grep -v '^$' || true)"
if [ -z "$relevant" ]; then
  emit none "no file that cargo test reads changed under backend/ since $base (the whole workspace is tested nightly)"
fi

full_hits="$(printf '%s\n' "$relevant" | grep -Ev '^backend/(crates/[^/]+|mcp)/' | grep -Ev '^backend/openapi\.json$' || true)"
kernel_hits="$(printf '%s\n' "$relevant" | grep -E '^backend/(crates/shared_kernel|app)/' || true)"
if [ -n "$full_hits$kernel_hits" ]; then
  emit full "these changes reach every crate (Cargo.toml, Cargo.lock, shared_kernel, app, or a workspace file), so the whole workspace is tested: $(printf '%s\n%s\n' "$full_hits" "$kernel_hits" | grep -v '^$' | sort -u | tr '\n' ' ')"
fi

metadata="$(cd backend && cargo metadata --no-deps --format-version 1 --locked)"
root="$(printf '%s' "$metadata" | jq -r '.workspace_root')"

seeds=""
for dir in $(printf '%s\n' "$relevant" | grep -Eo '^backend/(crates/[^/]+|mcp)' | sort -u); do
  manifest="$root/${dir#backend/}/Cargo.toml"
  name="$(printf '%s' "$metadata" | jq -r --arg m "$manifest" '.packages[] | select(.manifest_path == $m) | .name')"
  if [ -z "$name" ]; then
    emit full "$dir is not a workspace crate, so the whole workspace is tested"
  fi
  seeds="$seeds $name"
done
if printf '%s\n' "$relevant" | grep -q '^backend/openapi\.json$'; then
  seeds="$seeds app"
fi

selected="$(printf '%s' "$metadata" | jq -r --arg seeds "$seeds" '
  [.packages[] | {name, deps: [.dependencies[] | select(.path != null) | .name]}] as $pkgs
  | def grow($set):
      ($set + [$pkgs[] | select(any(.deps[]; . as $d | $set | index($d))) | .name] | unique) as $next
      | if ($next | length) == ($set | length) then $set else grow($next) end;
    grow($seeds | split(" ") | map(select(. != "")) | unique)
  | join(" ")')"

emit crates "only the crates changed since $base ($(echo $seeds | tr ' ' '\n' | sort -u | tr '\n' ' ' | sed 's/ $//')) and the workspace crates that depend on them are tested; the whole workspace is tested nightly" "$selected"
