#!/bin/sh
# Publishes VoiceBuddy app/version.txt (docs/features/release.md): builds,
# signs and notarizes the Apple silicon Mac app (scripts/release-app.sh),
# takes the unsigned Windows beta the VoiceBuddy Windows workflow built from
# the same commit, uploads them to R2 behind dl.voicebuddy.jyu.app, creates
# the GitHub release v<version>, and only then points every channel's
# manifest at it, which is when apps and the website's downloads see it.
#
#   HEX_TEAM_ID=<team> HEX_NOTARY_KEY=<.p8 path> HEX_NOTARY_KEY_ID=<id> \
#   HEX_NOTARY_ISSUER=<uuid> CLOUDFLARE_API_TOKEN=<token> \
#   CLOUDFLARE_ACCOUNT_ID=<id> scripts/publish-release.sh
#
# (HEX_NOTARY_PROFILE may replace the three HEX_NOTARY_* keys.) Needs gh
# signed in, wrangler, jq and curl. A version already published stops it
# before anything is built; published files never change.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
version=$(cat "$root/app/version.txt")
notes="$root/docs/features/releases/$version.md"
repo=junyudev/superhex
bucket=voicebuddy-releases
host=https://dl.voicebuddy.jyu.app
app=voicebuddy
# VoiceBuddy publishes no prereleases yet, so every channel follows stable.
channels="stable dev"

die() {
  echo "$*" >&2
  exit 1
}

: "${CLOUDFLARE_API_TOKEN:?Set CLOUDFLARE_API_TOKEN to a token that can write R2}"
: "${CLOUDFLARE_ACCOUNT_ID:?Set CLOUDFLARE_ACCOUNT_ID}"
[ -f "$notes" ] || die "Write the release notes at docs/features/releases/$version.md first."
published=$(curl -fsS "$host/$app/desktop/stable.json" 2>/dev/null | jq -r '.release.version' || true)
[ "$published" != "$version" ] || die "VoiceBuddy $version is already published. Raise app/version.txt."
if gh release view "v$version" --repo "$repo" >/dev/null 2>&1; then
  die "GitHub release v$version already exists."
fi
commit=$(git -C "$root" rev-parse HEAD)
windows_run=$(gh run list --repo "$repo" --workflow voicebuddy-windows.yml --commit "$commit" \
  --status success --limit 1 --json databaseId --jq '.[0].databaseId // empty')
[ -n "$windows_run" ] ||
  die "Build Windows from $commit first: gh workflow run voicebuddy-windows.yml --repo $repo --ref dev"

work=$(mktemp -d "${TMPDIR:-/tmp}/voicebuddy-publish.XXXXXX")
trap 'rm -rf "$work"' EXIT HUP INT TERM
gh run download "$windows_run" --repo "$repo" --dir "$work/windows" >&2

HEX_BUILD_CHANNEL=stable "$root/scripts/release-app.sh" >&2
dmg="$root/dist/voicebuddy-$version-macos-arm64.dmg"
zip="$root/dist/voicebuddy-$version-macos-arm64.zip"

# Uploads <file> once as files/<sha256>/<name> and prints its manifest target.
put() {
  sha=$(shasum -a 256 "$1" | cut -d' ' -f1)
  key="$app/files/$sha/$2"
  if ! curl -fsSI "$host/$key" >/dev/null 2>&1; then
    wrangler r2 object put "$bucket/$key" --remote --file "$1" --content-type "$3" \
      --content-disposition "attachment; filename=\"$2\"" \
      --cache-control "public, max-age=31536000, immutable" >&2
  fi
  jq -n --arg url "/$key" --argjson size "$(stat -f%z "$1")" --arg sha256 "$sha" \
    '{url: $url, size: $size, sha256: $sha256}'
}
update=$(put "$zip" VoiceBuddy.zip application/zip)
download=$(put "$dmg" VoiceBuddy.dmg application/x-apple-diskimage)
targets=$(jq -n --argjson update "$update" --argjson download "$download" \
  '{"macos-arm64": $update, "macos-arm64-dmg": $download}')
setups=
for arch in x64 arm64; do
  build="$work/windows/voicebuddy-windows-$arch"
  setup="$build/voicebuddy-setup-$version-windows-$arch.exe"
  [ -f "$setup" ] || die "The Windows run $windows_run has no $arch installer."
  exe=$(put "$build/voicebuddy-$version-windows-$arch.exe" voicebuddy.exe application/vnd.microsoft.portable-executable)
  cli=$(put "$build/voicebuddy-$version-windows-$arch.com" voicebuddy.com application/octet-stream)
  installer=$(put "$setup" VoiceBuddySetup.exe application/vnd.microsoft.portable-executable)
  targets=$(printf '%s' "$targets" | jq --arg arch "$arch" --argjson exe "$exe" --argjson cli "$cli" \
    --argjson setup "$installer" '. + {("windows-" + $arch): $exe,
      ("windows-" + $arch + "-cli"): $cli, ("windows-" + $arch + "-setup"): $setup}')
  setups="$setups $setup"
done

# shellcheck disable=SC2086 # one argument per installer
gh release create "v$version" "$dmg" $setups --repo "$repo" --target "$commit" \
  --title "VoiceBuddy $version" --notes-file "$notes" >&2

for channel in $channels; do
  jq -n --arg channel "$channel" --arg version "$version" \
    --argjson sequence "$(date +%s)" --arg at "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
    --arg notes "https://github.com/$repo/releases/tag/v$version" \
    --argjson targets "$targets" '{
      schema: 1, app: "voicebuddy", artifact: "desktop", channel: $channel,
      sequence: $sequence, published_at: $at,
      release: {
        version: $version, notes_url: $notes, rollout_percent: 100, required: false,
        targets: $targets, distributions: [{kind: "direct"}]
      }
    }' > "$work/$channel.json"
  wrangler r2 object put "$bucket/$app/desktop/$channel.json" --remote --file "$work/$channel.json" \
    --content-type application/json --cache-control no-cache >&2
done

live=$(curl -fsS "$host/$app/desktop/stable.json?v=$version" | jq -r '.release.version')
[ "$live" = "$version" ] || die "The stable manifest still names $live."
echo "Published VoiceBuddy $version: https://voicebuddy.jyu.app/download/mac, /download/windows"
