#!/usr/bin/env python3
"""Ретро-обработка графики «Монетополиса»: приглушённая «печатная» палитра,
матовые чёрные, мягкая постеризация с упорядоченным дизерингом (Bayer 4×4),
у фонов — виньетка, строчная структура и бумажное зерно.

Идемпотентно: исходники всегда берутся из git-ревизии (--src-rev), а не из
уже обработанных файлов. Размеры, альфа и имена не меняются.

    python3 tools/asset_pipeline/retro_grade.py --src-rev f004443
    python3 tools/asset_pipeline/pack_atlases.py
"""
from __future__ import annotations

import argparse
import io
import subprocess
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
BAYER = (np.array([[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]], float) + 0.5) / 16 - 0.5


def grade_rgb(rgb: np.ndarray, *, strength: float) -> np.ndarray:
    """rgb float 0..1 -> float 0..1."""
    lum = (rgb * [0.299, 0.587, 0.114]).sum(-1, keepdims=True)
    # приглушить насыщенность
    rgb = lum + (rgb - lum) * (1 - 0.24 * strength)
    # мягкий S-контраст
    rgb = rgb + (rgb - 0.5) * 0.10 * strength
    # сплит-тонирование: тени к холодному индиго, света к тёплому крему
    shadow = np.clip(1 - lum * 2, 0, 1)
    light = np.clip(lum * 2 - 1, 0, 1)
    rgb = rgb + shadow * np.array([-0.010, 0.000, 0.028]) * strength
    rgb = rgb + light * np.array([0.040, 0.020, -0.034]) * strength
    # матовые чёрные и «бумажные» белые
    rgb = 0.045 * strength + rgb * (1 - 0.045 * strength - 0.03 * strength) 
    return np.clip(rgb, 0, 1)


def posterize(rgb: np.ndarray, levels: int, amp: float, yy: np.ndarray, xx: np.ndarray) -> np.ndarray:
    d = BAYER[yy % 4, xx % 4][..., None] * amp
    q = np.round(rgb * (levels - 1) + d)
    return np.clip(q / (levels - 1), 0, 1)


def process(img: Image.Image, kind: str) -> Image.Image:
    rgba = img.convert("RGBA")
    a = np.asarray(rgba, np.uint8)
    rgb = a[..., :3].astype(float) / 255
    alpha = a[..., 3]
    h, w = alpha.shape
    yy, xx = np.mgrid[0:h, 0:w]
    if kind == "bg":
        rgb = grade_rgb(rgb, strength=1.15)
        # виньетка
        ny, nx = (yy - h / 2) / (h / 2), (xx - w / 2) / (w / 2)
        v = np.clip((nx ** 2 * 0.8 + ny ** 2) / 1.8, 0, 1)
        rgb = rgb * (1 - 0.30 * v ** 1.4)[..., None]
        # строчная структура (чёрточка раз в 3 строки) и зерно
        rgb = rgb * np.where(yy % 3 == 2, 0.965, 1.0)[..., None]
        rng = np.random.default_rng(7)
        rgb = rgb + rng.normal(0, 0.008, (h, w, 1))
        rgb = posterize(np.clip(rgb, 0, 1), 26, 0.9, yy, xx)
    else:
        rgb = grade_rgb(rgb, strength=1.0)
        rgb = posterize(rgb, 32, 0.7, yy, xx)
    out = np.dstack([np.clip(rgb * 255 + 0.5, 0, 255).astype(np.uint8), alpha])
    return Image.fromarray(out, "RGBA")


def load_src(path: Path, rev: str) -> Image.Image:
    rel = path.relative_to(ROOT).as_posix()
    data = subprocess.run(["git", "show", f"{rev}:{rel}"], cwd=ROOT, check=True, capture_output=True).stdout
    return Image.open(io.BytesIO(data))


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--src-rev", required=True, help="git-ревизия с исходной графикой")
    ap.add_argument("--only", help="подстрока пути для отладки")
    ap.add_argument("--out", help="писать не на место, а в каталог (отладка)")
    args = ap.parse_args()
    files = sorted((ROOT / "assets/sprites").rglob("*.png"))
    for p in files:
        rel = p.relative_to(ROOT / "assets/sprites")
        if args.only and args.only not in str(rel):
            continue
        src = load_src(p, args.src_rev)
        kind = "bg" if rel.parts[0] == "backgrounds" else "sprite"
        res = process(src, kind)
        if kind == "bg":
            # фоны были PNG-8: сохраняем компактность
            res = res.convert("RGB").quantize(colors=192, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
        dst = Path(args.out) / rel if args.out else p
        dst.parent.mkdir(parents=True, exist_ok=True)
        res.save(dst, optimize=True)
        print("ok", rel)


if __name__ == "__main__":
    main()
