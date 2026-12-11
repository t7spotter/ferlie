"""Record a real Ferlie session as an asciicast (v2) for `asciinema play`.

The editor runs in a pseudo-terminal. Keys and SGR mouse reports are sent as a
terminal would send them, and everything the editor writes is stored with its
timestamp. Usage: python3 cast.py OUT.cast
"""

import fcntl
import json
import os
import pty
import select
import struct
import sys
import termios
import time
from pathlib import Path

import fixtures

COLS, ROWS = 96, 26
FERLIE = Path(os.environ.get("FERLIE_BIN", "target/release/ferlie")).resolve()
HOME = Path(os.environ.get("MEDIA_WORK", "/tmp/ferlie-media")).resolve() / "cast-home"


def main(out):
    import shutil
    shutil.rmtree(HOME, ignore_errors=True)
    for rel, text in fixtures.FILES.items():
        path = HOME / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    env = dict(os.environ, HOME=str(HOME), XDG_CONFIG_HOME=str(HOME / ".config"),
               XDG_STATE_HOME=str(HOME / ".state"), TERM="xterm-256color",
               COLORTERM="truecolor", FERLIE_NO_UPDATE_CHECK="1")
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(HOME / "webapp")
        os.execve(FERLIE, [str(FERLIE), "server.toml"], env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
    events, start = [], time.monotonic()

    def pump(seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if select.select([fd], [], [], 0.02)[0]:
                try:
                    data = os.read(fd, 65536)
                except OSError:
                    return False
                if not data:
                    return False
                events.append([round(time.monotonic() - start, 4), "o", data.decode("utf-8", "replace")])
        return True

    def send(data, pause=0.4):
        os.write(fd, data.encode())
        return pump(pause)

    def mouse(kind, col, row):
        code = {"down": ("0", "M"), "up": ("0", "m"), "drag": ("32", "M")}[kind]
        return f"\x1b[<{code[0]};{col + 1};{row + 1}{code[1]}"

    def click(col, row, n=1, pause=0.5):
        for _ in range(n):
            send(mouse("down", col, row) + mouse("up", col, row), 0.08)
        pump(pause)

    def typed(text, delay=0.07):
        for ch in text:
            send(ch, delay)

    # A scene in screen cells, as in scenes.py: text starts at column 5, line n is row n + 2.
    pump(0.8)
    click(15, 7, pause=0.7)                     # click on "4"
    click(15, 7, n=2, pause=0.5)                # double-click the word
    typed("8")
    pump(0.6)
    click(15, 11, n=2, pause=0.4)               # double-click info
    typed("debug")
    pump(0.6)
    send(mouse("down", 5, 16)); pump(0.1)       # drag across the host line
    for col in range(5, 36, 3):
        send(mouse("drag", col, 16), 0.03)
    send(mouse("up", 35, 16), 0.5)
    send("\x03", 0.5)                           # Ctrl+C
    send("\x06", 0.5)                           # Ctrl+F
    typed("staging", 0.09)
    pump(0.9)
    send("\r", 0.8)                             # next match
    send("\x1b", 0.5)
    send("\x13", 1.0)                           # Ctrl+S
    send("\x11", 0.5)                           # Ctrl+Q
    pump(0.3)
    try:
        os.waitpid(pid, 0)
    except ChildProcessError:
        pass
    header = {"version": 2, "width": COLS, "height": ROWS, "timestamp": int(time.time()),
              "title": "Ferlie 0.7.0 editing server.toml", "env": {"TERM": "xterm-256color"}}
    with open(out, "w") as f:
        f.write(json.dumps(header) + "\n")
        for event in events:
            f.write(json.dumps(event, ensure_ascii=False) + "\n")
    print(f"{out}: {len(events)} events, {events[-1][0]:.1f}s")


if __name__ == "__main__":
    main(sys.argv[1])
