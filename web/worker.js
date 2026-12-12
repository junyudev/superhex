// voicebuddy.jyu.app: the static site in public/, and the /download/ links,
// which follow the stable channel's current Mac DMG and Windows installers on
// the download host (docs/features/release.md), so publishing a release never
// redeploys the site.
const DOWNLOADS = "https://dl.voicebuddy.jyu.app";
const MANIFEST = "voicebuddy/desktop/stable.json";
const TARGETS = {
  "/download/mac": "macos-arm64-dmg",
  "/download/windows": "windows-x64-setup",
  "/download/windows-arm64": "windows-arm64-setup",
};

export default {
  async fetch(request, env) {
    const target = TARGETS[new URL(request.url).pathname.replace(/\/$/, "")];
    if (!target) return env.ASSETS.fetch(request);
    const manifest = await env.RELEASES.get(MANIFEST);
    const file = manifest && (await manifest.json()).release?.targets?.[target];
    if (!file) {
      return new Response("VoiceBuddy can't be downloaded right now. Try again soon.", { status: 503 });
    }
    return Response.redirect(new URL(file.url, `${DOWNLOADS}/${MANIFEST}`).href, 302);
  },
};
