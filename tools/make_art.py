#!/usr/bin/env python3
"""DRIFT skin art — generated from the approved face.

The plates and tiles reproduce the composites Wallace approved
(analog-pads-build/face/DRIFT-{main,tone,fx,browser}.png) using the
same drawing code and constants: same panels, same header with the
chrome lockup, same knob design. Live elements are NOT baked into
the plates — preset names, values and captions are engine readouts,
knobs are filmstrips (body + pointer + ticks + moving amber arc),
buttons/tiles are widgets. Everything renders at 4x and downscales
with Lanczos, per the family standard.

Outputs (vst/art/): bg_main.png bg_tone.png bg_fx.png bg_browser.png
knob_big.png (96 frames x 144) knob_grid.png (128 x 96)
knob_small.png (128 x 88) move_off/move_on.png cat_off/cat_on.png
row_off/row_on.png ab_off/ab_on.png power_off/power_on.png tile.png
"""
import math, os
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

S = 4
W, H = 1280, 628
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "vst", "art")
FONTS = os.path.expanduser("~/workspace/mirage-build/ui/fonts")
LOGO = os.path.expanduser("~/workspace/ace-logo/final/ac3-technologies-header-304.png")
FACE_MAIN = os.path.expanduser("~/workspace/analog-pads-build/face/DRIFT-main.png")

AMBER = (242, 166, 59)
AMBER_DIM = (138, 95, 34)
INK = (242, 240, 235)
SUB = (168, 165, 156)
LABEL = (205, 202, 193)
GLASS = (6, 7, 8)


def F(name, px):
    return ImageFont.truetype(os.path.join(FONTS, name), px * S)


F_TITLE = F("TitilliumWeb-Bold.ttf", 30)
F_PRESET = F("TitilliumWeb-Bold.ttf", 27)
F_MED = F("TitilliumWeb-SemiBold.ttf", 15)
F_LAB = F("TitilliumWeb-SemiBold.ttf", 13)
F_SMALL = F("TitilliumWeb-Regular.ttf", 12)
F_VAL = F("TitilliumWeb-Bold.ttf", 14)
F_CAT = F("TitilliumWeb-Bold.ttf", 14)
F_HDR = F("TitilliumWeb-SemiBold.ttf", 16)


def sc(v):
    return int(round(v * S))


def vgrad(w, h, top, bot):
    t = np.linspace(0, 1, h)[:, None, None]
    a = np.array(top, np.float32)[None, None, :]
    b = np.array(bot, np.float32)[None, None, :]
    return Image.fromarray(((a * (1 - t) + b * t)).astype(np.uint8), "RGB").resize((w, h))


def rrect(img, box, rad, fill=None, outline=None, width=1):
    d = ImageDraw.Draw(img, "RGBA")
    d.rounded_rectangle([sc(box[0]), sc(box[1]), sc(box[2]), sc(box[3])],
                        radius=sc(rad), fill=fill,
                        outline=outline, width=sc(width) if outline else 1)
    return d


def panel(img, box, rad=14):
    x0, y0, x1, y1 = [sc(v) for v in box]
    body = vgrad(x1 - x0, y1 - y0, (30, 31, 36), (15, 15, 18))
    mask = Image.new("L", (x1 - x0, y1 - y0), 0)
    md = ImageDraw.Draw(mask)
    md.rounded_rectangle([0, 0, x1 - x0 - 1, y1 - y0 - 1], radius=sc(rad), fill=255)
    img.paste(body, (x0, y0), mask)
    gloss = Image.new("RGBA", (x1 - x0, y1 - y0), (0, 0, 0, 0))
    gd = ImageDraw.Draw(gloss)
    gd.rounded_rectangle([0, 0, x1 - x0 - 1, int((y1 - y0) * 0.45)],
                         radius=sc(rad), fill=(255, 255, 255, 16))
    gloss = gloss.filter(ImageFilter.GaussianBlur(sc(6)))
    img.paste(Image.alpha_composite(img.crop((x0, y0, x1, y1)).convert("RGBA"), gloss).convert("RGB"),
              (x0, y0))
    d = ImageDraw.Draw(img, "RGBA")
    d.rounded_rectangle([x0, y0, x1 - 1, y1 - 1], radius=sc(rad),
                        outline=(70, 72, 80, 255), width=sc(1))
    d.line([x0 + sc(rad), y0 + sc(1), x1 - sc(rad), y0 + sc(1)], fill=(120, 124, 134, 120), width=sc(1))
    for cx, cy in ((box[0] + 13, box[1] + 13), (box[2] - 13, box[1] + 13),
                   (box[0] + 13, box[3] - 13), (box[2] - 13, box[3] - 13)):
        d.ellipse([sc(cx - 4), sc(cy - 4), sc(cx + 4), sc(cy + 4)], fill=(10, 10, 12), outline=(88, 90, 98), width=sc(1))
        d.line([sc(cx - 2.6), sc(cy), sc(cx + 2.6), sc(cy)], fill=(140, 142, 150), width=sc(1))


