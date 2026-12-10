#!/usr/bin/env python3
"""Measure startup and one edit-and-save against the real release binary."""
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

from pty_editor import BINARY, Session, control


def measure(path, runs):
    samples = []
    for _ in range(runs):
        previous = path.stat()
        session = Session([BINARY, path], path.parent, cols=100, rows=30)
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
        print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
