#!/usr/bin/env python3
"""Checks that Windows programs carry the protections we count on (ADR 0010).

    python3 tools/pe_flags.py muzykant.exe muzykant-cli.exe
"""

import struct
import sys

SYSTEM32_ONLY = 0x800
WANTED = {0x20: "high entropy ASLR", 0x40: "ASLR", 0x100: "DEP"}


def problems(data: bytes) -> list[str]:
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[:2] != b"MZ" or data[pe : pe + 4] != b"PE\0\0":
        return ["not a Windows program"]
    sections, optional_size = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
    optional = pe + 24
    if struct.unpack_from("<H", data, optional)[0] != 0x20B:
        return ["not a 64-bit program"]
    characteristics = struct.unpack_from("<H", data, optional + 70)[0]
    found = [f"no {name}" for bit, name in WANTED.items() if not characteristics & bit]
    # Data directory 10 is the load configuration; it holds DependentLoadFlags.
    config = struct.unpack_from("<I", data, optional + 112 + 10 * 8)[0]
    for i in range(sections):
        size, start, _, raw = struct.unpack_from("<IIII", data, optional + optional_size + i * 40 + 8)
        if config and start <= config < start + size:
            flags = struct.unpack_from("<H", data, raw + config - start + 0x4E)[0]
            if flags == SYSTEM32_ONLY:
                return found
            return [*found, f"libraries may come from the program's folder (flags {flags:#x})"]
    return [*found, "no load configuration"]


if __name__ == "__main__":
    bad = False
    for path in sys.argv[1:]:
        with open(path, "rb") as f:
            found = problems(f.read())
        print(f"{path}: {'; '.join(found) or 'ok'}")
        bad |= bool(found)
    sys.exit(bad or len(sys.argv) < 2)
