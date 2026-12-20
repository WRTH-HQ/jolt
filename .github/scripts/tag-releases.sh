#!/usr/bin/env bash
# Tags every release commit in the history of HEAD that has no tag yet, and
# pushes each tag to `origin`. A release commit has the subject
# `chore(release): v0.M.R`. The tag's message is the release's section of
# CHANGELOG.md as it is in that commit.
set -euo pipefail

git log --reverse --format='%H %s' | while read -r commit subject; do
  if [[ ! $subject =~ ^chore\(release\):\ (v[0-9]+\.[0-9]+\.[0-9]+)(\ \(#[0-9]+\))?$ ]]; then
    continue
  fi
  tag=${BASH_REMATCH[1]}
  if git rev-parse --quiet --verify "refs/tags/$tag" >/dev/null; then
    continue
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
done
