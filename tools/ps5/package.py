#!/usr/bin/env python3
"""Make the title from a linked game: tools/ps5/package.py [PROFILE [RESOURCES]] (docs/ps5.md).

Writes dist/PPSA99364/, the folder a homebrew loader installs, and dist/PPSA99364.zip. With RESOURCES, a
prepared resources folder, the title has the game's files in it: Mojang's, so for your own console only. Takes the same
PS5_VULKAN and PS5_PAYLOAD_SDK as cargo.py.
"""

import json
import shutil
import sys
import zipfile
from pathlib import Path

from link import GRAPHICS, HERE, LOADED, MODULES, SDK, VULKAN, WORK, run

ROOT = HERE.parents[1]
# The versions and container a homebrew loader accepts: PS5_Vulkan's docs/PLATFORM_NOTES.md.
MODULE_SDK, COMPANION_SDK, MAGIC = "0x02000009", "0x08050001", "0x1D3D154F"


def landscape() -> Path:
    """The title's background, drawn once: it takes some minutes of all cores."""
    art = HERE / "art"
    made = WORK / "landscape.dds"
    if made.is_file() and made.stat().st_mtime > max(file.stat().st_mtime for file in art.iterdir()):
        return made
    WORK.mkdir(parents=True, exist_ok=True)
    for name in ("scene", "dds"):
        run("g++", "-O3", "-march=native", "-fopenmp", "-ffast-math", art / f"{name}.cpp", "-o", WORK / name)
    run(WORK / "scene", 3840, 2160, 64, WORK / "landscape.ppm")
    run(WORK / "dds", WORK / "landscape.ppm", made)
    return made


def main() -> None:
    profile = sys.argv[1] if len(sys.argv) > 1 else "fast"
    game = ROOT / "target/x86_64-ps5-freebsd" / profile / "prospero-horizon"
    # Both are made by PS5_Vulkan's tools/rebuild-libc.sh.
    tool = VULKAN / "build/runtime-shim/ps5-native-tool"
    loader_shim = VULKAN / "runtime/libc.prx"
    for file in (game, tool, loader_shim):
        if not file.is_file():
            sys.exit(f"missing {file}")

    title_id = json.loads((HERE / "title/param.json").read_text())["titleId"]
    title = ROOT / "dist" / title_id
    shutil.rmtree(title, ignore_errors=True)
    (title / "sce_sys").mkdir(parents=True)
    (title / "sce_module").mkdir()

    stubs = [SDK / f"target/lib/{name}.so" for name in MODULES]
    stubs += [WORK / f"{name}.so" for name in (*GRAPHICS, *LOADED)]
    converted = WORK / "eboot.elf"
    run(
        tool, "link", "--in", game, "--out", converted,
        *(argument for stub in stubs for argument in ("--stub", stub)),
        "--module-sdk", MODULE_SDK, "--companion-sdk", COMPANION_SDK, "--file-name", "eboot.elf",
    )
    run(tool, "self", "--sign", "--in", converted, "--out", title / "eboot.bin", "--magic", MAGIC)
    run(tool, "self", "--inspect", "--file", title / "eboot.bin")
    shutil.copy(loader_shim, title / "sce_module")
    for name in ("param.json", "icon0.png"):
        shutil.copy(HERE / "title" / name, title / "sce_sys")
    # Behind the title on the home screen, and while it starts.
    for name in ("pic0.dds", "pic1.dds"):
        shutil.copy(landscape(), title / "sce_sys" / name)

    # A title linked with PS5_Vulkan and the payload SDK is distributed under the GPL (docs/ps5.md).
    for name in ("LICENSES/GPL-3.0.txt", "THIRD_PARTY_NOTICES.md"):
        shutil.copy(ROOT / name, title)

    # What WebAssembly mods share: `cargo run -p cargo-horizon-mod -- wasm-std FILE`, or the one a Horizon release has.
    library = ROOT / "dist/horizon-wasm-std.wasm"
    if library.is_file():
        shutil.copy(library, title)
    else:
        print(f"no {library}: WebAssembly mods won't load")

    # What a console prepares the player's download with: `horizon-prepare pack-facts` (docs/ps5.md).
    tables = ROOT / "dist/horizon-facts.zip"
    if tables.is_file():
        shutil.copy(tables, title)
    else:
        print(f"no {tables}: the launcher can't get the game")

    if len(sys.argv) > 2:
        shutil.copytree(sys.argv[2], title / "resources", ignore=shutil.ignore_patterns("*.lock"))

    archive = title.with_suffix(".zip")
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as out:
        for file in sorted(title.rglob("*")):
            out.write(file, file.relative_to(title.parent))
    print(f"{title}\n{archive}")


if __name__ == "__main__":
    main()
