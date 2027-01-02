"""Makes crates/compose/fonts/SkewIcons.ttf: the signs of Phosphor Icons (MIT) that Skew uses, under the code points that the
icon font of Windows has for the same meaning, so that a view asks for a sign without knowing which font draws it. Our own
signs, those of kinds of apps, begin at U+E000. Needs fonttools and the package @phosphor-icons/web:
    npm pack @phosphor-icons/web && tar xzf *.tgz && python3 -I icons.py package"""
import json, pathlib, sys
from fontTools import subset, ttLib
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.pens.transformPen import TransformPen

SIGNS = {
    0xE701: "wifi-high", 0xE702: "bluetooth", 0xE706: "sun", 0xE707: "map-pin", 0xE708: "moon", 0xE70D: "caret-down", 0xE70E: "caret-up",
    0xE70F: "pencil-simple", 0xE710: "plus", 0xE711: "x", 0xE712: "dots-three", 0xE713: "gear-six", 0xE718: "push-pin", 0xE719: "storefront",
    0xE71A: "stop", 0xE71B: "link-simple", 0xE71D: "squares-four", 0xE71F: "minus", 0xE720: "microphone", 0xE721: "magnifying-glass",
    0xE722: "camera", 0xE72A: "arrow-right", 0xE72B: "arrow-left", 0xE72C: "arrow-clockwise", 0xE72E: "lock-simple", 0xE737: "app-window",
    0xE73E: "check", 0xE73F: "corners-in", 0xE740: "corners-out", 0xE74D: "trash", 0xE74E: "floppy-disk", 0xE74F: "speaker-x",
    0xE765: "keyboard", 0xE767: "speaker-high", 0xE768: "play.f", 0xE769: "pause.f", 0xE76B: "caret-left", 0xE76C: "caret-right",
    0xE770: "desktop", 0xE771: "paint-brush", 0xE774: "globe", 0xE776: "person-arms-spread", 0xE777: "arrow-counter-clockwise",
    0xE77A: "push-pin-slash", 0xE77B: "user", 0xE77F: "clipboard", 0xE783: "warning-circle", 0xE786: "slideshow", 0xE787: "calendar-blank",
    0xE7A6: "arrow-u-up-right", 0xE7A7: "arrow-u-up-left", 0xE7AC: "arrow-square-out", 0xE7AD: "arrow-clockwise", 0xE7BA: "warning",
    0xE7E8: "power", 0xE7F0: "closed-captioning", 0xE7F4: "monitor", 0xE7F5: "speaker-hifi", 0xE7F6: "headphones", 0xE80F: "house",
    0xE823: "clock", 0xE839: "network", 0xE890: "eye", 0xE892: "skip-back.f", 0xE893: "skip-forward.f", 0xE896: "download-simple",
    0xE8A3: "plus", 0xE8A5: "file-text", 0xE8A7: "app-window", 0xE8B2: "film-strip", 0xE8B7: "folder", 0xE8B9: "image", 0xE8BB: "x",
    0xE8C6: "scissors", 0xE8C8: "copy", 0xE8D2: "text-aa", 0xE8D6: "music-notes", 0xE8D7: "key", 0xE8E5: "folder-open", 0xE8EE: "repeat",
    0xE8EF: "calculator", 0xE916: "timer", 0xE921: "minus", 0xE922: "square", 0xE923: "cards", 0xE943: "code", 0xE945: "lightning",
    0xE946: "info", 0xE950: "cpu", 0xE964: "memory", 0xE968: "arrows-down-up", 0xE992: "speaker-none", 0xE993: "speaker-low",
    0xE994: "speaker-low", 0xE995: "speaker-high", 0xE9D5: "list-checks", 0xEA18: "shield-check", 0xEA8F: "bell", 0xEA99: "broom",
    0xEB5E: "wifi-none", 0xE872: "wifi-low", 0xE873: "wifi-low", 0xE874: "wifi-medium", 0xEC0A: "leaf", 0xEC15: "screencast", 0xEC4A: "gauge",
    0xEC4F: "music-notes", 0xED1A: "eye-slash", 0xED3C: "rewind", 0xED3D: "fast-forward", 0xEDA2: "hard-drives", 0xEEA0: "memory",
    0xEF3C: "eyedropper", 0xEFA5: "mouse-simple", 0xF08C: "moon-stars", 0xF0E3: "tray", 0xF272: "target", 0xF384: "wifi-slash", 0xF3B1: "sign-out",
    0xF5B0: "play.f", 0xF8AC: "skip-back.f", 0xF8AD: "skip-forward.f", 0xF8AE: "pause.f",
}
# Battery from empty to full, and the same while it is charged.
for i, c in enumerate([*range(0xE850, 0xE85A), 0xE83F]):
    SIGNS[c] = "battery-" + ("empty" if i < 1 else "low" if i < 4 else "medium" if i < 7 else "high" if i < 10 else "full")
