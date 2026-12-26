#!/usr/bin/env bash
# Publishes the scale app's release assets as a GitHub Release of the repository named in BASE_URL
# (ADR 0010 Amendments 2 and 3).
#
# Inputs (environment): GH_TOKEN (contents: write on that repository: the workflow's GITHUB_TOKEN for this one,
# SCALE_INSTALLERS_TOKEN for another), GITHUB_REPOSITORY, VERSION, BASE_URL, DIST (the folder holding
# scale-app-v<VERSION>/). In this repository the tag already exists (it triggered the run); in another one the
# release creates it on the default branch when it is published. Nothing is visible until the last gh call; a failure before it leaves at most a draft
# release, which this script never deletes.
set -euo pipefail

: "${GH_TOKEN:?GH_TOKEN is not set: pass a token that can write releases in the target repository}"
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
if [ "${repo,,}" = "${GITHUB_REPOSITORY,,}" ]; then
  tag_options=(--verify-tag)
  needs="The job needs 'permissions: contents: write' for GITHUB_TOKEN, and the tag must exist."
else
  tag_options=()
  needs="SCALE_INSTALLERS_TOKEN needs Contents: Read and write on $repo, and $repo needs a first commit."
  visibility="$(gh api "repos/$repo" --jq .visibility)" \
    || { echo "::error::Cannot read $repo with SCALE_INSTALLERS_TOKEN: check the address, the token's repository, and its expiry."; exit 1; }
  if [ "$visibility" != public ]; then
    echo "::error::$repo is $visibility: installed apps and the API read it without a token, so it must be public."
    exit 1
  fi
  if [ -n "$(TAG="$tag" gh api --paginate "repos/$repo/tags" --jq '.[] | select(.name == env.TAG) | .name')" ]; then
    echo "::error::The tag $tag already exists in $repo. The release creates it; a fix is a higher version."
    exit 1
  fi
fi

installer="$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["file"])' "$folder/download.json")"

# 1. assets are never replaced: stop if a release (even a draft) already exists for the tag.
if [ -n "$(TAG="$tag" gh api --paginate "repos/$repo/releases" --jq '.[] | select(.tag_name == env.TAG) | .id')" ]; then
  echo "::error::A release for $tag already exists in $repo (a draft from an earlier failed run?). Delete that draft by hand, then run the job again. A fix is a higher version."
  exit 1
fi

# 2. draft release.
gh release create "$tag" --repo "$repo" --draft ${tag_options[@]+"${tag_options[@]}"} --latest=false --title "Balança $VERSION" \
  --notes "Windows installer and update files of the SCVC scale app $VERSION. SHA-256 in SHA256SUMS." \
  || { echo "::error::Could not create the draft release $tag in $repo. $needs"; exit 1; }

# 3. upload in order; latest.json last.
for file in "$installer" "$installer.sig" SHA256SUMS download.json latest.json; do
  gh release upload "$tag" "$folder/$file" --repo "$repo"
done

# 4. read the draft's assets back with the token and compare with the build's files.
id="$(TAG="$tag" gh api --paginate "repos/$repo/releases" --jq '.[] | select(.tag_name == env.TAG and .draft) | .id')"
if [ -z "$id" ] || [ "$(printf '%s\n' "$id" | wc -l)" -ne 1 ]; then
  echo "::error::Expected exactly one draft for $tag, got: '$id'"
  exit 1
fi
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
for _ in 1 2 3 4 5 6; do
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
