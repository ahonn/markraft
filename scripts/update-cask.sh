#!/bin/bash
set -euo pipefail

# Point the Homebrew cask at one release's disk image.
# Usage: bash scripts/update-cask.sh <version> <sha256>
# Leaves the cask unchanged and exits non-zero when it already names a newer version.
if [ "$#" -ne 2 ]; then
    echo "Usage: $0 <version> <sha256>" >&2
    exit 1
fi
version=$1
sha256=$2
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "Not a release version: $version" >&2
    exit 1
fi
if ! [[ "$sha256" =~ ^[0-9a-f]{64}$ ]]; then
    echo "Not a SHA-256 digest: $sha256" >&2
    exit 1
fi

CASK="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/Casks/markraft.rb"
current=$(sed -n 's/^  version "\(.*\)"$/\1/p' "$CASK")
test -n "$current"
if [ "$current" != "$version" ] && [ "$(printf '%s\n%s\n' "$current" "$version" | sort -V | tail -n 1)" = "$current" ]; then
    echo "The cask names $current, newer than $version" >&2
    exit 1
fi

updated=$(sed -e "s/^  version \".*\"$/  version \"$version\"/" -e "s/^  sha256 \".*\"$/  sha256 \"$sha256\"/" "$CASK")
printf '%s\n' "$updated" > "$CASK"
grep -q "^  version \"$version\"$" "$CASK"
grep -q "^  sha256 \"$sha256\"$" "$CASK"