def knob_body(r, value):
    """The face's metal knob body (radius r+4 tile), pointer included."""
    D = sc(2 * (r + 4))
    yy, xx = np.mgrid[0:D, 0:D].astype(np.float32)
    cx = cy = D / 2
    dist = np.sqrt((xx - cx) ** 2 + (yy - cy) ** 2) / (D / 2)
    ang = np.arctan2(yy - cy, xx - cx)
    brush = 0.5 + 0.5 * np.sin(ang * 90 + 3 * np.sin(ang * 7))
    light = np.clip(1.0 - dist, 0, 1) ** 1.4
    shade = 34 + 96 * light + 26 * brush * np.clip(1 - dist, 0, 1)
    top = np.exp(-(((xx - cx * 0.72) / (D * 0.30)) ** 2 + ((yy - cy * 0.62) / (D * 0.26)) ** 2))
    shade = shade + 66 * top
    ring = (dist > 0.80) & (dist <= 1.0)
    shade = np.where(ring, 30 + 60 * (0.5 + 0.5 * np.sin(ang * 48)) + 18 * top, shade)
    img = np.zeros((D, D, 4), np.uint8)
    img[..., 0] = np.clip(shade * 1.02, 0, 255)
    img[..., 1] = np.clip(shade * 1.0, 0, 255)
    img[..., 2] = np.clip(shade * 1.10, 0, 255)
    img[..., 3] = np.where(dist <= 1.0, 255, 0)
    tile = Image.fromarray(img, "RGBA")
    d = ImageDraw.Draw(tile)
    d.ellipse([sc(2), sc(2), D - sc(2), D - sc(2)], outline=(8, 8, 10, 255), width=sc(2))
    a = math.radians(-225 + 270 * value)
    px, py = cx + math.cos(a) * D * 0.335, cy + math.sin(a) * D * 0.335
    d.line([cx, cy, px, py], fill=(245, 244, 240, 255), width=sc(3.4))
    d.ellipse([cx - sc(3), cy - sc(3), cx + sc(3), cy + sc(3)], fill=(16, 16, 18, 255))
    return tile


def knob_frame(r, frame_px, value):
    """One strip frame at 4x: ticks + dark track + amber progress arc
    + knob body, on transparency. Frame is frame_px wide at 1x; the
    body radius is r+4, ticks at r+5..r+8, arc at r+11 (face law)."""
    D = sc(frame_px)
    img = Image.new("RGBA", (D, D), (0, 0, 0, 0))
    d = ImageDraw.Draw(img, "RGBA")
    c = D / 2
    rr = sc(r + 11)
    d.arc([c - rr, c - rr, c + rr, c + rr], start=135, end=405, fill=(52, 52, 56, 255), width=sc(3.4))
    if value > 0:
        d.arc([c - rr, c - rr, c + rr, c + rr], start=135, end=135 + 270 * value,
              fill=AMBER + (255,), width=sc(3.4))
    for k in range(11):
        a = math.radians(135 + 27 * k)
        x0, y0 = c + math.cos(a) * sc(r + 5), c + math.sin(a) * sc(r + 5)
        x1, y1 = c + math.cos(a) * sc(r + 8), c + math.sin(a) * sc(r + 8)
        d.line([x0, y0, x1, y1], fill=(120, 118, 110, 255), width=sc(1.2))
    body = knob_body(r, value)
    img.paste(body, (int(c - body.width / 2), int(c - body.height / 2)), body)
    return img


def knob_strip(r, frame_px, frames):
    strip4 = Image.new("RGBA", (sc(frame_px), sc(frame_px) * frames), (0, 0, 0, 0))
    for i in range(frames):
        fr = knob_frame(r, frame_px, i / (frames - 1))
        strip4.paste(fr, (0, i * sc(frame_px)))
    return strip4.resize((frame_px, frame_px * frames), Image.LANCZOS)


