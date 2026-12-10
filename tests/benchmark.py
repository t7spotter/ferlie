#!/usr/bin/env python3
"""Measure startup and one edit-and-save against the real release binary."""
import json
import os
import select
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

from pty_editor import BINARY, Session, control

CTRL_END = b"\x1b[1;5F"
SHOW_CURSOR = b"\x1b[?25h"


def measure(path, runs, extra_env=None):
    samples = []
    for _ in range(runs):
        previous = path.stat()
        session = Session([BINARY, path], path.parent, cols=100, rows=30, extra_env=extra_env)
        try:
            output = session.read(timeout=12, stop=lambda data: b"\x1b[?25h" in data)
            start_ms = (time.monotonic() - session.start) * 1000
            assert b"\x1b[?25h" in output, output[-500:]
            rss_kib = int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(session.pid)]))
            before = time.monotonic()
            os.write(session.fd, b"X" + control("s"))
            saved = session.read(timeout=12, stop=lambda data: b"Saved " in data)
            save_ms = (time.monotonic() - before) * 1000
            assert b"Saved " in saved and path.stat().st_ino != previous.st_ino, saved[-500:]
            assert path.stat().st_size == previous.st_size + 1
            os.write(session.fd, control("q"))
            code, _ = session.wait()
            assert code == 0
            samples.append((start_ms, rss_kib, save_ms))
        finally:
            session.close()
    return {
        "runs": runs,
        "startup_ms_median": round(statistics.median(item[0] for item in samples), 2),
        "first_frame_rss_mib_median": round(statistics.median(item[1] for item in samples) / 1024, 2),
        "edit_and_save_ms_median": round(statistics.median(item[2] for item in samples), 2),
    }


def drain(session, quiet):
    while select.select([session.fd], [], [], quiet)[0]:
        try:
            if not os.read(session.fd, 1 << 20):
                return
        except OSError:
            return


def measure_keys(path, key, setup=b"", count=15):
    """Median time from one key to the end of the frame it causes."""
    session = Session([BINARY, path], path.parent, cols=120, rows=40)
    try:
        session.read(timeout=30, stop=lambda data: SHOW_CURSOR in data)
        os.write(session.fd, setup)
        drain(session, 1.0)
        samples = []
        for _ in range(count):
            start = time.monotonic()
            os.write(session.fd, key)
            output = b""
            while SHOW_CURSOR not in output and time.monotonic() - start < 30:
                if select.select([session.fd], [], [], 0.05)[0]:
                    output += os.read(session.fd, 1 << 20)
            samples.append((time.monotonic() - start) * 1000)
            drain(session, 0.05)
        return {"key_ms_median": round(statistics.median(samples), 2), "key_ms_max": round(max(samples), 2)}
    finally:
        session.close()


def measure_idle(path):
    session = Session([BINARY, path], path.parent, cols=100, rows=30)
    try:
        session.ready()
        stat = Path(f"/proc/{session.pid}/stat")
        if not stat.is_file():
            return None

        def cpu_ticks():
            fields = stat.read_text().rsplit(")", 1)[1].split()
            return sum(map(int, fields[11:13]))

        start = cpu_ticks()
        time.sleep(5)
        used = (cpu_ticks() - start) / os.sysconf("SC_CLK_TCK")
        os.write(session.fd, control("q"))
        code, _ = session.wait()
        assert code == 0
        return used
    finally:
        session.close()


def main():
    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        small = work / "small.txt"
        syntax = work / "service.toml"
        rust = work / "main.rs"
        large = work / "large.txt"
        long_line = work / "long-line.txt"
        small.write_text("A short configuration note.\n")
        syntax.write_text('[server]\nlisten = "127.0.0.1:8080"\nworkers = 4\n')
        rust.write_text('fn main() {\n    println!("Hello from Ferlie");\n}\n')
        line = b"2026-12-09 16:00:00 relay INFO request complete duration=12ms status=200\n"
        count = 50 * 1024 * 1024 // len(line)
        with large.open("wb") as file:
            blocks, remainder = divmod(count, 8192)
            for _ in range(blocks):
                file.write(line * 8192)
            file.write(line * remainder)
        long_line.write_bytes(b"a" * (8 * 1024 * 1024))
        results = {"binary_bytes": BINARY.stat().st_size}
        for path, runs in [(small, 9), (syntax, 9), (rust, 9), (large, 5), (long_line, 5)]:
            results[path.name] = {"initial_bytes": path.stat().st_size, **measure(path, runs)}
        results["idle_cpu_seconds_in_5s"] = measure_idle(small)
        slow = {"FERLIE_TEST_TAG": "v0.0.0", "FERLIE_TEST_CURL_DELAY": "2"}
        results["small.txt with a 2 s release check"] = measure(small, 5, extra_env=slow)

        unicode_line = work / "long-unicode-line.txt"
        unicode_line.write_text("é" * (4 * 1024 * 1024))
        wrapped = work / "wrapped-line.txt"
        wrapped.write_text(("word " * 180_000)[:900_000])
        source = work / "large.rs"
        source.write_text(Path(__file__).resolve().parent.parent.joinpath("src/ui.rs").read_text() * 12)
        for name, path, key, setup, count in [
            ("typing in small.txt", small, b"X", b"", 15),
            ("typing at the end of the 50 MiB file", large, b"X", CTRL_END, 15),
            ("typing at the end of an 8 MiB non-ASCII line", unicode_line, b"X", CTRL_END, 8),
            ("Left on an 8 MiB non-ASCII line", unicode_line, b"\x1b[D", CTRL_END, 8),
            ("typing at the end of a 900 KB wrapped line", wrapped, b"X", CTRL_END, 8),
            ("typing at the top of a 19k-line Rust file", source, b"X", b"", 15),
            ("typing at the end of a 19k-line Rust file", source, b"X", CTRL_END, 15),
            # The caret starts lower so it stays visible and the frame shows the cursor.
            ("scrolling the 50 MiB file", large, b"\x1b[<65;10;10M", b"\x1b[B" * 25, 6),
        ]:
            results[name] = measure_keys(path, key, setup, count)
        print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
