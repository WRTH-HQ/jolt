#!/usr/bin/env bash
# Creates and pushes an annotated release tag for a verified release commit.
# Usage:
#   .github/scripts/tag-releases.sh --commit <sha> --tag <v0.M.R>
# The tag's message is the release's section of CHANGELOG.md at <sha>.
set -euo pipefail

commit=""
tag=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --commit)
      commit="${2:-}"
      shift 2
      ;;
    --tag)
      tag="${2:-}"
      shift 2
      ;;
    *)
      echo "error: unknown argument: $1" >&2
      exit 1
      ;;
  esac
done

if [[ -z $commit || -z $tag ]]; then
  echo "usage: $0 --commit <sha> --tag <v0.M.R>" >&2
  exit 1
fi

if [[ ! $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "error: invalid release tag: $tag" >&2
  exit 1
fi

if git rev-parse --quiet --verify "refs/tags/$tag" >/dev/null; then
  existing=$(git rev-list -n 1 "refs/tags/$tag")
  echo "tag $tag already exists at $existing; skipping tag push"
  exit 0
fi

# Each filter reads its input to the end: one that stops early ends
# `git show` with a broken pipe once the file outgrows the pipe.
if git cat-file -e "$commit:compiler/jolt.json" 2>/dev/null; then
  version_source="compiler/jolt.json"
  built_version=$(git show "$commit:compiler/jolt.json" | awk -F'"' '
    /"version"[[:space:]]*:/ && !found { print $4; found = 1 }
  ')
elif git cat-file -e "$commit:src/jolt.json" 2>/dev/null; then
  version_source="src/jolt.json"
  built_version=$(git show "$commit:src/jolt.json" | awk -F'"' '
    /"version"[[:space:]]*:/ && !found { print $4; found = 1 }
  ')
elif git cat-file -e "$commit:jolt.json" 2>/dev/null; then
  version_source="jolt.json"
  built_version=$(git show "$commit:jolt.json" | awk -F'"' '
    /"version"[[:space:]]*:/ && !found { print $4; found = 1 }
  ')
else
  version_source="Cargo.toml"
  built_version=$(git show "$commit:Cargo.toml" | awk -F'"' '
    /^version = "/ && !found { print $2; found = 1 }
  ')
fi
if [[ "v$built_version" != "$tag" ]]; then
  echo "error: $commit is named $tag, and its $version_source says $built_version" >&2
  exit 1
fi

notes=$(git show "$commit:CHANGELOG.md" | awk -v heading="## $tag" '
  $0 == heading { in_section = 1; next }
  in_section && /^## / { past_section = 1 }
  in_section && !past_section { print }
')
if [[ -z ${notes//[[:space:]]/} ]]; then
  echo "error: CHANGELOG.md in $commit has no notes under \"## $tag\"" >&2
  exit 1
fi

# The tag carries the name and date of the release commit, so it reads as
# the work of whoever made the release.
GIT_COMMITTER_NAME=$(git log -1 --format=%an "$commit") \
GIT_COMMITTER_EMAIL=$(git log -1 --format=%ae "$commit") \
GIT_COMMITTER_DATE=$(git log -1 --format=%cI "$commit") \
  git tag --annotate "$tag" "$commit" --cleanup=whitespace --message "$tag" --message "$notes"
git push origin "refs/tags/$tag"
echo "tagged $commit as $tag"
