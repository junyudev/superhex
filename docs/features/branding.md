# VoiceBuddy identity and source installation

Keep the brand commit on top of the fork's feature commit when rebasing onto
`anomalyco/hex`. The feature commit owns speech and shortcut behavior. This
layer owns the installed identity, presentation and migration. Identifiers
follow the product domain `voicebuddy.jyu.app` as `app.jyu.voicebuddy`.

## iPhone

The phone app uses `app.jyu.voicebuddy.mobile`, extensions under
`.keyboard` and `.widgets`, App Group `group.app.jyu.voicebuddy.mobile`
and the `voicebuddy-dictation` URL scheme. It can coexist with Hex. No desktop
credentials or settings migrate. The Xcode scheme and Swift module keep the
upstream names `HEXMobile` and `HEX`. XcodeGen runs
`ios/scripts/voicebuddy-catalog.py` to brand the displayed strings without
rewriting upstream lookup keys or translation tables. See the
[iPhone build guide](../../ios/docs/build-and-test.md) for signing.

## Install and update

```ts
Install VoiceBuddy                              // setup.superhex-source
├── scripts/install-app.sh or scripts/install-linux.sh
│   ├── Clone https://github.com/junyudev/superhex.git at remote HEAD
│   └── --local builds the current checkout
├── macOS
│   ├── Sign with a local Developer ID when available, otherwise ad hoc;
│   │   no secure timestamp, so it installs offline
│   ├── Stage, verify, replace /Applications/VoiceBuddy.app and register
│   ├── Replace VoiceBuddy.app installed as io.github.junyudev.voicebuddy;
│   │   macOS asks for its permissions again
│   ├── Quit and trash Superhex.app only for io.github.junyudev.superhex
│   └── Open VoiceBuddy unless --no-open was passed
├── Linux → ~/.local/bin/voicebuddy and the desktop launcher
└── Run again to update → local build, commit shown, updates off
```

Downloads from `voicebuddy.jyu.app` are notarized releases that update
themselves; see [releasing](release.md).

`scripts/dev.sh` is the fast lane: it builds this checkout at the `fast`
Cargo profile (release dependencies, this crate incremental at `opt-level=1`)
and installs it the same way, so permissions, settings and data carry over.

Both installers support piping into Bash. The Linux source installer keeps
versions in `~/.local/lib/voicebuddy`, separate from user data. It leaves
launch and autostart to the user.

## Launch and migrate

```ts
Open VoiceBuddy                                 // maintain.superhex-identity
├── VoiceBuddy.app → voicebuddy → app.jyu.voicebuddy
│   ├── Managed preferences use the bundle ID
│   ├── Service helper → .service, capture helper → .scrawl-helper
│   └── VoiceBuddy Microphone → .microphone.driver
├── macOS test → VoiceBuddy Test.app, .test ID and voicebuddy-test://
├── Links → voicebuddy://labs and voicebuddy://settings/<pane>
├── Linux → app.jyu.voicebuddy desktop and icons, voicebuddy.service
├── Windows → voicebuddy.exe, voicebuddy.com and VoiceBuddy login item
└── Data → voicebuddy (voicebuddy-test for the macOS test build)
    ├── macOS → ~/Library/Application Support
    ├── Linux → $XDG_DATA_HOME or ~/.local/share
    ├── Windows → %APPDATA% and %LOCALAPPDATA% independently
    └── Config → ~/.config/voicebuddy/hex.config.ts
```

Before opening logs, [app paths](../../src/app_paths.rs) moves each matching
`superhex` or `superhex-test` directory into place when its destination is
absent. A destination without `settings.json` (only a lock, a log or an
empty workspace made it) takes the entries it lacks instead, never replacing
one; a destination with settings is left alone. This retains settings,
models, history, and `voice-buddy.json`. The config folder follows the same
rule independently. Windows Setup handles
the roaming root before creating the installation directory. There is no
merge, import, permission reset, forced quit or updater handoff from upstream
Hex. The [permission check](../../src/desktop/onboarding.rs) reopens setup
when the new identity needs grants.

## Presentation

[The formatter](../../src/brand.rs) runs after [translation lookup](../../src/desktop/i18n.rs).
The English keys and translation tables stay upstream-compatible. The
borrowed label cache stores rewritten templates, and `tr_fill` and `tr_named`
insert values afterwards. Clap help, errors, and CLI status and reply
messages use the same formatter. Transcripts and vocabulary entries stay
verbatim. Native menus, permission descriptions, installers, and system
registrations carry their own VoiceBuddy names. The settings sidebar's
credit reads "Built with Nodex" and links to `nodex.jyu.app`: it swaps the
name into upstream's translated OpenCode credit, so OpenCode's policy lock
no longer hides it. Other OpenCode copy names the integration and stays.

Keep the Cargo target `hex`, `hex.config.ts`, `@hex/commands`, `HEX_*`
overrides and the SDK package name stable. The [SDK](../../sdk/typescript/src/host.ts)
looks for the running app's `local-api.json` under VoiceBuddy data.

## Icons

[`scripts/voicebuddy-icons.py`](../../scripts/voicebuddy-icons.py) draws every
icon from one bear, peeking in from the lower right with two sound waves by its
ear: the masters in `assets/brand/`, the Icon Composer layers in
`app/AppIcon.icon` (its gradient fill lives in `icon.json`), the Linux hicolor
PNGs and symbolic tray icon, the Windows `.ico` and tray mark, and the macOS
menu-bar templates. Sizes of 32 px and below drop the waves. It needs
`rsvg-convert` and ImageMagick.

## Checks

Run `scripts/test-app-identity.sh` for macOS bundle guards and
`scripts/check app_paths brand:: i18n deep_link onboarding control::cli accessibility_tests`
for adoption, copy, links, permissions and window semantics. On Linux also
run `scripts/check linux::icons linux::portal`. These checks do not exercise
live permission prompts, microphone capture, the user’s installed app or
cross-app pasting.
