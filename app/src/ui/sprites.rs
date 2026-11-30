//! Спрайты, фоны и UI-иконки: грузятся асинхронно из assets/ (не раздувают wasm).
//! Если рядом есть атлас (`dist/assets/atlases` или `assets/atlases`) — одна текстура
//! на группу и UV кадра. Иначе прежние отдельные PNG.
//! `app.rs` по-прежнему получает `&Texture2D` по id: у кадра атласа свой ключ-текстура 1×1,
//! а рисунок берётся из атласа в `Gfx::texture_tint` (сигнатуру `building_of` не меняем).
//! Карта UV — `thread_local` без Mutex (игровой цикл однопоточный). Один proxy на уникальный rect.
use super::{batch, pal, Gfx};
use macroquad::prelude::*;
use rdg_core::model::Look;
use rdg_core::rivals;
use macroquad::experimental::coroutines::{start_coroutine, Coroutine};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

pub struct Sprites {
    pub hero_front: Option<Texture2D>,
    pub hero_back: Option<Texture2D>,
    pub hero_happy: Option<Texture2D>,
    pub hero_rich: Option<Texture2D>,
    pub hero_worried: Option<Texture2D>,
    pub hero_bankrupt: Option<Texture2D>,
    pub arch: [Option<Texture2D>; 5],
    pub realtor: Option<Texture2D>,
    pub monty: Option<Texture2D>,
    pub bg_title: Option<Texture2D>,
    pub bg_meadow: Option<Texture2D>,
    pub bg_street: Option<Texture2D>,
    pub bg_city: Option<Texture2D>,
    pub bg_market: Option<Texture2D>,
    pub bld_t1: [Option<Texture2D>; 4],
    pub bld_t2: [Option<Texture2D>; 4],
    pub bld_t3: [Option<Texture2D>; 4],
    pub bld_t4: [Option<Texture2D>; 4],
    pub bld_t5: [Option<Texture2D>; 4],
    pub bld_t6: [Option<Texture2D>; 4],
    pub bld_t7: [Option<Texture2D>; 4],
    pub bld_t8: [Option<Texture2D>; 4],
    pub bld_tiers: [Option<Texture2D>; 7], // T2..T8 (fallback)
    pub ic_coin: Option<Texture2D>,
    pub ic_flow: Option<Texture2D>,
    pub ic_expense: Option<Texture2D>,
    pub ic_calendar: Option<Texture2D>,
    pub ic_market: Option<Texture2D>,
    pub ic_portfolio: Option<Texture2D>,
    pub ic_events: Option<Texture2D>,
    pub ic_trophy: Option<Texture2D>,
    pub ic_wheel: Option<Texture2D>,
    pub ic_bank: Option<Texture2D>,
    pub badge_flagship: Option<Texture2D>,
    pub trap_car: Option<Texture2D>,
    pub trap_vacation: Option<Texture2D>,
    /// Имя файла без пути (`bld_t1_lemonade`) или id актива (`t1_shoe_shine`) даёт текстуру.
    bld_named: HashMap<String, Texture2D>,
    /// Держим GPU-атласы, пока живы кадры (ключи 1×1 на них ссылаются).
    atlases: Vec<Texture2D>,
    tiers_ready: [bool; 9],
    scene_bgs: bool,
    /// Заявки тиров с рынка; `poll` запускает их параллельно.
    queue: Vec<u8>,
    in_flight: HashSet<String>,
    atlas_jobs: Vec<AtlasJob>,
    loose_jobs: Vec<LooseJob>,
    boot_open: u32,
    scene_open: u32,
    scene_started: bool,
    jobs_started: u32,
}

#[derive(Clone, Copy)]
enum AfterAtlas {
    BootUi,
    BootChars,
    TitleBg,
    SceneBg,
    Tier(u8),
}

struct AtlasJob {
    stem: String,
    after: AfterAtlas,
    co: Coroutine<Option<(Vec<u8>, AtlasFile)>>,
}

struct LooseJob {
    rel: String,
    filter: FilterMode,
    name: String,
    boot: bool,
    scene: bool,
    tier: Option<u8>,
    co: Coroutine<Option<Vec<u8>>>,
}

struct UvSprite {
    atlas: Texture2D,
    src: Rect,
    w: f32,
    h: f32,
}

struct UvStore {
    by_id: HashMap<macroquad::miniquad::TextureId, UvSprite>,
    by_rect: HashMap<(u64, u32, u32, u32, u32), Texture2D>,
}

thread_local! {
    static UV: RefCell<UvStore> = RefCell::new(UvStore { by_id: HashMap::new(), by_rect: HashMap::new() });
}

fn atlas_key(atlas: &Texture2D) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    atlas.raw_miniquad_id().hash(&mut hasher);
    hasher.finish()
}

fn texture_key(tex: &Texture2D) -> u64 {
    atlas_key(tex)
}

/// Ключ кадра для `app.rs`: отдельный Texture2D, пиксели остаются в атласе.
/// Повтор той же пары (атлас, rect) переиспользует уже созданный proxy — без висячих 1×1.
fn adopt_uv(atlas: &Texture2D, src: Rect, w: f32, h: f32) -> Texture2D {
    let key = (atlas_key(atlas), src.x.to_bits(), src.y.to_bits(), src.w.to_bits(), src.h.to_bits());
    UV.with(|slot| {
        let mut store = slot.borrow_mut();
        if let Some(existing) = store.by_rect.get(&key) {
            return existing.clone();
        }
        let proxy = Texture2D::from_rgba8(1, 1, &[0, 0, 0, 0]);
        store.by_id.insert(proxy.raw_miniquad_id(), UvSprite { atlas: atlas.clone(), src, w, h });
        store.by_rect.insert(key, proxy.clone());
        proxy
    })
}

struct Sample {
    tex: Texture2D,
    source: Option<Rect>,
    w: f32,
    h: f32,
}

fn sample_of(tex: &Texture2D) -> Sample {
    UV.with(|slot| {
        if let Some(s) = slot.borrow().by_id.get(&tex.raw_miniquad_id()) {
            Sample { tex: s.atlas.clone(), source: Some(s.src), w: s.w, h: s.h }
        } else {
            Sample { tex: tex.clone(), source: None, w: tex.width().max(1.0), h: tex.height().max(1.0) }
        }
    })
}

#[derive(Deserialize)]
struct AtlasFile {
    frames: HashMap<String, AtlasFrame>,
    meta: AtlasMeta,
}