for c in [*range(0xE85A, 0xE863), 0xE83E, 0xEA93]:
    SIGNS[c] = "battery-charging"
# Kinds of apps, filled. Their order is that of `Kind` in crates/core/src/kinds.rs.
KINDS = ["app-window", "folder", "compass", "music-notes", "envelope-simple", "brackets-curly", "chat-circle", "note-pencil", "image", "terminal",
         "pulse", "storefront", "gear-six", "film-strip", "calculator", "map-pin", "paint-brush", "table", "clock", "file-text", "presentation",
         "game-controller", "calendar-blank", "video-camera", "book-open", "cloud", "phone", "robot", "cube", "shield-check", "file-zip", "microphone"]
for i, n in enumerate(KINDS):
    SIGNS[0xE000 + i] = n + ".f"
SIGNS[0xE0F0] = "arrow-elbow-down-left"
SIGNS[0xE0F1] = "square-split-horizontal"

SCALE, MIDDLE = 1.14, 448


def main(package):
    here = pathlib.Path(__file__).resolve().parent.parent
    src = {}
    for style, file in (("regular", "Phosphor"), ("fill", "Phosphor-Fill")):
        font = ttLib.TTFont(f"{package}/src/{style}/{file}.ttf")
        names = {}
        for icon in json.loads(pathlib.Path(f"{package}/src/{style}/selection.json").read_text())["icons"]:
            for n in icon["properties"]["name"].split(","):
                names[n.strip()] = icon["properties"]["code"]
        src[style] = (font, font.getBestCmap(), font.getGlyphSet(), names)
    from fontTools.fontBuilder import FontBuilder
    fb = FontBuilder(1024, isTTF=True)
    order, cmap, glyphs, widths = [".notdef"], {}, {".notdef": TTGlyphPen(None).glyph()}, {".notdef": (1024, 0)}
    for code, name in sorted(SIGNS.items()):
        fill = name.endswith(".f")
        font, chars, all_, names = src["fill" if fill else "regular"]
        name = name.removesuffix(".f")
        g = chars[names.get(name + "-fill", names.get(name))] if fill else chars[names[name]]
        rec, pen = DecomposingRecordingPen(all_), TTGlyphPen(None)
        all_[g].draw(rec)
        # A little larger than drawn, around the middle of the square, to match the signs of Windows.
        rec.replay(TransformPen(pen, (SCALE, 0, 0, SCALE, 512 * (1 - SCALE), MIDDLE * (1 - SCALE))))
        at = f"u{code:04X}"
        order.append(at)
        cmap[code], glyphs[at], widths[at] = at, pen.glyph(), (1024, 0)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    fb.setupHorizontalMetrics({g: (1024, fb.font["glyf"][g].xMin if hasattr(fb.font["glyf"][g], "xMin") else 0) for g in order})
    up, down = MIDDLE + 512, 512 - MIDDLE
    fb.setupHorizontalHeader(ascent=up, descent=-down)
    fb.setupNameTable({"copyright": "Copyright (c) 2020-2021 Phosphor Icons, MIT License", "familyName": "Skew Icons", "styleName": "Regular"})
    fb.setupOS2(version=4, sTypoAscender=up, sTypoDescender=-down, usWinAscent=up, usWinDescent=down, fsSelection=0xC0)
    fb.setupPost(keepGlyphNames=False)
    fb.save(here / "SkewIcons.ttf")
    print(len(order) - 1, "signs,", (here / "SkewIcons.ttf").stat().st_size, "bytes")


main(sys.argv[1])
