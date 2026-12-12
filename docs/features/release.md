# Releasing VoiceBuddy

VoiceBuddy ships as a notarized download for Apple silicon Macs. Linux,
Windows and iPhone stay source builds until they ship.

```ts
voicebuddy.jyu.app                     web/ → Worker voicebuddy-web
├── /                                  the page, English or Chinese (?lang=zh)
├── /privacy
├── /skill.md                          the agent skill the app also installs (web/public/skill.md)
└── /download/mac                      302 → the stable manifest's DMG
dl.voicebuddy.jyu.app                  R2 bucket voicebuddy-releases
└── voicebuddy/
    ├── desktop/stable.json, dev.json  what the app polls (release-service schema)
    └── files/<sha256>/VoiceBuddy.dmg  immutable, like VoiceBuddy.zip (the update)
```

The manifests follow [the release service's schema](../plans/release-service.md);
the updater reads them from `dl.voicebuddy.jyu.app` and installs only
notarized builds signed by team `8HGUT3HC4Z`
([`app/update-requirement.txt`](../../app/update-requirement.txt)). Every
channel follows stable until VoiceBuddy publishes prereleases. Source and
`scripts/dev.sh` builds never update themselves.

## Version

[`app/version.txt`](../../app/version.txt) is VoiceBuddy's version: the app,
its `--version`, the bundle and the microphone driver report it. The crate
version stays the Hex release the fork builds on, so upstream syncs and tests
keep it.

## Publish

1. Raise `app/version.txt` and write `docs/features/releases/<version>.md`.
2. Commit and push `dev`.
3. Run [`scripts/publish-release.sh`](../../scripts/publish-release.sh) with
   the signing team, the App Store Connect notary key and a Cloudflare token
   that can write R2.

It refuses a version already published, then builds, notarizes, uploads,
creates the GitHub release `v<version>`, and switches the manifests last.
A site change deploys on its own: `wrangler deploy` from `web/`.

The iPhone button on the page waits for TestFlight: give the
`data-testflight` link its public TestFlight URL and drop `aria-disabled`.
