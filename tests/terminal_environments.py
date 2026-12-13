#!/usr/bin/env python3
"""Optional native X11 and tmux smoke tests."""
import os
from pathlib import Path
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time

from pty_editor import BINARY, Session, click, control, paste, plain, process_running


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
        directory, rows=26, extra_env={"TMUX": None},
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


def tmux_hangup(directory):
    source = directory / "source.txt"
    source.write_text("original\n")
    tmux = shutil.which("tmux")
    assert tmux, "tmux is required"
    socket = str(directory / "tmux.sock")
    env = {**os.environ, "XDG_STATE_HOME": str(directory / "state"),
           "XDG_CONFIG_HOME": str(directory / "config"), "FERLIE_NO_UPDATE_CHECK": "1",
           "TERM": "xterm-256color"}
    env.pop("TMUX", None)
    command = shlex.join(map(str, [BINARY, source]))
    subprocess.run([tmux, "-S", socket, "-f", "/dev/null", "new-session", "-d", "-x", "80", "-y", "20",
                    command], env=env, check=True)
    pane = subprocess.run([tmux, "-S", socket, "list-panes", "-F", "#{pane_pid}"],
                          capture_output=True, text=True, check=True).stdout.split()
    time.sleep(1)
    subprocess.run([tmux, "-S", socket, "send-keys", "-l", "unsaved "], check=True)
    time.sleep(0.5)
    subprocess.run([tmux, "-S", socket, "kill-server"], check=False)
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline and any(process_running(int(pid)) for pid in pane):
        time.sleep(0.05)
    assert not any(process_running(int(pid)) for pid in pane), "editor kept running after tmux exited"
    drafts = list((directory / "state").glob("*/recovery/draft-*.txt"))
    assert [draft.read_text() for draft in drafts] == ["unsaved original\n"], drafts
    print("Closing tmux saved a recovery draft and left no editor process.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        {"x11": x11, "tmux": tmux, "tmux-hangup": tmux_hangup}[sys.argv[1]](Path(directory))
