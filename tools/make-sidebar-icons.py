"""Renders the Ajustes sidebar icons from Windows' Segoe Fluent Icons as white PNGs.

Run from windows/: py tools/make-sidebar-icons.py
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

FONT = Path(r"C:\Windows\Fonts\SegoeIcons.ttf")
OUT = Path(__file__).resolve().parent.parent / "ui" / "assets" / "sidebar"
SIZE = 64

ICONS = {
    "providers": "\ue753",  # Cloud
    "call": "\ue717",  # Call
    "voice": "\ue720",  # Microphone
    "shortcut": "\ue765",  # KeyboardClassic
    "actions": "\ue945",  # LightningBolt
    "safeguards": "\uea18",  # Shield
    "appearance": "\ue790",  # Color
    "privacy": "\ue72e",  # Lock
    "general": "\ue713",  # Settings
    "skills": "\uea86",  # Puzzle
    "memory": "\ue8f1",  # Library
    "history": "\ue81c",  # History
    "connections": "\ue71b",  # Link
    "downloads": "\ue896",  # Download
    "server": "\ue968",  # A local MCP server
    "messages": "\ue8bd",  # Message
    "devices": "\ue770",  # Devices
    "rules": "\ue8fd",  # Permissions
    "blocked": "\ue733",  # Blocked
    "terminal": "\ue756",  # Command prompt
    "cube": "\uf158",  # 3D
    "code": "\ue943",  # Code
    "market": "\ue719",  # Shop
    "remote": "\ue774",  # A remote MCP server
}


def render(glyph: str) -> Image.Image:
    big = SIZE * 4
    font = ImageFont.truetype(str(FONT), int(big * 0.78))
    img = Image.new("RGBA", (big, big), (255, 255, 255, 0))
    draw = ImageDraw.Draw(img)
    left, top, right, bottom = draw.textbbox((0, 0), glyph, font=font)
    x = (big - (right - left)) / 2 - left
    y = (big - (bottom - top)) / 2 - top
    draw.text((x, y), glyph, font=font, fill=(255, 255, 255, 255))
    return img.resize((SIZE, SIZE), Image.LANCZOS)


# The Model Context Protocol logo (viewBox 0 0 195 195, stroke 12, round caps): each stroke is
# a start point followed by line ("L", x, y) and cubic ("C", x1, y1, x2, y2, x, y) segments.
MCP_STROKES = [
    [(25, 97.8528), ("L", 92.8823, 29.9706),
     ("C", 102.255, 20.598, 117.451, 20.598, 126.823, 29.9706),
     ("C", 136.196, 39.3431, 136.196, 54.5391, 126.823, 63.9117), ("L", 75.5581, 115.177)],
    [(76.2653, 114.47), ("L", 126.823, 63.9117),
     ("C", 136.196, 54.5391, 151.392, 54.5391, 160.765, 63.9117), ("L", 161.118, 64.2652),
     ("C", 170.491, 73.6378, 170.491, 88.8338, 161.118, 98.2063), ("L", 99.7248, 159.6),
     ("C", 96.6006, 162.724, 96.6006, 167.789, 99.7248, 170.913), ("L", 112.331, 183.52)],
    [(109.853, 46.9411), ("L", 59.6482, 97.1457),
     ("C", 50.2757, 106.518, 50.2757, 121.714, 59.6482, 131.087),
     ("C", 69.0208, 140.459, 84.2168, 140.459, 93.5894, 131.087), ("L", 143.794, 80.8822)],
]


def flatten(stroke) -> list[tuple[float, float]]:
    points = [stroke[0]]
    for seg in stroke[1:]:
        x0, y0 = points[-1]
        if seg[0] == "L":
            ends = [(seg[1], seg[2])]
            steps = 24
        else:
            _, x1, y1, x2, y2, x3, y3 = seg
            steps = 48
            ends = []
            for i in range(1, steps + 1):
                t = i / steps
                u = 1 - t
                ends.append((u**3 * x0 + 3 * u * u * t * x1 + 3 * u * t * t * x2 + t**3 * x3,
                             u**3 * y0 + 3 * u * u * t * y1 + 3 * u * t * t * y2 + t**3 * y3))
            points += ends
            continue
        x3, y3 = ends[0]
        points += [(x0 + (x3 - x0) * i / steps, y0 + (y3 - y0) * i / steps) for i in range(1, steps + 1)]
    return points


def render_mcp() -> Image.Image:
    big = SIZE * 4
    img = Image.new("RGBA", (big, big), (255, 255, 255, 0))
    draw = ImageDraw.Draw(img)
    # The logo spans about 19..176 x 18..190 in its viewBox; fit it like the font glyphs.
    scale = big * 0.80 / 172
    ox = (big - 157 * scale) / 2 - 19 * scale
    oy = (big - 172 * scale) / 2 - 18 * scale
    radius = 6.5 * scale
    for stroke in MCP_STROKES:
        for x, y in flatten(stroke):
            cx, cy = ox + x * scale, oy + y * scale
            draw.ellipse((cx - radius, cy - radius, cx + radius, cy + radius), fill=(255, 255, 255, 255))
    return img.resize((SIZE, SIZE), Image.LANCZOS)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for name, glyph in ICONS.items():
        render(glyph).save(OUT / f"{name}.png")
    render_mcp().save(OUT / "mcp.png")
    print(f"{len(ICONS) + 1} icons in {OUT}")


if __name__ == "__main__":
    main()
