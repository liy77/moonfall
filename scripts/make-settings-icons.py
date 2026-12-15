#!/usr/bin/env python3
"""SF-style monochrome glyphs for MoonFall settings (light + dark)."""
from PIL import Image, ImageDraw

SIZE = 64
OUT = "/Users/brian/Projects/moonfall/app/assets/ui"


def canvas():
    return Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))


def save(name, draw_fn, color):
    im = canvas()
    d = ImageDraw.Draw(im)
    draw_fn(d, color)
    im.save(f"{OUT}/{name}.png")


def person(d, c):
    d.ellipse((22, 8, 42, 28), outline=c, width=3)
    d.arc((12, 30, 52, 70), 200, 340, fill=c, width=3)


def key(d, c):
    d.ellipse((8, 22, 32, 46), outline=c, width=3)
    d.line((30, 34, 54, 34), fill=c, width=3)
    d.line((46, 34, 46, 42), fill=c, width=3)
    d.line((52, 34, 52, 40), fill=c, width=3)


def login(d, c):
    d.rounded_rectangle((10, 14, 36, 50), radius=6, outline=c, width=3)
    d.line((32, 32, 54, 32), fill=c, width=3)
    d.polygon([(46, 24), (56, 32), (46, 40)], fill=c)


def spark(d, c):
    d.polygon([(32, 6), (36, 26), (56, 32), (36, 38), (32, 58), (28, 38), (8, 32), (28, 26)], fill=c)


def refresh(d, c):
    d.arc((14, 14, 50, 50), 40, 300, fill=c, width=4)
    d.polygon([(46, 10), (56, 22), (42, 22)], fill=c)


def swap(d, c):
    d.arc((10, 16, 40, 46), 200, 20, fill=c, width=3)
    d.polygon([(34, 12), (46, 18), (34, 26)], fill=c)
    d.arc((24, 22, 54, 52), 20, 200, fill=c, width=3)
    d.polygon([(30, 38), (18, 46), (30, 54)], fill=c)


LIGHT = (242, 240, 235, 255)
DARK = (26, 25, 22, 255)

for suffix, col in (("", LIGHT), ("-dark", DARK)):
    save(f"set-person{suffix}", person, col)
    save(f"set-key{suffix}", key, col)
    save(f"set-login{suffix}", login, col)
    save(f"set-spark{suffix}", spark, col)
    save(f"set-refresh{suffix}", refresh, col)
    save(f"set-swap{suffix}", swap, col)
print("ok")