#[derive(Deserialize)]
struct AtlasFrame {
    frame: AtlasRect,
    #[serde(default)]
    rotated: bool,
    #[serde(rename = "sourceSize")]
    source_size: Option<AtlasSize>,
}

#[derive(Deserialize)]
struct AtlasRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Deserialize)]
struct AtlasSize {
    w: f64,
    h: f64,
}

#[derive(Deserialize)]
struct AtlasMeta {
    image: String,
    #[serde(default)]
    image_webp: Option<String>,
    size: AtlasSize,
    #[serde(default)]
    filter: String,
}

fn atlas_json_candidates(stem: &str) -> Vec<String> {
    #[cfg(target_arch = "wasm32")]
    {
        vec![format!("assets/atlases/{stem}.json")]
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        vec![
            format!("dist/assets/atlases/{stem}.json"),
            format!("../dist/assets/atlases/{stem}.json"),
            format!("assets/atlases/{stem}.json"),
            format!("../assets/atlases/{stem}.json"),
        ]
    }
}

fn parent_dir(path: &str) -> String {
    match path.rfind('/') {
        Some(i) => path[..i].to_string(),
        None => String::new(),
    }
}

async fn read_bytes(path: &str) -> Option<Vec<u8>> {
    #[cfg(not(target_arch = "wasm32"))]
    if !std::path::Path::new(path).exists() {
        return None;
    }
    load_file(path).await.ok()
}

fn filter_of(_name: &str) -> FilterMode {
    // Мультяшные спрайты 256×256, не пиксель-арт: Linear, как на main.
    FilterMode::Linear
}

/// PNG через `Image` (Result). Не `Texture2D::from_file_with_format`: тот паникует на битом файле.
fn texture_from_png_bytes(bytes: &[u8], filter: FilterMode) -> Option<Texture2D> {
    let img = Image::from_file_with_format(bytes, Some(ImageFormat::Png)).ok()?;
    if img.width == 0 || img.height == 0 {
        return None;
    }
    let tex = Texture2D::from_image(&img);
    tex.set_filter(filter);
    Some(tex)
}

fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && bytes.starts_with(b"RIFF") && bytes[8..12] == *b"WEBP"
}

#[cfg(not(target_arch = "wasm32"))]
fn texture_from_webp_bytes(bytes: &[u8], filter: FilterMode) -> Option<Texture2D> {
    let mut dec = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let (w, h) = dec.dimensions();
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let has_alpha = dec.has_alpha();
    let buf_len = dec.output_buffer_size()?;
    let mut buf = vec![0u8; buf_len];
    dec.read_image(&mut buf).ok()?;
    let rgba = if has_alpha {
        buf
    } else {
        let mut out = Vec::with_capacity((w as usize) * (h as usize) * 4);
        for chunk in buf.chunks_exact(3) {
            out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
        }
        out
    };
    if (w as usize) * (h as usize) * 4 != rgba.len() {
        return None;
    }
    let tex = Texture2D::from_rgba8(w as u16, h as u16, &rgba);
    tex.set_filter(filter);
    Some(tex)
}

#[cfg(target_arch = "wasm32")]
fn texture_from_webp_bytes(_bytes: &[u8], _filter: FilterMode) -> Option<Texture2D> {
    // На wasm XHR/fetch в index.html перекодирует .webp в PNG до load_file.
    None
}

fn texture_from_image_bytes(bytes: &[u8], filter: FilterMode) -> Option<Texture2D> {
    if is_webp(bytes) {
        texture_from_webp_bytes(bytes, filter)
    } else {
        texture_from_png_bytes(bytes, filter)
    }
}

fn join_atlas_path(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn atlas_image_paths(dir: &str, doc: &AtlasFile) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(webp) = doc.meta.image_webp.as_deref() {
        if !webp.is_empty() {
            out.push(join_atlas_path(dir, webp));
        }
    }
    let png = doc.meta.image.as_str();
    if let Some(stem) = png.strip_suffix(".png") {
        let derived = format!("{stem}.webp");
        if doc.meta.image_webp.as_deref() != Some(derived.as_str()) {
            out.push(join_atlas_path(dir, &derived));
        }
    }
    out.push(join_atlas_path(dir, png));
    out
}

async fn load_atlas_payload(stem: String) -> Option<(Vec<u8>, AtlasFile)> {
    let mut text = None;
    let mut dir = String::new();
    for cand in atlas_json_candidates(&stem) {
        if let Some(bytes) = read_bytes(&cand).await {
            if let Ok(s) = String::from_utf8(bytes) {
                text = Some(s);
                dir = parent_dir(&cand);
                break;
            }
        }
    }
    let text = text?;
    let doc: AtlasFile = serde_json::from_str(&text).ok()?;
    for image_path in atlas_image_paths(&dir, &doc) {
        if let Some(bytes) = read_bytes(&image_path).await {
            if !bytes.is_empty() {
                return Some((bytes, doc));
            }
        }
    }
    None
}

fn loose_fallback(rel: &str) -> Option<&'static str> {
    Some(match rel {
        "characters/char_hero_back.png" => "placeholders/char_hero_back.png",
        "characters/char_rival_business.png" => "placeholders/char_archetype_business.png",
        "characters/char_rival_coder.png" => "placeholders/char_archetype_coder.png",
        "characters/char_rival_tycoon.png" => "placeholders/char_archetype_tycoon.png",
        "characters/char_rival_teacher.png" => "placeholders/char_archetype_teacher.png",
        "characters/char_rival_farmer.png" => "placeholders/char_archetype_farmer.png",
        _ => return None,
    })
}

async fn read_sprite_bytes(rel: String) -> Option<Vec<u8>> {
    #[cfg(target_arch = "wasm32")]
    let cands = [format!("assets/sprites/{rel}")];
    #[cfg(not(target_arch = "wasm32"))]
    let cands = [
        format!("assets/sprites/{rel}"),
        format!("../assets/sprites/{rel}"),
        format!("dist/assets/sprites/{rel}"),
    ];
    for c in cands {
        #[cfg(not(target_arch = "wasm32"))]
        if !std::path::Path::new(&c).exists() {
            continue;
        }
        if let Some(bytes) = read_bytes(&c).await {
            return Some(bytes);
        }
    }
    None
}

fn frame_stem(key: &str) -> &str {
    let name = key.rsplit('/').next().unwrap_or(key);
    name.strip_suffix(".png").unwrap_or(name)
}

