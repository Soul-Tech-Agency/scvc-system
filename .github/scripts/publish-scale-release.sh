#!/usr/bin/env bash
# Publishes the scale app's release assets as a GitHub Release of the repository that runs the workflow
# (ADR 0010 Amendment 2).
#
# Inputs (environment): GH_TOKEN (the workflow's GITHUB_TOKEN, contents: write), GITHUB_REPOSITORY, VERSION,
# BASE_URL (SCALE_UPDATE_BASE_URL), DIST (the folder holding scale-app-v<VERSION>/). The tag already exists
# (it triggered the run). Nothing is visible until the last gh call; a failure before it leaves at most a draft
# release, which this script never deletes.
set -euo pipefail

: "${GH_TOKEN:?GH_TOKEN is not set: pass the GITHUB_TOKEN of the workflow}"
: "${GITHUB_REPOSITORY:?}" "${VERSION:?}" "${BASE_URL:?}" "${DIST:?}"
if ! [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "::error::VERSION '$VERSION' is not X.Y.Z (digits only): the tag must be scale-app-vX.Y.Z."
  exit 1
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tag="scale-app-v${VERSION}"
folder="${DIST}/${tag}"

python3 "$here/scale_release.py" check --dist "$DIST" --version "$VERSION" --base-url "$BASE_URL"

repo="${BASE_URL#https://github.com/}"
repo="${repo%/releases}"
case "$repo" in
  */*/*|""|*/) echo "::error::Cannot derive owner/repo from $BASE_URL"; exit 1 ;;
esac
if [ "${repo,,}" != "${GITHUB_REPOSITORY,,}" ]; then
  echo "::error::SCALE_UPDATE_BASE_URL points to $repo, but the release is published in $GITHUB_REPOSITORY. Set it to https://github.com/$GITHUB_REPOSITORY/releases."
  exit 1
fi

installer="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["file"])' "$folder/download.json")"

# 1. assets are never replaced: stop if a release (even a draft) already exists for the tag.
if [ -n "$(TAG="$tag" gh api --paginate "repos/$repo/releases" --jq '.[] | select(.tag_name == env.TAG) | .id')" ]; then
  echo "::error::A release for $tag already exists in $repo (a draft from an earlier failed run?). Delete that draft by hand, then run the job again. A fix is a higher version."
  exit 1
fi

# 2. draft release on the existing tag (never created here).
gh release create "$tag" --repo "$repo" --draft --verify-tag --latest=false --title "Balança $VERSION" \
  --notes "Windows installer and update files of the SCVC scale app $VERSION. SHA-256 in SHA256SUMS." \
  || { echo "::error::Could not create the draft release $tag in $repo. The publish job needs 'permissions: contents: write' for GITHUB_TOKEN, and the tag must exist."; exit 1; }

# 3. upload in order; latest.json last.
for file in "$installer" "$installer.sig" SHA256SUMS download.json latest.json; do
  gh release upload "$tag" "$folder/$file" --repo "$repo"
done

# 4. read the draft's assets back with the token and compare with the build's files.
id="$(TAG="$tag" gh api --paginate "repos/$repo/releases" --jq '.[] | select(.tag_name == env.TAG and .draft) | .id')"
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
