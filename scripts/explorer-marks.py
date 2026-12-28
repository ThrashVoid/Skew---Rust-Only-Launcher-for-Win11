# Draws the explorer's marks into explorer/crates/rf-app/assets: the program's icon (a folder with Skew's swirl), the quick look's
# (the swirl under a lens) and the name beside the swirl. Needs Pillow and fontTools.
#   python3 scripts/explorer-marks.py
import math, os
from PIL import Image, ImageDraw
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from icon import blade, BLADES
CORAL, LIGHT, DARK, BACK = (255, 107, 84, 255), (245, 245, 248, 255), (30, 30, 36, 255), (58, 58, 67, 255)
out = os.path.join(os.path.dirname(__file__), "..", "explorer", "crates", "rf-app", "assets")
def swirl(d, x, y, r):
    for i in range(BLADES):
        d.polygon([(x + a * r, y + b * r) for a, b in blade(i)], fill=CORAL if i == 0 else LIGHT)
def folder(size):
    n = size * 8; u = n / 100
    im = Image.new("RGBA", (n, n)); d = ImageDraw.Draw(im)
    def box(l, t, r, b, round, fill): d.rounded_rectangle([l * u, t * u, r * u, b * u], round * u, fill=fill)
    box(4, 12, 50, 50, 10, BACK); box(4, 20, 96, 80, 12, BACK); box(4, 29, 96, 90, 13, DARK)
    # Small ones need all the room there is.
    swirl(d, 50 * u, 59.5 * u, (30 if size <= 24 else 25) * u)
    return im.resize((size, size), Image.LANCZOS)
def lens(size):
    n = size * 8; u = n / 100
    im = Image.new("RGBA", (n, n)); d = ImageDraw.Draw(im)
    d.line([(66 * u, 66 * u), (88 * u, 88 * u)], fill=CORAL, width=int(13 * u))
    d.ellipse([81.5 * u, 81.5 * u, 94.5 * u, 94.5 * u], fill=CORAL)
    d.ellipse([4 * u, 4 * u, 80 * u, 80 * u], fill=DARK, outline=LIGHT, width=int(6 * u))
    swirl(d, 42 * u, 42 * u, 27 * u)
    return im.resize((size, size), Image.LANCZOS)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
for name, draw in ("skewfiles", folder), ("skewlook", lens):
    all = [draw(s) for s in sizes]
    all[-1].save(os.path.join(out, name + ".ico"), sizes=[(s, s) for s in sizes], append_images=all[:-1])
hexed = lambda c: "#%02x%02x%02x" % c[:3]
def shapes(x, y, r, light):
    return "".join('<path fill="%s" d="M%sZ"/>' % (hexed(CORAL) if i == 0 else light, "L".join("%.1f %.1f" % (x + a * r, y + b * r) for a, b in blade(i))) for i in range(BLADES))
def write(name, w, h, body):
    with open(os.path.join(out, name), "w", newline="\n") as f:
        f.write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 %d %d">%s</svg>\n' % (w, h, body))
rect = lambda l, t, r, b, k, c: '<rect x="%d" y="%d" width="%d" height="%d" rx="%d" fill="%s"/>' % (l, t, r - l, b - t, k, hexed(c))
write("skewfiles-small.svg", 1000, 1000, rect(40, 120, 500, 500, 100, BACK) + rect(40, 200, 960, 800, 120, BACK) + rect(40, 290, 960, 900, 130, DARK) + shapes(500, 595, 300, hexed(LIGHT)))
# The name beside the swirl; the app paints the letters and two blades (#f2f0ec) in the colour of its text.
font = TTFont(os.path.join(out, "fonts", "BricolageGrotesque96pt-SemiBold.otf"))
glyphs, names, scale, x, letters = font.getGlyphSet(), font.getBestCmap(), 900 / font["head"].unitsPerEm, 1080, ""
for c in "Skew":
    pen = SVGPathPen(glyphs, lambda v: "%.1f" % v)
    glyphs[names[ord(c)]].draw(TransformPen(pen, (scale, 0, 0, -scale, x, 810)))
    letters += pen.getCommands(); x += glyphs[names[ord(c)]].width * scale
write("skewfiles-wordmark.svg", int(x) + 20, 1000, shapes(500, 500, 460, "#f2f0ec") + '<path fill="#f2f0ec" d="%s"/>' % letters)
