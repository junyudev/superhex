# Releasing VoiceBuddy

VoiceBuddy ships as a notarized download for Apple silicon Macs and an
unsigned Windows beta for x64 and ARM64, whose Setup brings up Windows'
security prompt. Linux and iPhone stay source builds until they ship.

```ts
voicebuddy.jyu.app                     web/ → Worker voicebuddy-web
├── /                                  the page, English or Chinese (?lang=zh)
├── /privacy
├── /skill.md                          the agent skill the app also installs (web/public/skill.md)
├── /download/mac                      302 → the stable manifest's DMG
└── /download/windows(-arm64)          302 → its Windows Setup
dl.voicebuddy.jyu.app                  R2 bucket voicebuddy-releases
└── voicebuddy/
    ├── desktop/stable.json, dev.json  what the app polls (release-service schema)
    └── files/<sha256>/VoiceBuddy.dmg  immutable, like VoiceBuddy.zip (the update),
                                       VoiceBuddySetup.exe, voicebuddy.exe and .com
```

The manifests follow [the release service's schema](../plans/release-service.md);
the updater reads them from `dl.voicebuddy.jyu.app`. On a Mac it installs
only notarized builds signed by team `8HGUT3HC4Z`
([`app/update-requirement.txt`](../../app/update-requirement.txt)). An
installed Windows beta updates from the same manifests, trusting the SHA-256
they name over HTTPS until builds are signed (`AUTHENTICODE_SIGNER` in
`src/updater/windows.rs`). Every channel follows stable until VoiceBuddy
publishes prereleases. Source and `scripts/dev.sh` builds never update
themselves.

## Version

[`app/version.txt`](../../app/version.txt) is VoiceBuddy's version: the app,
its `--version`, the bundle and the microphone driver report it. The crate
version stays the Hex release the fork builds on, so upstream syncs and tests
keep it.

## Publish

1. Raise `app/version.txt` and write `docs/features/releases/<version>.md`.
2. Commit and push `dev`.
3. Build Windows from it: `gh workflow run voicebuddy-windows.yml --ref dev`
   ([the workflow](../../.github/workflows/voicebuddy-windows.yml), about an
   hour).
4. Run [`scripts/publish-release.sh`](../../scripts/publish-release.sh) with
   the signing team, the App Store Connect notary key and a Cloudflare token
   that can write R2.

It refuses a version already published or a commit Windows wasn't built
from, then builds and notarizes the Mac app, uploads it with the Windows
run's files, creates the GitHub release `v<version>`, and switches the
manifests last.
A site change deploys on its own: `wrangler deploy` from `web/`.

The iPhone button on the page waits for TestFlight: give the
`data-testflight` link its public TestFlight URL and drop `aria-disabled`.
