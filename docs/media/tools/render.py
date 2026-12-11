"""Turn a recording plus its event log into an optimized, looping GIF.

The terminal pixels come straight from the recording. This step adds a margin,
a caption strip, a large pointer drawn at the logged pointer position, and a
short ring at each click. The tail cross-fades into the first frame so the
loop has no visible jump.
"""

import bisect
import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

OUT_FPS = 25
MARGIN = 20
CAPTION_H = 66
PAGE_BG = (10, 13, 18)
TERM_BG = (18, 24, 33)
TEXT = (220, 227, 236)
ACCENT = (116, 224, 199)
FONT_REG = "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf"
FONT_BOLD = "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Bold.ttf"
FADE_FRAMES = 10


def decode(rec, w, h):
    cmd = ["ffmpeg", "-loglevel", "error", "-i", str(rec), "-vf", f"fps={OUT_FPS}",
           "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE)
    size = w * h * 3
    while True:
        buf = proc.stdout.read(size)
        if len(buf) < size:
            break
        yield Image.frombytes("RGB", (w, h), buf)
    proc.wait()


def pointer_sprite():
    s = 4
    pts = [(0, 0), (0, 17), (4.2, 13.2), (7.2, 20), (9.8, 18.9), (6.9, 12.4), (12.5, 12.4)]
    size = 28 * s
    layers = []
    for dx, dy, fill in ((1.6, 2.2, (0, 0, 0, 70)), (0, 0, (14, 18, 24, 255))):
        im = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        ImageDraw.Draw(im).polygon([((x + 2 + dx) * s, (y + 2 + dy) * s) for x, y in pts], fill=fill)
        layers.append(im)
    inner = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    k = 0.72
    cx, cy = 3.2, 5.0
    ImageDraw.Draw(inner).polygon(
        [((cx + (x - 3.2) * k + 2 + 0.6) * s, (cy + (y - 5.0) * k + 2 + 0.2) * s) for x, y in pts],
        fill=(255, 255, 255, 255))
    out = Image.alpha_composite(Image.alpha_composite(layers[0], layers[1]), inner)
    return out.resize((size // s, size // s), Image.LANCZOS)


def caption_image(text, width, cache={}):
    key = (text, width)
    if key in cache:
        return cache[key]
    img = Image.new("RGBA", (width, CAPTION_H), (0, 0, 0, 0))
    if text:
        reg = ImageFont.truetype(FONT_REG, 21)
        bold = ImageFont.truetype(FONT_BOLD, 21)
        parts = [(p, i % 2 == 1) for i, p in enumerate(text.split("`")) if p]
        total = sum(int((bold if b else reg).getlength(p)) for p, b in parts)
        d = ImageDraw.Draw(img)
        x = (width - total) // 2
        for p, b in parts:
            f = bold if b else reg
            d.text((x, CAPTION_H // 2 - 2), p, font=f, fill=ACCENT if b else TEXT, anchor="lm")
            x += int(f.getlength(p))
    cache[key] = img
    return img


def write_mp4(frames, path):
    """H.264 for sites that play video better than GIF. No loop fade; ends on a held frame."""
    w, h = frames[0].size
    cmd = ["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}",
           "-r", str(OUT_FPS), "-i", "-", "-c:v", "libx264", "-preset", "slow", "-crf", "18",
           "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(path)]
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    for f in frames:
        proc.stdin.write(f.tobytes())
    proc.stdin.close()
    proc.wait()
    print(f"{path}: {Path(path).stat().st_size / 1024:.0f} KiB")


def render(rec, out_gif, hold_end=0.0, lossy=0, mp4=None):
    rec = Path(rec)
    ev = json.loads(rec.with_suffix(".json").read_text())
    probe = subprocess.check_output(
        ["ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "stream=width,height",
         "-of", "csv=p=0", str(rec)], text=True).strip().split(",")
    w, h = int(probe[0]), int(probe[1])
    W, H = w + 2 * MARGIN, h + 2 * MARGIN + CAPTION_H
    bg = Image.new("RGB", (W, H), PAGE_BG)
    mask = Image.new("L", (w * 3, h * 3), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, w * 3 - 1, h * 3 - 1], radius=30, fill=255)
    mask = mask.resize((w, h), Image.LANCZOS)
    sprite = pointer_sprite()
    sprite = sprite.resize((int(sprite.width * 1.25), int(sprite.height * 1.25)), Image.LANCZOS)

    frames = list(decode(rec, w, h))
    flash_idx = next(i for i, f in enumerate(frames) if np.asarray(f)[::40, ::40].mean() > 230)
    t_flash = ev["marks"]["flash"]
    # Driver time of output frame i.
    drv = lambda i: t_flash + (i - flash_idx) / OUT_FPS - 0.5 / OUT_FPS
    first = next(i for i in range(len(frames)) if drv(i) >= ev["marks"]["start"])
    last = max(i for i in range(len(frames)) if drv(i) <= ev["marks"]["end"])

    ptimes = [p[0] for p in ev["pointer"]]
    ctimes = [c[0] for c in ev["captions"]]

    def composite(i):
        t = drv(i)
        canvas = bg.copy()
        canvas.paste(frames[i], (MARGIN, MARGIN), mask)
        k = bisect.bisect_right(ctimes, t) - 1
        cap = ev["captions"][k][1] if k >= 0 else ""
        canvas.paste(caption_image(cap, W), (0, MARGIN + h), caption_image(cap, W))
        layer = None
        for ct, x, y, kind in ev["clicks"]:
            age = t - ct
            if kind == "up" or not (0 <= age < 0.5):
                continue
            if layer is None:
                layer = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
            r = 6 + 22 * (age / 0.5) ** 0.6
            a = int(210 * (1 - age / 0.5))
            d = ImageDraw.Draw(layer)
            d.ellipse([MARGIN + x - r, MARGIN + y - r, MARGIN + x + r, MARGIN + y + r],
                      outline=ACCENT + (a,), width=3)
        if layer is not None:
            canvas = Image.alpha_composite(canvas.convert("RGBA"), layer).convert("RGB")
        k = bisect.bisect_right(ptimes, t) - 1
        if k >= 0:
            _, px, py = ev["pointer"][k]
            canvas.paste(sprite, (round(MARGIN + px - 2), round(MARGIN + py - 2)), sprite)
        return canvas

    seq = [composite(i) for i in range(first, last + 1)]
    if hold_end:
        seq += [seq[-1]] * int(hold_end * OUT_FPS)
    video = list(seq) + [seq[-1]] * int(1.0 * OUT_FPS)
    a, b = seq[-1], seq[0]
    for n in range(1, FADE_FRAMES):
        seq.append(Image.blend(a, b, n / FADE_FRAMES))

    if mp4:
        write_mp4(video, mp4)

    # Collapse identical neighbours into one frame with a longer delay.
    work = Path(str(out_gif) + ".frames").resolve()
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir()
    entries, prev = [], None
    for img in seq:
        digest = hashlib.md5(img.tobytes()).digest()
        if digest == prev:
            entries[-1][1] += 1 / OUT_FPS
            continue
        prev = digest
        name = work / f"{len(entries):05d}.png"
        img.save(name)
        entries.append([name, 1 / OUT_FPS])
    # The loop restarts on frame 0 shortly after the fade ends.
    entries[-1][1] += 0.0
    lst = work / "list.ffconcat"
    with open(lst, "w") as f:
        f.write("ffconcat version 1.0\n")
        for name, dur in entries:
            f.write(f"file '{name}'\nduration {dur:.3f}\n")
        f.write(f"file '{entries[-1][0]}'\n")
    raw = Path(str(out_gif) + ".raw.gif")
    vf = ("split[a][b];[a]palettegen=max_colors=256:stats_mode=diff[p];"
          "[b][p]paletteuse=dither=none:diff_mode=rectangle")
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i", str(lst),
                    "-vf", vf, "-fps_mode", "vfr", "-loop", "0", str(raw)], check=True)
    subprocess.run(["gifsicle", "-O3", f"--lossy={lossy}", "--loopcount=forever", str(raw),
                    "-o", str(out_gif)], check=True)
    raw.unlink()
    shutil.rmtree(work)
    total = sum(d for _, d in entries)
    print(f"{out_gif}: {len(entries)} frames, {total:.1f}s, {Path(out_gif).stat().st_size / 1024:.0f} KiB")


if __name__ == "__main__":
    render(sys.argv[1], sys.argv[2], float(sys.argv[3]) if len(sys.argv) > 3 else 0.0)
