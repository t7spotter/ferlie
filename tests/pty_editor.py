#!/usr/bin/env python3
"""Exercise the real binary over a controlling Unix PTY."""
import codecs
import errno
import fcntl
import json
import os
from pathlib import Path
import platform
import pty
import re
import select
import signal
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import time
import unittest

BINARY = Path(sys.argv.pop(1) if len(sys.argv) > 1 else "target/debug/ferlie").resolve()
CSI = re.compile(rb"\x1b\[[0-?]*[ -/]*[@-~]")
OSC = re.compile(rb"\x1b\][^\x07]*(?:\x07|\x1b\\)")
UP, DOWN, RIGHT, END = b"\x1b[A", b"\x1b[B", b"\x1b[C", b"\x1b[F"
LEFT = b"\x1b[D"
SHIFT_RIGHT = b"\x1b[1;2C"
F4, F6, F10 = b"\x1bOS", b"\x1b[17~", b"\x1b[21~"


def control(letter):
    return bytes([ord(letter.lower()) & 31])


def paste(text):
    return b"\x1b[200~" + text.encode() + b"\x1b[201~"


def mouse(code, x, y, release=False):
    return f"\x1b[<{code};{x + 1};{y + 1}{'m' if release else 'M'}".encode()


def click(x, y):
    return mouse(0, x, y) + mouse(0, x, y, release=True)


def process_running(pid):
    """True while the process exists and is not a zombie, on Linux and macOS."""
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    state = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    return bool(state) and not state.startswith("Z")


def plain(data):
    return CSI.sub(b"", OSC.sub(b"", data)).decode(errors="replace")


def release_responder(directory):
    tools = directory / "release-tools"
    tools.mkdir(exist_ok=True)
    curl = tools / "curl"
    if not curl.exists():
        curl.write_text("""#!/bin/sh
set -eu
[ -z "${FERLIE_TEST_CURL_LOG:-}" ] || printf '%s\\n' "$$" >> "$FERLIE_TEST_CURL_LOG"
destination=
while [ "$#" -gt 1 ]; do
    case "$1" in
        --output|-o) destination=$2; shift ;;
    esac
    shift
done
release=https://github.com/t7spotter/ferlie/releases
case "$1" in
    "$release/latest")
        case "$FERLIE_TEST_TAG" in
            offline) exit 28 ;;
            hang) exec sleep 60 ;;
        esac
        sleep "${FERLIE_TEST_CURL_DELAY:-0}"
        printf '%s/tag/%s' "$release" "$FERLIE_TEST_TAG"
        ;;
    "$release/download/$FERLIE_TEST_TAG/"*)
        cp "$FERLIE_TEST_ASSETS/${1##*/}" "$destination"
        ;;
    *) exit 27 ;;
esac
""")
        curl.chmod(0o755)
    return tools


class Session:
    def __init__(self, argv, directory, cols=80, rows=18, extra_env=None, blocked_signals=(), erase=None):
        self.events = []
        self.rows, self.cols = rows, cols
        self.start = time.monotonic()
        release_tools = release_responder(directory)
        rd, wr = os.pipe()
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            try:
                os.close(wr)
                os.read(rd, 1)
                os.close(rd)
                os.chdir(directory)
                if blocked_signals:
                    signal.pthread_sigmask(signal.SIG_BLOCK, blocked_signals)
                if erase is not None:
                    settings = termios.tcgetattr(0)
                    settings[6][termios.VERASE] = erase
                    termios.tcsetattr(0, termios.TCSANOW, settings)
                env = os.environ.copy()
                for key in ("DISPLAY", "WAYLAND_DISPLAY", "SSH_TTY", "COLORTERM", "NO_COLOR", "FERLIE_NO_UPDATE_CHECK",
                            "FERLIE_TEST_CURL_LOG", "FERLIE_TEST_CURL_DELAY", "CARGO_HOME"):
                    env.pop(key, None)
                env.update(TERM="xterm-256color", XDG_CONFIG_HOME=str(directory / "config"),
                           XDG_STATE_HOME=str(directory / "state"), SSH_CONNECTION="pty-fixture",
                           PATH=f"{release_tools}:{env['PATH']}", FERLIE_TEST_TAG="v0.0.0",
                           FERLIE_TEST_ASSETS=str(directory / "release-assets"),
                           LC_ALL="C.UTF-8")
                if extra_env:
                    for key, value in extra_env.items():
                        if value is None:
                            env.pop(key, None)
                        else:
                            env[key] = value
                os.execvpe(str(argv[0]), list(map(str, argv)), env)
            except Exception as error:
                print(error, file=sys.stderr, flush=True)
                os._exit(127)
        os.close(rd)
        self.resize(cols, rows)
        self.original = termios.tcgetattr(self.fd)
        self.exited = False
        os.write(wr, b"1")
        os.close(wr)

    def resize(self, cols, rows):
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

    def read(self, timeout=1.5, quiet=0.045, stop=None):
        output = bytearray()
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            wait = min(deadline - time.monotonic(), quiet) if output and not stop else deadline - time.monotonic()
            if wait <= 0 or not select.select([self.fd], [], [], wait)[0]:
                break
            try:
                block = os.read(self.fd, 65536)
            except OSError as error:
                if error.errno == errno.EIO:
                    break
                raise
            if not block:
                break
            self.events.append((time.monotonic() - self.start, block))
            output.extend(block)
            if stop and stop(bytes(output)):
                break
        return bytes(output)

    def ready(self):
        output = self.read(timeout=5, stop=lambda data: b"\x1b[?25h" in data)
        assert all(code in output for code in (b"\x1b[?1049h", b"\x1b[?2004h", b"\x1b[?25h")), output
        return output

    def send(self, payload, stop=None):
        pending = memoryview(payload)
        while pending:
            sent = os.write(self.fd, pending)
            pending = pending[sent:]
        return self.read(timeout=3, quiet=0.10, stop=stop)

    def assert_file(self, path, expected, output=b""):
        deadline = time.monotonic() + 4
        actual = None
        while time.monotonic() < deadline:
            if path.exists():
                actual = path.read_bytes()
                if actual == expected:
                    return
            output += self.read(timeout=0.12)
        raise AssertionError(f"{path.name}: expected {expected!r}, got {actual!r}; screen updates: {plain(output)!r}; "
                             f"{self.diagnosis()}")

    def diagnosis(self):
        """Describe the editor process and its recent output for intermittent failures."""
        if self.exited:
            state = "exited"
        else:
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            state = f"exited with {os.waitstatus_to_exitcode(status)}" if pid else "running"
            self.exited = bool(pid)
        history = plain(b"".join(block for _, block in self.events))
        return f"editor {state}; last output: {history[-800:]!r}"

    def wait(self):
        output = self.read(timeout=4, quiet=4)
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                self.exited = True
                return os.waitstatus_to_exitcode(status), output + self.read(timeout=0.15)
            time.sleep(0.015)
        raise AssertionError(f"editor stayed open: {plain(output)!r}")

    def hangup(self):
        """Close the terminal side, as a closed window or dropped SSH connection does."""
        os.close(self.fd)
        self.fd = None

    def exit_code_after_hangup(self, timeout=4):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                self.exited = True
                return os.waitstatus_to_exitcode(status)
            time.sleep(0.02)
        return None

    def close(self):
        if not self.exited:
            os.kill(self.pid, signal.SIGKILL)
            os.waitpid(self.pid, 0)
            self.exited = True
        if self.fd is not None:
            self.hangup()


