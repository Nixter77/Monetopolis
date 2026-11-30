#!/usr/bin/env python3
"""Пишет assets/atlases/<stem>.avif из PNG-32. Флаги зафиксированы, другие q не кодирует."""

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ATLAS = ROOT / "assets" / "atlases"
FLAGS = ["-q", "90", "--qalpha", "100", "--yuv", "444", "-s", "6", "-j", "all"]


def main() -> int:
    pngs = sorted(ATLAS.glob("*.png"))
    if len(pngs) != 15:
        print(f"ожидалось 15 PNG, найдено {len(pngs)}", file=sys.stderr)
        return 1
    total = 0
    for png in pngs:
        dest = png.with_suffix(".avif")
        proc = subprocess.run(["avifenc", *FLAGS, str(png), str(dest)], capture_output=True, text=True)
        if proc.returncode != 0:
            sys.stderr.write(proc.stderr)
            return proc.returncode
        size = dest.stat().st_size
        total += size
        print(f"{dest.name} {size}")
    print(f"SUM {total}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
