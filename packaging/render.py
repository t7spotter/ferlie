#!/usr/bin/env python3
"""Render package-manager files from the verified release binaries.

Usage: render.py DIST_DIR OUT_DIR {wheels|formula|pkgbuild}

DIST_DIR holds the release assets (linux-x86_64, linux-x86_64.sha256, ...).
The version comes from Cargo.toml, so no other file carries a copy of it.
"""
import base64
import hashlib
import sys
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PACKAGE = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]
VERSION = PACKAGE["version"]
REPO = PACKAGE["repository"]
DESCRIPTION = PACKAGE["description"]
TAG = f"v{VERSION}"
RELEASE = f"{REPO}/releases/download/{TAG}"

# Release asset -> wheel platform tags. The Linux binaries are static musl, so one
# file serves glibc and musl systems. macOS tags match Rust's default minimums.
WHEELS = {
    "linux-x86_64": ["manylinux_2_17_x86_64", "manylinux2014_x86_64", "musllinux_1_1_x86_64"],
    "linux-arm64": ["manylinux_2_17_aarch64", "manylinux2014_aarch64", "musllinux_1_1_aarch64"],
    "macos-x86_64": ["macosx_10_12_x86_64"],
    "macos-arm64": ["macosx_11_0_arm64"],
}


def checksum(dist: Path, asset: str) -> str:
    fields = (dist / f"{asset}.sha256").read_text().split()
    digest = hashlib.sha256((dist / asset).read_bytes()).hexdigest()
    if fields[0] != digest or fields[1].lstrip("*") != asset:
        sys.exit(f"{asset} does not match its checksum file.")
    return digest


def record_hash(data: bytes) -> str:
    digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=")
    return f"sha256={digest.decode()}"


def wheels(dist: Path, out: Path) -> None:
    out = out / "wheels"
    for asset, tags in WHEELS.items():
        checksum(dist, asset)
        binary = (dist / asset).read_bytes()
        data = f"ferlie-{VERSION}.data"
        info = f"ferlie-{VERSION}.dist-info"
        license_text = (ROOT / "LICENSE").read_bytes()
        metadata = (
            "Metadata-Version: 2.4\n"
            f"Name: ferlie\nVersion: {VERSION}\nSummary: {DESCRIPTION}\n"
            "License-Expression: MIT\nLicense-File: LICENSE\n"
            "Keywords: editor,terminal,tui,text-editor,nano\n"
            "Classifier: Environment :: Console\n"
            "Classifier: Topic :: Text Editors\n"
            f"Project-URL: Homepage, {REPO}\nProject-URL: Source, {REPO}\n"
            f"Project-URL: Changelog, {REPO}/blob/main/CHANGELOG.md\n"
            "Requires-Python: >=3.8\nDescription-Content-Type: text/markdown\n\n"
            f"# Ferlie\n\n{DESCRIPTION}. This wheel installs the standalone native binary; "
            f"it needs no Python at run time.\n\nSee {REPO} for documentation.\n"
        ).encode()
        wheel = (
            "Wheel-Version: 1.0\nGenerator: ferlie-packaging\nRoot-Is-Purelib: false\n"
            + "".join(f"Tag: py3-none-{tag}\n" for tag in tags)
        ).encode()
        files = {
            f"{data}/scripts/ferlie": (binary, 0o755),
            f"{info}/METADATA": (metadata, 0o644),
            f"{info}/WHEEL": (wheel, 0o644),
            f"{info}/licenses/LICENSE": (license_text, 0o644),
        }
        record = "".join(
            f"{name},{record_hash(body)},{len(body)}\n" for name, (body, _) in files.items()
        ) + f"{info}/RECORD,,\n"
        files[f"{info}/RECORD"] = (record.encode(), 0o644)
        out.mkdir(parents=True, exist_ok=True)
        path = out / f"ferlie-{VERSION}-py3-none-{'.'.join(tags)}.whl"
        with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as archive:
            for name, (body, mode) in files.items():
                entry = zipfile.ZipInfo(name, date_time=(2020, 1, 1, 0, 0, 0))
                entry.external_attr = (0o100000 | mode) << 16
                entry.compress_type = zipfile.ZIP_DEFLATED
                archive.writestr(entry, body)
        print(path)


def formula(dist: Path, out: Path) -> None:
    def source(asset: str) -> str:
        return f'      url "{RELEASE}/{asset}"\n      sha256 "{checksum(dist, asset)}"\n'

    text = f'''class Ferlie < Formula
  desc "{DESCRIPTION}"
  homepage "{REPO}"
  version "{VERSION}"
  license "MIT"

  on_macos do
    on_arm do
{source("macos-arm64")}    end
    on_intel do
{source("macos-x86_64")}    end
  end

  on_linux do
    on_arm do
{source("linux-arm64")}    end
    on_intel do
{source("linux-x86_64")}    end
  end

  def install
    bin.install Dir["{{linux,macos}}-*"].first => "ferlie"
  end

  test do
    assert_equal "ferlie #{{version}}", shell_output("#{{bin}}/ferlie --version").strip
  end
end
'''
    out.mkdir(parents=True, exist_ok=True)
    (out / "ferlie.rb").write_text(text)


def pkgbuild(dist: Path, out: Path) -> None:
    def source(asset: str, arch: str) -> str:
        return (
            f'source_{arch}=("ferlie-$pkgver-{arch}::{REPO}/releases/download/v$pkgver/{asset}")\n'
            f"sha256sums_{arch}=('{checksum(dist, asset)}')\n"
        )

    license_sum = hashlib.sha256((ROOT / "LICENSE").read_bytes()).hexdigest()
    text = f"""pkgname=ferlie-bin
pkgver={VERSION}
pkgrel=1
pkgdesc="{DESCRIPTION} (prebuilt binary)"
arch=('x86_64' 'aarch64')
url="{REPO}"
license=('MIT')
provides=('ferlie')
conflicts=('ferlie')
options=('!strip')
source=("LICENSE-$pkgver::https://raw.githubusercontent.com/t7spotter/ferlie/v$pkgver/LICENSE")
sha256sums=('{license_sum}')
{source("linux-x86_64", "x86_64")}{source("linux-arm64", "aarch64")}
package() {{
  install -Dm755 "$srcdir/ferlie-$pkgver-$CARCH" "$pkgdir/usr/bin/ferlie"
  install -Dm644 "$srcdir/LICENSE-$pkgver" "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}}
"""
    out = out / "aur"
    out.mkdir(parents=True, exist_ok=True)
    (out / "PKGBUILD").write_text(text)


if __name__ == "__main__":
    if len(sys.argv) != 4 or sys.argv[3] not in ("wheels", "formula", "pkgbuild"):
        sys.exit(__doc__)
    {"wheels": wheels, "formula": formula, "pkgbuild": pkgbuild}[sys.argv[3]](
        Path(sys.argv[1]), Path(sys.argv[2])
    )
