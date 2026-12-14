#!/usr/bin/env python3
# Generate the basalt logo PNGs for the bar tab from the engine's own
# favicon geometry (served at /web/favicon.svg, hardcoded here).
#
# The SVG has no background and no stroke: seven hexagons with ~1 unit of
# empty gap between them, edge cells touching the viewBox border. The icon
# recipe the user asked for: keep a white contour around the cells (so the
# comb never fuses into one blob), then nothing beyond it - the canvas
# outside the contour stays fully transparent.
#
# Pipeline: rasterize at 576 px (12x the 48 px target) - first the dilation
# of every cell filled white, then the cells in their real colors - then
# box-downsample 12x12 with premultiplied alpha for clean edges.
# Two versions, mirroring the favicon's prefers-color-scheme pair:
#   basalt-logo-48.png      light scheme (dark slate cells)
#   basalt-logo-48-dark.png dark scheme (light slate cells)
import zlib, struct, sys

# viewBox 0.02 0.02 63.96 63.96 -> work in a 0..64 space.
CELLS = [
    [(53.67,20.10),(63.98,26.05),(63.98,37.95),(53.67,43.90),(43.36,37.95),(43.36,26.05)],
    [(42.83,38.87),(53.13,44.81),(53.13,56.72),(42.83,62.66),(32.52,56.72),(32.52,44.81)],
    [(21.17,38.87),(31.48,44.81),(31.48,56.72),(21.17,62.66),(10.87,56.72),(10.87,44.81)],
    [(10.33,20.10),(20.64,26.05),(20.64,37.95),(10.33,43.90),(0.02,37.95),(0.02,26.05)],
    [(21.17,1.34),(31.48,7.29),(31.48,19.19),(21.17,25.14),(10.87,19.19),(10.87,7.29)],
    [(42.83,1.34),(53.13,7.29),(53.13,19.19),(42.83,25.14),(32.52,19.19),(32.52,7.29)],
]
EMBER_CELL = [(32.00,20.10),(42.31,26.05),(42.31,37.95),(32.00,43.90),(21.69,37.95),(21.69,26.05)]
FILLS_LIGHT = ["#4A5560","#3A444E","#4A5560","#3A444E","#5A6670","#4A5560"]
FILLS_DARK  = ["#7C8893","#6B7782","#7C8893","#6B7782","#8E9AA5","#7C8893"]
EMBER = [(0.0,(0xFF,0xC5,0x66)),(0.55,(0xF2,0x66,0x2B)),(1.0,(0xC9,0x46,0x1C))]

DILATE = 0.55   # stroke half-width in viewBox units (1 unit ~ 4.5 px at 48)
PAD = 0.95      # white contour sticks this far past the cells; nothing beyond
R = 576         # raster resolution: 12 px per target px, box-downsampled
T = 48          # target size

def hexrgb(s):
    s = s.lstrip("#")
    return tuple(int(s[i:i+2], 16) for i in (0, 2, 4))

def dilate(poly, w):
    cx = sum(p[0] for p in poly) / len(poly)
    cy = sum(p[1] for p in poly) / len(poly)
    # apothem: center -> closest edge midpoint (vertices sit farther out)
    n = len(poly)
    r_in = min(
        ((poly[i][0]+poly[(i+1) % n][0])/2 - cx)**2 +
        ((poly[i][1]+poly[(i+1) % n][1])/2 - cy)**2
        for i in range(n)) ** 0.5
    s = (r_in + w) / r_in
    return [(cx + (p[0]-cx)*s, cy + (p[1]-cy)*s) for p in poly]

def spans_for(poly):
    # scanline spans for a convex polygon at resolution R in viewBox coords
    # [0,64]+PAD mapping: px_x = (x + PAD) * R / (64 + 2*PAD)
    K = R / (64 + 2*PAD)
    rows = {}
    n = len(poly)
    for i in range(n):
        x0, y0 = poly[i]
        x1, y1 = poly[(i+1) % n]
        r0, r1 = int((y0+PAD)*K), int((y1+PAD)*K)
        if r0 == r1:
            continue
        step = (x1-x0)/(r1-r0)
        x = (x0+PAD)*K
        lo, hi = sorted((r0, r1))
        for r in range(lo, min(hi, R-1)+1):
            rows.setdefault(r, []).append(x + step*(r-r0))
            x += step
    return {r: (min(xs), max(xs)) for r, xs in rows.items()}

