//! Манифест атласов без GL: 96 id и исходные 32 имени, кадр внутри картинки.
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;

const ORIGINAL_32: &[&str] = &[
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
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn stem(key: &str) -> &str {
    let name = key.rsplit('/').next().unwrap_or(key);
    name.strip_suffix(".png").unwrap_or(name)
}

#[test]
fn atlas_manifest_covers_catalog_without_gl() {
    let root = repo_root();
    let data: Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("data/assets.json")).expect("assets.json"),
    )
    .expect("json каталога");
    let assets = data["assets"].as_array().expect("assets");
    assert_eq!(assets.len(), 96, "каталог больше не 96 id");
    let mut ids = HashSet::new();
    for asset in assets {
        ids.insert(asset["id"].as_str().expect("id").to_string());
    }

    let dir = root.join("assets/atlases");
    let mut stems = HashSet::new();
    let mut seen_ids = HashSet::new();
    let mut files = 0u32;
    for entry in std::fs::read_dir(&dir).expect("assets/atlases") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if path.file_name().and_then(|n| n.to_str()) == Some("index.json") {
            continue;
        }
        files += 1;
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let meta = &doc["meta"];
        let aw = meta["size"]["w"].as_f64().unwrap();
        let ah = meta["size"]["h"].as_f64().unwrap();
        assert!(aw > 0.0 && ah > 0.0 && aw <= 2048.0 && ah <= 2048.0, "{}", path.display());
        let image = meta["image"].as_str().expect("image");
        let webp = meta["image_webp"].as_str().expect("image_webp");
        let png_path = dir.join(image);
        let webp_path = dir.join(webp);
        assert!(png_path.is_file() && png_path.metadata().unwrap().len() > 0, "{}", image);
        assert!(webp_path.is_file() && webp_path.metadata().unwrap().len() > 0, "{}", webp);
        let filter = meta["filter"].as_str().unwrap_or("");
        if path.file_name().unwrap().to_str().unwrap().starts_with("buildings_") {
            assert_eq!(filter, "nearest", "здания — Nearest");
        }
        if image.starts_with("bg_") {
            assert_eq!(filter, "linear", "фоны 1280×720 — Linear");
        }
        let frames = doc["frames"].as_object().expect("frames");
        let mut rects: Vec<(i64, i64, i64, i64)> = Vec::new();
        for (key, rec) in frames {
            assert_eq!(rec["rotated"].as_bool(), Some(false), "{key}");
            let fr = &rec["frame"];
            let x = fr["x"].as_i64().unwrap();
            let y = fr["y"].as_i64().unwrap();
            let w = fr["w"].as_i64().unwrap();
            let h = fr["h"].as_i64().unwrap();
            assert!(w > 0 && h > 0, "{key}");
            assert!(x >= 0 && y >= 0 && (x + w) as f64 <= aw && (y + h) as f64 <= ah, "{key} вне атласа");
            let st = stem(key);
            stems.insert(st.to_string());
            if ids.contains(key) || ids.contains(st) {
                seen_ids.insert(if ids.contains(key) { key.clone() } else { st.to_string() });
            }
            let rect = (x, y, w, h);
            if !rects.contains(&rect) {
                rects.push(rect);
            }
        }
        for (i, a) in rects.iter().enumerate() {
            for b in rects.iter().skip(i + 1) {
                let sep_x = a.0 >= b.0 + b.2 || b.0 >= a.0 + a.2;
                let sep_y = a.1 >= b.1 + b.3 || b.1 >= a.1 + a.3;
                assert!(sep_x || sep_y, "пересечение кадров в {}", path.display());
            }
        }
    }
    assert!(files >= 8, "мало манифестов: {files}");
    let missing_ids: Vec<_> = ids.iter().filter(|id| !seen_ids.contains(*id)).cloned().collect();
    assert!(missing_ids.is_empty(), "нет id: {missing_ids:?}");
    let missing_names: Vec<_> = ORIGINAL_32.iter().copied().filter(|n| !stems.contains(*n)).collect();
    assert!(missing_names.is_empty(), "нет исходных 32 имён: {missing_names:?}");
    for tier in 2..=8 {
        assert!(stems.contains(&format!("bld_t{tier}")), "нет силуэта bld_t{tier}");
    }
}
