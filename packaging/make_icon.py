"""Draw the Learning Circles icon and write it in every form the app needs.

    python3 packaging/make_icon.py [out_dir]     (default: assets/)

Writes icon.png (1024 px, for macOS), icon-256.png (the window icon),
icon-<n>.png for the small sizes and icon.ico (Windows, 16-256 px).

The design: a white rounded tile; on it the repeat circles of the app as
coloured rings (6 months, 1 month, 1 week, 1 day, 10 minutes, learn now),
and in the centre a small, slightly tilted index card.
Plain Python only (no extra packages), so it runs anywhere.
"""
import math
import os
import struct
import sys
import zlib

OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "..", "assets")

# Rings outside in: the colours of the app's circles.
RINGS = [
    (0.400, (214, 80, 140)),   # 6 months
    (0.350, (22, 158, 160)),   # 1 month
    (0.300, (150, 95, 215)),   # 1 week
    (0.250, (214, 172, 20)),   # 1 day
    (0.200, (240, 140, 40)),   # 10 minutes
]
CENTRE = (0.150, (58, 120, 230))  # learn now
GAP = 0.010                        # white gap between rings
TILE = 0.86                        # tile size (share of the icon)
RADIUS = 0.20                      # tile corner radius
CARD_W, CARD_H, CARD_R = 0.200, 0.140, 0.016
CARD_TILT = math.radians(-8)
INK = (40, 44, 58)
RULE = (196, 212, 236)
PAPER = (255, 254, 247)


def cover(d, aa):
    """How much of a pixel is inside an edge at signed distance d (negative = inside)."""
    return max(0.0, min(1.0, 0.5 - d / aa))


def box(x, y, hw, hh, r):
    qx = abs(x) - hw + r
    qy = abs(y) - hh + r
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r


def over(col, c, a):
    return [col[k] * (1 - a) + c[k] * a for k in range(3)]


def render(n):
    aa = 1.4 / n
    ct, st = math.cos(CARD_TILT), math.sin(CARD_TILT)
    rows = []
    for j in range(n):
        row = bytearray([0])
        y = (j + 0.5) / n - 0.5
        for i in range(n):
            x = (i + 0.5) / n - 0.5
            shadow = cover(box(x, y - 0.014, TILE / 2, TILE / 2, RADIUS), 0.035) * 0.25
            tile = cover(box(x, y, TILE / 2, TILE / 2, RADIUS), aa)
            if tile <= 0.0 and shadow <= 0.0:
                row += b"\0\0\0\0"
                continue
            # The tile: white with a faint cool shade towards the bottom.
            shade = 0.04 * (y + 0.5)
            col = [255 - 14 * shade * 10, 255 - 10 * shade * 10, 255 - 4 * shade * 10]
            d = math.hypot(x, y)
            # Rings: each a band from its radius in to the next one, with a white gap.
            radii = [r for r, _ in RINGS] + [CENTRE[0]]
            for k, (r, c) in enumerate(RINGS):
                inner = radii[k + 1] + GAP
                a = cover(d - r, aa) * (1 - cover(d - inner, aa))
                if a > 0:
                    col = over(col, c, a)
            col = over(col, CENTRE[1], cover(d - CENTRE[0], aa))
            # The index card, tilted, with a soft shadow.
            cx, cy = x * ct + y * st, -x * st + y * ct
            sx, sy = (x - 0.006) * ct + (y - 0.012) * st, -(x - 0.006) * st + (y - 0.012) * ct
            col = over(col, (20, 30, 60), cover(box(sx, sy, CARD_W / 2, CARD_H / 2, CARD_R), 0.02) * 0.35)
            card = cover(box(cx, cy, CARD_W / 2, CARD_H / 2, CARD_R), aa)
            if card > 0:
                pc = list(PAPER)
                top = -CARD_H / 2 + 0.038
                # A blue headline rule and three faint lines.
                if n >= 48:
                    pc = over(pc, (58, 120, 230), cover(abs(cy - top) - 0.006, aa))
                    for k in range(1, 4):
                        ly = top + k * 0.025
                        pc = over(pc, RULE, cover(abs(cy - ly) - 0.003, aa) * cover(abs(cx) - CARD_W / 2 + 0.018, aa))
                    # A dot for the card's number corner, in ink.
                    pc = over(pc, INK, cover(math.hypot(cx + CARD_W / 2 - 0.028, cy - top + 0.019) - 0.008, aa))
                else:
                    pc = over(pc, (58, 120, 230), cover(abs(cy - top) - 0.011, aa))
                col = over(col, pc, card)
            alpha = tile + shadow * (1 - tile)
            out = [v * tile / alpha for v in col]
            row += bytes([max(0, min(255, int(round(v)))) for v in out] + [int(round(alpha * 255))])
        rows.append(bytes(row))
    return rows


def png(n, rows):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(b"".join(rows), 9))
        + chunk(b"IEND", b"")
    )


def main():
    os.makedirs(OUT, exist_ok=True)
    images = {}
    for n in (1024, 256, 128, 64, 48, 32, 16):
        images[n] = png(n, render(n))
    with open(os.path.join(OUT, "icon.png"), "wb") as f:
        f.write(images[1024])
    for n in (256, 64, 32):
        with open(os.path.join(OUT, f"icon-{n}.png"), "wb") as f:
            f.write(images[n])
    # Windows .ico with PNG images inside (Windows Vista and later).
    sizes = [16, 32, 48, 64, 128, 256]
    head = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    entries, blobs = b"", b""
    for n in sizes:
        data = images[n]
        entries += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(data), offset + len(blobs))
        blobs += data
    with open(os.path.join(OUT, "icon.ico"), "wb") as f:
        f.write(head + entries + blobs)
    print("icon written to", os.path.abspath(OUT))


if __name__ == "__main__":
    main()
