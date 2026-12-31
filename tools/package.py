#!/usr/bin/env python3
"""Puts the programs of a release build, the examples, the extras and the documentation into one zip file.
Run it in the root after `cargo build --workspace --release`: python3 tools/package.py windows-x64"""

import pathlib
import re
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
PROGRAMS = ["openwarband-window", "openwarband", "openwarband-server", "openwarband-mcp", "openwarband-edit"]
LIBRARY = {"windows": "openwarband_c.dll", "linux": "libopenwarband_c.so", "macos": "libopenwarband_c.dylib"}
TEXTS = ["README.md", "README.zh-CN.md", "CONTRIBUTING.md", "CONTRIBUTING.zh-CN.md", "LICENSE", "THIRD_PARTY.md"]


def main(name):
    system = name.split("-")[0]
    version = re.search(r'^version = "(.+)"$', (ROOT / "Cargo.toml").read_text(), re.MULTILINE)[1]
    folder = f"openwarband-{version}-{name}"
    built = ROOT / "target" / "release"
    files = {program + (".exe" if system == "windows" else ""): None for program in PROGRAMS}
    files = {place: built / place for place in files}
    files[f"c/{LIBRARY[system]}"] = built / LIBRARY[system]
    files["c/openwarband.h"] = ROOT / "crates" / "capi" / "include" / "openwarband.h"
    files |= {text: ROOT / text for text in TEXTS}
    for part in ("docs", "examples", "extras"):
        for path in sorted((ROOT / part).rglob("*")):
            if path.is_file() and not path.name.startswith("."):
                files[path.relative_to(ROOT).as_posix()] = path
    missing = [str(path) for path in files.values() if not path.exists()]
    if missing:
        sys.exit("not there: " + ", ".join(missing))
    target = ROOT / "dist" / f"{folder}.zip"
    target.parent.mkdir(exist_ok=True)
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as package:
        for place, path in files.items():
            info = zipfile.ZipInfo.from_file(path, f"{folder}/{place}")
            info.compress_type = zipfile.ZIP_DEFLATED
            # Programs stay programs when they are unpacked on Linux and macOS.
            info.external_attr = (0o755 if place in PROGRAMS else 0o644) << 16
            package.writestr(info, path.read_bytes())
    print(f"{target.relative_to(ROOT)}: {len(files)} files, {target.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1].split("-")[0] not in LIBRARY:
        sys.exit(__doc__)
    main(sys.argv[1])
