#!/usr/bin/env python3
"""Сборка атласов Монетополиса из исходных PNG (их не меняет и не удаляет).

Атлас ≤ 2048×2048, отступ 2 px, extrude 1 px, манифест TexturePacker JSON Hash.
Рядом с PNG-32 (исходник / нативный фолбэк) лежит WebP near-lossless 60:
визуально без потерь (ошибка канала ≤ 2), сильно легче PNG. Не квантовать в 256 цветов.
Запуск из корня репозитория или откуда угодно:

    python3 tools/asset_pipeline/pack_atlases.py
    python3 tools/asset_pipeline/pack_atlases.py --check
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import defaultdict
from pathlib import Path

from PIL import Image

MAX_ATLAS = 2048
PADDING = 2
EXTRUDE = 1
WEBP_NEAR_LOSSLESS = 60
# Исходные 32 имени спрайтов (до расширения каталога 30.11.2026).
ORIGINAL_32 = [
    "bld_t1_lemonade",
    "bld_t1_coffee_cart",
    "bld_t1_donut_kiosk",
    "bld_t1_scooters",
    "bld_t2_room",
    "bld_t2_studio",
    "bld_t2_flat",
    "bld_t2_shop",
    "bld_t3_cafe",
    "bld_t3_carwash",
    "bld_t3_laundry",
    "bld_t3_hostel",
    "bld_t4_apartments8",
    "bld_t4_office_floor",
    "bld_t4_mall",
    "bld_t4_bakery_chain",
    "bld_t5_packaging",
    "bld_t5_plastics",
    "bld_t5_food_plant",
    "bld_t5_electronics",
    "bld_t6_solar",
    "bld_t6_seaport",
    "bld_t6_logistics",
    "bld_t6_petrochem",
    "bld_t7_bank",
    "bld_t7_telecom",
    "bld_t7_airport",
    "bld_t7_energy",
    "bld_t8_monetia",
    "bld_t8_groshia",
    "bld_t8_dukatia",
    "bld_t8_taleria",
]

ROOT = Path(__file__).resolve().parents[2]
SPRITES = ROOT / "assets" / "sprites"
ATLASES = ROOT / "assets" / "atlases"
ASSETS_JSON = ROOT / "data" / "assets.json"
CONTACT_SHEET = Path("/tmp/monetopolis-atlas-contact.png")
CONTACT_T1 = Path("/tmp/monetopolis-atlas-t1.png")
CONTACT_T8 = Path("/tmp/monetopolis-atlas-t8.png")


def sprite_id_map() -> dict[str, str]:
    data = json.loads(ASSETS_JSON.read_text(encoding="utf-8"))
    out = {}
    for asset in data["assets"]:
        out[asset["sprite"]] = asset["id"]
    if len(data["assets"]) != 96:
        raise SystemExit(f"в assets.json {len(data['assets'])} активов, ожидалось 96")
    return out


def zero_hidden_rgb(im: Image.Image) -> Image.Image:
    """Прозрачные пиксели не должны занимать цвета палитры и давать цветной ореол."""
    im = im.copy()
    px = im.load()
    w, h = im.size
    for y in range(h):
        for x in range(w):
            r, g, b, a = px[x, y]
            if a == 0 and (r or g or b):
                px[x, y] = (0, 0, 0, 0)
    return im


def blit_extruded(atlas: Image.Image, sprite: Image.Image, frame_x: int, frame_y: int) -> None:
    """Прямая копия RGBA, не paste: paste смешивает полупрозрачный край с нулём."""
    sprite = sprite.convert("RGBA")
    w, h = sprite.size
    sp = sprite.load()
    ap = atlas.load()
    for yy in range(h):
        for xx in range(w):
            ap[frame_x + xx, frame_y + yy] = sp[xx, yy]
    for i in range(EXTRUDE):
        for yy in range(h):
            ap[frame_x - 1 - i, frame_y + yy] = sp[0, yy]
            ap[frame_x + w + i, frame_y + yy] = sp[w - 1, yy]
        for xx in range(w):
            ap[frame_x + xx, frame_y - 1 - i] = sp[xx, 0]
            ap[frame_x + xx, frame_y + h + i] = sp[xx, h - 1]
        ap[frame_x - 1 - i, frame_y - 1 - i] = sp[0, 0]
        ap[frame_x + w + i, frame_y - 1 - i] = sp[w - 1, 0]
        ap[frame_x - 1 - i, frame_y + h + i] = sp[0, h - 1]
        ap[frame_x + w + i, frame_y + h + i] = sp[w - 1, h - 1]


class Shelf:
    def __init__(self) -> None:
        self.pages: list[list[tuple[Path, int, int, int, int]]] = [[]]
        self._reset_page()

    def _reset_page(self) -> None:
        self.shelves: list[dict] = []
        self.width = 0
        self.height = 0

    def place(self, w: int, h: int) -> tuple[int, int] | None:
        cw, ch = w + 2 * EXTRUDE, h + 2 * EXTRUDE
        if cw > MAX_ATLAS or ch > MAX_ATLAS:
            return None
        for shelf in self.shelves:
            if shelf["x"] + cw <= MAX_ATLAS and ch <= shelf["h"]:
                x, y = shelf["x"], shelf["y"]
                shelf["x"] += cw + PADDING
                self.width = max(self.width, x + cw)
                self.height = max(self.height, y + ch)
                return x + EXTRUDE, y + EXTRUDE
        y = 0 if not self.shelves else self.height + PADDING
        if y + ch > MAX_ATLAS:
            return None
        self.shelves.append({"y": y, "h": ch, "x": cw + PADDING})
        self.width = max(self.width, cw)
        self.height = max(self.height, y + ch)
        return EXTRUDE, y + EXTRUDE

    def pack(self, files: list[Path]) -> list[list[tuple[Path, int, int]]]:
        sized = []
        for path in files:
            with Image.open(path) as im:
                sized.append((path, im.size[0], im.size[1]))
        sized.sort(key=lambda it: (-it[2], -it[1], it[0].as_posix()))
        pages: list[list[tuple[Path, int, int]]] = [[]]
        self._reset_page()
        for path, w, h in sized:
            pos = self.place(w, h)
            if pos is None:
                pages.append([])
                self._reset_page()
                pos = self.place(w, h)
                if pos is None:
                    raise SystemExit(f"{path} не входит в {MAX_ATLAS}×{MAX_ATLAS} даже один")
            pages[-1].append((path, pos[0], pos[1]))
        return [p for p in pages if p]


def even(n: int) -> int:
    return n + (n & 1)


def save_png(im: Image.Image, path: Path, palette_src: Image.Image | None) -> None:
    """PNG-32 RGBA без квантования: контур и градиенты без потери цвета."""
    del palette_src
    im.convert("RGBA").save(path, format="PNG", optimize=True, compress_level=9)


def save_webp(im: Image.Image, path: Path) -> None:
    """Визуально lossless WebP: cwebp -near_lossless 60, иначе Pillow lossless."""
    import shutil
    import subprocess
    import tempfile

    cwebp = shutil.which("cwebp")
    if cwebp:
        with tempfile.NamedTemporaryFile(suffix=".png", delete=False) as tmp:
            tmp_path = Path(tmp.name)
        try:
            im.convert("RGBA").save(tmp_path, format="PNG")
            subprocess.check_call(
                [cwebp, "-near_lossless", str(WEBP_NEAR_LOSSLESS), "-quiet", str(tmp_path), "-o", str(path)],
                stderr=subprocess.DEVNULL,
            )
        finally:
            tmp_path.unlink(missing_ok=True)
        if path.is_file() and path.stat().st_size > 0:
            return
    # Фолбэк: lossless WebP (тяжелее near-lossless, но без грязи q82).
    im.convert("RGBA").save(path, format="WEBP", lossless=True, quality=100, method=6, exact=True, alpha_quality=100)


def frame_record(x: int, y: int, w: int, h: int, pivot: tuple[float, float]) -> dict:
    return {
        "frame": {"x": x, "y": y, "w": w, "h": h},
        "rotated": False,
        "trimmed": False,
        "spriteSourceSize": {"x": 0, "y": 0, "w": w, "h": h},
        "sourceSize": {"w": w, "h": h},
        "pivot": {"x": pivot[0], "y": pivot[1]},
    }


def build_page(
    placements: list[tuple[Path, int, int]],
    rel_key,
    pivot: tuple[float, float],
    palette_from_first: bool,
) -> tuple[Image.Image, dict, Image.Image | None]:
    max_r = 1
    max_b = 1
    opened: list[tuple[Path, Image.Image, int, int]] = []
    for path, x, y in placements:
        im = Image.open(path).convert("RGBA")
        opened.append((path, im, x, y))
        max_r = max(max_r, x + im.size[0] + EXTRUDE)
        max_b = max(max_b, y + im.size[1] + EXTRUDE)
    atlas = Image.new("RGBA", (even(max_r), even(max_b)), (0, 0, 0, 0))
    frames: dict[str, dict] = {}
    for path, im, x, y in opened:
        blit_extruded(atlas, im, x, y)
        w, h = im.size
        rec = frame_record(x, y, w, h, pivot)
        frames[rel_key(path)] = rec
    palette_src = None
    if palette_from_first and len(placements) == 1:
        with Image.open(placements[0][0]) as src:
            if src.mode == "P":
                palette_src = src.copy()
    return zero_hidden_rgb(atlas), frames, palette_src


def check_extrude(atlas: Image.Image, frames: dict) -> None:
    px = atlas.load()
    for key, rec in frames.items():
        f = rec["frame"]
        x, y, w, h = f["x"], f["y"], f["w"], f["h"]
        if w <= 0 or h <= 0:
            raise SystemExit(f"{key}: нулевой кадр")
        if x < EXTRUDE or y < EXTRUDE:
            raise SystemExit(f"{key}: нет места под extrude")
        if x + w + EXTRUDE > atlas.size[0] or y + h + EXTRUDE > atlas.size[1]:
            raise SystemExit(f"{key}: extrude вылезает за атлас {atlas.size}")
        for yy in range(h):
            left = px[x, y + yy]
            right = px[x + w - 1, y + yy]
            if px[x - 1, y + yy] != left or px[x + w, y + yy] != right:
                raise SystemExit(f"{key}: extrude по X не совпал с краем")
        for xx in range(w):
            top = px[x + xx, y]
            bot = px[x + xx, y + h - 1]
            if px[x + xx, y - 1] != top or px[x + xx, y + h] != bot:
                raise SystemExit(f"{key}: extrude по Y не совпал с краем")


def distinct_rects(frames: dict) -> list[tuple[int, int, int, int]]:
    seen = []
    for rec in frames.values():
        f = rec["frame"]
        rect = (f["x"], f["y"], f["w"], f["h"])
        if rect not in seen:
            seen.append(rect)
    return seen


def gap_ok(frames: dict) -> None:
    rects = distinct_rects(frames)
    need = 2 * EXTRUDE + PADDING
    for i, a in enumerate(rects):
        ax, ay, aw, ah = a
        for b in rects[i + 1 :]:
            bx, by, bw, bh = b
            sep_x = ax >= bx + bw or bx >= ax + aw
            sep_y = ay >= by + bh or by >= ay + ah
            if not sep_x and not sep_y:
                raise SystemExit(f"кадры пересекаются: {a} и {b}")
            if not sep_y:
                gap = ax - (bx + bw) if ax > bx else bx - (ax + aw)
                if gap < need:
                    raise SystemExit(f"зазор по X {gap} < {need} между {a} и {b}")
            elif not sep_x:
                gap = ay - (by + bh) if ay > by else by - (ay + ah)
                if gap < need:
                    raise SystemExit(f"зазор по Y {gap} < {need} между {a} и {b}")


def add_aliases(frames: dict, ids: dict[str, str]) -> None:
    extra = {}
    for key, rec in frames.items():
        stem = Path(key).stem
        asset_id = ids.get(stem)
        if asset_id and asset_id not in frames and asset_id not in extra:
            extra[asset_id] = json.loads(json.dumps(rec))
    frames.update(extra)


def write_manifest(path: Path, image_name: str, webp_name: str, size: tuple[int, int], frames: dict, filt: str, tier: int | None) -> None:
    ordered = {k: frames[k] for k in sorted(frames)}
    meta = {
        "app": "monetopolis-asset-pipeline",
        "version": "1.0",
        "image": image_name,
        "image_webp": webp_name,
        "format": "RGBA8888",
        "size": {"w": size[0], "h": size[1]},
        "scale": "1",
        "filter": filt,
        "padding": PADDING,
        "extrude": EXTRUDE,
    }
    if tier is not None:
        meta["tier"] = tier
    doc = {"frames": ordered, "meta": meta}
    path.write_text(json.dumps(doc, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def rel_under_sprites(path: Path) -> str:
    rel = path.relative_to(SPRITES).as_posix()
    return rel


def pack_group(name: str, files: list[Path], filt: str, tier: int | None, pivot: tuple[float, float], ids: dict[str, str], palette: bool) -> dict:
    if not files:
        raise SystemExit(f"пустая группа {name}")
    pages = Shelf().pack(files)
    if len(pages) != 1:
        raise SystemExit(f"{name}: {len(pages)} страниц, загрузчик ждёт одну (≤ {MAX_ATLAS})")
    atlas, frames, palette_src = build_page(pages[0], rel_under_sprites, pivot, palette)
    if atlas.size[0] > MAX_ATLAS or atlas.size[1] > MAX_ATLAS:
        raise SystemExit(f"{name}: {atlas.size} больше {MAX_ATLAS}")
    check_extrude(atlas, frames)
    gap_ok(frames)
    add_aliases(frames, ids if name.startswith("buildings_") else {})
    png_name = f"{name}.png"
    webp_name = f"{name}.webp"
    png_path = ATLASES / png_name
    webp_path = ATLASES / webp_name
    save_png(atlas, png_path, palette_src)
    save_webp(atlas, webp_path)
    with Image.open(png_path) as check:
        if check.size != atlas.size:
            raise SystemExit(f"{png_name}: размер файла {check.size} != {atlas.size}")
    with Image.open(webp_path) as check:
        if check.size != atlas.size:
            raise SystemExit(f"{webp_name}: размер файла {check.size} != {atlas.size}")
    write_manifest(ATLASES / f"{name}.json", png_name, webp_name, atlas.size, frames, filt, tier)
    return {
        "name": name,
        "filter": filt,
        "tier": tier,
        "size": list(atlas.size),
        "png": png_path.stat().st_size,
        "webp": webp_path.stat().st_size,
        "frames": len(frames),
        "sprites": len(files),
    }


def building_groups() -> list[tuple[str, list[Path], int]]:
    by_tier: dict[int, list[Path]] = defaultdict(list)
    for path in sorted((SPRITES / "buildings").glob("bld_t*.png")):
        parts = path.stem.split("_")
        if len(parts) < 2 or not parts[1].startswith("t") or not parts[1][1:].isdigit():
            raise SystemExit(f"непонятное имя здания: {path.name}")
        by_tier[int(parts[1][1:])].append(path)
    groups = []
    for tier in range(1, 9):
        files = by_tier.get(tier) or []
        if len(files) < 12:
            raise SystemExit(f"тир {tier}: {len(files)} png, ожидалось ≥ 12")
        groups.append((f"buildings_t{tier}", files, tier))
    return groups


def all_groups(ids: dict[str, str]) -> list[dict]:
    """ids нужен только чтобы не забыть прочитать каталог до упаковки."""
    del ids
    groups = []
    for name, files, tier in building_groups():
        groups.append((name, files, "linear", tier, (0.5, 1.0), False))
    ui = sorted((SPRITES / "ui").glob("*.png"))
    groups.append(("boot_ui", ui, "linear", None, (0.5, 0.5), False))
    chars = sorted((SPRITES / "characters").glob("*.png")) + sorted((SPRITES / "placeholders").glob("*.png"))
    groups.append(("boot_characters", chars, "linear", None, (0.5, 1.0), False))
    for path in sorted((SPRITES / "backgrounds").glob("*.png")):
        groups.append((path.stem, [path], "linear", None, (0.5, 0.5), True))
    return groups


def stem_of(key: str) -> str:
    return Path(key).stem


def verify() -> dict:
    ids = sprite_id_map()
    manifest_paths = sorted(p for p in ATLASES.glob("*.json") if p.name != "index.json")
    if not manifest_paths:
        raise SystemExit(f"нет манифестов в {ATLASES}")
    found_stems: set[str] = set()
    found_ids: set[str] = set()
    png_bytes = 0
    webp_bytes = 0
    building_png = 0
    building_webp = 0
    for path in manifest_paths:
        doc = json.loads(path.read_text(encoding="utf-8"))
        frames = doc["frames"]
        meta = doc["meta"]
        aw, ah = meta["size"]["w"], meta["size"]["h"]
        if aw > MAX_ATLAS or ah > MAX_ATLAS or aw <= 0 or ah <= 0:
            raise SystemExit(f"{path.name}: размер атласа {aw}×{ah}")
        png = ATLASES / meta["image"]
        webp = ATLASES / meta["image_webp"]
        if not png.is_file() or png.stat().st_size <= 0:
            raise SystemExit(f"нет PNG {png}")
        if not webp.is_file() or webp.stat().st_size <= 0:
            raise SystemExit(f"нет WebP {webp}")
        with Image.open(png) as im:
            if im.size != (aw, ah):
                raise SystemExit(f"{png.name}: {im.size} != манифест {(aw, ah)}")
        with Image.open(webp) as im:
            if im.size != (aw, ah):
                raise SystemExit(f"{webp.name}: {im.size} != манифест {(aw, ah)}")
        png_bytes += png.stat().st_size
        webp_bytes += webp.stat().st_size
        if path.name.startswith("buildings_"):
            building_png += png.stat().st_size
            building_webp += webp.stat().st_size
        rects = []
        for key, rec in frames.items():
            if rec.get("rotated"):
                raise SystemExit(f"{path.name}:{key} повёрнут, загрузчик это не рисует")
            if rec.get("trimmed"):
                raise SystemExit(f"{path.name}:{key} обрезан, якорь здания съедет")
            f = rec["frame"]
            x, y, w, h = f["x"], f["y"], f["w"], f["h"]
            if w <= 0 or h <= 0:
                raise SystemExit(f"{path.name}:{key} нулевой прямоугольник")
            if x < 0 or y < 0 or x + w > aw or y + h > ah:
                raise SystemExit(f"{path.name}:{key} вне атласа")
            src = rec["sourceSize"]
            if src["w"] <= 0 or src["h"] <= 0:
                raise SystemExit(f"{path.name}:{key} пустой sourceSize")
            found_stems.add(stem_of(key))
            if key in ids.values() or stem_of(key) in ids.values():
                found_ids.add(key if key in ids.values() else stem_of(key))
            rects.append((x, y, w, h))
        # алиасы делят один прямоугольник — это не пересечение разных спрайтов
        uniq = []
        for rect in rects:
            if rect not in uniq:
                uniq.append(rect)
        for i, a in enumerate(uniq):
            for b in uniq[i + 1 :]:
                sep_x = a[0] >= b[0] + b[2] or b[0] >= a[0] + a[2]
                sep_y = a[1] >= b[1] + b[3] or b[1] >= a[1] + a[3]
                if not sep_x and not sep_y:
                    raise SystemExit(f"{path.name}: пересечение {a} и {b}")
    missing_ids = [i for i in ids.values() if i not in found_ids]
    missing_names = [n for n in ORIGINAL_32 if n not in found_stems]
    if missing_ids:
        raise SystemExit(f"в манифесте нет id: {missing_ids}")
    if missing_names:
        raise SystemExit(f"в манифесте нет исходных имён: {missing_names}")
    for tier in range(2, 9):
        if f"bld_t{tier}" not in found_stems:
            raise SystemExit(f"нет силуэта bld_t{tier}")
    src_buildings = sum(p.stat().st_size for p in (SPRITES / "buildings").glob("*.png"))
    return {
        "source_buildings_png": src_buildings,
        "atlas_buildings_png": building_png,
        "atlas_buildings_webp": building_webp,
        "atlas_all_png": png_bytes,
        "atlas_all_webp": webp_bytes,
        "ids": len(ids),
        "original_32": len(ORIGINAL_32),
        "manifests": len(manifest_paths),
    }


def contact_sheets() -> None:
    """Контакт-лист исходников и кропы T1/T8 из атласа. В git не кладём."""
    files = sorted((SPRITES / "buildings").glob("bld_t*.png"))
    cell = 64
    cols = 12
    rows = (len(files) + cols - 1) // cols
    sheet = Image.new("RGBA", (cols * cell, rows * cell), (18, 24, 38, 255))
    for i, path in enumerate(files):
        im = Image.open(path).convert("RGBA").resize((cell, cell), Image.Resampling.BOX)
        sheet.paste(im, ((i % cols) * cell, (i // cols) * cell), im)
    sheet.save(CONTACT_SHEET, optimize=True)
    for tier, dest in ((1, CONTACT_T1), (8, CONTACT_T8)):
        png = ATLASES / f"buildings_t{tier}.png"
        doc = json.loads((ATLASES / f"buildings_t{tier}.json").read_text(encoding="utf-8"))
        atlas = Image.open(png).convert("RGBA")
        crops = []
        for key in sorted(doc["frames"]):
            if not Path(key).stem.startswith(f"bld_t{tier}"):
                continue
            f = doc["frames"][key]["frame"]
            crops.append(atlas.crop((f["x"], f["y"], f["x"] + f["w"], f["y"] + f["h"])))
        if not crops:
            continue
        c = 4
        r = (len(crops) + c - 1) // c
        thumb = 160
        out = Image.new("RGBA", (c * thumb, r * thumb), (18, 24, 38, 255))
        for i, crop in enumerate(crops):
            small = crop.resize((thumb, thumb), Image.Resampling.BOX)
            out.paste(small, ((i % c) * thumb, (i // c) * thumb), small)
        out.save(dest, optimize=True)


def pack_all() -> list[dict]:
    ATLASES.mkdir(parents=True, exist_ok=True)
    ids = sprite_id_map()
    reports = []
    for name, files, filt, tier, pivot, palette in all_groups(ids):
        print(f"pack {name} ({len(files)} png, {filt})", flush=True)
        reports.append(pack_group(name, files, filt, tier, pivot, ids, palette))
    index = {"atlases": reports, "padding": PADDING, "extrude": EXTRUDE, "max": MAX_ATLAS, "webp_near_lossless": WEBP_NEAR_LOSSLESS}
    (ATLASES / "index.json").write_text(json.dumps(index, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return reports


def main() -> None:
    parser = argparse.ArgumentParser(description="Атласы Монетополиса")
    parser.add_argument("--check", action="store_true", help="только проверить манифесты и картинки")
    args = parser.parse_args()
    if not args.check:
        pack_all()
        contact_sheets()
    stats = verify()
    print(json.dumps(stats, ensure_ascii=False, indent=2))
    if not args.check:
        for p in (CONTACT_SHEET, CONTACT_T1, CONTACT_T8):
            print(f"contact {p} {p.stat().st_size} bytes")


if __name__ == "__main__":
    try:
        main()
    except BrokenPipeError:
        sys.exit(0)
