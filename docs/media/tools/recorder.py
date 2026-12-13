"""Drive a real Ferlie session in xterm on a virtual display and record it.

Everything on screen is the real editor. Input is real X11 mouse and keyboard
events sent with xdotool. ffmpeg grabs the display. The pointer path, click
times, and captions are written to a JSON log so render.py can draw a large
pointer and click rings over the recording.
"""

import json
import math
import os
import random
import shutil
import subprocess
import time
from pathlib import Path

DISPLAY = ":99"
COLS, ROWS = 96, 26
FONT, FONT_SIZE = "JetBrains Mono", 12
BORDER = 14
BG = "#121821"  # Ferlie dark theme background
ROOT = "#0a0d12"  # shows around the window when it is resized, same as the GIF margin
FPS = 30


def sh(*args, **kw):
    return subprocess.run(args, check=True, env=kw.pop("env", ENV), **kw)


ENV = dict(os.environ, DISPLAY=DISPLAY)


class Session:
    """One recording: a fresh HOME, an xterm, and ffmpeg."""

    def __init__(self, name, work, ferlie, files, ferlie_args="", launch="direct",
                 config="", cols=COLS, rows=ROWS):
        self.name, self.work, self.ferlie = name, Path(work), Path(ferlie)
        self.cols, self.rows = cols, rows
        self.events = {"pointer": [], "clicks": [], "captions": [], "marks": {}}
        self.pos = (0, 0)
        self.files, self.ferlie_args, self.launch, self.config = files, ferlie_args, launch, config

    # -- setup ---------------------------------------------------------
    def prepare_home(self):
        self.home = self.work / "home"
        if self.home.exists():
            shutil.rmtree(self.home)
        (self.home / "webapp").mkdir(parents=True)
        for rel, text in self.files.items():
            path = self.home / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        if self.config:
            cfg = self.home / ".config" / "ferlie"
            cfg.mkdir(parents=True)
            (cfg / "config.toml").write_text(self.config)
        (self.home / ".bashrc").write_text(
            "PS1='\\[\\e[38;2;116;224;199m\\]$\\[\\e[0m\\] '\n")

    def start(self, rec_path):
        self.prepare_home()
        env = dict(ENV, HOME=str(self.home), XDG_CONFIG_HOME=str(self.home / ".config"),
                   XDG_STATE_HOME=str(self.home / ".state"), FERLIE_NO_UPDATE_CHECK="1",
                   TERM="xterm-256color", COLORTERM="truecolor", SHELL="/bin/bash")
        self.env = env
        sh("xsetroot", "-solid", ROOT)
        # The first launch reveals the exact window size, which we need for ffmpeg.
        bin_dir = self.work / "bin"
        bin_dir.mkdir(exist_ok=True)
        link = bin_dir / "ferlie"
        link.unlink(missing_ok=True)
        link.symlink_to(self.ferlie)
        cmd = "export COLORTERM=truecolor; cd ~/webapp; "
        if self.launch == "shell":
            cmd += f"export PATH={bin_dir}:$PATH; exec bash --rcfile ~/.bashrc -i"
        else:
            cmd += f"exec {self.ferlie} {self.ferlie_args}"
        self.xterm = subprocess.Popen(
            ["xterm", "-fa", FONT, "-fs", str(FONT_SIZE), "-geometry", f"{self.cols}x{self.rows}+0+0",
             "-bg", BG, "-fg", "#dce3ec", "-tn", "xterm-256color", "-b", str(BORDER), "+sb", "-bc", "-title", self.name,
             "-xrm", "XTerm*pointerShape: left_ptr", "-xrm", "XTerm*cursorBlink: false",
             "-e", "bash", "-c", cmd], env=env)
        time.sleep(1.2)
        info = subprocess.check_output(["xwininfo", "-root", "-tree"], env=ENV, text=True)
        for line in info.splitlines():
            if '"xterm"' in line:
                w, h = line.split()[-2].split("+")[0].split("x")
                self.w, self.h = int(w), int(h)
        self.cw = (self.w - 2 * BORDER) / self.cols
        self.ch = (self.h - 2 * BORDER) / self.rows
        self.rec_path = Path(rec_path)
        self.ffmpeg = subprocess.Popen(
            ["ffmpeg", "-loglevel", "error", "-y", "-f", "x11grab", "-draw_mouse", "0",
             "-framerate", str(FPS), "-video_size", f"{self.w}x{self.h}", "-i", f"{DISPLAY}+0,0",
             "-c:v", "ffv1", "-pix_fmt", "bgr0", str(self.rec_path)],
            env=ENV, stdin=subprocess.PIPE)
        time.sleep(0.6)
        self.t0 = time.time()
        # A one-frame white flash of the whole window lets render.py sync the clocks.
        self.flash()
        self.events["marks"]["start"] = self.now()
        self.park()

    def flash(self):
        win = subprocess.check_output(["xdotool", "search", "--name", self.name], env=ENV, text=True).split()[0]
        sh("xdotool", "windowunmap", win)
        sh("xsetroot", "-solid", "white")
        self.events["marks"]["flash"] = self.now()
        time.sleep(0.25)
        sh("xsetroot", "-solid", ROOT)
        sh("xdotool", "windowmap", win)
        time.sleep(0.6)

    def stop(self):
        self.events["marks"]["end"] = self.now()
        time.sleep(0.2)
        self.ffmpeg.stdin.write(b"q")
        self.ffmpeg.stdin.flush()
        self.ffmpeg.wait(timeout=30)
        self.xterm.terminate()
        try:
            self.xterm.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.xterm.kill()
        out = self.rec_path.with_suffix(".json")
        out.write_text(json.dumps(self.events))

    # -- helpers -------------------------------------------------------
    def now(self):
        return time.time() - self.t0

    def px(self, col, row, dx=0.5, dy=0.5):
        return (BORDER + (col + dx) * self.cw, BORDER + (row + dy) * self.ch)

    def snapshot(self, path):
        sh("ffmpeg", "-loglevel", "error", "-y", "-f", "x11grab", "-draw_mouse", "0",
           "-video_size", f"{self.w}x{self.h}", "-i", f"{DISPLAY}+0,0", "-frames:v", "1", str(path))

    # -- actions -------------------------------------------------------
    def wait(self, seconds):
        time.sleep(seconds)

    def caption(self, text):
        """Show a caption from now on. An empty string clears it."""
        self.events["captions"].append([self.now(), text])

    def park(self, col=None, row=None):
        x, y = self.px(self.cols - 6, self.rows - 4) if col is None else self.px(col, row)
        self._warp(x, y)

    def _warp(self, x, y):
        sh("xdotool", "mousemove", str(round(x)), str(round(y)))
        self.pos = (x, y)
        self.events["pointer"].append([self.now(), x, y])

    def move(self, col, row, dx=0.5, dy=0.5, duration=0.55):
        """Glide the pointer to a cell with an eased path, as a person would."""
        x1, y1 = self.px(col, row, dx, dy)
        x0, y0 = self.pos
        dist = math.hypot(x1 - x0, y1 - y0)
        duration = min(duration, 0.2 + dist / 1700)
        steps = max(6, int(duration * 40))
        start = time.time()
        for i in range(1, steps + 1):
            t = i / steps
            e = t * t * (3 - 2 * t)
            self._warp(x0 + (x1 - x0) * e, y0 + (y1 - y0) * e)
            target = start + duration * t
            time.sleep(max(0, target - time.time()))

    def _click_mark(self, kind="click"):
        self.events["clicks"].append([self.now(), *self.pos, kind])

    def click(self, col, row, dx=0.5, dy=0.5, pause=0.25):
        self.move(col, row, dx, dy)
        time.sleep(0.12)
        self._click_mark()
        sh("xdotool", "click", "1")
        time.sleep(pause)

    def multiclick(self, col, row, n, dx=0.5, dy=0.5, pause=0.35):
        self.move(col, row, dx, dy)
        time.sleep(0.12)
        for i in range(n):
            self._click_mark()
            sh("xdotool", "click", "1")
            time.sleep(0.11)
        time.sleep(pause)

    def drag(self, c0, r0, c1, r1, dx0=0.0, dx1=0.0, duration=0.9, pause=0.4, hold=0.15):
        self.move(c0, r0, dx0, 0.5)
        time.sleep(0.12)
        self._click_mark("down")
        sh("xdotool", "mousedown", "1")
        time.sleep(0.12)
        x1, y1 = self.px(c1, r1, dx1, 0.5)
        x0, y0 = self.pos
        steps = int(duration * 40)
        start = time.time()
        for i in range(1, steps + 1):
            t = i / steps
            e = t * t * (3 - 2 * t)
            self._warp(x0 + (x1 - x0) * e, y0 + (y1 - y0) * e)
            time.sleep(max(0, start + duration * t - time.time()))
        time.sleep(hold)
        sh("xdotool", "mouseup", "1")
        self._click_mark("up")
        time.sleep(pause)

    def key(self, *keys, pause=0.45, delay=80):
        for k in keys:
            sh("xdotool", "key", "--delay", str(delay), k)
            time.sleep(0.05)
        time.sleep(pause)

    def type(self, text, delay=75, pause=0.4, jitter=True):
        for ch in text:
            sh("xdotool", "type", "--delay", "0", ch)
            time.sleep((delay + (random.randint(-20, 25) if jitter else 0)) / 1000)
        time.sleep(pause)

    def resize(self, cols, rows, pause=0.6):
        win = subprocess.check_output(["xdotool", "search", "--name", self.name], env=ENV, text=True).split()[0]
        w = round(cols * self.cw + 2 * BORDER)
        h = round(rows * self.ch + 2 * BORDER)
        sh("xdotool", "windowsize", win, str(w), str(h))
        self.cols, self.rows = cols, rows
        time.sleep(pause)
