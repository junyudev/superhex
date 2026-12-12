#!/usr/bin/env python3
"""Draws every VoiceBuddy icon from one bear.

Writes the masters in assets/brand/, the macOS Icon Composer layers in
app/AppIcon.icon, the Linux hicolor PNGs, the Windows .ico and tray mark, the
Linux symbolic tray icon, and the macOS menu-bar templates. Needs rsvg-convert
(librsvg) and ImageMagick's `magick`. Run from anywhere:

    python3 scripts/voicebuddy-icons.py
"""
import math
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP_ID = "app.jyu.voicebuddy"
MANAGED = "X-Hex-Managed=true"
TOP, BOTTOM, GLOW = "#6C8DFF", "#5A41F0", "#FF8FD0"

# The bear in its own frame: head and round ears around the origin, the face
# screen cut out lower right (Inkscape's union and difference of a rounded
# rectangle, two circles, and the screen).
HEAD = "M -262 -380 A 118 118 0 0 0 -380 -262 A 118 118 0 0 0 -353.09 -187.28 C -382.84 -138.66 -400 -81.41 -400 -20 L -400 20 C -400 197.27 -257.27 340 -80 340 L 80 340 C 257.27 340 400 197.27 400 20 L 400 -20 C 400 -81.41 382.84 -138.66 353.09 -187.28 A 118 118 0 0 0 380 -262 A 118 118 0 0 0 262 -380 A 118 118 0 0 0 164.85 -328.63 C 137.83 -335.99 109.41 -340 80 -340 L -80 -340 C -109.34 -340 -137.71 -336.01 -164.67 -328.67 A 118 118 0 0 0 -262 -380 z M -100 -150 L 160 -150 C 270.79 -150 360 -60.79 360 50 L 360 70 C 360 180.79 270.79 270 160 270 L -100 270 C -210.79 270 -300 180.79 -300 70 L -300 50 C -300 -60.79 -210.79 -150 -100 -150 z "
# The same head without the face screen, for the one-colour mark.
SILHOUETTE = "M -262 -380 A 118 118 0 0 0 -380 -262 A 118 118 0 0 0 -353.09 -187.28 C -382.84 -138.66 -400 -81.41 -400 -20 L -400 20 C -400 197.27 -257.27 340 -80 340 L 80 340 C 257.27 340 400 197.27 400 20 L 400 -20 C 400 -81.41 382.84 -138.66 353.09 -187.28 A 118 118 0 0 0 380 -262 A 118 118 0 0 0 262 -380 A 118 118 0 0 0 164.85 -328.63 C 137.83 -335.99 109.41 -340 80 -340 L -80 -340 C -109.34 -340 -137.71 -336.01 -164.67 -328.67 A 118 118 0 0 0 -262 -380 z "
EYES = ((-150, -50, 84, 170), (140, -50, 84, 170))
# Peeking in from the lower right, as WorkBuddy's cat does.
POSE = "translate(610 700) rotate(-26) scale(0.88)"


def pill(x, y, w, h):
    r = w / 2
    return f"M{x} {y + r}A{r} {r} 0 0 1 {x + w} {y + r}V{y + h - r}A{r} {r} 0 0 1 {x} {y + h - r}Z"


def svg(body, defs="", size=1024):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" width="{size}" height="{size}">'
        f"<defs>{defs}</defs>{body}</svg>\n"
    )


BODY = (
    '<linearGradient id="body" gradientUnits="userSpaceOnUse" x1="-300" y1="-500" x2="250" y2="350">'
    '<stop offset="0" stop-color="#fff" stop-opacity=".8"/><stop offset=".55" stop-color="#fff"/></linearGradient>'
)
GLOW_GRADIENT = (
    f'<radialGradient id="glow"><stop offset="0" stop-color="{GLOW}" stop-opacity=".6"/>'
    f'<stop offset="1" stop-color="{GLOW}" stop-opacity="0"/></radialGradient>'
)


def head():
    return f'<path transform="{POSE}" fill="url(#body)" d="{HEAD}"/>'


