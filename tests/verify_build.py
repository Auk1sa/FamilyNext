# -*- coding: utf-8 -*-
"""Verify that the built EXE is x64 and contains the exact embedded DLL."""
import argparse
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=ROOT / "dist" / "FamilyNext.exe")
    parser.add_argument("--dll", type=Path, default=ROOT / "payload" / "SteamFamily.dll")
    args = parser.parse_args()

    exe_path = args.exe.resolve()
    dll_path = args.dll.resolve()
    if not exe_path.is_file():
        raise SystemExit(f"[verify] EXE not found: {exe_path}")
    if not dll_path.is_file():
        raise SystemExit(f"[verify] DLL not found: {dll_path}")

    exe = exe_path.read_bytes()
    dll = dll_path.read_bytes()
    if exe[:2] != b"MZ":
        raise SystemExit("[verify] Invalid DOS header.")
    pe_offset = struct.unpack_from("<I", exe, 0x3C)[0]
    if exe[pe_offset : pe_offset + 4] != b"PE\0\0":
        raise SystemExit("[verify] Invalid PE header.")
    machine = struct.unpack_from("<H", exe, pe_offset + 4)[0]
    if machine != 0x8664:
        raise SystemExit(f"[verify] Expected x64 machine 0x8664, got 0x{machine:04x}.")
    if dll not in exe:
        raise SystemExit("[verify] Embedded DLL bytes were not found in the EXE.")

    print(f"[verify] PASS: {exe_path.name} is x64 and embeds {dll_path.name}.")


if __name__ == "__main__":
    main()
