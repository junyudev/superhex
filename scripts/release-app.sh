#!/bin/sh
set -eu

# Builds the release VoiceBuddy.app from a clean, pushed commit, signs it with
# the Developer ID of HEX_TEAM_ID, notarizes and staples the app and its DMG,
# and leaves the two files scripts/publish-release.sh publishes
# (docs/features/release.md):
#   dist/voicebuddy-<version>-macos-arm64.dmg   download (target macos-arm64-dmg)
#   dist/voicebuddy-<version>-macos-arm64.zip   in-app update, root VoiceBuddy.app (target macos-arm64)
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
: "${HEX_TEAM_ID:?Set HEX_TEAM_ID to the Apple Developer signing team}"
. "$root/scripts/macos-signing.sh"
version=$(hex_version "$root")
build_number=$(hex_build_number "$version")
dist="$root/dist"
dmg="$dist/voicebuddy-$version-macos-arm64.dmg"
zip="$dist/voicebuddy-$version-macos-arm64.zip"

if [ "$#" -gt 1 ] || { [ "$#" -eq 1 ] && [ "$1" != prepare ]; }; then
  echo "Usage: $0 [prepare]" >&2
  exit 1
fi
if [ -n "$(git -C "$root" status --porcelain)" ]; then
  echo "Commit or remove all working-tree changes before releasing." >&2
  exit 1
fi
# GitHub Actions checks out the exact pushed commit, detached from any branch.
if [ "${GITHUB_ACTIONS:-}" != true ]; then
  upstream=$(git -C "$root" rev-parse --abbrev-ref '@{upstream}' 2>/dev/null || true)
  if [ -z "$upstream" ] || [ "$(git -C "$root" rev-parse HEAD)" != "$(git -C "$root" rev-parse "$upstream")" ]; then
    echo "Push the release commit to its upstream branch before releasing." >&2
    exit 1
  fi
fi

# The binary reports VoiceBuddy's version (app/version.txt, or HEX_VERSION);
# the crate keeps the Hex version it builds on. A release is no local build:
# it checks for updates, and notarization needs its secure timestamps.
export HEX_VERSION="$version" HEX_BUILD_NUMBER="$build_number" HEX_LOCAL_BUILD=0
bundle=$("$root/scripts/build-app.sh")
"$root/scripts/validate-app.sh" "$bundle" VoiceBuddy.app "$version" "$build_number" >/dev/null
mkdir -p "$dist"
rm -f "$dmg" "$zip"
"$root/scripts/notarize-app.sh" "$bundle" "$dmg" VoiceBuddy
# The updater unpacks this beside the installed bundle and swaps it in.
/usr/bin/ditto -c -k --sequesterRsrc --keepParent "$bundle" "$zip"

echo "$dmg"
echo "$zip"
