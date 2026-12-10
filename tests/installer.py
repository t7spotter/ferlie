#!/usr/bin/env python3
"""Test the installer with release assets and a deterministic HTTPS responder."""
import hashlib
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import unittest

BINARY = Path(sys.argv.pop(1) if len(sys.argv) > 1 else "target/debug/ferlie").resolve()
SCRIPT = Path(__file__).resolve().parents[1] / "install.sh"


class Installer(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.work = Path(work.name)
        self.bin_dir = self.work / "user binaries"
        tools = self.work / "tools"
        tools.mkdir()
        self.data = self.work / "release"
        self.data.mkdir()
        platform_os = {"Linux": "linux", "Darwin": "macos"}[platform.system()]
        arch = {"x86_64": "x86_64", "arm64": "arm64", "aarch64": "arm64"}[platform.machine()]
        self.asset = f"{platform_os}-{arch}"
        self.name = subprocess.check_output([BINARY, "--version"], text=True).split()[0]
        responder = tools / "curl"
        responder.write_text("""#!/bin/sh
set -eu
while [ "$#" -gt 2 ]; do shift; done
case "$2" in
    https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh) exec cat "$FIXTURE_INSTALLER" ;;
    https://github.com/demo/ferlie/releases/*|https://github.com/t7spotter/ferlie/releases/latest/download/*) ;;
    *) exit 27 ;;
esac
cp "$FIXTURES/${2##*/}" "$1"
if [ -n "${REPLACE_INSTALLATION:-}" ] && [ "${2##*/}" = "$FIXTURE_ASSET" ]; then
    mv "$FIXTURES/replacement" "$REPLACE_INSTALLATION"
fi
""")
        responder.chmod(0o755)
        self.env = os.environ | {"PATH": f"{tools}:{os.environ['PATH']}", "FIXTURES": str(self.data),
                                 "FIXTURE_ASSET": self.asset, "FIXTURE_INSTALLER": str(SCRIPT)}
        self.env.pop("REPLACE_INSTALLATION", None)
        self.deposit(BINARY.read_bytes())

    def deposit(self, data, asset=None):
        asset = asset or self.asset
        (self.data / asset).write_bytes(data)
        digest = hashlib.sha256(data).hexdigest()
        (self.data / (asset + ".sha256")).write_text(f"{digest}  {asset}\n")

    def run_installer(self, *args, expected=0):
        result = subprocess.run(
            ["sh", SCRIPT, "--bin-dir", self.bin_dir, *args],
            env=self.env, capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, expected, result.stdout + result.stderr)
        return result.stdout + result.stderr

    def run_update(self, expected=0, **env):
        result = subprocess.run(
            [self.bin_dir / self.name, "--update"], env=self.env | env,
            stdin=subprocess.DEVNULL, capture_output=True, text=True,
        )
        self.assertEqual(result.returncode, expected, result.stdout + result.stderr)
        return result.stdout + result.stderr

    def test_simplified_and_legacy_install_commands_on_supported_platforms(self):
        uname = self.work / "tools" / "uname"
        uname.write_text("""#!/bin/sh
case "$1" in
    -s) printf '%s\\n' "$FIXTURE_OS" ;;
    -m) printf '%s\\n' "$FIXTURE_ARCH" ;;
    *) exit 1 ;;
esac
""")
        uname.chmod(0o755)
        pipeline = 'curl -fsSL https://raw.githubusercontent.com/t7spotter/ferlie/main/install.sh | sh "$@"'
        invocations = [("simplified", []), ("legacy", ["-s", "--", "--repo", "t7spotter/ferlie"])]
        for system, arch, asset in (
            ("Linux", "x86_64", "linux-x86_64"),
            ("Linux", "aarch64", "linux-arm64"),
            ("Darwin", "x86_64", "macos-x86_64"),
            ("Darwin", "arm64", "macos-arm64"),
        ):
            payload = f"#!/bin/sh\nprintf 'ferlie {asset}\\n'\n".encode()
            self.deposit(payload, asset)
            for label, args in invocations:
                with self.subTest(asset=asset, command=label):
                    destination = self.work / f"{asset}-{label}"
                    env = self.env | {"XDG_BIN_HOME": str(destination), "FIXTURE_OS": system, "FIXTURE_ARCH": arch}
                    result = subprocess.run(["sh", "-c", pipeline, "install", *args],
                                            env=env, capture_output=True, text=True)
                    output = result.stdout + result.stderr
                    self.assertEqual(result.returncode, 0, output)
                    self.assertIn(f"Using t7spotter/ferlie release latest for {asset}", output)
                    installed = destination / self.name
                    self.assertEqual(installed.read_bytes(), payload)
                    self.assertEqual(subprocess.check_output([installed], text=True), f"ferlie {asset}\n")

    def test_install_upgrade_and_uninstall(self):
        output = self.run_installer("--repo", "demo/ferlie")
        for message in (
            f"Using demo/ferlie release latest for {self.asset}",
            f"Downloading {self.asset}.sha256...",
            f"Downloading {self.asset}...",
            "Verifying SHA-256 checksum...",
            "Installing to ",
            "Installed ",
            "export PATH=",
        ):
            self.assertIn(message, output)
        installation = self.bin_dir / self.name
        self.assertEqual(installation.read_bytes(), BINARY.read_bytes())
        self.assertIn(self.name + " ", subprocess.check_output([installation, "--version"], text=True))
        self.deposit(b"#!/bin/sh\nprintf 'ferlie newer\\n'\n")
        output = self.run_installer("--repo", "demo/ferlie", "--version", "v0.2.0")
        self.assertIn("Updating ", output)
        self.assertIn("Updated ", output)
        self.assertEqual(subprocess.check_output([installation], text=True), "ferlie newer\n")
        self.run_installer("--uninstall")
        self.assertFalse(installation.exists())
        self.assertEqual(list(self.bin_dir.iterdir()), [])
        self.assertIn("already absent", self.run_installer("--uninstall"))

    def test_checksum_failure_leaves_previous_binary_in_place(self):
        self.run_installer("--repo", "demo/ferlie")
        self.deposit(b"new release")
        (self.data / self.asset).write_bytes(b"tampered")
        self.assertIn("Checksum mismatch", self.run_installer("--repo", "demo/ferlie", expected=1))
        self.assertIn("Checksum mismatch", self.run_update(expected=1))
        self.assertEqual((self.bin_dir / self.name).read_bytes(), BINARY.read_bytes())
        self.assertEqual(len(list(self.bin_dir.iterdir())), 1)

    def test_running_installation_updates_in_place_without_a_terminal(self):
        self.run_installer("--repo", "demo/ferlie")
        installed = self.bin_dir / self.name
        old_inode = installed.stat().st_ino
        (self.data / self.asset).unlink()
        self.assertIn("Already up to date", self.run_update())
        self.assertEqual(installed.stat().st_ino, old_inode)

        other_dir = self.work / "other-bin"
        other_dir.mkdir()
        other = other_dir / self.name
        other.write_bytes(b"another installation")
        self.deposit(b"#!/bin/sh\nprintf 'ferlie newer\\n'\n")
        output = self.run_update(XDG_BIN_HOME=str(other_dir))
        self.assertIn("Using t7spotter/ferlie release latest", output)
        self.assertIn("Updated ", output)
        self.assertEqual(subprocess.check_output([installed], text=True), "ferlie newer\n")
        self.assertEqual(other.read_bytes(), b"another installation")
        self.assertEqual(list(self.bin_dir.iterdir()), [installed])

    def test_update_preserves_an_installation_changed_during_download(self):
        self.run_installer("--repo", "demo/ferlie")
        installed = self.bin_dir / self.name
        self.deposit(b"new release")
        (self.data / "replacement").write_bytes(b"concurrent update")
        output = self.run_update(expected=1, REPLACE_INSTALLATION=str(installed))
        self.assertIn("Installation changed", output)
        self.assertEqual(installed.read_bytes(), b"concurrent update")
        self.assertEqual(list(self.bin_dir.iterdir()), [installed])

    def test_running_installation_uninstalls_without_a_terminal(self):
        self.run_installer("--repo", "demo/ferlie")
        installed = self.bin_dir / self.name
        other_dir = self.work / "other-bin"
        other_dir.mkdir()
        other = other_dir / self.name
        other.write_bytes(b"another installation")
        config = self.work / "config" / self.name / "config.toml"
        draft = self.work / "state" / self.name / "recovery" / "draft.txt"
        for path, content in ((config, "theme = 'dark'\n"), (draft, "saved draft\n")):
            path.parent.mkdir(parents=True)
            path.write_text(content)
        env = self.env | {
            "XDG_BIN_HOME": str(other_dir),
            "XDG_CONFIG_HOME": str(self.work / "config"),
            "XDG_STATE_HOME": str(self.work / "state"),
        }
        result = subprocess.run([installed, "--uninstall"], env=env, stdin=subprocess.DEVNULL,
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(result.stdout.startswith("Removed "), result.stdout)
        self.assertEqual(Path(result.stdout.removeprefix("Removed ").strip()).resolve(), installed.resolve())
        self.assertFalse(installed.exists())
        self.assertEqual(other.read_bytes(), b"another installation")
        self.assertEqual(config.read_text(), "theme = 'dark'\n")
        self.assertEqual(draft.read_text(), "saved draft\n")

    def test_unsupported_platform_and_symlink_are_safe(self):
        uname = self.work / "tools" / "uname"
        uname.write_text("#!/bin/sh\nprintf 'Plan9\\n'\n")
        uname.chmod(0o755)
        self.assertIn("Unsupported OS", self.run_installer("--repo", "demo/ferlie", expected=1))
        self.bin_dir.mkdir()
        (self.bin_dir / self.name).symlink_to(BINARY)
        self.assertIn("Expected a regular file", self.run_installer("--uninstall", expected=1))
        self.assertTrue(BINARY.is_file())


if __name__ == "__main__":
    unittest.main(verbosity=2)