/// Имена зданий тира, включая силуэт `bld_t2`…`bld_t8`. Порядок первых четырёх — как у полей `bld_tN`.
fn tier_sprite_names(tier: u8) -> &'static [&'static str] {
    match tier {
        1 => &[
            "bld_t1_lemonade", "bld_t1_coffee_cart", "bld_t1_donut_kiosk", "bld_t1_scooters",
            "bld_t1_shoe_shine", "bld_t1_flower_stall", "bld_t1_corn_cart", "bld_t1_newspaper",
            "bld_t1_key_copy", "bld_t1_bubble_tea", "bld_t1_ice_cream", "bld_t1_phone_booth",
        ],
        2 => &[
            "bld_t2_room", "bld_t2_studio", "bld_t2_flat", "bld_t2_shop",
            "bld_t2_garage", "bld_t2_loft", "bld_t2_attic", "bld_t2_one_room",
            "bld_t2_workshop", "bld_t2_garden_house", "bld_t2_townhouse", "bld_t2_mini_market",
            "bld_t2",
        ],
        3 => &[
            "bld_t3_cafe", "bld_t3_carwash", "bld_t3_laundry", "bld_t3_hostel",
            "bld_t3_barber", "bld_t3_gym", "bld_t3_pet", "bld_t3_bakery",
            "bld_t3_coworking", "bld_t3_auto_service", "bld_t3_sushi", "bld_t3_guest_house",
            "bld_t3",
        ],
        4 => &[
            "bld_t4_apartments8", "bld_t4_office_floor", "bld_t4_mall", "bld_t4_bakery_chain",
            "bld_t4_townhouses", "bld_t4_warehouse", "bld_t4_office_tower", "bld_t4_clinic",
            "bld_t4_supermarket", "bld_t4_hotel_boutique", "bld_t4_cinema", "bld_t4_fitness_chain",
            "bld_t4",
        ],
        5 => &[
            "bld_t5_packaging", "bld_t5_plastics", "bld_t5_food_plant", "bld_t5_electronics",
            "bld_t5_furniture", "bld_t5_textile", "bld_t5_dairy", "bld_t5_cement",
            "bld_t5_auto_parts", "bld_t5_pharma", "bld_t5_glass", "bld_t5_print",
            "bld_t5",
        ],
        6 => &[
            "bld_t6_solar", "bld_t6_seaport", "bld_t6_logistics", "bld_t6_petrochem",
            "bld_t6_wind", "bld_t6_data_center", "bld_t6_rail", "bld_t6_cold_chain",
            "bld_t6_shipyard", "bld_t6_agro_hold", "bld_t6_mining", "bld_t6_refinery",
            "bld_t6",
        ],
        7 => &[
            "bld_t7_bank", "bld_t7_telecom", "bld_t7_airport", "bld_t7_energy",
            "bld_t7_insure", "bld_t7_exchange", "bld_t7_media", "bld_t7_satellite",
            "bld_t7_highspeed", "bld_t7_seaport_hub", "bld_t7_hydro", "bld_t7_grid",
            "bld_t7",
        ],
        _ => &[
            "bld_t8_monetia", "bld_t8_groshia", "bld_t8_dukatia", "bld_t8_taleria",
            "bld_t8_obolia", "bld_t8_kassara", "bld_t8_nomalia", "bld_t8_chekania",
            "bld_t8_aversia", "bld_t8_kladria", "bld_t8_pfuggia", "bld_t8_reversia",
            "bld_t8",
        ],
    }
}

#[allow(dead_code)]
async fn try_tex(rel: &str, filter: FilterMode) -> Option<Texture2D> {
    #[cfg(target_arch = "wasm32")]
    let cands = [format!("assets/sprites/{rel}")];
    #[cfg(not(target_arch = "wasm32"))]
    let cands = [
        format!("assets/sprites/{rel}"),
        format!("../assets/sprites/{rel}"),
        format!("dist/assets/sprites/{rel}"),
    ];
    for c in cands.iter() {
        #[cfg(not(target_arch = "wasm32"))]
        if !std::path::Path::new(c).exists() {
            continue;
        }
        if let Ok(t) = load_texture(c).await {
            t.set_filter(filter);
            return Some(t);
        }
    }
    None
}

impl Sprites {
    pub fn blank() -> Sprites {
        Sprites {
            hero_front: None,
            hero_back: None,
            hero_happy: None,
            hero_rich: None,
            hero_worried: None,
            hero_bankrupt: None,
            arch: [None, None, None, None, None],
            realtor: None,
            monty: None,
            bg_title: None,
            bg_meadow: None,
            bg_street: None,
            bg_city: None,
            bg_market: None,
            bld_t1: [None, None, None, None],
            bld_t2: [None, None, None, None],
            bld_t3: [None, None, None, None],
            bld_t4: [None, None, None, None],
            bld_t5: [None, None, None, None],
            bld_t6: [None, None, None, None],
            bld_t7: [None, None, None, None],
            bld_t8: [None, None, None, None],
            bld_tiers: [None, None, None, None, None, None, None],
            ic_coin: None,
            ic_flow: None,
            ic_expense: None,
            ic_calendar: None,
            ic_market: None,
            ic_portfolio: None,
            ic_events: None,
            ic_trophy: None,
            ic_wheel: None,
            ic_bank: None,
            badge_flagship: None,
            trap_car: None,
            trap_vacation: None,
            bld_named: HashMap::new(),
            atlases: Vec::new(),
            tiers_ready: [false; 9],
            scene_bgs: false,
            queue: Vec::new(),
            in_flight: HashSet::new(),
            atlas_jobs: Vec::new(),
            loose_jobs: Vec::new(),
            boot_open: 0,
            scene_open: 0,
            scene_started: false,
            jobs_started: 0,
        }
    }

    pub fn start_boot(&mut self) {
        self.request_atlas("boot_ui", AfterAtlas::BootUi, true, false);
        self.request_atlas("boot_characters", AfterAtlas::BootChars, true, false);
        self.request_atlas("bg_title", AfterAtlas::TitleBg, true, false);
    }

    pub fn boot_ready(&self) -> bool {
        self.boot_open == 0
    }

    /// (готово, всего, фаза 0=boot, 1=сцена, 2=прочее). Для полосы загрузки.
    pub fn load_progress(&self) -> (u32, u32, u32) {
        let pending = (self.atlas_jobs.len() + self.loose_jobs.len() + self.queue.len()) as u32;
        let total = self.jobs_started.max(pending);
        let done = total.saturating_sub(pending);
        let phase = if self.boot_open > 0 {
            0
        } else if self.scene_started && !self.scene_bgs {
            1
        } else {
            2
        };
        (done, total, phase)
    }

