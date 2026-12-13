# Build and test

Part of [VoiceBuddy for iPhone](../README.md).

To install on a connected iPhone, run
`VOICEBUDDY_TEAM=<team id> scripts/install-device.sh` (`--device <udid>` picks
one of several). It generates the project, builds Release signed for your team
through the account signed in to Xcode, and installs with `devicectl`; the team
stays out of the project. Apple's API can't create App Groups, so a new team
registers `group.app.jyu.voicebuddy.mobile` once, in the developer portal
(Identifiers → App Groups) or by opening the app target's Signing &
Capabilities in Xcode. If the identifiers are taken, replace the bundle and
group prefix consistently in the project, entitlements, Swift bridge and
privacy audit before generating.
The simulator needs no team. Generation also requires Python 3 and Rust
(`rustup target add aarch64-apple-ios aarch64-apple-ios-sim`). It writes the
branded catalog and VoiceBuddy Cloud's client to `.voicebuddy/`; after changing
`crates/voice-buddy`, run `scripts/build-voice-buddy.sh` or generate again.

To run the phone port's focused checks, append these to the test command below.

```sh
-only-testing:HEXMobileTests/CloudDictationTests \
-only-testing:HEXMobileTests/GPTDictationTests \
-only-testing:HEXMobileTests/DictationControllerTests \
-only-testing:HEXMobileTests/KeyboardBridgeTests \
-only-testing:HEXMobileTests/SpeechModelInstallTests
```

On hardware, verify Cloud setup, sign-in, sign-out, a keyboard recording with Full Access,
a warm handoff, the Action Button with the screen locked, and a proposal that
is cancelled without inserting text. Simulators cannot establish those results.

Prerequisites: Xcode 26+, [XcodeGen](https://github.com/yonaskolb/XcodeGen) 2.46.0+ and Rust.

```sh
cd ios
xcodegen generate
xcodebuild test -project HEXMobile.xcodeproj -scheme HEXMobile -destination "id=<SIM_UDID>"
```

The emoji index files are generated and committed: after changing
`scripts/emoji-aliases-en.txt` or the sources, run `scripts/build-emoji-data.py`
(it downloads the pinned Unicode and CLDR files, or reads them from `--sources`).

The cleanup tagger's schema-3 Core ML package (`CleanupTaggerV3.mlpackage`, ~28.5 MB)
is downloaded on demand by the host app (`CleanupV3ModelStore`, release
`model-cleanup-tagger-3`) into `Application Support/models/cleanup-v3/`; neither
`HEX.app` nor `HEXKeyboard.appex` bundles its weights.

Labs › Smart context autocorrect's typing model (`HexTypingLM.mlpackage`) is downloaded
on demand by the host app too (`TypingLMModelStore`, release `ios-typing-lm-v1`), compiled
there, and kept in the App Group's `Application Support/models/typing-lm-v1/` for the
keyboard to load; neither target bundles its weights. The simulator and the tests have no
download: `HEX_TYPING_LM_DIR` (a debug build only) names a folder to load from instead,
holding a compiled `HexTypingLM.mlmodelc`, the release's `tokenizer.json` and
`metadata.json`. With it set (`TEST_RUNNER_HEX_TYPING_LM_DIR` for xcodebuild), the opt-in
tests run against the real model: `CleanupV3Tests` checks the tokenizer against the
trainer's on every case of the exporter's `tokenizer-parity.json`,
`KeyboardRuntimeFixesTests` the model's answers against its `reference.json`, and
`RetroactiveRepairTests` the repair corpus with the model answering. `HEX_TYPING_LM_ZIP`
names the release's own zip (`HexTypingLM-38M-v1-fp16.zip`): `CleanupV3Tests` then puts it
through the installer as a download would be (its size and digest must be the pinned ones),
compiles it, loads it and asks it a word boundary and a clause. `scripts/typing-gate.py`'s
replay types with the switch on when `TEST_RUNNER_HEX_TYPING_GATE_SMART_CONTEXT=1` is set
beside `HEX_TYPING_LM_DIR`.

### Replaying real typing

`TypingReplayTests` runs converted swipe or tap recordings through the live key plane,
Swipe typing or Spatial autocorrect, and spacing. Prefix runner variables with
`TEST_RUNNER_` (`HEX_SWIPE_REPLAY`, `HEX_TAP_REPLAY`, optional `HEX_REPLAY_LIMIT` and
`HEX_REPLAY_OUT`):

```sh
TEST_RUNNER_HEX_SWIPE_REPLAY=/path/swipes.json xcodebuild test \
  -project HEXMobile.xcodeproj -scheme HEXMobile -destination "id=<SIM_UDID>" \
  -only-testing:HEXMobileTests/TypingReplayTests
```

See [`benchmark/typing-replay/README.md`](../benchmark/typing-replay/README.md) for the
JSON schemas, scoring metrics, public datasets, and `convert.py` commands.
