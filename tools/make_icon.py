"""B9 icon, design A2 'stream': dark tile whose right edge breaks into square pixels.

Big sizes (48+) are scaled down from a 1024 master; 16/24/32 are drawn pixel by pixel
with a 3x5 font so the letters stay readable in the tray and taskbar.
Usage: python tools/make_icon.py <out_dir>  -> master.png, icon.ico, preview.png
"""
import sys
from PIL import Image, ImageDraw, ImageFilter, ImageChops, ImageFont

S = 1024
CYAN, PINK, AMBER = (0, 229, 200), (255, 63, 180), (255, 176, 32)
GLYPHS = {
    "B": ["11110", "10001", "10001", "11110", "10001", "10001", "11110"],
    "9": ["01110", "10001", "10001", "01111", "00001", "00010", "01100"],
}


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def glow(layer, radius, strength=1.0):
    g = layer.filter(ImageFilter.GaussianBlur(radius))
    if strength != 1.0:
        g.putalpha(g.getchannel("A").point(lambda v: min(255, int(v * strength))))
    return g


def font(size):
    for name in ["seguibl.ttf", "segoeuib.ttf", "arialbd.ttf"]:
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default()

OUT = sys.argv[1]
TOP, BOT = (34, 38, 46), (9, 11, 14)
TILE = (50, 120, 720, 904)      # solid part of the tile (left, top, right, bottom)
RADIUS = 150                    # left corners only; the right side is pixels


def hsh(a, b):
    """Deterministic 0..1 noise for which pixels drop out."""
    n = (a * 374761393 + b * 668265263) & 0xFFFFFFFF
    n = (n ^ (n >> 13)) * 1274126177 & 0xFFFFFFFF
    return ((n ^ (n >> 16)) & 0xFFFF) / 0xFFFF


def gradient(c0, c1, vertical=True, size=S):
    g = Image.new("RGBA", (size, size))
    d = ImageDraw.Draw(g)
    for i in range(size):
        col = lerp(c0, c1, i / size) + (255,)
        d.line([(0, i), (size, i)] if vertical else [(i, 0), (i, size)], fill=col)
    return g