def header_plate(img):
    d = ImageDraw.Draw(img, "RGBA")
    d.rectangle([0, 0, sc(W), sc(76)], fill=(10, 10, 12, 255))
    logo = Image.open(LOGO).convert("RGBA")
    lh = sc(56)
    logo = logo.resize((int(logo.width * lh / logo.height), lh), Image.LANCZOS)
    img.paste(logo, (sc(18), sc(10)), logo)
    d.line([0, sc(75), sc(W), sc(75)], fill=(235, 235, 235, 255), width=sc(1.6))
    panel(img, (452, 10, 792, 66), rad=10)
    d = ImageDraw.Draw(img, "RGBA")
    d.text((sc(1152), sc(24)), "DRIFT", font=F_TITLE, fill=(216, 216, 222), anchor="ma")
    gx, gy = 1218, 38
    for k in range(8):
        a = math.radians(45 * k)
        d.line([sc(gx + math.cos(a) * 9), sc(gy + math.sin(a) * 9),
                sc(gx + math.cos(a) * 13), sc(gy + math.sin(a) * 13)], fill=SUB, width=sc(3))
    d.ellipse([sc(gx - 9), sc(gy - 9), sc(gx + 9), sc(gy + 9)], outline=SUB, width=sc(3))
    d.ellipse([sc(gx - 3), sc(gy - 3), sc(gx + 3), sc(gy + 3)], outline=SUB, width=sc(2))


def base_canvas():
    img = vgrad(sc(W), sc(H), (18, 18, 21), (8, 8, 10)).convert("RGB")
    rng = np.random.default_rng(3)
    noise = (rng.normal(0, 2.2, (sc(H), sc(W)))[:, :, None]).astype(np.float32)
    a = np.asarray(img).astype(np.float32) + noise
    return Image.fromarray(np.clip(a, 0, 255).astype(np.uint8), "RGB")


def scope(img, box, seed=11):
    x0, y0, x1, y1 = box
    rrect(img, box, 10, fill=GLASS + (255,), outline=(64, 66, 72, 255), width=1)
    d = ImageDraw.Draw(img, "RGBA")
    for gx in np.linspace(x0 + 14, x1 - 14, 9):
        d.line([sc(gx), sc(y0 + 8), sc(gx), sc(y1 - 8)], fill=(38, 40, 44, 255), width=sc(1))
    for gy in np.linspace(y0 + 10, y1 - 10, 4):
        d.line([sc(x0 + 8), sc(gy), sc(x1 - 8), sc(gy)], fill=(38, 40, 44, 255), width=sc(1))
    rng = np.random.default_rng(seed)
    xs = np.linspace(0, 1, 700)
    ph = rng.uniform(0, 6.28, 5)
    wv = sum(np.sin(2 * np.pi * (k + 1) * xs + ph[k]) / (k + 1.6) for k in range(5))
    wv = wv / np.max(np.abs(wv)) * 0.72
    pts = [(sc(x0 + 10 + v * (x1 - x0 - 20)), sc((y0 + y1) / 2 + wv[i] * (y1 - y0) * 0.36))
           for i, v in enumerate(xs)]
    d.line(pts, fill=AMBER + (235,), width=sc(2))


def down(img, name):
    img.resize((W, H), Image.LANCZOS).save(os.path.join(OUT, name))
    print("art", name)


def bg_main():
    img = base_canvas()
    header_plate(img)
    panel(img, (24, 100, 470, 512))
    scope(img, (48, 226, 446, 356), seed=11)
    d = ImageDraw.Draw(img, "RGBA")
    d.text((sc(48), sc(372)), "MOVEMENT", font=F_LAB, fill=LABEL, anchor="la")
    d.text((sc(48), sc(452)), "Analog Lab-style pads, AC3's own engine-rendered pool.\n256 presets · 8 categories · one pool, no outside samples.",
           font=F_SMALL, fill=SUB, anchor="la")
    panel(img, (494, 100, 1256, 512))
    for row, labels in enumerate((("BRIGHT", "SHAPE", "TIME", "DRIFT"),
                                  ("CHORUS", "PHASER", "DELAY", "REVERB"))):
        cy = 208 if row == 0 else 396
        for i, lab in enumerate(labels):
            cx = 588 + i * 192
            d.text((sc(cx), sc(cy + 100)), lab, font=F_LAB, fill=LABEL, anchor="ma")
    panel(img, (24, 524, 1256, 620))
    d.text((sc(560), sc(540)), "PRESET STEP", font=F_LAB, fill=LABEL, anchor="la")
    return img


def bg_grid(title, power_label_pos=None):
    img = base_canvas()
    header_plate(img)
    panel(img, (24, 100, 1256, 612))
    d = ImageDraw.Draw(img, "RGBA")
    d.text((sc(48), sc(118)), title, font=F_MED, fill=AMBER, anchor="la")
    if power_label_pos:
        cx, cy = power_label_pos
        d.text((sc(cx), sc(cy + 46)), "POWER", font=F_LAB, fill=LABEL, anchor="ma")
    return img


def bg_browser():
    img = base_canvas()
    header_plate(img)
    panel(img, (24, 100, 330, 612))
    panel(img, (354, 100, 1256, 612))
    d = ImageDraw.Draw(img, "RGBA")
    d.text((sc(48), sc(118)), "CATEGORY", font=F_MED, fill=AMBER, anchor="la")
    return img


