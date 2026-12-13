# VoiceBuddy

<img src=".github/assets/voicebuddy-icon.png" width="96" alt="VoiceBuddy icon">

Hold your dictation shortcut, speak, and release it to paste at the cursor.
VoiceBuddy is a fork of [Hex](https://github.com/anomalyco/hex) for macOS,
Linux and Windows, at [voicebuddy.jyu.app](https://voicebuddy.jyu.app). The
[iPhone source build](ios/README.md) includes the keyboard, Action Button,
GPT dictation and Buddy rules.

## Install on macOS

[Download VoiceBuddy](https://voicebuddy.jyu.app/download/mac) for an Apple
silicon Mac running macOS 15 or later, open it and drag VoiceBuddy into
Applications. The download updates itself.

To build from source instead, install Xcode 26 or later, Rust with rustup,
Git, CMake, jq and pkg-config. Then run

```sh
curl -fsSL https://raw.githubusercontent.com/junyudev/superhex/HEAD/scripts/install-app.sh | bash
```

The installer builds the repository's current default branch, signs with a
local Developer ID if available or ad hoc otherwise, and opens
`/Applications/VoiceBuddy.app`. To build a checkout instead, run
`scripts/install-app.sh --local`. Add `--no-open` to skip launch.

**Upgrading from Superhex** — the installer quits the old Superhex app
and moves it to the Trash after replacing VoiceBuddy. On first launch,
VoiceBuddy moves the old data and config folders into place unless VoiceBuddy
already keeps settings there. Your upstream Hex installation stays separate.
macOS may ask for new permissions.

## Install on Linux

With the [Linux build dependencies](docs/linux.md) installed, run

```sh
curl -fsSL https://raw.githubusercontent.com/junyudev/superhex/HEAD/scripts/install-linux.sh | bash
```

Or run `scripts/install-linux.sh --local` from a checkout. Open VoiceBuddy
from the application launcher or run `~/.local/bin/voicebuddy`.
On Windows, the [installer source](packaging/windows/hex.iss) targets
a per-user installation.

## Speech

On macOS, dictation goes to [VoiceBuddy Cloud](docs/dictation.md) once you set
it up or import a configuration, or to GPT-6.3-Astra once you connect your
Codex sign-in; until then it stays on a local model, which you can also pick
at any time in Settings › General. With GPT connected, it can also take over
a dictation VoiceBuddy Cloud couldn't finish.

## Use VoiceBuddy

- Follow setup to grant permissions and choose a speech model.
- Use General to change the shortcut and microphone, Output to correct
  words or run transformations, and History to find a dictation.
- Run `voicebuddy --help` for commands and `voicebuddy status` to check
  the running app. `voicebuddy transcribe <file>` sends a recording where
  dictation goes (`voicebuddy speech`). Agents can learn the commands from
  [the skill](https://voicebuddy.jyu.app/skill.md). Custom transformations
  live in `~/.config/voicebuddy/hex.config.ts`.

Source installs show the build commit and have automatic updates disabled.
Run the installer again to update. See the [identity and migration
contract](docs/features/branding.md) for paths and verification.

[MIT license](LICENSE)
