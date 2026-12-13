# VoiceBuddy for iPhone

This is a source build for iOS 18 and later. Build the `HEXMobile` scheme using
[the build guide](docs/build-and-test.md). The keyboard and the Control Center
and Live Activity extension are embedded. To install on a connected iPhone, run
`VOICEBUDDY_TEAM=<team id> scripts/install-device.sh` from `ios/`.

1. Open VoiceBuddy and allow microphone access. For typing in other apps, add
   VoiceBuddy Keyboard in iOS Settings and allow Full Access.
2. Dictation starts locally. In **Settings → Dictation → Speech**, tap
   **VoiceBuddy Cloud** to register this iPhone with the speech service, or
   **GPT** to sign in with ChatGPT on this iPhone. **Buddy rules** comes on
   with GPT; turn it off under **Prompts and Buddy rules**. Your account must
   have access to the configured model, from a country or region OpenAI serves.
3. Dictate in the app or keyboard. For the Action Button, select the **Dictate
   with VoiceBuddy** shortcut. Press once to start and again to copy the result.
4. Say “Buddy, remember to write it in English when I end with ‘in English’.”
   Confirm the rule in the app or keyboard. Next time, end a sentence with
   “in English”. Use **Verbatim** to bypass Buddy.

VoiceBuddy Cloud sends only the audio. GPT sends the audio, style, prompts,
custom vocabulary and any active rules to OpenAI. Identities, rules and edited
prompts are shared between the app and keyboard on this iPhone. They do not
sync with your Mac. See [dictation](docs/dictation.md)
for the data flow and limits.

The area docs below include upstream Hex implementation notes. Its TestFlight
and App Store instructions refer to the upstream product.

## Area docs

| Doc | What it covers |
| --- | --- |
| [`docs/onboarding-and-setup.md`](docs/onboarding-and-setup.md) | First run, the setup sheet, Full Access, opening Hex from the keyboard, cold start and the handoff |
| [`docs/keyboard.md`](docs/keyboard.md) | The full keyboard and dictation bar: the Hex key, auto-start, push to talk, autocorrect and the typing models, Learn how I type, Adaptive touch, Smart context autocorrect, swipe typing, languages and layouts, size and touch targets, iPhone Duo and iPad, emoji, the Dot Scope |
| [`docs/dictation.md`](docs/dictation.md) | Engines and speech models, warm sessions, styles and cleanup, dictation language, translation, live dictation (Live words), capture and audio, Action Button and Live Activity |
| [`docs/settings-and-home.md`](docs/settings-and-home.md) | Home's screen, the four Settings pages, the Labs list, and every `--snap-state` scene |
| [`docs/build-and-test.md`](docs/build-and-test.md) | Prerequisites, generating the project, the cleanup tagger's and the typing model's downloads, the emoji index, replaying real typing |
| [`docs/verification.md`](docs/verification.md) | What the simulator proves, what needs a physical iPhone, and the measured numbers behind each check |
| [`docs/releasing.md`](docs/releasing.md) | TestFlight releases: marketing version, App Store versions, tags and the Xcode Cloud workflow |
| [`docs/acknowledgements.md`](docs/acknowledgements.md) | Third-party data, models and their licences, shown in Settings › Acknowledgements |
| [`docs/typing-logs.md`](docs/typing-logs.md) | Record typing logs: files, NDJSON schema and events |
| [`docs/keyboard-research.md`](docs/keyboard-research.md) | Internal typing drills, zero-prose session drops, and public binary privacy gate |

## Layout

| Path | What's there |
| --- | --- |
| `HEXMobile/` | The containing app: Home, onboarding, Settings, the dictation controller |
| `HEXKeyboard/` | The keyboard extension, its dictation bar and in-keyboard dictation |
| `HEXShared/` | Shared by both: the full keyboard engine, layouts, typing models, cleanup, Dot Scope |
| `HEXActivity/`, `HEXWidgets/` | ActivityKit attributes and intents, the Live Activity and Control Center widgets |
| `HEXMobileTests/` | Unit tests, run with `xcodebuild test` |
| `benchmark/`, `scripts/` | Typing replays; build-time helpers for the emoji index and typing models |
| `ci_scripts/` | Xcode Cloud's post-clone step |

## Build and test

Prerequisites: Xcode 26+, [XcodeGen](https://github.com/yonaskolb/XcodeGen) 2.46.0+ and Rust with
the `aarch64-apple-ios` and `aarch64-apple-ios-sim` targets.

```sh
cd ios
xcodegen generate
xcodebuild test -project HEXMobile.xcodeproj -scheme HEXMobile -destination "id=<SIM_UDID>"
```

No CI job compiles or tests the iOS targets, so these checks run only in a local
`xcodebuild test`. The emoji index files are generated and committed: after
changing `scripts/emoji-aliases-en.txt` or the sources, run
`scripts/build-emoji-data.py`.

What each run covers, and what needs a physical iPhone, is in
[`docs/build-and-test.md`](docs/build-and-test.md) and
[`docs/verification.md`](docs/verification.md).

## Docs

Change an area doc in the same commit as the behaviour it describes. Facts that
only apply to one area belong in that area's doc; this README stays a map.