class EditorPTY(unittest.TestCase):
    def setUp(self):
        if not BINARY.is_file():
            self.fail(f"Build the editor first: {BINARY}")
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.work = Path(work.name)

    def start(self, filename="text.txt", data=None, options=(), cols=80, rows=18):
        path = self.work / filename
        if data is not None:
            path.write_bytes(data)
        session = Session([BINARY, *options, path], self.work, cols, rows)
        self.addCleanup(session.close)
        session.ready()
        return session, path

    def finish(self, session, expected=0):
        os.write(session.fd, control("q"))
        code, output = session.wait()
        self.assertEqual(code, expected, plain(output))
        self.assertIn(b"\x1b[?1049l", output)
        self.assertEqual(termios.tcgetattr(session.fd), session.original)

    def update_session(self, tag="v9.0.0", binary=BINARY, args=(), **env):
        log = self.work / "curl.log"
        session = Session([binary, *args], self.work,
                          extra_env={"FERLIE_TEST_TAG": tag, "FERLIE_TEST_CURL_LOG": str(log), **env})
        self.addCleanup(session.close)
        # Startup must never wait for the release check.
        output = session.read(timeout=2, stop=lambda data: b"\x1b[?25h" in data)
        self.assertIn(b"\x1b[?25h", output, "startup waited for the network")
        self.assertNotIn(b"[y/N]", output)
        return session, output

    def curl_calls(self):
        log = self.work / "curl.log"
        return log.read_text().split() if log.exists() else []

    def update_state(self):
        path = self.work / "state" / "ferlie" / "update-check"
        return path.read_text(errors="replace") if path.is_file() and not path.is_symlink() else ""

    def wait_until(self, condition, timeout=4):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if condition():
                return
            time.sleep(0.02)
        self.fail("condition was not reached")

    def quit_cleanly(self, session):
        os.write(session.fd, control("q"))
        code, output = session.wait()
        self.assertEqual(code, 0, plain(output))
        return plain(output)

    def workspace(self, *paths, **options):
        session = Session([BINARY, *paths], self.work, cols=120, rows=22,
                          extra_env={"SHELL": "/bin/sh", "PS1": "guest> "}, **options)
        self.addCleanup(session.close)
        return session

    def test_tab_press_selects_and_closes_during_rapid_editing(self):
        one, two = self.work / "one.txt", self.work / "two.txt"
        one.write_text("first\n")
        two.write_text("second\n")
        session = self.workspace(one, two)
        session.ready()

        # Type, press the neighbouring tab, then type again before its release.
        session.send(b"A" + mouse(0, 17, 1) + b"B" + mouse(0, 17, 1, release=True))
        session.send(control("s"))
        session.assert_file(two, b"Bsecond\n")
        self.assertEqual(one.read_text(), "first\n")

        # Close the background draft using its ×. Cancel leaves it intact.
        pressed = plain(session.send(mouse(0, 12, 1)))
        self.assertIn("Save changes to one.txt?", pressed)
        session.send(mouse(0, 12, 1, release=True) + b"\x1b")
        session.send(click(4, 1) + control("s"))
        session.assert_file(one, b"Afirst\n")
        closed = session.send(mouse(0, 12, 1))
        self.assertIn("second", plain(closed))
        self.finish(session)

    def test_files_detects_external_changes_in_expanded_folders(self):
        project = self.work / "project"
        nested = project / "nested"
        nested.mkdir(parents=True)
        session = self.workspace(project)
        self.assertIn(b"nested", session.read(stop=lambda data: b"nested" in data))
        session.send(click(7, 3))

        # Create files outside Ferlie while the expanded tree is idle.
        source = nested / "fresh.txt"
        source.write_text("external\n")
        new_root_file = project / "top.txt"
        new_root_file.write_text("top\n")
        result = session.read(timeout=5, stop=lambda data: b"fresh.txt" in data and b"top.txt" in data)
        self.assertIn(b"fresh.txt", result)
        self.assertIn(b"top.txt", result)

        # The nested folder is still expanded. Rename the file externally, then
        # open the replacement through the same tree row.
        renamed = source.with_name("renamed.txt")
        source.rename(renamed)
        self.assertIn("renamed", plain(session.read(timeout=5, stop=lambda data: b"renamed" in data)))
        session.send(click(8, 4) + b"Z" + control("s"))
        session.assert_file(renamed, b"Zexternal\n")
        self.assertFalse(source.exists())
        self.finish(session)

    def test_workspace_panel_shortcuts_toggle_and_keep_shell_input(self):
        project = self.work / "project"
        project.mkdir()
        source = project / "xyz.txt"
        source.write_text("original")
        (project / ".env").touch()
        session = self.workspace(source)
        session.ready()

        tree = session.send(control("b"), stop=lambda data: b".env" in data)
        self.assertIn(b".env", tree)
        self.assertIn(b"\x1b[?25h", session.send(control("b")))

        panel = session.send(control("j"))
        self.assertIn("Shell 1", plain(panel))
        session.send(b"""printf '%s_%s\\n' SHORTCUT SHELL""")
        session.send(control("j"))
        session.send(b"draft " + control("s"))
        session.assert_file(source, b"draft original")

        session.send(control("j"))
        command = session.send(b"\r", stop=lambda data: b"SHORTCUT_SHELL" in data)
        self.assertIn(b"SHORTCUT_SHELL", command)

        tree = session.send(control("b"), stop=lambda data: b".env" in data)
        self.assertIn(b".env", tree)
        session.send(control("b") + control("j"))
        # Reopen the same shell and exit using ordinary Enter.
        session.send(control("j") + b"exit\r")
        session.send(control("j"))
        self.finish(session)

    def test_panel_grips_resize_from_titles_and_across_host_resize(self):
        project = self.work / "project"
        project.mkdir()
        source = project / "xyz.txt"
        text = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ\n"
        source.write_bytes(text)
        session = self.workspace(project)
        self.assertIn(b"xyz.txt", session.read(stop=lambda data: b"xyz.txt" in data))
        session.send(click(8, 3))

        # Some terminals coalesce motion. The release still applies the final size.
        session.send(mouse(0, 4, 1) + mouse(0, 16, 1, release=True))
        session.send(click(41, 1) + b"!" + control("s"))
        session.assert_file(source, b"!" + text)

        # The divider still owns the gesture when the pointer leaves its column.
        session.send(mouse(0, 36, 8) + mouse(32, 7, 8) + mouse(0, 7, 8, release=True))
        session.send(click(21, 1) + b"?" + control("s"))
        session.assert_file(source, b"?!" + text)

        session.send(click(89, 0))
        session.send(mouse(0, 3, 15) + mouse(32, 35, 13))
        session.resize(120, 23)
        session.read(timeout=0.25)
        session.send(mouse(0, 50, 11, release=True))
        # Ferlie repaints only the cells that changed, so a repeated line can arrive as
        # fragments. Read the size from files instead of searching the screen updates.
        grown, shrunk = self.work / "grown.size", self.work / "shrunk.size"
        session.send(f"stty size > '{grown}'\r".encode())
        session.assert_file(grown, b"10 119\n")

        # Release over the terminal grid should finish the resize.
        session.send(mouse(0, 60, 10) + mouse(0, 60, 18, release=True))
        session.send(f"stty size > '{shrunk}'\r".encode())
        session.assert_file(shrunk, b"3 119\n")
        session.send(b"exit\r")
        session.send(click(22, 1))
        self.finish(session)

    def test_panel_scrollbars_and_dotfiles(self):
        project = self.work / "project"
        config = project / ".cfg"
        config.mkdir(parents=True)
        (config / ".secret").touch()
        (project / ".env").touch()
        for index in range(70):
            (project / f"row-{index:02}.txt").touch()
        (project / "zz-bottom.txt").touch()
        session = self.workspace(project)
        tree = session.read(stop=lambda data: b".cfg" in data and b".env" in data)
        self.assertIn(b".cfg", tree)
        self.assertIn(b".env", tree)
        self.assertIn(".secret", plain(session.send(click(8, 3))))
        session.send(click(8, 3))

        self.assertIn("zz-bottom.txt", plain(session.send(click(23, 20))))
        drag = mouse(0, 23, 19) + mouse(32, 50, 1) + mouse(0, 50, 1, release=True)
        self.assertIn(".cfg", plain(session.send(drag)))

        session.send(click(89, 0))
        command = b"""printf '%s-%s\\n' OLDEST ROW; i=1; while [ "$i" -le 70 ]; do printf 'TAIL-%02d\\n' "$i"; i=$((i+1)); done; printf '%s_%s\\n' LIVE PROMPT\r"""
        output = session.send(command, stop=lambda data: b"LIVE_PROMPT" in data)
        self.assertIn("LIVE_PROMPT", plain(output))
        self.assertIn("OLDEST-ROW", plain(session.send(click(119, 16))))
        drag = mouse(0, 119, 16) + mouse(32, 50, 21) + mouse(0, 50, 21, release=True)
        self.assertIn("LIVE_PROMPT", plain(session.send(drag)))
        session.send(F10 + b"\r")
        self.assertIn("End running shells", plain(session.send(control("q"))))
        os.write(session.fd, LEFT + b"\r")
        code, output = session.wait()
        self.assertEqual(code, 0, plain(output))

    def test_workspace_tree_split_and_live_terminal(self):
        project = self.work / "project"
        source = project / "src"
        source.mkdir(parents=True)
        a, b = source / "a.txt", source / "b.txt"
        a.write_text("alpha\n")
        b.write_text("beta\n")
        (source / "loop").symlink_to(project, target_is_directory=True)
        (source / ".secret").touch()
        os.mkfifo(source / "pipe")
        session = self.workspace(project)
        initial = plain(session.read(stop=lambda data: b"src" in data))
        self.assertIn("project", initial)
        tree = plain(session.send(click(8, 3)))
        self.assertIn("a.txt", tree)
        self.assertIn("b.txt", tree)
        self.assertRegex(tree, r"↗ *loop")
        self.assertIn(".secret", tree)
        self.assertIn("regular", plain(session.send(click(8, 8))))
        session.send(click(8, 5))
        session.send(b"draft ")
        session.send(click(8, 6))
        drag = mouse(0, 40, 1) + mouse(32, 113, 6)
        self.assertIn("Split right", plain(session.send(drag)))
        session.send(mouse(0, 113, 6, release=True))
        session.resize(1, 1)
        session.read(timeout=0.15)
        session.resize(120, 22)
        session.read(stop=lambda data: b"b.txt" in data)
        session.send(click(77, 2) + b"R" + control("s"))
        session.assert_file(b, b"Rbeta\n")
        session.send(click(29, 2) + control("s"))
        session.assert_file(a, b"draft alpha\n")
        session.send(click(8, 6))
        session.send(click(77, 2) + b"S" + control("s"))
        session.assert_file(b, b"SRbeta\n")

        self.assertIn("Shell 1", plain(session.send(click(89, 0))))
        command = b"""test -t 0 && test -f src/a.txt && set -- $(stty size) && printf 'SIZE_%s_%s\\n' "$1" "$2"\r"""
        output = session.send(command, stop=lambda data: b"SIZE_5_119" in data)
        self.assertIn("SIZE_5_119", plain(output))
        session.send(b'sleep 1; printf "%s-%s\\n" HIDDEN DONE\r')
        session.send(click(89, 0))
        session.send(click(29, 2) + b"Z" + control("s"))
        session.assert_file(a, b"Zdraft alpha\n")
        time.sleep(1)
        self.assertIn("HIDDEN-DONE", plain(session.send(click(89, 0))))

        # New shell starts in the same folder and leaves the first one available.
        session.send(click(24, 15))
        session.send(b'exit 7\r')
        # The label appears once Ferlie reaps the shell, which a slow runner may delay.
        deadline = time.monotonic() + 8
        while not re.search(r"· *exit *7", session.diagnosis()) and time.monotonic() < deadline:
            session.read(timeout=0.2)
        self.assertRegex(session.diagnosis(), r"· *exit *7")
        session.send(click(15, 15) + b"\r")
        session.send(b'sleep 30\r')
        show = session.send(control("c") + b'printf "%s-%s\\n" CTRL C\r',
                            stop=lambda data: b"CTRL-C" in data)
        self.assertIn("CTRL-C", plain(show))
        session.resize(132, 23)
        output = session.send(b"""set -- $(stty size); printf 'SIZE_%s_%s\\n' "$1" "$2"\r""",
                              stop=lambda data: b"SIZE_6_131" in data)
        self.assertIn("SIZE_6_131", plain(output))
        session.send(click(29, 2) + b"!")
        self.assertIn("Save changes", plain(session.send(control("q"))))
        self.assertIn("End running shells", plain(session.send(RIGHT + b"\r")))
        session.send(b"\r")  # The safe default cancels quit.
        session.send(control("s"))
        self.assertIn("End running shells", plain(session.send(control("q"))))
        os.write(session.fd, LEFT + b"\r")
        code, output = session.wait()
        self.assertEqual(code, 0, plain(output))
        self.assertEqual(termios.tcgetattr(session.fd), session.original)

    def test_workspace_folder_picker_refresh_and_failed_shell_start(self):
        old = self.work / "old"
        new = self.work / "new"
        old.mkdir()
        new.mkdir()
        (old / "old-file").touch()
        (new / ".secret-file").touch()
        session = self.workspace(old)
        self.assertIn(b"old-file", session.read(stop=lambda data: b"old-file" in data))
        self.assertIn("Open folder", plain(session.send(click(9, 1))))
        session.send(paste(str(new)) + b"\r")
        (new / "external-file").touch()
        self.assertIn("Refresh", plain(session.send(click(17, 1))))
        session.send(DOWN + b"\r")
        session.send(click(17, 1) + DOWN * 2 + b"\r")
        session.send(click(8, 3) + b"seen" + control("s"))
        session.assert_file(new / "external-file", b"seen")
        session.send(click(17, 1) + DOWN * 2 + b"\r")
        session.send(click(8, 3) + b"visible" + control("s"))
        session.assert_file(new / ".secret-file", b"visible")
        (new / ".secret-file").unlink()
        (new / "external-file").unlink()
        new.rmdir()
        self.assertIn("Could not start shell", plain(session.send(click(89, 0))))
        session.send(b"\x1b")
        self.finish(session)

    def test_workspace_terminal_emulates_full_screen_mouse_and_paste(self):
        path = self.work / "notes.txt"
        path.write_text("original")
        script = self.work / "guest.py"
        script.write_text(r"""import os
import select
import termios
import time
import tty
from pathlib import Path

before = termios.tcgetattr(0)
tty.setraw(0)
try:
    seq = b"\x1b[?1049h\x1b[H\x1b[31m" + "界 FULL".encode()
    os.write(1, seq + b"\x1b[0m\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[6n\x1b]52;c;Z3Vlc3Q=\a")
    data = b""
    deadline = time.monotonic() + 5
    while b"\x1b[201~" not in data and time.monotonic() < deadline:
        if select.select([0], [], [], 0.15)[0]:
            data += os.read(0, 4096)
    Path("guest-input").write_bytes(data)
finally:
    os.write(1, b"\x1b[?1049l\x1b[?1002l\x1b[?1006l\x1b[?2004l")
    termios.tcsetattr(0, termios.TCSANOW, before)
""")
        session = self.workspace(path)
        session.ready()
        session.send(click(89, 0))
        output = session.send(b"python3 guest.py\r", stop=lambda data: b"FULL" in data)
        self.assertIn("界", plain(output))
        self.assertIn("FULL", plain(output))
        self.assertNotIn(b"\x1b]52;", output)
        session.send(click(7, 17) + paste("α\nβ"))
        result = self.work / "guest-input"
        self.wait_until(result.is_file)
        raw = result.read_bytes()
        self.assertIn(b"\x1b[1;8R", raw)
        self.assertIn(b"\x1b[<0;8;2M\x1b[<0;8;2m", raw)
        self.assertIn(paste("α\nβ"), raw)

        # The history extends past one screen and remains anchored as output arrives.
        output = session.send(b"""i=1; while [ "$i" -le 70 ]; do printf 'HIST_%02d\\n' "$i"; i=$((i+1)); done\r""",
                              stop=lambda data: b"HIST_70" in data)
        self.assertIn("HIST_70", plain(output))
        history = plain(session.send(mouse(64, 10, 17) * 5))
        self.assertRegex(history, r"HIST_[56][0-9]")
        session.send(F10 + b"\r")
        session.send(b"Z" + control("s"))
        session.assert_file(path, b"Zoriginal")
        self.assertIn("End running shells", plain(session.send(control("q"))))
        os.write(session.fd, LEFT + b"\r")
        code, output = session.wait()
        self.assertEqual(code, 0, plain(output))

    def test_workspace_hangup_reaps_shell_pipeline_and_recovers_tabs(self):
        first, second = self.work / "one.txt", self.work / "two.txt"
        first.write_text("one")
        second.write_text("two")
        session = self.workspace(first, second, blocked_signals=(signal.SIGHUP,))
        session.ready()
        session.send(mouse(0, 16, 1) + mouse(32, 113, 6) + mouse(0, 113, 6, release=True))
        session.send(click(4, 2) + b"A" + click(64, 2) + b"B")
        session.send(click(89, 0))
        session.send(b"""echo "$$" > shell.pid; sh -c 'trap "" HUP TERM; echo "$$" > job.pid; exec sleep 30' | cat\r""")
        job, shell = self.work / "job.pid", self.work / "shell.pid"
        self.wait_until(lambda: job.exists() and shell.exists() and job.stat().st_size and shell.stat().st_size)
        pids = [int(path.read_text()) for path in (job, shell)]
        self.assertTrue(all(process_running(pid) for pid in pids))
        session.hangup()
        self.assertEqual(session.exit_code_after_hangup(), 1)
        self.wait_until(lambda: not any(process_running(pid) for pid in pids))
        drafts = (self.work / "state").glob("*/recovery/draft-*.txt")
        self.assertEqual(sorted(draft.read_text() for draft in drafts), ["Aone", "Btwo"])

    def test_update_check_runs_in_background_and_notices_once_a_day(self):
        # --update can replace only a copy in a writable folder.
        installed = self.work / "bin" / "ferlie"
        installed.parent.mkdir()
        shutil.copy2(BINARY, installed)
        session, _ = self.update_session(binary=installed)
        self.wait_until(lambda: "latest=v9.0.0" in self.update_state())
        output = self.quit_cleanly(session)
        self.assertIn("Ferlie 9.0.0 is available (you have", output)
        self.assertIn("Update: ferlie --update", output)

        second, startup = self.update_session(binary=installed)
        self.assertIn("Ferlie 9.0.0 is available · run ferlie --update", plain(startup))
        self.assertNotIn("you have", self.quit_cleanly(second))
        self.assertEqual(len(self.curl_calls()), 1)

        # A copy that --update cannot replace still hears about the release.
        (self.work / "state" / "ferlie" / "update-notice").unlink()
        installed.parent.chmod(0o555)
        self.addCleanup(installed.parent.chmod, 0o755)
        if os.access(installed.parent, os.W_OK):
            return
        third, startup = self.update_session(binary=installed)
        self.assertIn("Ferlie 9.0.0 is available", plain(startup))
        self.assertNotIn("ferlie --update", plain(startup))
        output = self.quit_cleanly(third)
        self.assertIn("Ferlie 9.0.0 is available (you have", output)
        self.assertNotIn("Update:", output)

    def test_offline_unavailable_and_hanging_networks_stay_silent(self):
        for tag, env in [("offline", {}), ("v9.0.0", {"PATH": "/nonexistent"}), ("hang", {})]:
            with self.subTest(tag=tag, env=env):
                state = self.work / "state"
                shutil.rmtree(state, ignore_errors=True)
                (self.work / "curl.log").unlink(missing_ok=True)
                session, startup = self.update_session(tag, **env)
                if tag == "hang":
                    self.wait_until(lambda: self.curl_calls())
                else:
                    self.wait_until(lambda: "checked=" in self.update_state())
                started = time.monotonic()
                output = self.quit_cleanly(session)
                self.assertLess(time.monotonic() - started, 3, "quitting waited for the network")
                for text in (plain(startup), output):
                    self.assertNotIn("available", text)
                    self.assertNotIn("Update check", text)
                for pid in map(int, self.curl_calls()):
                    self.wait_until(lambda: not process_running(pid))
                if tag == "hang":
                    # An interrupted request records only when it started.
                    self.assertRegex(self.update_state(), r"^attempted=\d+\n$")
                else:
                    self.assertNotIn("latest=", self.update_state())

    def test_short_sessions_retry_hourly_and_concurrent_editors_check_once(self):
        session, _ = self.update_session("hang")
        self.wait_until(lambda: len(self.curl_calls()) == 1)
        self.quit_cleanly(session)
        attempted = self.update_state()
        self.assertRegex(attempted, r"^attempted=\d+\n$")
        # A second short session within the hour makes no request.
        session, _ = self.update_session("hang")
        time.sleep(0.5)
        self.quit_cleanly(session)
        self.assertEqual(len(self.curl_calls()), 1)
        # After an hour the interrupted check is retried.
        state = self.work / "state" / "ferlie" / "update-check"
        state.write_text(f"attempted={int(time.time()) - 3601}\n")
        session, _ = self.update_session("hang")
        self.wait_until(lambda: len(self.curl_calls()) == 2)
        self.quit_cleanly(session)

        state.unlink()
        (self.work / "curl.log").unlink()
        first, _ = self.update_session(FERLIE_TEST_CURL_DELAY="1")
        second, _ = self.update_session(FERLIE_TEST_CURL_DELAY="1")
        self.wait_until(lambda: "latest=v9.0.0" in self.update_state())
        self.quit_cleanly(first)
        self.quit_cleanly(second)
        self.assertEqual(len(self.curl_calls()), 1)

    def test_release_requests_end_with_the_editor(self):
        for ending in ("quit", "SIGTERM", "hangup"):
            with self.subTest(ending=ending):
                shutil.rmtree(self.work / "state", ignore_errors=True)
                (self.work / "curl.log").unlink(missing_ok=True)
                session, _ = self.update_session("hang")
                self.wait_until(lambda: self.curl_calls())
                session.send(b"unsaved ")
                if ending == "quit":
                    os.write(session.fd, control("q") + b"\x1b[C\r")
                    session.wait()
                elif ending == "SIGTERM":
                    os.kill(session.pid, signal.SIGTERM)
                    session.wait()
                else:
                    session.hangup()
                    self.assertIsNotNone(session.exit_code_after_hangup())
                (pid,) = map(int, self.curl_calls())
                self.wait_until(lambda: not process_running(pid), timeout=2)

    def test_damaged_symlinked_and_unwritable_state_is_ignored(self):
        state = self.work / "state" / "ferlie"
        state.mkdir(parents=True)
        (state / "update-check").write_bytes(b"\xff\x00checked=tomorrow\nlatest=v9\n")
        session, _ = self.update_session()
        self.wait_until(lambda: "latest=v9.0.0" in self.update_state())
        self.quit_cleanly(session)

        victim = self.work / "victim.txt"
        victim.write_text("keep\n")
        (state / "update-check").unlink()
        (state / "update-check").symlink_to(victim)
        session, _ = self.update_session("v9.1.0")
        self.wait_until(lambda: "latest=v9.1.0" in self.update_state())
        self.quit_cleanly(session)
        self.assertEqual(victim.read_text(), "keep\n")

        (state / "update-check").unlink()
        (state / "update-check").mkdir()
        (state / "update-notice").unlink()
        (state / "update-notice").mkdir()
        session, _ = self.update_session("v9.2.0")
        self.wait_until(lambda: len(self.curl_calls()) == 3)
        self.assertNotIn("available", self.quit_cleanly(session))

    def test_opt_outs_and_package_managed_copies_skip_update_checks(self):
        state = self.work / "state" / "ferlie"
        state.mkdir(parents=True)
        (state / "update-check").write_text(f"checked={int(time.time())}\nlatest=v9.0.0\n")
        config = self.work / "config" / "ferlie"
        config.mkdir(parents=True)
        managed = self.work / "Cellar" / "ferlie" / "0.5.0" / "bin" / "ferlie"
        managed.parent.mkdir(parents=True)
        shutil.copy2(BINARY, managed)
        for binary, env, settings in [
            (BINARY, {"FERLIE_NO_UPDATE_CHECK": "1"}, ""),
            (BINARY, {}, "update_check = false\n"),
            (managed, {}, ""),
        ]:
            with self.subTest(binary=binary, env=env, settings=settings):
                (config / "config.toml").write_text(settings)
                (state / "update-check").write_text("latest=v9.0.0\n")
                session, startup = self.update_session(binary=binary, **env)
                time.sleep(0.3)
                output = self.quit_cleanly(session)
                for text in (plain(startup), output):
                    self.assertNotIn("available", text)
                self.assertEqual(self.curl_calls(), [])
        result = subprocess.run([managed, "--update"], capture_output=True, text=True, timeout=10)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("managed by Homebrew", result.stderr)

    def test_drag_copy_cut_internal_paste_and_undo(self):
        session, path = self.start(data=b"alpha beta\ngamma delta\n")
        session.send(mouse(0, 4, 1) + mouse(32, 9, 1) + mouse(0, 9, 1, release=True))
        copied = session.send(control("c"))
        self.assertIn("board", plain(copied))
        session.send(END + control("v") + control("z") + control("y"))
        output = session.send(control("s"))
        session.assert_file(path, b"alpha betaalpha\ngamma delta\n", output)
        session.send(click(4, 2) * 2)
        session.send(control("x"))
        output = session.send(control("s"))
        session.assert_file(path, b"alpha betaalpha\n delta\n", output)
        self.finish(session)

    def test_input_bursts_are_not_lost(self):
        session, path = self.start(data=b"end\n")
        # Nothing follows the burst, so its last key must not wait for more input.
        burst = b"abcdefghij" * 60 + LEFT * 5 + b"X" + click(0, 1) + b"<" + control("s")
        os.write(session.fd, burst)
        expected = b"<" + b"abcdefghij" * 59 + b"abcdeXfghijend\n"
        session.assert_file(path, expected)
        self.finish(session)

    def test_keyboard_unicode_crlf_paste_and_selection_delete(self):
        session, path = self.start(data="\t界e\u0301 x\r\nlast\r\n".encode(), options=("+1:2",))
        session.send(SHIFT_RIGHT + "🐈".encode() + SHIFT_RIGHT + b"\x1b[3~")
        output = session.send(paste("A\nB") + control("s"))
        session.assert_file(path, "\t🐈A\r\nB x\r\nlast\r\n".encode(), output)
        output = session.send(control("z") + control("s"))
        session.assert_file(path, "\t🐈 x\r\nlast\r\n".encode(), output)
        self.finish(session)

    def test_persian_source_and_ascii_punctuation_round_trip(self):
        source = 'value = {"name": "شرکت نمونه فارسی", "city": "تهران، ایران", "id": 12}\r\n'
        path = self.work / "mixed.py"
        path.write_bytes(source.encode())
        session = Session([BINARY, path], self.work)
        self.addCleanup(session.close)
        before = session.ready()
        self.assertIn(b"\x1b[?7l", before)
        self.assertIn(b"\x1b[2K", before)

        output = session.send(END + b" # update" + control("s"))
        session.assert_file(path, source.replace("\r\n", " # update\r\n").encode(), output)
        output = session.send(control("z") + control("s"))
        session.assert_file(path, source.encode(), output)
        os.write(session.fd, control("q"))
        code, output = session.wait()
        self.assertEqual(code, 0, plain(output))
        self.assertIn(b"\x1b[?7h", output)
        self.assertEqual(termios.tcgetattr(session.fd), session.original)

    def test_wrap_hit_resize_and_triple_click(self):
        session, path = self.start(data=b"hello world yay\nother\n", cols=15, rows=10)
        output = session.send(click(4, 2) + b"X" + control("s"))
        session.assert_file(path, b"hello Xworld yay\nother\n", output)
        session.resize(55, 12)
        resized = session.read(timeout=4, stop=lambda data: b"\x1b[?25h" in data)
        self.assertIn(b"\x1b[?25h", resized)
        session.send(click(5, 1) * 3)
        output = session.send(paste("replacement\n") + control("s"))
        session.assert_file(path, b"replacement\nother\n", output)
        self.finish(session)

    def test_wheel_keeps_cursor_and_word_navigation(self):
        session, path = self.start(data=b"one two\n" * 22, rows=8)
        session.send(mouse(65, 6, 2) * 3)
        output = session.send(b"\x1b[1;5C" + b"X" + control("s"))
        session.assert_file(path, b"one Xtwo\n" + b"one two\n" * 21, output)
        self.finish(session)

    def test_scrollbar_track_and_drag_keep_the_caret_in_place(self):
        data = b"FIRST LINE\n" + b"middle\n" * 200 + b"LAST LINE\n"
        session, path = self.start(data=data)
        column, top, bottom = session.cols - 2, 1, session.rows - 2
        self.assertIn("LAST LINE", plain(session.send(click(column, bottom))))

        drag = mouse(0, column, bottom) + mouse(32, column, top) + mouse(0, column, top, release=True)
        self.assertIn("FIRST LINE", plain(session.send(drag)))
        self.assertIn("LAST LINE", plain(session.send(click(column, bottom))))
        output = session.send(b"X" + control("s"))
        session.assert_file(path, b"X" + data, output)
        self.finish(session)

    def test_minimap_toggle_and_click_to_navigate(self):
        data = b"FIRST LINE\n" + b"middle\n" * 1_000 + b"LAST LINE\n"
        session, path = self.start(data=data)
        open_view = F10 + LEFT
        braille = r"[\u2801-\u28ff]"
        self.assertRegex(plain(session.send(open_view)), r"(?<!✓ )Minimap")
        enabled = plain(session.send(DOWN * 5 + b"\r"))
        self.assertIn("Minimap on", enabled)
        self.assertRegex(enabled, braille)

        column = session.cols - 8
        self.assertIn("LAST LINE", plain(session.send(click(column, session.rows - 2))))
        self.assertIn("FIRST LINE", plain(session.send(click(column, 1))))
        self.assertIn("✓ Minimap", plain(session.send(open_view)))
        disabled = plain(session.send(DOWN * 5 + b"\r"))
        self.assertIn("Minimap off", disabled)
        self.assertNotRegex(plain(session.send(click(session.cols - 2, session.rows - 2))), braille)
        output = session.send(b"X" + control("s"))
        session.assert_file(path, b"X" + data, output)
        self.finish(session)

    def test_find_replace_all_and_go_to_line(self):
        session, path = self.start(data=b"cat dog\ncat dog\n")
        session.send(control("f"))
        session.send(b"dog\r")
        session.send(b"\x1b", stop=lambda data: b"\x1b[?25h" in data)
        session.send(b"fox")
        session.send(F4)
        session.send(b"cat\towl\t\t\t\r")
        session.send(b"\x1b", stop=lambda data: b"\x1b[?25h" in data)
        session.send(control("g") + b"2:1\r")
        output = session.send(b">" + control("s"))
        session.assert_file(path, b"owl dog\n>owl fox\n", output)
        self.finish(session)

    def test_backspace_that_sends_control_h(self):
        path = self.work / "erase.txt"
        path.write_bytes(b"abc\n")
        session = Session([BINARY, path], self.work, erase=b"\x08")
        self.addCleanup(session.close)
        session.original[6][termios.VERASE] = b"\x08"
        session.ready()
        output = session.send(END + b"\x08" + control("s"))
        session.assert_file(path, b"ab\n", output)
        self.assertIn("Find and replace", plain(session.send(F4)))
        session.send(b"\x1b", stop=lambda data: b"\x1b[?25h" in data)
        self.finish(session)

        default, _ = self.start(data=b"abc\n")
        self.assertIn("Find and replace", plain(default.send(control("h"))))
        default.send(b"\x1b", stop=lambda data: b"\x1b[?25h" in data)
        self.finish(default)

    def test_conflict_confirmation_open_and_save_as(self):
        session, path = self.start(data=b"original\n")
        session.send(b"edit ")
        path.write_text("external\n")
        self.assertIn("File changed on disk", plain(session.send(control("s"))))
        self.assertEqual(path.read_text(), "external\n")
        self.assertIn("Save changes to text.txt?", plain(session.send(control("q"))))
        session.send(b"\x1b", stop=lambda data: b"\x1b[?25h" in data)
        copy = self.work / "copy.txt"
        session.send(F10)
        session.send(DOWN * 3 + b"\r")
        output = session.send(paste(str(copy)) + b"\r")
        session.assert_file(copy, b"edit original\n", output)
        self.assertEqual(path.read_text(), "external\n")
        fresh = self.work / "fresh.txt"
        session.send(control("o"))
        session.send(paste(str(fresh)) + b"\r")
        output = session.send(b"hello" + control("s"))
        session.assert_file(fresh, b"hello", output)
        self.finish(session)

    def test_read_only_and_mouse_toggle(self):
        path = self.work / "locked.txt"
        path.write_text("protected")
        path.chmod(0o444)
        session = Session([BINARY, path], self.work)
        self.addCleanup(session.close)
        self.assertIn("Read-only", plain(session.ready()))
        self.assertIn("Read-only", plain(session.send(b"X")))
        self.assertIn(b"\x1b[?1006l", session.send(b"\x1bOQ"))
        self.assertIn(b"\x1b[?1006h", session.send(b"\x1bOQ"))
        self.assertEqual(path.read_text(), "protected")
        self.finish(session)

    def test_footer_quit_prompts_to_save_before_quitting(self):
        session, path = self.start(data=b"original\n")
        footer_quit = click(57, session.rows - 1)
        session.send(b"edit ")
        self.assertIn("Save changes to text.txt?", plain(session.send(footer_quit)))
        session.send(b"\x1b", stop=lambda data: b"\x1b[?25h" in data)
        self.assertEqual(path.read_bytes(), b"original\n")
        self.assertIn("Save changes to text.txt?", plain(session.send(footer_quit)))
        os.write(session.fd, b"\r")
        code, output = session.wait()
        self.assertEqual(code, 0, plain(output))
        self.assertEqual(path.read_bytes(), b"edit original\n")
        self.assertEqual(termios.tcgetattr(session.fd), session.original)

    def test_platform_number_shortcuts_jump_to_tabs(self):
        paths = [self.work / f"tab-{index}.txt" for index in range(1, 11)]
        for path in paths:
            path.write_bytes(b"original\n")
        session = Session([BINARY, *paths], self.work)
        self.addCleanup(session.close)
        session.ready()
        for digit, path in [("2", paths[1]), ("0", paths[9])]:
            if platform.system() == "Darwin":
                chord = f"\x1b[{ord(digit)};5u".encode()
            else:
                chord = b"\x1b" + digit.encode()
            output = session.send(chord + b"X" + control("s"))
            session.assert_file(path, b"Xoriginal\n", output)
        self.assertEqual(paths[0].read_bytes(), b"original\n")
        self.finish(session)

    def test_save_path_completion_from_root_with_arrows_and_mouse(self):
        (self.work / "pictures").mkdir()
        destination = self.work / "projects" / "alpha farm"
        destination.mkdir(parents=True)
        (destination.parent / "zeta").mkdir()
        session = Session([BINARY], self.work)
        self.addCleanup(session.close)
        session.ready()
        session.send(b"draft" + control("s"))
        self.assertIn("Navigate", plain(session.send(b"/")))
        output = session.send(control("a") + paste(str(self.work) + "/p"))
        self.assertIn("pictures/", plain(output))
        self.assertIn("projects/", plain(output))
        self.assertIn("alpha farm/", plain(session.send(DOWN * 2 + b"\r")))
        # The panel rests on the footer: hint, button, two suggestions. Click the first.
        session.send(click(15, session.rows - 5))
        output = session.send(b"final.txt\r")
        session.assert_file(destination / "final.txt", b"draft", output)
        self.finish(session)

    def test_open_path_completion_with_tab_and_enter(self):
        directory = self.work / "folder"
        directory.mkdir()
        path = directory / "café report.txt"
        path.write_bytes(b"original\n")
        session = Session([BINARY], self.work)
        self.addCleanup(session.close)
        session.ready()
        output = session.send(control("o") + b"fo\t")
        self.assertIn("café report.txt", plain(output))
        session.send(b"caf" + DOWN + b"\r\r")
        output = session.send(b"X" + control("s"))
        session.assert_file(path, b"Xoriginal\n", output)
        self.finish(session)

    @unittest.skipIf(os.geteuid() == 0, "root can bypass directory write permissions")
    def test_unwritable_parent_leaves_draft_and_original_intact(self):
        directory = self.work / "protected"
        directory.mkdir()
        path = directory / "file.txt"
        path.write_text("original")
        directory.chmod(0o500)
        self.addCleanup(directory.chmod, 0o700)
        session = Session([BINARY, path], self.work)
        self.addCleanup(session.close)
        self.assertIn("folder is not writable", plain(session.ready()))
        session.send(b"edit ")
        response = plain(session.send(control("s")))
        self.assertIn("Cannot write in this folder (permission denied) · use Save as", response)
        self.assertEqual(path.read_text(), "original")
        session.send(control("q"))
        session.send(b"\t\r")
        code, output = session.wait()
        self.assertEqual(code, 0, plain(output))

    def test_signal_restores_terminal_and_recovers_dirty_text(self):
        session, path = self.start(data=b"original")
        session.send(b"draft ")
        os.kill(session.pid, signal.SIGTERM)
        code, output = session.wait()
        self.assertEqual(code, 1, plain(output))
        self.assertIn("Recovered", plain(output))
        self.assertIn(b"\x1b[?1049l", output)
        self.assertEqual(termios.tcgetattr(session.fd), session.original)
        drafts = list((self.work / "state").glob("*/recovery/draft-*.txt"))
        self.assertEqual(len(drafts), 1)
        self.assertEqual(drafts[0].read_bytes(), b"draft original")
        self.assertEqual(drafts[0].stat().st_mode & 0o777, 0o600)
        self.assertEqual(path.read_bytes(), b"original")

    def assert_hangup_recovers(self, blocked_signals=()):
        path = self.work / "notes.txt"
        path.write_bytes(b"original")
        session = Session([BINARY, path], self.work, blocked_signals=blocked_signals)
        self.addCleanup(session.close)
        session.ready()
        session.send(b"unsaved ")
        session.hangup()
        code = session.exit_code_after_hangup()
        self.assertIsNotNone(code, "editor kept running after its terminal closed")
        self.assertEqual(code, 1)
        drafts = list((self.work / "state").glob("*/recovery/draft-*.txt"))
        self.assertEqual(len(drafts), 1)
        self.assertEqual(drafts[0].read_bytes(), b"unsaved original")
        self.assertEqual(drafts[0].stat().st_mode & 0o777, 0o600)
        for folder in (drafts[0].parent, drafts[0].parent.parent):
            self.assertEqual(folder.stat().st_mode & 0o777, 0o700, folder)
        self.assertEqual(path.read_bytes(), b"original")

    def test_terminal_hangup_exits_and_recovers_dirty_text(self):
        self.assert_hangup_recovers()

    def test_terminal_hangup_without_sighup_still_exits(self):
        self.assert_hangup_recovers(blocked_signals=(signal.SIGHUP,))

    def test_osc52_reports_request_and_internal_copy_stays_available(self):
        name = subprocess.check_output([BINARY, "--version"], text=True).split()[0]
        config = self.work / "config" / name
        config.mkdir(parents=True)
        (config / "config.toml").write_text("osc52 = true\n")
        session, path = self.start(data=b"hello\nworld")
        data = session.send(control("a") + control("c"))
        self.assertIn(b"\x1b]52;c;aGVsbG8Kd29ybGQ=\x07", data)
        self.assertIn("terminal copy requested", plain(data))
        output = session.send(END + control("v") + control("s"))
        session.assert_file(path, b"hello\nworldhello\nworld", output)
        self.finish(session)

    def test_appearance_preview_cancel_apply_and_save(self):
        config = self.work / "config" / "ferlie" / "config.toml"
        config.parent.mkdir(parents=True)
        before = b"# Personal settings\r\n\"theme\"  = 'dark' # keep this\r\ntab_size = 8\r\nosc52 = true\r\n"
        config.write_bytes(before)
        config.chmod(0o640)
        session, path = self.start(data=b"hello\nworld\n")
        self.assertIn("Appearance", plain(session.send(click(70, 0) + b"\r")))
        self.assertIn("Live preview", plain(session.send(RIGHT)))
        session.send(b"\x1b", stop=lambda data: b"\x1b[?25h" in data)
        self.assertEqual(config.read_bytes(), before)
        self.assertIn("Dark", plain(session.send(F6)))
        self.assertIn("Appearance applied", plain(session.send(RIGHT + b"\t" * 7 + b"\r")))
        self.assertEqual(config.read_bytes(), before)
        self.assertIn("Light", plain(session.send(F6)))
        # Choose Violet, switch off line numbers, then save the draft.
        session.send(b"\t" + RIGHT * 2 + b"\t " + b"\t" * 6)
        output = session.send(b"\r")
        self.assertIn("Appearance saved as default", plain(output))
        content = config.read_bytes()
        self.assertEqual(content.splitlines()[:4], before.replace(b"'dark'", b'"light"').splitlines())
        self.assertIn(b'accent = "violet"\r\n', content)
        self.assertIn(b"line_numbers = false\r\n", content)
        self.assertEqual(config.stat().st_mode & 0o777, 0o640)
        self.assertEqual(path.read_bytes(), b"hello\nworld\n")
        self.finish(session)

        second, _ = self.start()
        reopened = plain(second.send(F6))
        self.assertIn("Light", reopened)
        self.assertIn("Violet", reopened)
        second.send(b"\x1b", stop=lambda data: b"\x1b[?25h" in data)
        self.finish(second)

    def test_appearance_save_error_keeps_draft_with_no_color(self):
        config = self.work / "config" / "ferlie" / "config.toml"
        session = Session([BINARY], self.work, extra_env={"NO_COLOR": "1"})
        self.addCleanup(session.close)
        session.ready()
        self.assertIn("NO_COLORisset", re.sub(r"\s+", "", plain(session.send(F6))))
        session.send(RIGHT + b"\t" * 8)
        config.parent.mkdir(parents=True)
        config.write_text('theme = "unfinished\n')
        self.assertIn("Could not save appearance", plain(session.send(b"\r")))
        self.assertEqual(config.read_text(), 'theme = "unfinished\n')
        config.write_text("tab_size = 6\n")
        self.assertIn("Appearance saved as default", plain(session.send(b"\r")))
        self.assertIn('theme = "light"', config.read_text())
        self.assertIn("tab_size = 6", config.read_text())
        self.finish(session)


