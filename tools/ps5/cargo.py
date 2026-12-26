#!/usr/bin/env python3
"""Run cargo for the PlayStation 5 target: tools/ps5/cargo.py check -p horizon-game (docs/ps5.md).

PS5_VULKAN names a checkout of https://github.com/mihawk-99/PS5_Vulkan with RADV built, and
PS5_PAYLOAD_SDK an install of https://github.com/mihawk-99/PS5_PayloadSDK.

Rust ships no std for the console, so this builds one from the toolchain's rust-src component. The
sources are copied to target/ps5/ first, with one fix: std assumes FreeBSD 12's 64-bit inode numbers
in directory entries, and the console's libc has FreeBSD 11's 32-bit ones.
"""

import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TARGET = ROOT / "tools/ps5/x86_64-ps5-freebsd.json"
DIRENT = Path("std/src/sys/fs/unix.rs")
INODE = "d_ino: (*entry_ptr).d_fileno,"
WIDENED = "d_ino: (*entry_ptr).d_fileno as u64,"


def rustc(*args: str) -> str:
    return subprocess.run(
        ["rustc", *args], cwd=ROOT, check=True, capture_output=True, text=True
    ).stdout.strip()


def patched_source() -> Path:
    """The toolchain's standard library sources with the fix, copied once per compiler version."""
    source = Path(rustc("--print", "sysroot")) / "lib/rustlib/src/rust/library"
    if not (source / DIRENT).is_file():
        sys.exit("The Rust sources are missing: rustup component add rust-src")
    commit = next(
        line.split()[1] for line in rustc("-vV").splitlines() if line.startswith("commit-hash:")
    )
    copy = ROOT / "target/ps5" / f"library-{commit}"
    if copy.is_dir():
        return copy
    text = (source / DIRENT).read_text()
    if text.count(INODE) != 1:
        sys.exit(f"{DIRENT} no longer has `{INODE}` once: check std's dirent for this compiler")
    # Finished under another name, so an interrupted copy is never taken for a whole one.
    partial = copy.with_suffix(".partial")
    shutil.rmtree(partial, ignore_errors=True)
    shutil.copytree(source, partial)
    (partial / DIRENT).write_text(text.replace(INODE, WIDENED))
    partial.rename(copy)
    return copy


# This port's own Microsoft app, no secret (docs/ps5.md, "Accounts"). Another port registers its own.
CLIENT_ID = "43fe1ec3-a185-4190-83ec-f9017698f8b7"


def main() -> int:
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    command, *rest = sys.argv[1:]
    vulkan, sdk = (Path(os.environ.get(name, "")).resolve() for name in ("PS5_VULKAN", "PS5_PAYLOAD_SDK"))
    if not (vulkan / "tools/radv-link.sh").is_file() or not (sdk / "bin/prospero-clang").is_file():
        sys.exit("PS5_VULKAN and PS5_PAYLOAD_SDK must name the console's driver and SDK (docs/ps5.md)")
    here = ROOT / "tools/ps5"
    env = {"HORIZON_MSA_CLIENT_ID": CLIENT_ID} | os.environ | {
        "PS5_VULKAN": str(vulkan),
        "PS5_PAYLOAD_SDK": str(sdk),
        "CC_x86_64_ps5_freebsd": str(here / "cc.py"),
        "AR_x86_64_ps5_freebsd": str(sdk / "bin/llvm-ar"),
        "CARGO_TARGET_X86_64_PS5_FREEBSD_LINKER": str(here / "link.py"),
        "RUSTC_BOOTSTRAP": "1",
        "__CARGO_TESTS_ONLY_SRC_ROOT": str(patched_source()),
    }
    return subprocess.run(
        [
            "cargo", command,
            "-Zbuild-std=std,panic_abort", "-Zjson-target-spec", "--target", str(TARGET),
            *rest,
        ],
        cwd=ROOT,
        env=env,
    ).returncode


if __name__ == "__main__":
    sys.exit(main())