    pub fn request_scene_backgrounds(&mut self) {
        if self.scene_bgs || self.scene_started {
            return;
        }
        self.scene_started = true;
        self.request_atlas("bg_board_meadow", AfterAtlas::SceneBg, false, true);
        self.request_atlas("bg_board_street", AfterAtlas::SceneBg, false, true);
        self.request_atlas("bg_board_city", AfterAtlas::SceneBg, false, true);
        self.request_atlas("bg_market", AfterAtlas::SceneBg, false, true);
    }

    /// Текущий тир рынка и соседи. Повторный вызов ничего не качает.
    #[allow(dead_code)]
    pub fn ensure_tier(&mut self, tier: u8) {
        if !(1..=8).contains(&tier) {
            return;
        }
        self.queue_tier(tier);
        if tier > 1 {
            self.queue_tier(tier - 1);
        }
        if tier < 8 {
            self.queue_tier(tier + 1);
        }
    }

    /// Синхронная заявка из `open_market` / вкладок тира. Качает `poll`.
    pub fn queue_tier(&mut self, tier: u8) {
        if !(1..=8).contains(&tier) {
            return;
        }
        if self.tiers_ready[tier as usize] {
            return;
        }
        if !self.queue.contains(&tier) {
            self.queue.push(tier);
        }
        self.kick_queue();
    }

    fn kick_queue(&mut self) {
        let queued = std::mem::take(&mut self.queue);
        for tier in queued {
            if self.tiers_ready[tier as usize] {
                continue;
            }
            let stem = format!("buildings_t{tier}");
            self.request_atlas(&stem, AfterAtlas::Tier(tier), false, false);
        }
    }

    /// Забирает готовые атласы и PNG. Без `await` — цикл продолжает рисовать и принимать ввод.
    pub fn poll(&mut self) {
        self.kick_queue();
        self.poll_atlas_jobs();
        self.poll_loose_jobs();
        if self.scene_started && self.scene_open == 0 {
            self.scene_bgs = true;
        }
    }

    /// Для тестов без игрового цикла: крутим те же корутины, пока не кончатся.
    #[allow(dead_code)]
    async fn finish_blocking(&mut self) {
        // На нативе корутины без next_frame могут не продвинуться — грузим напрямую.
        let pending: Vec<(String, AfterAtlas, bool, bool)> = self
            .atlas_jobs
            .iter()
            .map(|j| (j.stem.clone(), j.after, matches!(j.after, AfterAtlas::BootUi | AfterAtlas::BootChars | AfterAtlas::TitleBg), matches!(j.after, AfterAtlas::SceneBg)))
            .collect();
        self.atlas_jobs.clear();
        for (stem, after, boot, scene) in pending {
            self.in_flight.remove(&stem);
            if let Some((bytes, doc)) = load_atlas_payload(stem.clone()).await {
                if self.install_atlas_bytes(&bytes, doc) {
                    self.on_atlas_done(&stem, after, true, boot, scene);
                    continue;
                }
            }
            self.on_atlas_done(&stem, after, false, boot, scene);
        }
        // оставшиеся loose — тоже напрямую
        let loose: Vec<(String, FilterMode, String, bool, bool, Option<u8>)> = self
            .loose_jobs
            .iter()
            .map(|j| (j.rel.clone(), j.filter, j.name.clone(), j.boot, j.scene, j.tier))
            .collect();
        self.loose_jobs.clear();
        for (rel, filter, name, boot, scene, tier) in loose {
            if let Some(bytes) = read_sprite_bytes(rel).await {
                if let Some(tex) = texture_from_png_bytes(&bytes, filter) {
                    self.apply_frame(&name, tex);
                }
            }
            self.on_loose_done(boot, scene, tier);
        }
        if self.scene_started && self.scene_open == 0 {
            self.scene_bgs = true;
        }
    }

    fn request_atlas(&mut self, stem: &str, after: AfterAtlas, boot: bool, scene: bool) {
        if self.in_flight.contains(stem) {
            return;
        }
        if let AfterAtlas::Tier(t) = after {
            if self.tiers_ready[t as usize] {
                return;
            }
        }
        self.in_flight.insert(stem.to_string());
        if boot {
            self.boot_open = self.boot_open.saturating_add(1);
        }
        if scene {
            self.scene_open = self.scene_open.saturating_add(1);
        }
        self.jobs_started = self.jobs_started.saturating_add(1);
        let name = stem.to_string();
        let co = start_coroutine(async move { load_atlas_payload(name).await });
        self.atlas_jobs.push(AtlasJob { stem: stem.to_string(), after, co });
    }

    fn poll_atlas_jobs(&mut self) {
        let mut i = 0;
        while i < self.atlas_jobs.len() {
            if !self.atlas_jobs[i].co.is_done() {
                i += 1;
                continue;
            }
            let job = self.atlas_jobs.remove(i);
            self.in_flight.remove(&job.stem);
            let boot = matches!(job.after, AfterAtlas::BootUi | AfterAtlas::BootChars | AfterAtlas::TitleBg);
            let scene = matches!(job.after, AfterAtlas::SceneBg);
            let installed = match job.co.retrieve() {
                Some(Some((bytes, doc))) => self.install_atlas_bytes(&bytes, doc),
                _ => false,
            };
            self.on_atlas_done(&job.stem, job.after, installed, boot, scene);
        }
    }

    fn on_atlas_done(&mut self, stem: &str, after: AfterAtlas, installed: bool, boot: bool, scene: bool) {
        if installed {
            if let AfterAtlas::Tier(t) = after {
                // Атлас может не покрыть силуэт/редкие имена — доберём недостающее без блокировки.
                self.start_tier_loose(t);
            }
            self.finish_counter(boot, scene);
            return;
        }
        match after {
            AfterAtlas::BootUi => self.start_ui_loose(true),
            AfterAtlas::BootChars => self.start_characters_loose(true),
            AfterAtlas::TitleBg => {
                self.start_loose("backgrounds/bg_title.png", FilterMode::Linear, "bg_title", true, false, None);
                // start_loose already inc boot_open; drop the atlas's boot token
                self.finish_counter(true, false);
            }
            AfterAtlas::SceneBg => {
                let rel = format!("backgrounds/{stem}.png");
                self.start_loose(&rel, FilterMode::Linear, stem, false, true, None);
                self.finish_counter(false, true);
            }
            AfterAtlas::Tier(t) => {
                self.start_tier_loose(t);
                // start_tier_loose takes over readiness; atlas counter N/A (tier not boot/scene)
            }
        }
        if matches!(after, AfterAtlas::BootUi | AfterAtlas::BootChars) {
            // loose batch inherits the boot token: start_* increments per file, drop atlas token
            self.finish_counter(true, false);
        }
    }