def record(destination):
    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        path = work / "service.toml"
        path.write_text(
            "# Relay service\n\n[server]\nlisten = \"127.0.0.1:8080\"\nworkers = 4\n\n"
            "[logging]\nlevel = \"info\"\nformat = \"compact\"\n\n"
            "[timeouts]\nconnect_ms = 250\nrequest_ms = 1500\n"
        )
        session = Session([BINARY, path], work, cols=78, rows=19, extra_env={"COLORTERM": "truecolor"})
        try:
            session.ready()
            time.sleep(1.0)
            session.send(mouse(0, 12, 6) + mouse(32, 28, 6) + mouse(0, 28, 6, release=True))
            time.sleep(0.9)
            session.send(control("f") + paste("workers"))
            time.sleep(1.0)
            session.send(b"\x1b")
            session.send(control("g") + b"5:12\r")
            session.send(b"\x7f6")
            time.sleep(0.8)
            session.send(control("s"))
            time.sleep(0.9)
            session.send(control("q"))
            session.wait()
            assert "workers = 6" in path.read_text(), path.read_text()
        finally:
            session.close()
        header = {"version": 2, "width": 78, "height": 19, "title": "Ferlie editing service.toml",
                  "env": {"TERM": "xterm-256color"}}
        with open(destination, "w", encoding="utf-8") as file:
            file.write(json.dumps(header) + "\n")
            decoder = codecs.getincrementaldecoder("utf-8")(errors="replace")
            for timestamp, block in session.events:
                text = decoder.decode(block)
                if text:
                    file.write(json.dumps([round(timestamp, 4), "o", text], ensure_ascii=False) + "\n")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--record":
        record(sys.argv[2])
    else:
        unittest.main(verbosity=2)
