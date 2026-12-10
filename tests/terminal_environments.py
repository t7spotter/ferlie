#!/usr/bin/env python3
"""Optional native X11 and tmux smoke tests."""
import os
from pathlib import Path
import shlex
import shutil
import signal
import sys
import tempfile

from pty_editor import BINARY, Session, click, control, paste, plain


def close(session):
    status, output = session.wait()
    assert status == 0, plain(output)


def x11(directory):
    source = directory / "source.txt"
    source.write_text("system\nclipboard\n")
    output = directory / "pasted.txt"
    env = {"DISPLAY": os.environ["DISPLAY"], "SSH_CONNECTION": None}
    first = Session([BINARY, source], directory, extra_env=env)
    try:
        first.ready()
        copied = first.send(control("a") + control("c"))
        assert "System" in plain(copied), plain(copied)
        second = Session([BINARY, output], directory, extra_env=env)
        try:
            second.ready()
            pasted = second.send(control("v") + control("s"))
            second.assert_file(output, source.read_bytes(), pasted)
            second.send(control("q"))
            close(second)
        finally:
            second.close()
        first.send(control("q"))
        close(first)
    finally:
        first.close()
    print("Native X11 clipboard copied multiline text between two editor processes.")


def tmux(directory):
    source = directory / "source.txt"
    source.write_text("first\nsecond\n")
    tmux = shutil.which("tmux")
    assert tmux, "tmux is required"
    socket = directory / "tmux.sock"
    command = shlex.join(map(str, [BINARY, source]))
    session = Session(
        [tmux, "-S", socket, "-f", "/dev/null", "new-session", "-s", "editor", command],
        directory, extra_env={"TMUX": None},
    )
    try:
        output = session.read(timeout=5, stop=lambda data: "first" in plain(data))
        assert "first" in plain(output), plain(output)
        session.send(click(4, 4))
        saved = session.send(paste("inserted ") + control("s"))
        session.assert_file(source, b"first\ninserted second\n", saved)
        os.write(session.fd, control("q"))
        close(session)
    finally:
        if not session.exited:
            os.kill(session.pid, signal.SIGTERM)
        session.close()
    print("tmux passed through mouse positioning, bracketed paste, save, and quit.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        {"x11": x11, "tmux": tmux}[sys.argv[1]](Path(directory))