    fn finish_counter(&mut self, boot: bool, scene: bool) {
        if boot {
            self.boot_open = self.boot_open.saturating_sub(1);
        }
        if scene {
            self.scene_open = self.scene_open.saturating_sub(1);
        }
    }

    fn start_loose(&mut self, rel: &str, filter: FilterMode, name: &str, boot: bool, scene: bool, tier: Option<u8>) {
        let key = format!("loose:{rel}");
        if self.in_flight.contains(&key) {
            return;
        }
        self.in_flight.insert(key);
        if boot {
            self.boot_open = self.boot_open.saturating_add(1);
        }
        if scene {
            self.scene_open = self.scene_open.saturating_add(1);
        }
        self.jobs_started = self.jobs_started.saturating_add(1);
        let rel_s = rel.to_string();
        let co = start_coroutine(async move { read_sprite_bytes(rel_s).await });
        self.loose_jobs.push(LooseJob {
            rel: rel.to_string(),
            filter,
            name: name.to_string(),
            boot,
            scene,
            tier,
            co,
        });
    }

    fn poll_loose_jobs(&mut self) {
        let mut i = 0;
        while i < self.loose_jobs.len() {
            if !self.loose_jobs[i].co.is_done() {
                i += 1;
                continue;
            }
            let job = self.loose_jobs.remove(i);
            self.in_flight.remove(&format!("loose:{}", job.rel));
            if let Some(Some(bytes)) = job.co.retrieve() {
                if let Some(tex) = texture_from_png_bytes(&bytes, job.filter) {
                    self.apply_frame(&job.name, tex);
                }
            } else if let Some(fb) = loose_fallback(&job.rel) {
                self.start_loose(fb, job.filter, &job.name, job.boot, job.scene, job.tier);
            }
            self.on_loose_done(job.boot, job.scene, job.tier);
        }
    }

    fn on_loose_done(&mut self, boot: bool, scene: bool, tier: Option<u8>) {
        self.finish_counter(boot, scene);
        if let Some(t) = tier {
            if (1..=8).contains(&t)
                && !self.loose_jobs.iter().any(|j| j.tier == Some(t))
                && !self.atlas_jobs.iter().any(|j| matches!(j.after, AfterAtlas::Tier(x) if x == t))
            {
                self.tiers_ready[t as usize] = true;
                self.fill_building_slots();
            }
        }
    }

    fn start_ui_loose(&mut self, boot: bool) {
        let items = [
            ("ui/ui_icon_coin.png", "ui_icon_coin"),
            ("ui/ui_icon_flow.png", "ui_icon_flow"),
            ("ui/ui_icon_expense.png", "ui_icon_expense"),
            ("ui/ui_icon_calendar.png", "ui_icon_calendar"),
            ("ui/ui_icon_market.png", "ui_icon_market"),
            ("ui/ui_icon_portfolio.png", "ui_icon_portfolio"),
            ("ui/ui_icon_events.png", "ui_icon_events"),
            ("ui/ui_icon_trophy.png", "ui_icon_trophy"),
            ("ui/ui_icon_wheel.png", "ui_icon_wheel"),
            ("ui/ui_icon_bank.png", "ui_icon_bank"),
            ("ui/ui_badge_flagship.png", "ui_badge_flagship"),
            ("ui/ui_trap_car.png", "ui_trap_car"),
            ("ui/ui_trap_vacation.png", "ui_trap_vacation"),
        ];
        for (rel, name) in items {
            self.start_loose(rel, FilterMode::Linear, name, boot, false, None);
        }
    }

    fn start_characters_loose(&mut self, boot: bool) {
        let items = [
            ("placeholders/char_hero_front.png", "char_hero_front"),
            ("characters/char_hero_back.png", "char_hero_back"),
            ("characters/char_hero_happy.png", "char_hero_happy"),
            ("characters/char_hero_rich.png", "char_hero_rich"),
            ("characters/char_hero_worried.png", "char_hero_worried"),
            ("characters/char_hero_bankrupt.png", "char_hero_bankrupt"),
            ("characters/char_rival_business.png", "char_rival_business"),
            ("characters/char_rival_coder.png", "char_rival_coder"),
            ("characters/char_rival_tycoon.png", "char_rival_tycoon"),
            ("characters/char_rival_teacher.png", "char_rival_teacher"),
            ("characters/char_rival_farmer.png", "char_rival_farmer"),
            ("characters/char_npc_realtor.png", "char_npc_realtor"),
            ("characters/char_npc_monty.png", "char_npc_monty"),
        ];
        for (rel, name) in items {
            self.start_loose(rel, FilterMode::Linear, name, boot, false, None);
        }
    }

    fn start_tier_loose(&mut self, tier: u8) {
        for name in tier_sprite_names(tier) {
            if self.bld_named.contains_key(*name) {
                continue;
            }
            self.start_loose(&format!("buildings/{name}.png"), FilterMode::Linear, name, false, false, Some(tier));
        }
        // если все имена уже есть — тир готов сразу
        if !self.loose_jobs.iter().any(|j| j.tier == Some(tier)) {
            self.tiers_ready[tier as usize] = true;
            self.fill_building_slots();
        }
    }

    fn install_atlas_bytes(&mut self, bytes: &[u8], doc: AtlasFile) -> bool {
        let Some(tex) = texture_from_image_bytes(bytes, filter_of(&doc.meta.filter)) else {
            return false;
        };
        let tw = f64::from(tex.width());
        let th = f64::from(tex.height());
        if (doc.meta.size.w - tw).abs() > 1.0 || (doc.meta.size.h - th).abs() > 1.0 {
            return false;
        }
        self.atlases.push(tex.clone());
        for (key, fr) in doc.frames {
            if fr.rotated || fr.frame.w <= 0.0 || fr.frame.h <= 0.0 {
                continue;
            }
            if fr.frame.x < 0.0 || fr.frame.y < 0.0 || fr.frame.x + fr.frame.w > tw + 0.51 || fr.frame.y + fr.frame.h > th + 0.51 {
                continue;
            }
            let (lw, lh) = match fr.source_size {
                Some(s) if s.w > 0.0 && s.h > 0.0 => (s.w as f32, s.h as f32),
                _ => (fr.frame.w as f32, fr.frame.h as f32),
            };
            let src = Rect::new(fr.frame.x as f32, fr.frame.y as f32, fr.frame.w as f32, fr.frame.h as f32);
            let proxy = adopt_uv(&tex, src, lw, lh);
            self.apply_frame(&key, proxy);
        }
        self.fill_building_slots();
        true
    }

