"""Draw the Learning Circles icon (the logo's coloured rings on a white tile) as a PNG.

Usage: python3 make_icon.py <out.png> [size]
Plain Python only (no extra packages), so it runs anywhere.
"""
import math
import struct
import sys
import zlib

OUT = sys.argv[1]
N = int(sys.argv[2]) if len(sys.argv) > 2 else 1024

# The rings of the app's logo, outside in: 6 months, 1 week, 10 min, learn now.
RINGS = [(0.40, (214, 80, 140)), (0.30, (150, 95, 215)), (0.20, (240, 140, 40)), (0.10, (58, 120, 230))]
TILE = 0.82          # tile size (share of the icon), like macOS icons
RADIUS = 0.185       # corner radius (share of the icon)


def cover(d, aa):
    """How much of a pixel lies inside an edge at signed distance d (negative = inside)."""
    return max(0.0, min(1.0, 0.5 - d / aa))


def rounded_box(x, y, half, r):
    qx = abs(x) - half + r
    qy = abs(y) - half + r
    out = math.hypot(max(qx, 0.0), max(qy, 0.0))
    return out + min(max(qx, qy), 0.0) - r


rows = []
aa = 1.0 / N * 1.5
for j in range(N):
    row = bytearray([0])
    y = (j + 0.5) / N - 0.5
    for i in range(N):
        x = (i + 0.5) / N - 0.5
        # Soft shadow under the tile.
        sh = cover(rounded_box(x, y - 0.012, TILE / 2, RADIUS), 0.03) * 0.22
        tile = cover(rounded_box(x, y, TILE / 2, RADIUS), aa)
        col = [255.0, 255.0, 255.0]
        dist = math.hypot(x, y)
        for rad, c in RINGS:
            a = cover(dist - rad, aa)
            col = [col[k] * (1 - a) + c[k] * a for k in range(3)]
        alpha = tile + sh * (1 - tile)
        if alpha <= 0:
            row += b"\0\0\0\0"
            continue
        # Shadow is black; blend tile over it.
        out = [col[k] * tile / alpha for k in range(3)]
        row += bytes([int(round(v)) for v in out] + [int(round(alpha * 255))])
    rows.append(bytes(row))


def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 6, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b"")
with open(OUT, "wb") as f:
    f.write(png)
print(f"{OUT}: {N}x{N}")
