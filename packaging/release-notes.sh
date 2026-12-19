#!/usr/bin/env bash
# Prints the GitHub Release notes for a version: packaging/release-notes.md with
# VERSION filled in and CHANGES replaced by that version's section of CHANGELOG.md.
# Fails if CHANGELOG.md has no section (or an empty one) for the version, so a release
# can't go out without a change log.
#
# Usage:  bash packaging/release-notes.sh v1.2.3
set -euo pipefail

version="${1:?usage: release-notes.sh v1.2.3}"
version="v${version#v}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# The lines after "## v1.2.3" (or "## v1.2.3 - date") up to the next "## " heading,
# without the blank lines around them.
changes="$(awk -v v="$version" '
    /^## / { if (found) exit; found = ($2 == v) ; next }
    found
' "$root/CHANGELOG.md" | sed -e '/./,$!d' | tac | sed -e '/./,$!d' | tac)"

if [[ -z "$changes" ]]; then
    echo "error: CHANGELOG.md has no \"## $version\" section (or it's empty). Add one, then tag again." >&2
    exit 1
fi

# Passed through the environment, not awk -v, which would eat backslashes.
VERSION="$version" CHANGES="$changes" awk '
    $0 == "CHANGES" { print ENVIRON["CHANGES"]; next }
    { gsub(/VERSION/, ENVIRON["VERSION"]); print }
' "$root/packaging/release-notes.md"