def master():
    x0, y0, x1, y1 = TILE
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    body = Image.new("L", (S, S), 0)
    bd = ImageDraw.Draw(body)
    bd.rounded_rectangle([x0, y0, x1, y1], RADIUS, fill=255)
    bd.rectangle([x0 + RADIUS, y0, x1, y1], fill=255)  # square off the right corners

    # the stream: a grid of square pixels that shrink and drop out to the right
    step = 46
    rows = round((y1 - y0) / step)
    step_y = (y1 - y0) / rows
    sparks = []
    for ci in range(8):
        t = ci / 7
        x = x1 + step * ci
        for ri in range(rows):
            y = y0 + step_y * ri
            mid = abs((y + step_y / 2 - (y0 + y1) / 2) / ((y1 - y0) / 2))
            keep = 1.0 - t * 1.05 - max(0.0, mid - (0.9 - 0.6 * t)) * 1.6
            if hsh(ci, ri) > keep:
                if 0.25 < t < 0.95 and hsh(ri, ci + 11) > 0.86:
                    sparks.append((x, y, t))
                continue
            size = step * (1.0 - 0.55 * t) - 4
            ox = (step - size) / 2
            oy = (step_y - size) / 2
            bd.rectangle([x + ox, y + oy, x + ox + size, y + oy + size], fill=255)
    solid = Image.new("L", (S, S), 0)
    sdr = ImageDraw.Draw(solid)
    sdr.rounded_rectangle([x0, y0, x1, y1], RADIUS, fill=255)
    sdr.rectangle([x0 + RADIUS, y0, x1, y1], fill=255)
    stream = ImageChops.subtract(body, solid)
    img.paste(gradient(TOP, BOT), (0, 0), solid)
    tint = Image.new("RGBA", (S, S))
    tdr = ImageDraw.Draw(tint)
    for x in range(S):
        t = min(1.0, max(0.0, (x - x1) / (S - x1)))
        tdr.line([(x, 0), (x, S)], fill=lerp((44, 49, 60), (92, 34, 78), t) + (255,))
    img.paste(tint, (0, 0), stream)

    # cyan rim on the left, fading out along the top and bottom toward the pixels
    inner = Image.new("L", (S, S), 0)
    idr = ImageDraw.Draw(inner)
    w = 20
    idr.rounded_rectangle([x0 + w, y0 + w, x1 + 400, y1 - w], RADIUS - w, fill=255)
    ring = ImageChops.subtract(body, inner)
    fade = Image.new("L", (S, S), 0)
    fd = ImageDraw.Draw(fade)
    for x in range(S):
        a = 255 if x < 420 else max(0, int(255 * (1 - (x - 420) / (x1 - 420))))
        fd.line([(x, 0), (x, S)], fill=a)
    ring = ImageChops.multiply(ring, fade)
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    layer.paste(gradient(CYAN, (0, 150, 135), vertical=False), (0, 0), ring)
    img.alpha_composite(glow(layer, 14, 0.9))
    img.alpha_composite(layer)

    # a few lit pixels flying off the edge
    sp = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sp)
    colors = [PINK, AMBER, PINK, CYAN, PINK]
    for i, (x, y, t) in enumerate(sparks[:6]):
        size = 30 * (1.0 - 0.5 * t)
        c = colors[i % len(colors)]
        sd.rectangle([x + 8, y + 8, x + 8 + size, y + 8 + size], fill=c + (255,))
    img.alpha_composite(glow(sp, 12, 1.3))
    img.alpha_composite(sp)

    # the B9 dot matrix, cyan to pink
    grid = [GLYPHS["B"][r] + "0" + GLYPHS["9"][r] for r in range(7)]
    cell, rad = 56, 23
    cx, cy = (x0 + x1) / 2 + 6, (y0 + y1) / 2
    ox, oy = cx - 5 * cell, cy - 3 * cell
    lit = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ld, d = ImageDraw.Draw(lit), ImageDraw.Draw(img)
    for r in range(7):
        for c in range(11):
            x, y = ox + c * cell, oy + r * cell
            if grid[r][c] == "1":
                ld.ellipse([x - rad, y - rad, x + rad, y + rad], fill=lerp(CYAN, PINK, c / 10) + (255,))
            else:
                d.ellipse([x - 8, y - 8, x + 8, y + 8], fill=(255, 255, 255, 22))
    img.alpha_composite(glow(lit, 26, 1.5))
    img.alpha_composite(lit)
    return img


# 3x5 letters for the tiny sizes
SMALL = {"B": ["110", "101", "110", "101", "110"], "9": ["111", "101", "111", "001", "111"]}


