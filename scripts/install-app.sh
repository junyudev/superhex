#!/bin/bash
# Install the current HEAD of junyudev/superhex. Also works via `curl | bash`.
set -euo pipefail

usage() {
  cat <<'HELP'
Usage: install-app.sh [--local] [--no-open]

Build and install VoiceBuddy.app from https://github.com/junyudev/superhex HEAD.
Requires Apple silicon, macOS 15+, Xcode 26+, Rust, CMake, jq and pkg-config.
Uses a Developer ID certificate when available; otherwise signs ad hoc.

  --local    Build this checkout instead of fetching GitHub HEAD.
  --no-open  Install without launching.

VOICEBUDDY_INSTALL_DIR overrides /Applications.
VOICEBUDDY_BUILD_CACHE overrides ~/Library/Caches/voicebuddy.
HEX_TEAM_ID selects a Developer ID signing team.
HELP
}

local_build=0
launch=1
for argument in "$@"; do
  case "$argument" in
    --local) local_build=1 ;;
    --no-open) launch=0 ;;
    --help|-h) usage; exit 0 ;;
    *) usage >&2; exit 1 ;;
  esac
done
if [ "$(uname -s) $(uname -m)" != 'Darwin arm64' ]; then
  echo 'VoiceBuddy.app requires an Apple silicon Mac.' >&2
  exit 1
fi
for required in git cargo cmake pkg-config xcrun jq; do
  if ! command -v "$required" >/dev/null 2>&1; then
    echo "Missing $required. Install the prerequisites listed in the README." >&2
    exit 1
  fi
done
xcrun --find actool >/dev/null

temporary=
cleanup() {
  [ -z "$temporary" ] || rm -rf "$temporary"
}
stop_bundle() {
  [ -d "$1" ] || return 0
  local executable="$1/Contents/MacOS/${2:-voicebuddy}"
  local pids
  executable=$(printf '%s' "$executable" | sed 's/[][(){}.^$*+?|\\]/\\&/g')
  pids=$(pgrep -f "^$executable([[:space:]]|$)" || true)
  [ -n "$pids" ] || return 0
  kill -TERM $pids
  for ((attempt=0; attempt<30; attempt++)); do
    pgrep -f "^$executable([[:space:]]|$)" >/dev/null || return 0
    sleep 1
  done
  echo "$1 is still finishing its work. Try again after it quits." >&2
  exit 1
}
trap cleanup EXIT
if [ "$local_build" = 1 ]; then
  root=$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
else
  cache=${VOICEBUDDY_BUILD_CACHE:-"$HOME/Library/Caches/voicebuddy"}
  mkdir -p "$cache"
  temporary=$(mktemp -d "$cache/source.XXXXXX")
  root="$temporary/source"
  git clone --depth 1 https://github.com/junyudev/superhex.git "$root" >&2
  export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$cache/target"}
fi
commit=$(git -C "$root" rev-parse HEAD)
echo "Building VoiceBuddy from $commit" >&2
source_bundle=$(HEX_LOCAL_BUILD=1 HEX_TEST_BUILD=0 HEX_RELEASE_UNSIGNED=0 HEX_COMMIT="$commit" "$root/scripts/build-app.sh")
codesign --verify --deep --strict "$source_bundle"
source_id=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$source_bundle/Contents/Info.plist")
if [ "$source_id" != app.jyu.voicebuddy ]; then
  echo 'The build did not produce the VoiceBuddy application.' >&2
  exit 1
fi

install_dir=${VOICEBUDDY_INSTALL_DIR:-/Applications}
installed_bundle="$install_dir/VoiceBuddy.app"
if [ -e "$installed_bundle" ] || [ -L "$installed_bundle" ]; then
  existing_id=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$installed_bundle/Contents/Info.plist" 2>/dev/null || true)
  # io.github.junyudev.voicebuddy was VoiceBuddy's identity before voicebuddy.jyu.app.
  case "$existing_id" in
    app.jyu.voicebuddy | io.github.junyudev.voicebuddy) ;;
    *) echo "Refusing to replace $installed_bundle: it is not VoiceBuddy." >&2; exit 1 ;;
  esac
fi
mkdir -p "$install_dir"
# Stage and verify before stopping or replacing an installed copy.
staging=$(mktemp -d "$install_dir/.voicebuddy.XXXXXX")
trap 'rm -rf "$staging"; cleanup' EXIT
ditto "$source_bundle" "$staging/VoiceBuddy.app"
codesign --verify --deep --strict "$staging/VoiceBuddy.app"
stop_bundle "$installed_bundle"
if [ -d "$installed_bundle" ]; then
  mv "$installed_bundle" "$staging/previous.app"
fi
if ! mv "$staging/VoiceBuddy.app" "$installed_bundle"; then
  [ ! -d "$staging/previous.app" ] || mv "$staging/previous.app" "$installed_bundle"
  exit 1
fi
'/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister' -f "$installed_bundle"
previous="$install_dir/Superhex.app"
if [ -d "$previous" ] && [ ! -L "$previous" ] &&
   [ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$previous/Contents/Info.plist" 2>/dev/null || true)" = io.github.junyudev.superhex ]; then
  stop_bundle "$previous" superhex
  /usr/bin/trash "$previous"
fi
if [ "$launch" = 1 ]; then
  # LaunchServices can still be retiring the copy that just quit (-600).
  open "$installed_bundle" 2>/dev/null || { sleep 1; open "$installed_bundle"; }
fi
echo "$installed_bundle"
