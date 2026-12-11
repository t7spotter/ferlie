"""Build the 1280 x 640 social preview image from the current screenshot.

Usage: python3 social.py OUT.png   (run from the repository root)
GitHub shows it when the repository is shared; upload it under Settings,
Social preview. It also works as an image for posts.
"""

import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[3]
BG, TEXT, MUTED, ACCENT = (10, 13, 18), (220, 227, 236), (140, 154, 170), (116, 224, 199)
BOLD = "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Bold.ttf"
REG = "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf"


def main(out):
    W, H = 1280, 640
    img = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(img)

    shot = Image.open(ROOT / "docs" / "editor.png").convert("RGB")
    width = 700
    shot = shot.resize((width, round(shot.height * width / shot.width)), Image.LANCZOS)
    mask = Image.new("L", shot.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, shot.width - 1, shot.height - 1], radius=14, fill=255)
    x, y = W - width - 56, (H - shot.height) // 2
    d.rounded_rectangle([x - 1, y - 1, x + shot.width, y + shot.height], radius=15, outline=(38, 48, 62), width=2)
    img.paste(shot, (x, y), mask)

    png = Path("/tmp/ferlie-mascot.png")
    subprocess.run(["convert", "-background", "none", "-density", "1200",
                    str(ROOT / "docs/media/ferlie-mascot.svg"), "-resize", "168x84", str(png)], check=True)
    mascot = Image.open(png).convert("RGBA")
    img.paste(mascot, (56, 150), mascot)

    d.text((56, 262), "Ferlie", font=ImageFont.truetype(BOLD, 92), fill=TEXT)
    tag = ImageFont.truetype(REG, 27)
    for i, line in enumerate(["Terminal editing,", "without the learning curve."]):
        d.text((58, 394 + i * 40), line, font=tag, fill=ACCENT)
    d.text((58, 520), "Mouse-friendly. No modes. Rust.", font=ImageFont.truetype(REG, 22), fill=MUTED)
    d.text((58, 556), "Linux and macOS", font=ImageFont.truetype(REG, 22), fill=MUTED)
    img.save(out, optimize=True)
    print(f"{out}: {Path(out).stat().st_size / 1024:.0f} KiB")


if __name__ == "__main__":
    main(sys.argv[1])
