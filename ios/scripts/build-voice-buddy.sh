#!/bin/sh
# Builds VoiceBuddy Cloud's Rust client (crates/voice-buddy-ffi) for the iPhone and the
# Apple silicon simulator, as .voicebuddy/VoiceBuddyFFI.xcframework. XcodeGen runs it before
# generating; run it again after changing the Rust client.
set -eu
ios=$(cd "$(dirname "$0")/.." && pwd)
root=$(dirname "$ios")
crate="$root/crates/voice-buddy-ffi"
export CARGO_TARGET_DIR="$root/target/voice-buddy-ios" IPHONEOS_DEPLOYMENT_TARGET=18.0
for target in aarch64-apple-ios aarch64-apple-ios-sim; do
    (cd "$crate" && cargo build --quiet --locked --release --target "$target")
done
out="$ios/.voicebuddy/VoiceBuddyFFI.xcframework"
rm -rf "$out"
xcodebuild -create-xcframework \
    -library "$CARGO_TARGET_DIR/aarch64-apple-ios/release/libvoice_buddy_ffi.a" -headers "$crate/include" \
    -library "$CARGO_TARGET_DIR/aarch64-apple-ios-sim/release/libvoice_buddy_ffi.a" -headers "$crate/include" \
    -output "$out" >/dev/null