def tiny(n):
    """Pixel-drawn icon for 16, 24 and 32 px."""
    px = {16: 2, 24: 3, 32: 3, 48: 5}[n]
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # tile: 7 letter columns + 1 margin each side, height 5 rows + margins
    cols_w = 7 * px
    tile_x0 = 0
    tile_y0 = (n - (5 * px + 2 * px)) // 2
    tile_y1 = tile_y0 + 5 * px + 2 * px - 1
    solid_x1 = min(n - 1, px + cols_w + (px // 2 if n >= 32 else n))
    r = max(1, px // 2 + (1 if n >= 24 else 0))
    for y in range(tile_y0, tile_y1 + 1):
        t = (y - tile_y0) / max(1, tile_y1 - tile_y0)
        d.line([(tile_x0, y), (solid_x1, y)], fill=lerp(TOP, BOT, t) + (255,))
    # round the two left corners
    for (cx, cy) in [(tile_x0, tile_y0), (tile_x0, tile_y1)]:
        for dy in range(r):
            for dx in range(r - dy):
                yy = cy + dy if cy == tile_y0 else cy - dy
                if dx + dy < r - 0.5:
                    img.putpixel((cx + dx, yy), (0, 0, 0, 0))
    # square pixels streaming off the right edge
    step = max(2, px)
    x = solid_x1 + 1
    ci = 0
    while x < n:
        for yi, y in enumerate(range(tile_y0, tile_y1 + 1, step)):
            if hsh(ci, yi) < 0.75 - 0.3 * ci:
                sz = max(1, step - 1 - ci // 2)
                d.rectangle([x, y, x + sz - 1, y + sz - 1], fill=lerp(TOP, BOT, (y - tile_y0) / (tile_y1 - tile_y0 + 1)) + (255,))
        x += step
        ci += 1
    # cyan left edge
    d.line([(tile_x0, tile_y0 + r), (tile_x0, tile_y1 - r)], fill=CYAN + (255,))
    if n >= 24:
        d.line([(tile_x0 + r, tile_y0), (tile_x0 + cols_w // 2, tile_y0)], fill=CYAN + (180,))
        d.line([(tile_x0 + r, tile_y1), (tile_x0 + cols_w // 2, tile_y1)], fill=CYAN + (180,))
    # letters
    gx0, gy0 = tile_x0 + px, tile_y0 + px
    for rr in range(5):
        row = SMALL["B"][rr] + "0" + SMALL["9"][rr]
        for cc, ch in enumerate(row):
            if ch == "1":
                col = lerp(CYAN, PINK, cc / 6)
                x0, y0 = gx0 + cc * px, gy0 + rr * px
                inset = 0 if px <= 2 else 1 if px == 3 else 1
                d.rectangle([x0, y0, x0 + px - 1 - inset, y0 + px - 1 - inset], fill=col + (255,))
    # one pink spark pixel off to the right
    if n >= 32:
        sx, sy = n - px - 1, tile_y0 - px // 2
        d.rectangle([sx, sy, sx + px // 2, sy + px // 2], fill=PINK + (255,))
    return img


def build():
    # The 32 px pixel design is the icon: bigger sizes are exact pixel-for-pixel blow-ups.
    base32 = tiny(32)
    m = base32.resize((S, S), Image.NEAREST)
    m.save(f"{OUT}/icon-master.png")
    imgs = {sz: base32.resize((sz, sz), Image.NEAREST) for sz in (256, 128, 64)}
    imgs[48] = tiny(48)
    for sz in (32, 24, 16):
        imgs[sz] = tiny(sz)
    for sz, im in imgs.items():
        im.save(f"{OUT}/icon-{sz}.png")
    order = [256, 128, 64, 48, 32, 24, 16]
    imgs[256].save(f"{OUT}/icon.ico", sizes=[(s, s) for s in order], append_images=[imgs[s] for s in order[1:]])
    # preview: master plus every size on dark and light, and 4x zooms of the tiny ones
    W, H = 1000, 520
    sh = Image.new("RGBA", (W, H), (24, 26, 30, 255))
    d = ImageDraw.Draw(sh)
    d.text((24, 14), "B9 pixel icon", font=font(30), fill=(230, 230, 230))
    sh.alpha_composite(m.resize((300, 300), Image.LANCZOS), (24, 64))
    for row, bg in enumerate([(24, 26, 30, 255), (243, 243, 243, 255)]):
        y = 390 + row * 64
        d.rectangle([20, y - 8, W - 20, y + 56], fill=bg)
        xx = 30
        for sz in (48, 32, 24, 16):
            sh.alpha_composite(imgs[sz], (xx, y + (48 - sz) // 2))
            xx += sz + 30
    xx = 360
    for sz in (32, 24, 16):
        z = imgs[sz].resize((sz * 6, sz * 6), Image.NEAREST)
        sh.alpha_composite(z, (xx, 70))
        d.text((xx, 70 + sz * 6 + 6), f"{sz}px x6", font=font(20), fill=(170, 170, 170))
        xx += sz * 6 + 30
    sh.convert("RGB").save(f"{OUT}/icon-final-preview.png")


if __name__ == "__main__":
    build()
    print("ok")