    fn apply_frame(&mut self, raw_key: &str, tex: Texture2D) {
        let stem = frame_stem(raw_key);
        let placeholder = raw_key.contains("placeholders/");
        let arch = match stem {
            "char_rival_business" | "char_archetype_business" => Some(0),
            "char_rival_coder" | "char_archetype_coder" => Some(1),
            "char_rival_tycoon" | "char_archetype_tycoon" => Some(2),
            "char_rival_teacher" | "char_archetype_teacher" => Some(3),
            "char_rival_farmer" | "char_archetype_farmer" => Some(4),
            _ => None,
        };
        if let Some(i) = arch {
            if placeholder {
                if self.arch[i].is_none() {
                    self.arch[i] = Some(tex);
                }
            } else {
                self.arch[i] = Some(tex);
            }
            return;
        }
        match stem {
            "char_hero_front" => self.hero_front = Some(tex),
            "char_hero_back" => {
                if placeholder {
                    if self.hero_back.is_none() {
                        self.hero_back = Some(tex);
                    }
                } else {
                    self.hero_back = Some(tex);
                }
            }
            "char_hero_happy" => self.hero_happy = Some(tex),
            "char_hero_rich" => self.hero_rich = Some(tex),
            "char_hero_worried" => self.hero_worried = Some(tex),
            "char_hero_bankrupt" => self.hero_bankrupt = Some(tex),
            "char_npc_realtor" => self.realtor = Some(tex),
            "char_npc_monty" => self.monty = Some(tex),
            "bg_title" => self.bg_title = Some(tex),
            "bg_board_meadow" => self.bg_meadow = Some(tex),
            "bg_board_street" => self.bg_street = Some(tex),
            "bg_board_city" => self.bg_city = Some(tex),
            "bg_market" => self.bg_market = Some(tex),
            "ui_icon_coin" => self.ic_coin = Some(tex),
            "ui_icon_flow" => self.ic_flow = Some(tex),
            "ui_icon_expense" => self.ic_expense = Some(tex),
            "ui_icon_calendar" => self.ic_calendar = Some(tex),
            "ui_icon_market" => self.ic_market = Some(tex),
            "ui_icon_portfolio" => self.ic_portfolio = Some(tex),
            "ui_icon_events" => self.ic_events = Some(tex),
            "ui_icon_trophy" => self.ic_trophy = Some(tex),
            "ui_icon_wheel" => self.ic_wheel = Some(tex),
            "ui_icon_bank" => self.ic_bank = Some(tex),
            "ui_badge_flagship" => self.badge_flagship = Some(tex),
            "ui_trap_car" => self.trap_car = Some(tex),
            "ui_trap_vacation" => self.trap_vacation = Some(tex),
            _ => self.insert_building(stem, tex),
        }
    }

    fn insert_building(&mut self, name: &str, tex: Texture2D) {
        self.bld_named.insert(name.to_string(), tex.clone());
        // `bld_t1_lemonade` кладётся ещё как `t1_lemonade`. Силуэт `bld_t2` не алиасим в `t2`.
        if name.matches('_').count() >= 2 {
            if let Some(id) = name.strip_prefix("bld_") {
                self.bld_named.insert(id.to_string(), tex);
            }
        }
    }

    fn fill_building_slots(&mut self) {
        let pull = |map: &HashMap<String, Texture2D>, key: &str| map.get(key).cloned();
        let t1 = [
            pull(&self.bld_named, "bld_t1_lemonade"),
            pull(&self.bld_named, "bld_t1_coffee_cart"),
            pull(&self.bld_named, "bld_t1_donut_kiosk"),
            pull(&self.bld_named, "bld_t1_scooters"),
        ];
        let t2 = [
            pull(&self.bld_named, "bld_t2_room"),
            pull(&self.bld_named, "bld_t2_studio"),
            pull(&self.bld_named, "bld_t2_flat"),
            pull(&self.bld_named, "bld_t2_shop"),
        ];
        let t3 = [
            pull(&self.bld_named, "bld_t3_cafe"),
            pull(&self.bld_named, "bld_t3_carwash"),
            pull(&self.bld_named, "bld_t3_laundry"),
            pull(&self.bld_named, "bld_t3_hostel"),
        ];
        let t4 = [
            pull(&self.bld_named, "bld_t4_apartments8"),
            pull(&self.bld_named, "bld_t4_office_floor"),
            pull(&self.bld_named, "bld_t4_mall"),
            pull(&self.bld_named, "bld_t4_bakery_chain"),
        ];
        let t5 = [
            pull(&self.bld_named, "bld_t5_packaging"),
            pull(&self.bld_named, "bld_t5_plastics"),
            pull(&self.bld_named, "bld_t5_food_plant"),
            pull(&self.bld_named, "bld_t5_electronics"),
        ];
        let t6 = [
            pull(&self.bld_named, "bld_t6_solar"),
            pull(&self.bld_named, "bld_t6_seaport"),
            pull(&self.bld_named, "bld_t6_logistics"),
            pull(&self.bld_named, "bld_t6_petrochem"),
        ];
        let t7 = [
            pull(&self.bld_named, "bld_t7_bank"),
            pull(&self.bld_named, "bld_t7_telecom"),
            pull(&self.bld_named, "bld_t7_airport"),
            pull(&self.bld_named, "bld_t7_energy"),
        ];
        let t8 = [
            pull(&self.bld_named, "bld_t8_monetia"),
            pull(&self.bld_named, "bld_t8_groshia"),
            pull(&self.bld_named, "bld_t8_dukatia"),
            pull(&self.bld_named, "bld_t8_taleria"),
        ];
        let tiers = [
            pull(&self.bld_named, "bld_t2"),
            pull(&self.bld_named, "bld_t3"),
            pull(&self.bld_named, "bld_t4"),
            pull(&self.bld_named, "bld_t5"),
            pull(&self.bld_named, "bld_t6"),
            pull(&self.bld_named, "bld_t7"),
            pull(&self.bld_named, "bld_t8"),
        ];
        for (i, tex) in t1.into_iter().enumerate() {
            if tex.is_some() { self.bld_t1[i] = tex; }
        }
        for (i, tex) in t2.into_iter().enumerate() {
            if tex.is_some() { self.bld_t2[i] = tex; }
        }
        for (i, tex) in t3.into_iter().enumerate() {
            if tex.is_some() { self.bld_t3[i] = tex; }
        }
        for (i, tex) in t4.into_iter().enumerate() {
            if tex.is_some() { self.bld_t4[i] = tex; }
        }
        for (i, tex) in t5.into_iter().enumerate() {
            if tex.is_some() { self.bld_t5[i] = tex; }
        }
        for (i, tex) in t6.into_iter().enumerate() {
            if tex.is_some() { self.bld_t6[i] = tex; }
        }
        for (i, tex) in t7.into_iter().enumerate() {
            if tex.is_some() { self.bld_t7[i] = tex; }
        }
        for (i, tex) in t8.into_iter().enumerate() {
            if tex.is_some() { self.bld_t8[i] = tex; }
        }
        for (i, tex) in tiers.into_iter().enumerate() {
            if tex.is_some() { self.bld_tiers[i] = tex; }
        }
    }