def tile_img(w, h, draw):
    img = Image.new("RGBA", (sc(w), sc(h)), (0, 0, 0, 0))
    draw(img)
    return img.resize((w, h), Image.LANCZOS)


def move_tiles():
    # single TEXT-FREE tile per state (the device draws the option label over
    # it -- the BASS seg law); 136x36 with the chrome inset to 126 wide.
    seg_w, seg_h = 136, 36

    def make(on):
        def dr(img):
            rrect(img, (0, 0, 126, seg_h), 8,
                  fill=(28, 29, 33, 255),
                  outline=(AMBER_DIM + (255,) if on else (70, 72, 80, 255)), width=1)
        return tile_img(seg_w, seg_h, dr)
    make(False).save(os.path.join(OUT, "move_off.png"))
    make(True).save(os.path.join(OUT, "move_on.png"))
    print("art move tiles")


def cat_tiles():
    # single TEXT-FREE tile per state, 266x56: chrome in the top 44 px, the
    # 12 px gap transparent below (the face's key pitch).
    seg_w, seg_h = 266, 56

    def make(on):
        def dr(img):
            rrect(img, (0, 0, seg_w, 44), 9,
                  fill=(43, 36, 21, 255) if on else (26, 27, 31, 255),
                  outline=(AMBER + (255,) if on else (70, 72, 80, 255)), width=1)
        return tile_img(seg_w, seg_h, dr)
    make(False).save(os.path.join(OUT, "cat_off.png"))
    make(True).save(os.path.join(OUT, "cat_on.png"))
    print("art cat tiles")


def row_tiles():
    def make(on):
        def dr(img):
            rrect(img, (0, 0, 854, 44), 9,
                  fill=(34, 32, 26, 255) if on else (24, 25, 28, 255),
                  outline=(AMBER + (255,) if on else (58, 59, 64, 255)), width=1)
        return tile_img(854, 44, dr)
    make(False).save(os.path.join(OUT, "row_off.png"))
    make(True).save(os.path.join(OUT, "row_on.png"))
    print("art row tiles")


def ab_tiles():
    def make(on):
        def dr(img):
            d = ImageDraw.Draw(img, "RGBA")
            rrect(img, (0, 0, 48, 48), 9,
                  fill=(43, 36, 21, 255) if on else (26, 27, 31, 255),
                  outline=(AMBER + (255,) if on else (80, 82, 90, 255)), width=1)
            d.text((sc(24), sc(12)), "A/B", font=F_LAB, fill=(AMBER if on else INK), anchor="ma")
        return tile_img(48, 48, dr)
    make(False).save(os.path.join(OUT, "ab_off.png"))
    make(True).save(os.path.join(OUT, "ab_on.png"))
    print("art ab tiles")


def power_tiles():
    def make(on):
        def dr(img):
            d = ImageDraw.Draw(img, "RGBA")
            rrect(img, (0, 0, 88, 56), 10,
                  fill=(40, 34, 20, 255) if on else (26, 27, 31, 255),
                  outline=(AMBER + (255,) if on else (70, 72, 80, 255)), width=1)
            d.text((sc(44), sc(20)), "ON" if on else "OFF", font=F_VAL,
                   fill=(AMBER if on else SUB), anchor="ma")
        return tile_img(88, 56, dr)
    make(False).save(os.path.join(OUT, "power_off.png"))
    make(True).save(os.path.join(OUT, "power_on.png"))
    print("art power tiles")


def browser_tile():
    im = Image.open(FACE_MAIN).convert("RGB")
    # centre-crop to 270:110 aspect, then resize
    target = 270 / 110
    w, h = im.size
    ch = int(w / target)
    y0 = (h - ch) // 2
    im.crop((0, y0, w, y0 + ch)).resize((270, 110), Image.LANCZOS).save(
        os.path.join(OUT, "tile.png"))
    print("art tile.png")


def main():
    os.makedirs(OUT, exist_ok=True)
    down(bg_main(), "bg_main.png")
    down(bg_grid("TONE"), "bg_tone.png")
    fx_cx = 176 + (15 % 4) * 308
    fx_cy = 188 + (15 // 4) * 114
    down(bg_grid("FX", power_label_pos=(fx_cx, fx_cy)), "bg_fx.png")
    down(bg_browser(), "bg_browser.png")
    knob_strip(56, 144, 128).save(os.path.join(OUT, "knob_big.png"))
    print("art knob_big.png")
    knob_strip(32, 96, 128).save(os.path.join(OUT, "knob_grid.png"))
    print("art knob_grid.png")
    knob_strip(28, 88, 128).save(os.path.join(OUT, "knob_small.png"))
    print("art knob_small.png")
    move_tiles()
    cat_tiles()
    row_tiles()
    ab_tiles()
    power_tiles()
    browser_tile()


if __name__ == "__main__":
    main()
