#!/usr/bin/env python3
"""Licence texts of everything linked into the Windows programs. A release has to carry them."""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-msvc"
NAMES = ("license", "licence", "copying", "notice", "unlicense", "ofl", "ufl")


def cargo(*args: str) -> str:
    run = subprocess.run(["cargo", *args], cwd=ROOT, capture_output=True, text=True)
    if run.returncode:
        sys.exit(run.stderr)
    return run.stdout


def texts(folder: Path) -> list[Path]:
    def is_licence(p: Path) -> bool:
        # Font licences lie next to the fonts, some under the name of the font.
        by_name = p.name.lower().startswith(NAMES) or "license" in p.name.lower()
        beside_font = p.suffix == ".txt" and p.with_suffix(".ttf").exists()
        return p.is_file() and p.suffix in ("", ".txt", ".md") and (by_name or beside_font)

    found = [p for p in folder.iterdir() if is_licence(p)]
    for sub in ("fonts", "LICENSES", "licenses"):
        if (folder / sub).is_dir():
            found += [p for p in (folder / sub).iterdir() if is_licence(p) or sub != "fonts"]
    return sorted(p for p in found if p.is_file())


def main() -> None:
    tree = cargo("tree", "--locked", "--edges=normal", f"--target={TARGET}", "--prefix=none",
                 "--format={p}", "-p", "muzykant-app", "-p", "muzykant-cli")
    used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    packages = json.loads(cargo("metadata", "--locked", "--format-version=1"))["packages"]
    print("Programy muzykant są na licencji MIT. Zawierają też poniższe biblioteki i fonty.\n")
    print((ROOT / "LICENSE").read_text())
    for p in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if (p["name"], "v" + p["version"]) not in used or p["source"] is None:
            continue
        print("=" * 80)
        print(f"{p['name']} {p['version']}, {p['license']}, {p['repository'] or ''}\n")
        found = texts(Path(p["manifest_path"]).parent)
        for path in found:
            print(f"--- {path.name}\n{path.read_text(errors='replace').strip()}\n")
        if not found:
            print(f"Pakiet nie zawiera pliku z licencją. Autorzy: {', '.join(p['authors'])}\n")


if __name__ == "__main__":
    main()
