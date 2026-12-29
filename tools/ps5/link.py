#!/usr/bin/env python3
"""The linker of the PlayStation 5 target: cargo calls it like cc (docs/ps5.md).

Of cargo's arguments only the objects, archives and output path are kept. The rest of the link is the
title's: PS5_Vulkan's start-up code and its recipe for linking RADV, the payload SDK's stubs of the
console's modules, and title/, which fills in the libc functions the console lacks.
"""

import os
import re
import shlex
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SDK = Path(os.environ["PS5_PAYLOAD_SDK"])
VULKAN = Path(os.environ["PS5_VULKAN"])
# Kept in one place for package.py, which needs the stubs.
WORK = HERE.parents[1] / "target/ps5/link"
RADV = VULKAN / ".deps/native/radv-release/lib/libvulkan_radeon.ps5.a"

# std is built for FreeBSD 11 and names that version of these; the console's are unversioned.
VERSIONED = {
    "stat": "FBSD_1.0",
    "lstat": "FBSD_1.0",
    "fstat": "FBSD_1.0",
    "fstatat": "FBSD_1.1",
    "readdir": "FBSD_1.0",
    "kevent": "FBSD_1.0",
}

# The payload SDK's platform layer has these for a title (ps5platform/libc.h): the console's own fault,
# are refused or don't exist. PS5_Vulkan's recipe binds the ones RADV needs.
PLATFORM = (
    "accept4", "fchown", "fork", "gai_strerror", "if_nametoindex", "isatty", "realpath",
    "setsid",
)

# title/ defines these as __wrap_NAME, in front of the console's: the log, the way out, and a working folder.
WRAPPED = (
    "main", "exit", "sysctl", "write", "writev", "chdir", "ps5_getcwd",
    "open", "fopen", "stat", "lstat", "mkdir", "rmdir", "unlink", "chmod", "utimes", "rename",
    "fchmod", "close", "fcntl", "ftruncate", "flock", "fdatasync", "fsync", "ioctl", "connect",
    "read", "readv", "pread", "lseek", "fstat", "getdents",
)

# The console's modules a title can import from. The SDK has stubs of more, and an import from one
# the console doesn't give a title is no error there: it is null, and the call jumps to address 0.
MODULES = (
    "libkernel", "libSceLibcInternal", "libScePad", "libSceSystemService", "libSceUserService",
    "libSceVideoOut",
)

# Modules a title loads when it runs, and the functions title/modules.c finds in them. They are imports too, and
# the console may leave those null.
LOADED = {
    "libSceSysmodule": ("sceSysmoduleLoadModule",),
    "libSceKeyboard": ("sceKeyboardInit", "sceKeyboardOpen", "sceKeyboardRead", "sceKeyboardClose"),
    "libSceMouse": ("sceMouseInit", "sceMouseOpen", "sceMouseRead", "sceMouseClose"),
    "libSceUsbd": ("sceUsbdInit", "sceUsbdGetDeviceList", "sceUsbdFreeDeviceList", "sceUsbdGetDeviceDescriptor",
                   "sceUsbdGetDeviceAddress", "sceUsbdOpen", "sceUsbdClose", "sceUsbdSetConfiguration",
                   "sceUsbdDetachKernelDriver", "sceUsbdClaimInterface", "sceUsbdGetDescriptor",
                   "sceUsbdInterruptTransfer", "sceUsbdControlTransfer"),
    "libSceAudioOut": ("sceAudioOutInit", "sceAudioOutOpen", "sceAudioOutOutput", "sceAudioOutClose"),
    "libSceNetCtl": ("sceNetCtlInit", "sceNetCtlGetInfo"),
}

# The graphics modules: PS5_Vulkan has the source of their stubs, the SDK none.
GRAPHICS = {
    "libSceAgc": "agc_canary_link_stub.c",
    "libSceAgcDriver": "agc_driver_canary_link_stub.c",
}


def run(*command: object) -> None:
    result = subprocess.run([str(c) for c in command])
    if result.returncode:
        sys.exit(result.returncode)


