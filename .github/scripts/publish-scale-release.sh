#!/usr/bin/env bash
# Publishes the scale app's release assets to the public GitHub repository (ADR 0010 Amendment 1, A1.4).
#
# Inputs (environment): GH_TOKEN (SCALE_RELEASES_TOKEN), VERSION, BASE_URL (SCALE_UPDATE_BASE_URL), DIST
# (the folder holding scale-app-v<VERSION>/). Nothing is visible until the last gh call; a failure before it
# leaves at most a draft release, which this script never deletes.
set -euo pipefail

: "${GH_TOKEN:?SCALE_RELEASES_TOKEN is not set in the scale-release environment}"
: "${VERSION:?}" "${BASE_URL:?}" "${DIST:?}"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tag="scale-app-v${VERSION}"
folder="${DIST}/${tag}"

python3 "$here/scale_release.py" check --dist "$DIST" --version "$VERSION" --base-url "$BASE_URL"

repo="${BASE_URL#https://github.com/}"
repo="${repo%/releases}"
case "$repo" in
  */*/*|""|*/) echo "::error::Cannot derive owner/repo from $BASE_URL"; exit 1 ;;
esac

installer="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["file"])' "$folder/download.json")"

# 0. the token must reach the public repository (an expired token fails here, before anything exists).
gh api "repos/$repo" --jq .full_name > /dev/null \
  || { echo "::error::SCALE_RELEASES_TOKEN cannot read $repo (expired, wrong repository, or no Contents permission). Renew it (release.md)."; exit 1; }
gh api "repos/$repo/commits?per_page=1" --jq '.[0].sha' > /dev/null 2>&1 \
  || { echo "::error::$repo has no commit yet: create its first commit (a README.md saying it holds binaries only) once."; exit 1; }

# 1. assets are never replaced: stop if the tag or a release (even a draft) already exists.
if gh api "repos/$repo/git/ref/tags/$tag" > /dev/null 2>&1; then
  echo "::error::The tag $tag already exists in $repo. A fix is a higher version."
  exit 1
fi
if [ -n "$(gh api --paginate "repos/$repo/releases" --jq ".[] | select(.tag_name == \"$tag\") | .id")" ]; then
  echo "::error::A release for $tag already exists in $repo (a draft from an earlier failed run?). Delete that draft by hand, then run the job again."
  exit 1
fi

# 2. draft release, target: the default branch.
branch="$(gh api "repos/$repo" --jq .default_branch)"
gh release create "$tag" --repo "$repo" --draft --target "$branch" --title "Balança $VERSION" \
  --notes "Windows installer and update files of the SCVC scale app $VERSION. SHA-256 in SHA256SUMS."

# 3. upload in order; latest.json last.
for file in "$installer" "$installer.sig" SHA256SUMS download.json latest.json; do
  gh release upload "$tag" "$folder/$file" --repo "$repo"
done

# 4. read the draft's assets back with the token and compare with the build's files.
id="$(gh api --paginate "repos/$repo/releases" --jq ".[] | select(.tag_name == \"$tag\" and .draft) | .id")"
[ -n "$id" ] && [ "$(printf '%s\n' "$id" | wc -l)" -eq 1 ] || { echo "::error::Expected exactly one draft for $tag, got: '$id'"; exit 1; }
verify="$(mktemp -d)"
mkdir "$verify/$tag"
count=0
for asset in $(gh api "repos/$repo/releases/$id" --jq '.assets[] | "\(.id):\(.name)"'); do
  gh api -H "Accept: application/octet-stream" "repos/$repo/releases/assets/${asset%%:*}" > "$verify/$tag/${asset#*:}"
  count=$((count + 1))
done
[ "$count" -eq 5 ] || { echo "::error::The draft has $count assets, expected 5."; exit 1; }
for file in "$installer" "$installer.sig" SHA256SUMS download.json latest.json; do
  cmp "$folder/$file" "$verify/$tag/$file" || { echo "::error::$file in the draft differs from the build."; exit 1; }
done
python3 "$here/scale_release.py" check --dist "$verify" --version "$VERSION" --base-url "$BASE_URL"

# 5. publish: the only step that makes anything visible.
gh release edit "$tag" --repo "$repo" --draft=false --latest

# 6. without the token, what readers get.
seen=""
for attempt in 1 2 3 4 5 6; do
  seen="$(env -u GH_TOKEN curl -fsSL --max-time 20 "$BASE_URL/latest/download/download.json" \
    | python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("version",""))' 2>/dev/null || true)"
  [ "$seen" = "$VERSION" ] && break
  sleep 10
done
if [ "$seen" != "$VERSION" ]; then
  echo "::error::$BASE_URL/latest/download/download.json shows version '$seen', expected $VERSION. The release stays published; investigate (release.md, Rollback)."
  exit 1
fi
echo "Published $tag; latest/download/download.json shows $VERSION."
