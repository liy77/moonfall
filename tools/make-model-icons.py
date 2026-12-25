"""Builds 128x128 white monochrome icons from the official logos of each local model.

Sources (downloaded into %TEMP%\\mlogos first):
- Parakeet: NVIDIA mark (lobehub icons-static-svg nvidia.svg); Parakeet is NVIDIA NeMo's model.
- Kokoro: hexgrad's mark (Hugging Face avatar of the Kokoro author).
- ShowUI: the cursor mark from showlab/ShowUI assets/showui.png.
- Qwen: Qwen mark (lobehub icons-static-svg qwen.svg).

Run from windows/: py tools/make-model-icons.py
"""

import os
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageOps

SRC = Path(os.environ["TEMP"]) / "mlogos"
OUT = Path(__file__).resolve().parent.parent / "ui" / "assets" / "models"
SIZE = 128
EDGE = Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
if not EDGE.exists():
    EDGE = Path(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe")


def white(alpha: Image.Image) -> Image.Image:
    img = Image.new("RGBA", alpha.size, (255, 255, 255, 0))
    img.putalpha(alpha)
    return img


def fit(img: Image.Image, pad: float = 0.06) -> Image.Image:
    box = img.getchannel("A").getbbox()
    if box:
        img = img.crop(box)
    inner = int(SIZE * (1 - 2 * pad))
    scale = inner / max(img.size)
    img = img.resize((max(1, round(img.width * scale)), max(1, round(img.height * scale))), Image.LANCZOS)
    canvas = Image.new("RGBA", (SIZE, SIZE), (255, 255, 255, 0))
    canvas.paste(img, ((SIZE - img.width) // 2, (SIZE - img.height) // 2), img)
    return canvas


def svg(name: str) -> Image.Image:
    text = (SRC / f"{name}.svg").read_text(encoding="utf-8")
    text = text.replace('fill="currentColor"', 'fill="#ffffff"').replace('height="1em"', 'height="480"').replace('width="1em"', 'width="480"')
    with tempfile.TemporaryDirectory() as tmp:
        html = Path(tmp) / "i.html"
        shot = Path(tmp) / "i.png"
        html.write_text(f'<!doctype html><body style="margin:0;background:#000">{text}</body>', encoding="utf-8")
        subprocess.run(
            [str(EDGE), "--headless=new", "--disable-gpu", "--hide-scrollbars", "--window-size=480,480", f"--screenshot={shot}", html.as_uri()],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        lum = Image.open(shot).convert("L").crop((0, 0, 480, 480))
    return white(lum)


def kokoro() -> Image.Image:
    # White and gray shapes on black: brightness becomes opacity, so the gray keeps its tone.
    return white(Image.open(SRC / "kokoro.png").convert("L"))


def showui() -> Image.Image:
    # Black cursor mark at the right of the wordmark, on white.
    img = Image.open(SRC / "showui.png").convert("RGBA")
    flat = Image.new("RGBA", img.size, (255, 255, 255, 255))
    flat.alpha_composite(img)
    lum = flat.convert("L")
    mark = lum.crop((int(img.width * 0.78), 0, img.width, img.height))
    return white(ImageOps.invert(mark))


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    icons = {"parakeet": svg("nvidia"), "kokoro": kokoro(), "showui": showui(), "qwen": svg("qwen")}
    for name, img in icons.items():
        fit(img).save(OUT / f"{name}.png")
    print(f"{len(icons)} model icons in {OUT}")


if __name__ == "__main__":
    main()