def parse(arguments: list[str]) -> tuple[Path, list[str]]:
    expanded: list[str] = []
    for argument in arguments:
        if argument.startswith("@"):
            expanded += shlex.split(Path(argument[1:]).read_text())
        else:
            expanded.append(argument)
    output = Path(expanded[expanded.index("-o") + 1])
    inputs = [a for a in expanded if not a.startswith("-") and a.endswith((".o", ".rlib", ".a"))]
    return output, inputs


def radv_recipe() -> dict[str, list[str]]:
    """The arrays PS5_Vulkan's tools/radv-link.sh sets for a title."""
    script = """
set -euo pipefail
source "$1/tools/radv-link.sh"
radv_link_recipe "$1" "$2" "$3"
for name in radv_linker_script radv_link_inputs radv_link_flags; do
    declare -n values=$name
    printf '%s\\0' "$name" "${#values[@]}" "${values[@]}"
done
"""
    out = subprocess.run(
        ["bash", "-c", script, "radv-recipe", VULKAN, SDK, RADV],
        check=True, stdout=subprocess.PIPE,
    ).stdout.decode()
    fields = iter(out.split("\0"))
    recipe = {}
    for name in fields:
        if name:
            recipe[name] = [next(fields) for _ in range(int(next(fields)))]
    return recipe


def refuse_self_calls(output: Path, names: list[str]) -> None:
    """Fail when a libc function was bound to a platform function that uses it, which then calls itself
    until the stack ends: ps5_sysconf did, on the first run on a console."""
    listing = subprocess.run(
        ["llvm-objdump", "-d", "--no-show-raw-insn",
         "--disassemble-symbols=" + ",".join(f"ps5_{name}" for name in names), output],
        check=True, capture_output=True, text=True,
    ).stdout
    start = label = None
    checked = 0
    for line in listing.splitlines():
        if head := re.match(r"([0-9a-f]+) <(.+)>:", line):
            start, label = int(head[1], 16), head[2]
            checked += 1
        elif call := re.search(r"\bcallq\s+0x([0-9a-f]+) ", line):
            if int(call[1], 16) == start:
                output.unlink()
                sys.exit(f"{label} calls itself: it can't stand in for a function it uses")
    if not checked:
        sys.exit("llvm-objdump listed no platform function to check")


def write_imports(source: Path, names: list[str]) -> None:
    """`each_import` of title/start.c over `names`. An address comes from the slot the calls go through."""
    loaded = {name for functions in LOADED.values() for name in functions}
    declared = "".join(
        f'extern const char import_{i}[] __asm__("{name}"){"" if name in loaded else " __attribute__((weak))"};\n'
        for i, name in enumerate(names)
    )
    visits = "".join(f'    visit("{name}", import_{i});\n' for i, name in enumerate(names))
    source.write_text(
        f"{declared}void each_import(void (*visit)(const char *name, const void *address))\n"
        f"{{\n    (void)visit;\n{visits}}}\n"
    )