    pub fn hero_mood(&self, free: bool, worried: bool, bankrupt: bool) -> Option<&Texture2D> {
        if bankrupt {
            self.hero_bankrupt.as_ref().or(self.hero_front.as_ref())
        } else if worried {
            self.hero_worried.as_ref().or(self.hero_front.as_ref())
        } else if free {
            self.hero_rich.as_ref().or(self.hero_front.as_ref())
        } else {
            self.hero_happy.as_ref().or(self.hero_front.as_ref())
        }
    }

    pub fn rival(&self, look: &Look) -> Option<&Texture2D> {
        let name = rivals::archetype_of(look);
        let i = rivals::ARCHETYPES.iter().position(|&n| n == name).unwrap_or(0);
        self.arch[i].as_ref()
    }

    #[allow(dead_code)]
    pub fn building(&self, kind: &str, tier: u8) -> Option<&Texture2D> {
        self.building_of(kind, "", tier)
    }

    /// Сначала поле `sprite` из каталога, затем id вида, затем прежний match / силуэт тира.
    pub fn building_of(&self, kind: &str, sprite: &str, tier: u8) -> Option<&Texture2D> {
        if !sprite.is_empty() {
            if let Some(t) = self.bld_named.get(sprite) {
                return Some(t);
            }
        }
        if let Some(t) = self.bld_named.get(kind) {
            return Some(t);
        }
        match kind {
            "t1_lemonade" => self.bld_t1[0].as_ref(),
            "t1_coffee_cart" => self.bld_t1[1].as_ref(),
            "t1_donut_kiosk" => self.bld_t1[2].as_ref(),
            "t1_scooters" => self.bld_t1[3].as_ref(),
            "t2_room" => self.bld_t2[0].as_ref().or(self.bld_tiers[0].as_ref()),
            "t2_studio" => self.bld_t2[1].as_ref().or(self.bld_tiers[0].as_ref()),
            "t2_flat" => self.bld_t2[2].as_ref().or(self.bld_tiers[0].as_ref()),
            "t2_shop" => self.bld_t2[3].as_ref().or(self.bld_tiers[0].as_ref()),
            "t3_cafe" => self.bld_t3[0].as_ref().or(self.bld_tiers[1].as_ref()),
            "t3_carwash" => self.bld_t3[1].as_ref().or(self.bld_tiers[1].as_ref()),
            "t3_laundry" => self.bld_t3[2].as_ref().or(self.bld_tiers[1].as_ref()),
            "t3_hostel" => self.bld_t3[3].as_ref().or(self.bld_tiers[1].as_ref()),
            "t4_apartments8" => self.bld_t4[0].as_ref().or(self.bld_tiers[2].as_ref()),
            "t4_office_floor" => self.bld_t4[1].as_ref().or(self.bld_tiers[2].as_ref()),
            "t4_mall" => self.bld_t4[2].as_ref().or(self.bld_tiers[2].as_ref()),
            "t4_bakery_chain" => self.bld_t4[3].as_ref().or(self.bld_tiers[2].as_ref()),
            "t5_packaging" => self.bld_t5[0].as_ref().or(self.bld_tiers[3].as_ref()),
            "t5_plastics" => self.bld_t5[1].as_ref().or(self.bld_tiers[3].as_ref()),
            "t5_food_plant" => self.bld_t5[2].as_ref().or(self.bld_tiers[3].as_ref()),
            "t5_electronics" => self.bld_t5[3].as_ref().or(self.bld_tiers[3].as_ref()),
            "t6_solar" => self.bld_t6[0].as_ref().or(self.bld_tiers[4].as_ref()),
            "t6_seaport" => self.bld_t6[1].as_ref().or(self.bld_tiers[4].as_ref()),
            "t6_logistics" => self.bld_t6[2].as_ref().or(self.bld_tiers[4].as_ref()),
            "t6_petrochem" => self.bld_t6[3].as_ref().or(self.bld_tiers[4].as_ref()),
            "t7_bank" => self.bld_t7[0].as_ref().or(self.bld_tiers[5].as_ref()),
            "t7_telecom" => self.bld_t7[1].as_ref().or(self.bld_tiers[5].as_ref()),
            "t7_airport" => self.bld_t7[2].as_ref().or(self.bld_tiers[5].as_ref()),
            "t7_energy" => self.bld_t7[3].as_ref().or(self.bld_tiers[5].as_ref()),
            "t8_monetia" => self.bld_t8[0].as_ref().or(self.bld_tiers[6].as_ref()),
            "t8_groshia" => self.bld_t8[1].as_ref().or(self.bld_tiers[6].as_ref()),
            "t8_dukatia" => self.bld_t8[2].as_ref().or(self.bld_tiers[6].as_ref()),
            "t8_taleria" => self.bld_t8[3].as_ref().or(self.bld_tiers[6].as_ref()),
            _ => {
                if (2..=8).contains(&tier) {
                    self.bld_tiers[(tier - 2) as usize].as_ref()
                } else {
                    self.bld_t1[0].as_ref()
                }
            }
        }
    }
}

impl Gfx {
    pub fn texture(&self, tex: &Texture2D, x: f32, y: f32, w: f32, h: f32) {
        self.texture_tint(tex, x, y, w, h, WHITE);
    }

    pub fn texture_tint(&self, tex: &Texture2D, x: f32, y: f32, w: f32, h: f32, tint: Color) {
        let sample = sample_of(tex);
        batch::note_texture(texture_key(&sample.tex));
        draw_texture_ex(
            &sample.tex,
            self.tx(x),
            self.ty(y),
            tint,
            DrawTextureParams {
                dest_size: Some(vec2(w * self.v.s, h * self.v.s)),
                source: sample.source,
                ..Default::default()
            },
        );
    }

