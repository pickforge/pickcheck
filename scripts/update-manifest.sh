#!/usr/bin/env bash
# Writes <dir>/update.json: the version of a release, its expiry timestamp
# (default: 90 days from now), and the size and SHA-256 of each platform
# archive in <dir>. The release workflow signs this file, and `talanton update`
# (and legacy `pickcheck update`) trusts nothing else.
#
#   scripts/update-manifest.sh <dir> <version> [expires_unix]
set -euo pipefail

dir=${1:?usage: update-manifest.sh <dir> <version> [expires_unix]}
version=${2:?usage: update-manifest.sh <dir> <version> [expires_unix]}
if ! [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "not a version: $version" >&2
  exit 1
fi
if [ $# -ge 3 ]; then
  expires=$3
else
  expires=$(( $(date -u +%s) + 90 * 24 * 60 * 60 ))
fi
if ! [[ $expires =~ ^[0-9]+$ ]]; then
  echo "not an expiry timestamp: $expires" >&2
  exit 1
fi

cd "$dir"
assets='{}'
for file in pickforge-talanton-*.tar.xz pickforge-talanton-*.zip pickcheck-*.tar.xz pickcheck-*.zip; do
  [ -f "$file" ] || continue
  size=$(wc -c <"$file" | tr -d ' ')
  sha256=$(sha256sum "$file" | cut -d' ' -f1)
  assets=$(jq --arg name "$file" --argjson size "$size" --arg sha256 "$sha256" \
    '.[$name] = {size: $size, sha256: $sha256}' <<<"$assets")
done
if [ "$assets" = '{}' ]; then
  echo "no release archive in $dir" >&2
  exit 1
fi
jq -n --arg version "$version" --argjson expires "$expires" --argjson assets "$assets" \
  '{version: $version, expires: $expires, assets: $assets}' >update.json