def main() -> None:
    output, inputs = parse(sys.argv[1:])
    work = WORK
    work.mkdir(parents=True, exist_ok=True)
    clang, lld = SDK / "bin/prospero-clang", SDK / "bin/prospero-lld"

    objects = []
    native = VULKAN / "tooling/native"
    for source in (native / "app_crt.cpp", native / "app_cpp_runtime.cpp"):
        objects.append(work / f"{source.stem}.o")
        run(f"{clang}++", "-std=c++20", "-O2", "-fno-exceptions", "-fno-rtti", "-c", source, "-o", objects[-1])
    for source in sorted((HERE / "title").glob("*.c")):
        objects.append(work / f"{source.stem}.o")
        run(clang, "-std=gnu11", "-O2", "-fPIC", "-Wall", "-Wextra", "-Werror", "-c", source, "-o", objects[-1])

    # The platform layer's threads under other names, for title/threads.c to stand in front of them.
    threads = work / "platform-threads.o"
    threads.write_bytes(subprocess.run(
        ["llvm-ar", "p", SDK / "target/lib/libps5platform.a", "threads.o"], check=True, stdout=subprocess.PIPE,
    ).stdout)
    run("llvm-objcopy", *(f"--redefine-sym=__wrap_pthread_{name}=platform_pthread_{name}"
                          for name in ("create", "join", "detach")), threads)
    objects.append(threads)

    stubs = []
    for library, source in GRAPHICS.items():
        stubs.append(work / f"{library}.so")
        run(clang, "-std=c11", "-O2", "-fPIC", "-c", VULKAN / "vendor/ps5/sdk/stubs" / source, "-o", work / f"{library}.o")
        run(lld, "--shared", "-soname", f"{library}.prx", "-o", stubs[-1], work / f"{library}.o")

    for library, functions in LOADED.items():
        source, stub = work / f"{library}.c", work / f"{library}.so"
        source.write_text("".join(f"int {name}(void) {{ return -1; }}\n" for name in functions))
        stubs.append(stub)
        run(clang, "-std=c11", "-O2", "-fPIC", "-c", source, "-o", work / f"{library}.o")
        run(lld, "--shared", "-soname", f"{library}.sprx", "-o", stub, work / f"{library}.o")

    # A title may export nothing that libc defines, so whatever title/ defines stays local.
    listed = subprocess.run(
        [SDK / "bin/llvm-nm", "--defined-only", "--extern-only", "--format=just-symbols",
         *(work / f"{s.stem}.o" for s in (HERE / "title").glob("*.c"))],
        check=True, capture_output=True, text=True,
    ).stdout.split()
    names = sorted({name for name in listed if not name.endswith(":")}
                   | {"title_image", "title_code_end", "each_import", *PLATFORM})
    local = work / "title-local.map"
    local.write_text("{\n    local:\n" + "".join(f"        {name};\n" for name in names) + "};\n")

    recipe = radv_recipe()
    # The platform layer refuses every name lookup and link; title/net.c and links.c make them.
    recipe["radv_link_flags"] = [
        flag.replace("=ps5_", "=title_") if flag in ("--defsym=getaddrinfo=ps5_getaddrinfo",
                                                     "--defsym=freeaddrinfo=ps5_freeaddrinfo",
                                                     "--defsym=symlink=ps5_symlink") else flag
        for flag in recipe["radv_link_flags"]
    ]
    bound = [flag.split("=")[1] for flag in recipe["radv_link_flags"] if "=ps5_" in flag]
    # Linked twice: what the title imports is known after the first time.
    imports = work / "imports.c"
    imported = sorted(name for functions in LOADED.values() for name in functions)
    for _ in range(2):
        write_imports(imports, imported)
        run(clang, "-std=gnu11", "-O2", "-fPIC", "-Wall", "-Wextra", "-Werror", "-c", imports,
            "-o", imports.with_suffix(".o"))
        run(
            lld, *recipe["radv_linker_script"], "--error-limit=0", "--eh-frame-hdr", "--gc-sections",
            "-z", "nodynamic-undefined-weak", *recipe["radv_link_flags"], "--undefined-version",
            *(f'--defsym="{name}@{version}"=ps5_abi_{name}' for name, version in VERSIONED.items()),
            *(f"--defsym={name}=ps5_{name}" for name in PLATFORM),
            "--defsym=title_image=ADDR(.text)", "--defsym=title_code_end=ADDR(.text)+SIZEOF(.text)",
            *(f"--wrap={name}" for name in WRAPPED),
            "--version-script", local, "--version-script", native / "app-symbols.map", "--exclude-libs=ALL",
            "-e", "_start", "-o", output,
            *objects, imports.with_suffix(".o"), "--start-group", *inputs, "--end-group", *stubs,
            *recipe["radv_link_inputs"],
            "--as-needed", *(SDK / f"target/lib/{name}.so" for name in MODULES),
        )
        imported = sorted({name.split("@")[0] for name in subprocess.run(
            [SDK / "bin/llvm-nm", "-D", "--undefined-only", "--format=just-symbols", output],
            check=True, capture_output=True, text=True,
        ).stdout.split()})
    refuse_self_calls(output, [*bound, *PLATFORM])


if __name__ == "__main__":
    main()