def eyes():
    rects = "".join(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{w / 2}"/>' for x, y, w, h in EYES)
    return f'<g transform="{POSE}" fill="#fff">{rects}</g>'


def waves():
    """Two arcs beside the upper ear: the buddy is listening."""
    c, s = math.cos(math.radians(-26)), math.sin(math.radians(-26))
    cx, cy = 610 + 0.88 * (262 * c + 262 * s), 700 + 0.88 * (262 * s - 262 * c)
    arcs = []
    for r in (170, 245):
        a0, a1 = math.radians(-80), math.radians(-20)
        arcs.append(
            f'<path d="M {cx + r * math.cos(a0):.1f} {cy + r * math.sin(a0):.1f} '
            f'A {r} {r} 0 0 1 {cx + r * math.cos(a1):.1f} {cy + r * math.sin(a1):.1f}"/>'
        )
    return f'<g fill="none" stroke="#fff" stroke-width="34" stroke-linecap="round">{"".join(arcs)}</g>'


def glow():
    return '<circle cx="800" cy="1060" r="400" fill="url(#glow)"/>'


def icon(small=False, radius=229):
    """The full-colour tile; `small` drops the sound waves, which blur below 48 px."""
    defs = (
        f'<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{TOP}"/>'
        f'<stop offset="1" stop-color="{BOTTOM}"/></linearGradient>{GLOW_GRADIENT}{BODY}'
        f'<clipPath id="tile"><rect width="1024" height="1024" rx="{radius}"/></clipPath>'
    )
    body = (
        f'<g clip-path="url(#tile)"><rect width="1024" height="1024" fill="url(#bg)"/>{glow()}'
        f'{"" if small else waves()}{head()}{eyes()}</g>'
    )
    return svg(body, defs)


def mark(fill="#000", size=36, dot=False, comment=""):
    """The whole head with its eyes cut out, in one colour; `dot` adds the
    recording dot with a clear gap around it."""
    holes = "".join(pill(*eye) for eye in EYES)
    pose = f"translate({size / 2} {size / 2}) rotate(-12) scale({size / 1180:.5f}) translate(0 30)"
    shape = f'<path transform="{pose}" fill="{fill}" fill-rule="evenodd" d="{SILHOUETTE}{holes}"/>'
    if not dot:
        return svg(comment + shape, size=size)
    r = size * 0.17
    c = size - r
    cut = (
        f'<mask id="gap" maskUnits="userSpaceOnUse" x="0" y="0" width="{size}" height="{size}">'
        f'<rect width="{size}" height="{size}" fill="#fff"/><circle cx="{c:.2f}" cy="{c:.2f}" r="{r + size * 0.075:.2f}"/></mask>'
    )
    return svg(f'<g mask="url(#gap)">{shape}</g><circle cx="{c:.2f}" cy="{c:.2f}" r="{r:.2f}" fill="{fill}"/>', cut, size)


def symbolic():
    """The tray's symbolic icon: KDE recolours it through its stylesheet and
    other hosts through the -symbolic name, so it is plain paths only."""
    holes = "".join(pill(*eye) for eye in EYES)
    pose = "translate(16 16) rotate(-12) scale(0.02712) translate(0 30)"
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">\n'
        "  <!--\n"
        "    VoiceBuddy's tray mark as a symbolic icon: the bear's head with its eyes\n"
        "    cut out, drawn in the panel's text color.\n"
        "\n"
        "    Plasma 6 loads this icon name with the panel's own palette and recolors it\n"
        "    through KDE's current-color-scheme stylesheet. GNOME's AppIndicator\n"
        "    extension and Waybar recolor it because its name ends in -symbolic, not\n"
        "    through that stylesheet. Hosts that do not recolor it show this default,\n"
        "    chosen like the tray pixmap from the desktop's color-scheme preference.\n"
        "\n"
        f"    {MANAGED}\n"
        "  -->\n"
        '  <style id="current-color-scheme" type="text/css">.ColorScheme-Text { color:#ffffff; }</style>\n'
        f'  <path class="ColorScheme-Text" fill="currentColor" fill-rule="evenodd" transform="{pose}" d="{SILHOUETTE}{holes}"/>\n'
        "</svg>\n"
    )


def write(path, text):
    path = ROOT / path
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    return path


def rasterize(source, size, out, comment=None):
    out = ROOT / out
    out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), str(source), "-o", str(out)], check=True)
    command = ["magick", str(out), "-define", "png:exclude-chunks=date,time,gAMA,cHRM,bKGD,iCCP,sRGB,tIME"]
    if comment:
        command += ["-set", "comment", comment]
    subprocess.run(command + [f"PNG32:{out}"], check=True)
    return out


def main():
    full = write("assets/brand/voicebuddy.svg", icon())
    small = write("assets/brand/voicebuddy-small.svg", icon(small=True))
    write("assets/brand/voicebuddy-mark.svg", mark(size=1024))

    # macOS: Icon Composer layers over icon.json's gradient fill.
    layers = ROOT / "app/AppIcon.icon/Assets"
    for old in layers.glob("*"):
        old.unlink()
    write("app/AppIcon.icon/Assets/Head.svg", svg(head(), BODY))
    write("app/AppIcon.icon/Assets/Eyes.svg", svg(eyes()))
    write("app/AppIcon.icon/Assets/Waves.svg", svg(waves()))
    write("app/AppIcon.icon/Assets/Glow.svg", svg(glow(), GLOW_GRADIENT))

    # macOS menu bar templates (18 pt at 2x).
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        (tmp / "idle.svg").write_text(mark())
        (tmp / "recording.svg").write_text(mark(dot=True))
        rasterize(tmp / "idle.svg", 36, "assets/icons/menubar-idle@2x.png")
        rasterize(tmp / "recording.svg", 36, "assets/icons/menubar-recording@2x.png")

        # Linux hicolor icons, marked as managed copies (src/linux/icons.rs).
        for size in (16, 24, 32, 48, 64, 128, 256, 512):
            source = small if size <= 32 else full
            rasterize(source, size, f"packaging/linux/icons/hicolor/{size}x{size}/apps/{APP_ID}.png", MANAGED)
        write(f"resources/linux/{APP_ID}-symbolic.svg", symbolic())

        # Windows: the executable/taskbar icon and the white tray mark (raw RGBA).
        frames = []
        for size in (256, 64, 48, 40, 32, 24, 20, 16):
            frame = tmp / f"ico-{size}.png"
            subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), str(small if size <= 32 else full), "-o", str(frame)], check=True)
            frames.append(str(frame))
        subprocess.run(["magick", *frames, str(ROOT / "resources/windows/voicebuddy.ico")], check=True)
        (tmp / "tray.svg").write_text(mark("#fff", size=32))
        subprocess.run(["rsvg-convert", "-w", "32", "-h", "32", str(tmp / "tray.svg"), "-o", str(tmp / "tray.png")], check=True)
        subprocess.run(["magick", str(tmp / "tray.png"), "-depth", "8", f"RGBA:{ROOT / 'resources/windows/tray-32.rgba'}"], check=True)

    rasterize(full, 192, ".github/assets/voicebuddy-icon.png")


if __name__ == "__main__":
    main()
