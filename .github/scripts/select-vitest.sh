#!/usr/bin/env bash
# Chooses which Vitest tests a push runs: "full" (every file, 8 shards), "changed" (the test files
# related to the files changed since BASE, through `vitest run --changed BASE`) or "none" (nothing
# under frontend/src changed). Prints the choice and the reason, and writes mode, base, reason and
# matrix to $GITHUB_OUTPUT when it is set. Usage: select-vitest.sh <base-sha-or-empty> [head, default HEAD]
set -euo pipefail

base="${1:-}"
head="${2:-HEAD}"
zero=0000000000000000000000000000000000000000
shards='{"shard":[1,2,3,4,5,6,7,8]}'
single='{"shard":[1]}'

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
  emit full "no previous push to compare with (first push of the branch, a called run or workflow_dispatch): the full suite runs" "$shards"
fi
if ! git cat-file -e "$base^{commit}" 2>/dev/null; then
  missing="$base"
  base=""
  emit full "the previous push $missing is not in the history (force push or shallow clone): the full suite runs" "$shards"
fi

changed="$(git diff --name-only "$base" "$head")"
echo "Files changed since $base:"
if [ -n "$changed" ]; then printf '  %s\n' $changed; else echo "  (none)"; fi

full_rules='^(frontend/vitest\.config\.[cm]?[jt]s|frontend/tsconfig[^/]*\.json|frontend/package\.json|frontend/pnpm-lock\.yaml|frontend/src/test/.*|frontend/src/lib/.*|\.github/workflows/frontend\.yml|\.github/scripts/select-vitest\.sh)$'
if triggers="$(printf '%s\n' "$changed" | grep -E "$full_rules")"; then
  emit full "these changes affect every test, so the full suite runs: $(echo "$triggers" | tr '\n' ' ')" "$shards"
fi

if ! printf '%s\n' "$changed" | grep -q '^frontend/src/'; then
  emit none "nothing under frontend/src changed since $base: no Vitest test is affected (the full suite runs nightly)" "$single"
fi

emit changed "only the test files related to the frontend/src files changed since $base run (vitest --changed $base); the full suite runs nightly" "$single"
