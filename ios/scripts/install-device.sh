#!/bin/sh
# Builds VoiceBuddy for a connected iPhone and installs it, without opening Xcode.
#
#   VOICEBUDDY_TEAM=<team id> ios/scripts/install-device.sh [--device <udid>]
#
# A Release build, automatically signed for your team through the account signed in to Xcode.
# XCODEGEN overrides the xcodegen binary.
set -eu
ios=$(cd "$(dirname "$0")/.." && pwd)
team=${VOICEBUDDY_TEAM:?Set VOICEBUDDY_TEAM to your Apple developer team ID.}
device=""
if [ "${1:-}" = --device ]; then device=${2:?--device needs a UDID}; fi

if [ -z "$device" ]; then
    list=$(mktemp)
    trap 'rm -f "$list"' EXIT
    xcrun devicectl list devices --json-output "$list" >/dev/null
    device=$(python3 - "$list" <<'PY'
import json, sys
devices = json.load(open(sys.argv[1]))["result"]["devices"]
phones = [d["hardwareProperties"]["udid"] for d in devices
          if d["hardwareProperties"].get("reality") == "physical"
          and d["hardwareProperties"].get("platform") == "iOS"
          and d["connectionProperties"].get("tunnelState") == "connected"]
if len(phones) != 1:
    sys.exit(f"Connect one iPhone, or pass --device <udid> ({len(phones)} connected).")
print(phones[0])
PY
)
fi

cd "$ios"
"${XCODEGEN:-xcodegen}" generate --quiet
derived="$ios/.voicebuddy/device"
xcodebuild -quiet -project HEXMobile.xcodeproj -scheme HEXMobile -configuration Release \
    -destination "id=$device" -derivedDataPath "$derived" -allowProvisioningUpdates \
    DEVELOPMENT_TEAM="$team" build
xcrun devicectl device install app --device "$device" "$derived/Build/Products/Release-iphoneos/HEX.app" >/dev/null
echo "Installed VoiceBuddy on $device."
