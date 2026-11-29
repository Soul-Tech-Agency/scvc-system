#!/usr/bin/env bash
# Chooses which Vitest tests a push runs, comparing HEAD with BASE (the head SHA of the last
# successful run of frontend.yml on the branch, read by its dedupe job):
#   full     every file, 8 shards (no usable base, a called or dispatched run, or a change that can
#            reach any test: config, dependencies, src/test, src/lib or src/components (other than
#            their test files), a deleted or renamed file under src, a non-module file under src
#            such as CSS or SVG);
#   changed  `vitest related` on the changed module files plus every test that reads from disk;
#   none     nothing under frontend/src, frontend/public or frontend/next.config.* changed.
# Prints the changed files, the mode and the reason, and writes mode, base, reason and matrix to
# $GITHUB_OUTPUT when it is set.
# Usage: select-vitest.sh <base-sha-or-empty> [head, default HEAD]
#        select-vitest.sh --related-inputs <base-sha> [head]   (the files to pass to vitest related,
#        one per line, relative to frontend/)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

related_inputs=false
if [ "${1:-}" = --related-inputs ]; then
  related_inputs=true
  shift
fi
base="${1:-}"
head="${2:-HEAD}"
zero=0000000000000000000000000000000000000000
shards='{"shard":[1,2,3,4,5,6,7,8]}'
single='{"shard":[1]}'
module='\.(ts|tsx|js|jsx|mjs|cjs|mts|cts|json)$'

disk_tests() {
  git grep -l -E 'node:fs|readFileSync|readdirSync|from ["'"'"'](node:)?fs(/promises)?["'"'"']|import\.meta\.glob|\?raw["'"'"']|new URL\([^)]*import\.meta\.url' "$head" -- 'frontend/src/*.test.ts' 'frontend/src/*.test.tsx' | sed "s|^$head:||"
}

if [ "$related_inputs" = true ]; then
  {
    git -c core.quotePath=false diff --name-only --diff-filter=AM "$base" "$head" -- frontend/src 'frontend/next.config.*' \
      | grep -E "$module" || true
    disk_tests
  } | sort -u | sed 's|^frontend/||'
  exit 0
fi

emit() {
  local mode="$1" reason="$2" matrix="$3"
  echo "Vitest selection: $mode"
  echo "Reason: $reason"
  if [ -n "${GITHUB_OUTPUT:-}" ]; then
    {
      echo "mode=$mode"
      echo "base=$base"
      echo "reason=$reason"
      echo "matrix=$matrix"
    } >> "$GITHUB_OUTPUT"
  fi
  if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
    echo "Vitest selection: **$mode**. $reason" >> "$GITHUB_STEP_SUMMARY"
  fi
  exit 0
}

if [ -z "$base" ] || [ "$base" = "$zero" ]; then
  base=""
  emit full "no base to compare with (no earlier successful run of frontend.yml on this branch, a called run, or workflow_dispatch): the full suite runs" "$shards"
fi
if ! git cat-file -e "$base^{commit}" 2>/dev/null || ! git merge-base --is-ancestor "$base" "$head"; then
  missing="$base"
  base=""
  emit full "the base $missing is not an ancestor of this commit (force push or missing history): the full suite runs" "$shards"
fi

status="$(git -c core.quotePath=false diff --name-status -M "$base" "$head")"
changed="$(git -c core.quotePath=false diff --name-only "$base" "$head")"
echo "Files changed since $base:"
if [ -n "$status" ]; then printf '%s\n' "$status" | sed 's/^/  /'; else echo "  (none)"; fi

moved="$(printf '%s\n' "$status" | awk -F'\t' '$1 ~ /^[DR]/ { for (i = 2; i <= NF; i++) if ($i ~ /^frontend\/src\//) print $1 " " $i }')"
if [ -n "$moved" ]; then
  emit full "files under frontend/src were deleted or renamed (vitest related cannot follow them), so the full suite runs: $(printf '%s\n' "$moved" | tr '\n' ' ')" "$shards"
fi

full_rules='^(frontend/vitest\.config\.[cm]?[jt]s|frontend/tsconfig[^/]*\.json|frontend/package\.json|frontend/pnpm-lock\.yaml|frontend/pnpm-workspace\.yaml|frontend/src/test/.*|frontend/src/lib/.*|frontend/src/components/.*|\.github/workflows/frontend\.yml|\.github/scripts/select-vitest\.sh)$'
if triggers="$(printf '%s\n' "$changed" | grep -Ev '^frontend/src/(lib|components)/.*\.test\.[cm]?[jt]sx?$' | grep -E "$full_rules")"; then
  emit full "these changes can reach any test, so the full suite runs: $(printf '%s\n' "$triggers" | tr '\n' ' ')" "$shards"
fi

assets="$(printf '%s\n' "$changed" | grep '^frontend/src/' | grep -Ev "$module" || true)"
if [ -n "$assets" ]; then
  emit full "non-module files under frontend/src changed (the import graph does not follow them), so the full suite runs: $(printf '%s\n' "$assets" | tr '\n' ' ')" "$shards"
fi

if ! printf '%s\n' "$changed" | grep -qE '^frontend/(src/|public/|next\.config\.)'; then
  emit none "nothing under frontend/src, frontend/public or frontend/next.config.* changed since $base: no Vitest test is affected (the full suite runs nightly)" "$single"
fi

emit changed "the tests related to the module files changed since $base (vitest related) and every test that reads from disk ($(disk_tests | wc -l | tr -d ' ') files) run in one job; the full suite runs nightly" "$single"