def paint(buf, spans, rgb):
    for r, (a, b) in spans.items():
        a = max(0, int(a)); b = min(R, int(round(b)))
        row = buf[r]
        for c in range(a, b):
            row[c] = rgb + (255,)

def ember_at(poly, x, y):
    # objectBoundingBox linear gradient (0,0)->(1,1): t averages both axes
    xs = [p[0] for p in poly]; ys = [p[1] for p in poly]
    t = ((x-min(xs))/(max(xs)-min(xs)) + (y-min(ys))/(max(ys)-min(ys))) / 2
    for (t0, c0), (t1, c1) in zip(EMBER, EMBER[1:]):
        if t <= t1 or t1 == 1.0:
            f = 0.0 if t1 == t0 else min(1.0, max(0.0, (t-t0)/(t1-t0)))
            return tuple(round(c0[k] + (c1[k]-c0[k])*f) for k in range(3))

def paint_ember(buf, poly):
    K = R / (64 + 2*PAD)
    xs = [p[0] for p in poly]; ys = [p[1] for p in poly]
    # normalize the winding sign so the half-plane test is winding-agnostic
    n = len(poly)
    area = sum(poly[i][0]*poly[(i+1) % n][1] - poly[(i+1) % n][0]*poly[i][1]
               for i in range(n))
    sgn = 1 if area >= 0 else -1
    r0 = max(0, int((min(ys)+PAD)*K)); r1 = min(R-1, int((max(ys)+PAD)*K))
    for r in range(r0, r1+1):
        y = r/K - PAD
        c0 = max(0, int((min(xs)+PAD)*K)); c1 = min(R-1, int((max(xs)+PAD)*K))
        for c in range(c0, c1+1):
            x = c/K - PAD
            inside = True
            for i in range(n):
                ax, ay = poly[i]; bx, by = poly[(i+1) % n]
                if ((bx-ax)*(y-ay) - (by-ay)*(x-ax)) * sgn < 0:
                    inside = False; break
            if inside:
                buf[r][c] = ember_at(poly, x, y) + (255,)

def downsample(buf):
    f = R // T
    out = []
    for tr in range(T):
        row = []
        for tc in range(T):
            sa = sr = sg = sb = 0.0
            for rr in range(tr*f, tr*f+f):
                br = buf[rr]
                for cc in range(tc*f, tc*f+f):
                    r_, g_, b_, a_ = br[cc]
                    sa += a_
                    sr += r_*a_; sg += g_*a_; sb += b_*a_
            if sa == 0:
                row.append((0, 0, 0, 0))
            else:
                na = sa / (f*f)
                row.append((int(sr/sa+0.5), int(sg/sa+0.5), int(sb/sa+0.5), int(na+0.5)))
        out.append(row)
    return out

def write_png(path, px):
    raw = b""
    for row in px:
        raw += b"\x00" + b"".join(struct.pack("4B", *p) for p in row)
    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    png = (b"\x89PNG\r\n\x1a\n"
           + chunk(b"IHDR", struct.pack(">IIBBBBB", T, T, 8, 6, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(raw, 9))
           + chunk(b"IEND", b""))
    open(path, "wb").write(png)

def build(path, fills):
    buf = [[(0, 0, 0, 0) for _ in range(R)] for _ in range(R)]
    all_polys = CELLS + [EMBER_CELL]
    for p in all_polys:
        paint(buf, spans_for(dilate(p, DILATE)), (255, 255, 255))
    for p, f in zip(CELLS, fills):
        paint(buf, spans_for(p), hexrgb(f))
    paint_ember(buf, EMBER_CELL)
    write_png(path, downsample(buf))
    print(path)

if __name__ == "__main__":
    out = sys.argv[1] if len(sys.argv) > 1 else "assets"
    build(f"{out}/basalt-logo-48.png", FILLS_LIGHT)
    build(f"{out}/basalt-logo-48-dark.png", FILLS_DARK)
