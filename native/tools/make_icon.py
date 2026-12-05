"""Render the Rivet mark (site/public/assets/icon.svg) to app/res/rivet.ico. Run from native/."""
import sys
from PIL import Image, ImageDraw

def cubic(p0, p1, p2, p3, n=24):
    out = []
    for i in range(1, n + 1):
        t = i / n
        a = (1 - t) ** 3; b = 3 * (1 - t) ** 2 * t; c = 3 * (1 - t) * t * t; d = t ** 3
        out.append((a*p0[0]+b*p1[0]+c*p2[0]+d*p3[0], a*p0[1]+b*p1[1]+c*p2[1]+d*p3[1]))
    return out

# Outer contour of the R.
outer = [(19, 16), (33, 16)]
outer += cubic((33, 16), (43, 16), (49, 21), (49, 29))
outer += cubic((49, 29), (49, 35), (46, 39), (41, 41))
outer += [(51, 53), (38, 53), (27, 39), (27, 53), (19, 53)]
# Counter (hole).
hole = [(27, 25), (27, 32), (34, 32)]
hole += cubic((34, 32), (38, 32), (40, 31), (40, 28))
hole += cubic((40, 28), (40, 25), (38, 24), (34, 24))
hole += [(27, 24)]

GREEN = (0xD5, 0xF2, 0x8A, 255)
INK = (0x23, 0x29, 0x1A, 255)

def render(size):
    ss = 8
    S = size * ss
    k = S / 64
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([0, 0, S - 1, S - 1], radius=20 * k, fill=GREEN)
    d.polygon([(x * k, y * k) for x, y in outer], fill=INK)
    d.polygon([(x * k, y * k) for x, y in hole], fill=GREEN)
    d.ellipse([(20 - 2) * k, (13 - 2) * k, (20 + 2) * k, (13 + 2) * k], fill=INK)
    return img.resize((size, size), Image.LANCZOS)

out = sys.argv[1] if len(sys.argv) > 1 else "app/res/rivet.ico"
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
big = render(256)
big.save(out, format="ICO", sizes=[(s, s) for s in sizes], append_images=[render(s) for s in sizes[:-1]])
render(256).save(out.replace(".ico", ".png"))
print("wrote", out)
