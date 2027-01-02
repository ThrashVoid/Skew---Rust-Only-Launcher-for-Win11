# Draws crates/shell/res/skew.ico: the mark of crates/shapes/src/swirl.rs on a dark plate. Needs Pillow.
#   python3 scripts/icon.py
import math, os
from PIL import Image, ImageDraw
BLADES, STEPS, SPAN, FROM, TO, WIDE = 3, 40, math.radians(-156), 0.70, 0.25, 0.185
def blade(n):
    start = 2 * math.pi * n / BLADES - math.pi / 2
    def on(i, side):
        t = i / STEPS
        a, r = start + SPAN * t, FROM + (TO - FROM) * t + side * WIDE * (1 - t) ** 0.6
        return math.cos(a) * r, math.sin(a) * r
    x, y = math.cos(start) * FROM, math.sin(start) * FROM
    head = [start + math.pi - math.pi * k / 16 for k in range(1, 16)]
    return [on(i, 1) for i in range(STEPS + 1)] + [on(i, -1) for i in reversed(range(STEPS))] + [(x + WIDE * math.cos(a), y + WIDE * math.sin(a)) for a in head]
def icon(size):
    n = size * 8
    im = Image.new("RGBA", (n, n))
    d = ImageDraw.Draw(im)
    # Small ones need all the room there is.
    edge, part = (0, 0.96) if size <= 24 else (n // 32, 0.80)
    d.rounded_rectangle([edge, edge, n - 1 - edge, n - 1 - edge], int((n - 2 * edge) * 0.24), fill=(18, 18, 22, 255))
    r = (n / 2 - edge) * part
    for i in range(BLADES):
        d.polygon([(n / 2 + x * r, n / 2 + y * r) for x, y in blade(i)], fill=(255, 107, 84, 255) if i == 0 else (245, 245, 248, 255))
    return im.resize((size, size), Image.LANCZOS)
if __name__ == "__main__":
  sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
  all = [icon(s) for s in sizes]
  out = os.path.join(os.path.dirname(__file__), "..", "crates", "shell", "res", "skew.ico")
  all[-1].save(out, sizes=[(s, s) for s in sizes], append_images=all[:-1])