    pub fn draw_bg(&self, tex: Option<&Texture2D>, fallback: Color) {
        if let Some(t) = tex {
            self.texture(t, 0.0, 0.0, super::W, super::H);
        } else {
            self.draw_bg_placeholder(fallback);
        }
    }

    /// Плейсхолдер, пока атлас фона качается: градиент, не чёрный экран.
    pub fn draw_bg_placeholder(&self, mid: Color) {
        let lift = |c: Color, d: f32| Color {
            r: (c.r + d).clamp(0.08, 1.0),
            g: (c.g + d).clamp(0.08, 1.0),
            b: (c.b + d).clamp(0.10, 1.0),
            a: 1.0,
        };
        let top = lift(mid, 0.16);
        let bot = lift(mid, -0.04);
        let bands = 12;
        let h = super::H / bands as f32;
        for i in 0..bands {
            let t = i as f32 / (bands - 1).max(1) as f32;
            let col = Color {
                r: top.r + (bot.r - top.r) * t,
                g: top.g + (bot.g - top.g) * t,
                b: top.b + (bot.b - top.b) * t,
                a: 1.0,
            };
            self.rect(0.0, i as f32 * h, super::W, h + 0.5, col);
        }
    }

    pub fn draw_load_bar(&self, done: u32, total: u32, phase: u32) {
        if total == 0 || done >= total { return; }
        let pct = (done as f32 / total as f32).clamp(0.0, 1.0);
        let label = match phase {
            0 => "Загрузка",
            1 => "Фоны сцены",
            _ => "Ресурсы",
        };
        let bar_w = 420.0;
        let x = (super::W - bar_w) * 0.5;
        let y = 640.0;
        self.panel_r(x - 18.0, y - 14.0, bar_w + 36.0, 52.0, 12.0, Color { a: 0.88, ..super::pal::NAVY_DEEP });
        self.panel_r(x, y + 8.0, bar_w, 10.0, 5.0, super::pal::PANEL);
        self.panel_r(x, y + 8.0, (bar_w * pct).max(8.0), 10.0, 5.0, super::pal::GOLD);
        let text = format!("{label} · {}%", (pct * 100.0).round() as u32);
        self.text_c(&text, super::W * 0.5, y - 8.0, 16.0, super::pal::CREAM);
    }

    /// Рисует спрайт с якорем внизу по центру и мягкой тенью-эллипсом. Возвращает (x, y, w, h).
    pub fn draw_sprite_bottom(
        &self,
        tex: &Texture2D,
        cx: f32,
        foot_y: f32,
        h: f32,
        shadow_alpha: f32,
    ) -> (f32, f32, f32, f32) {
        self.draw_sprite_bottom_tint(tex, cx, foot_y, h, shadow_alpha, WHITE)
    }

    pub fn draw_sprite_bottom_tint(
        &self,
        tex: &Texture2D,
        cx: f32,
        foot_y: f32,
        h: f32,
        shadow_alpha: f32,
        tint: Color,
    ) -> (f32, f32, f32, f32) {
        let sample = sample_of(tex);
        let aspect = sample.w / sample.h;
        let w = h * aspect;
        let x = cx - w * 0.5;
        let y = foot_y - h;
        if shadow_alpha > 0.0 {
            self.panel(
                cx - w * 0.34,
                foot_y - 7.0,
                w * 0.68,
                14.0,
                Color { a: shadow_alpha, ..pal::INK },
            );
        }
        self.texture_tint(tex, x, y, w, h, tint);
        (x, y, w, h)
    }

    pub fn draw_icon(&self, tex: Option<&Texture2D>, x: f32, y: f32, sz: f32, fallback_col: Color) {
        if let Some(t) = tex {
            self.texture(t, x, y, sz, sz);
        } else {
            self.circle(x + sz * 0.5, y + sz * 0.5, sz * 0.42, fallback_col);
        }
    }

    /// Рисует текстуру персонажа (или процедурный чиби-фоллбэк, если текстура не загрузилась); якорь — ноги.
    pub fn character(
        &self,
        tex: Option<&Texture2D>,
        cx: f32,
        foot_y: f32,
        h: f32,
    ) -> (f32, f32, f32, f32) {
        if let Some(t) = tex {
            return self.draw_sprite_bottom(t, cx, foot_y, h, 0.28);
        }
        let w = h * 0.55;
        let x = cx - w / 2.0;
        let y = foot_y - h;
        self.panel(
            cx - w * 0.35,
            foot_y - 6.0,
            w * 0.7,
            10.0,
            Color { a: 0.28, ..pal::INK },
        );
        self.panel(cx - w * 0.28, foot_y - h * 0.52, w * 0.56, h * 0.48, pal::BLUE);
        self.circle(cx, y + h * 0.28, h * 0.22, pal::INK);
        self.circle(cx, y + h * 0.30, h * 0.19, pal::SKIN);
        (x, y, w, h)
    }
}


#[cfg(test)]
mod atlas_decode_tests {
    use super::*;

    #[test]
    fn garbage_png_bytes_do_not_panic() {
        assert!(Image::from_file_with_format(b"not a png", Some(ImageFormat::Png)).is_err());
        assert!(Image::from_file_with_format(b"\x89PNG\r\n\x1a\ntruncated", Some(ImageFormat::Png)).is_err());
        assert!(texture_from_png_bytes(b"????", FilterMode::Nearest).is_none());
        assert!(texture_from_image_bytes(b"????", FilterMode::Linear).is_none());
        assert!(texture_from_webp_bytes(b"RIFF????WEBP", FilterMode::Linear).is_none());
    }

    #[test]
    fn tiny_lossless_webp_decodes() {
        // 2×2 lossless WebP, записанный Pillow: красный, зелёный, полупрозрачный синий, прозрачный.
        const WEBP: &[u8] = &[
            82,73,70,70,52,0,0,0,87,69,66,80,86,80,56,76,39,0,0,0,47,1,64,0,16,31,32,16,72,218,31,122,13,1,65,145,255,163,205,191,128,36,161,233,45,55,134,21,116,40,72,219,128,69,251,139,232,127,232,0,
        ];
        assert!(is_webp(WEBP));
        let mut dec = image_webp::WebPDecoder::new(std::io::Cursor::new(WEBP)).expect("webp header");
        assert_eq!(dec.dimensions(), (2, 2));
        assert!(dec.has_alpha());
        let mut buf = vec![0u8; dec.output_buffer_size().unwrap()];
        dec.read_image(&mut buf).expect("decode");
        assert_eq!(&buf[0..4], &[255, 0, 0, 255]);
        assert_eq!(&buf[4..8], &[0, 255, 0, 255]);
    }
}
