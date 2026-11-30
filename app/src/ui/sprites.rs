//! Спрайты, фоны и UI-иконки: грузятся асинхронно из assets/ (не раздувают wasm).
//! Если рядом есть атлас (`dist/assets/atlases` или `assets/atlases`) — одна текстура
//! на группу и UV кадра. Иначе прежние отдельные PNG.
//! `app.rs` по-прежнему получает `&Texture2D` по id: у кадра атласа свой ключ-текстура 1×1,
//! а рисунок берётся из атласа в `Gfx::texture_tint` (сигнатуру `building_of` не меняем).
use super::{pal, Gfx};
use macroquad::prelude::*;
use rdg_core::model::Look;
use rdg_core::rivals;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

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
    /// Синхронная очередь для `open_market`. Читает `pump` после патча координатора.
    #[allow(dead_code)]
    queue: Vec<u8>,
}

struct UvSprite {
    atlas: Texture2D,
    src: Rect,
    w: f32,
    h: f32,
}

fn uv_map() -> &'static Mutex<HashMap<macroquad::miniquad::TextureId, UvSprite>> {
    static UV: OnceLock<Mutex<HashMap<macroquad::miniquad::TextureId, UvSprite>>> = OnceLock::new();
    UV.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Ключ кадра для `app.rs`: отдельный Texture2D, пиксели остаются в атласе.
fn adopt_uv(atlas: &Texture2D, src: Rect, w: f32, h: f32) -> Texture2D {
    let proxy = Texture2D::from_rgba8(1, 1, &[0, 0, 0, 0]);
    let id = proxy.raw_miniquad_id();
    if let Ok(mut map) = uv_map().lock() {
        map.insert(id, UvSprite { atlas: atlas.clone(), src, w, h });
    }
    proxy
}

struct Sample {
    tex: Texture2D,
    source: Option<Rect>,
    w: f32,
    h: f32,
}

fn sample_of(tex: &Texture2D) -> Sample {
    if let Ok(map) = uv_map().lock() {
        if let Some(s) = map.get(&tex.raw_miniquad_id()) {
            return Sample { tex: s.atlas.clone(), source: Some(s.src), w: s.w, h: s.h };
        }
    }
    Sample { tex: tex.clone(), source: None, w: tex.width().max(1.0), h: tex.height().max(1.0) }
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

fn filter_of(name: &str) -> FilterMode {
    if name == "linear" { FilterMode::Linear } else { FilterMode::Nearest }
}

/// PNG, не WebP: image 0.24 внутри macroquad 0.4 не декодирует WebP и паникует в `from_file`.
async fn load_atlas_texture(stem: &str) -> Option<(Texture2D, AtlasFile)> {
    let mut text = None;
    let mut dir = String::new();
    for cand in atlas_json_candidates(stem) {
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
    let image_path = if dir.is_empty() { doc.meta.image.clone() } else { format!("{dir}/{}", doc.meta.image) };
    let bytes = read_bytes(&image_path).await?;
    let tex = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
    tex.set_filter(filter_of(&doc.meta.filter));
    let _ = doc.meta.size;
    Some((tex, doc))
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
    fn blank() -> Sprites {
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
        }
    }

    /// Титул: фон титула, UI, герой и портреты (мелкие). Здания и фоны доски — не здесь.
    pub async fn load_boot() -> Sprites {
        let mut s = Sprites::blank();
        s.load_boot_parts().await;
        s
    }

    /// Как раньше для `main.rs`: boot + фоны доски/рынка + все тиры зданий.
    pub async fn load() -> Sprites {
        let mut s = Sprites::load_boot().await;
        s.ensure_scene_backgrounds().await;
        for tier in 1..=8 {
            s.load_tier(tier).await;
        }
        s
    }

    /// Текущий тир рынка и соседи (если есть). Повторный вызов ничего не качает.
    /// Пока `main.rs` зовёт `load()`, метод не используется — это API для координатора.
    #[allow(dead_code)]
    pub async fn ensure_tier(&mut self, tier: u8) {
        if !(1..=8).contains(&tier) {
            return;
        }
        self.load_tier(tier).await;
        if tier > 1 {
            self.load_tier(tier - 1).await;
        }
        if tier < 8 {
            self.load_tier(tier + 1).await;
        }
    }

    /// Синхронная заявка из `open_market` / вкладок тира. Качает `pump` в главном цикле.
    #[allow(dead_code)]
    pub fn queue_tier(&mut self, tier: u8) {
        if !(1..=8).contains(&tier) {
            return;
        }
        if !self.tiers_ready[tier as usize] && !self.queue.contains(&tier) {
            self.queue.push(tier);
        }
    }

    #[allow(dead_code)]
    pub async fn pump(&mut self) {
        let queued = std::mem::take(&mut self.queue);
        for tier in queued {
            self.ensure_tier(tier).await;
        }
    }

    /// Луг / улица / город и фон рынка. Linear, не на критическом пути титула.
    pub async fn ensure_scene_backgrounds(&mut self) {
        if self.scene_bgs {
            return;
        }
        if !self.try_install_atlas("bg_board_meadow").await {
            self.bg_meadow = try_tex("backgrounds/bg_board_meadow.png", FilterMode::Linear).await;
        }
        if !self.try_install_atlas("bg_board_street").await {
            self.bg_street = try_tex("backgrounds/bg_board_street.png", FilterMode::Linear).await;
        }
        if !self.try_install_atlas("bg_board_city").await {
            self.bg_city = try_tex("backgrounds/bg_board_city.png", FilterMode::Linear).await;
        }
        if !self.try_install_atlas("bg_market").await {
            self.bg_market = try_tex("backgrounds/bg_market.png", FilterMode::Linear).await;
        }
        self.scene_bgs = true;
    }

    async fn load_boot_parts(&mut self) {
        if !self.try_install_atlas("boot_ui").await {
            self.load_ui_loose().await;
        }
        if !self.try_install_atlas("boot_characters").await {
            self.load_characters_loose().await;
        }
        if !self.try_install_atlas("bg_title").await {
            self.bg_title = try_tex("backgrounds/bg_title.png", FilterMode::Linear).await;
        }
    }

    async fn load_tier(&mut self, tier: u8) {
        if !(1..=8).contains(&tier) || self.tiers_ready[tier as usize] {
            return;
        }
        let stem = format!("buildings_t{tier}");
        let _ = self.try_install_atlas(&stem).await;
        self.load_tier_loose(tier).await;
        self.tiers_ready[tier as usize] = true;
    }

    async fn try_install_atlas(&mut self, stem: &str) -> bool {
        let Some((tex, doc)) = load_atlas_texture(stem).await else {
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

    async fn load_tier_loose(&mut self, tier: u8) {
        for name in tier_sprite_names(tier) {
            if self.bld_named.contains_key(*name) {
                continue;
            }
            if let Some(tex) = try_tex(&format!("buildings/{name}.png"), FilterMode::Nearest).await {
                self.insert_building(name, tex);
            }
        }
        self.fill_building_slots();
    }

    async fn load_ui_loose(&mut self) {
        self.ic_coin = try_tex("ui/ui_icon_coin.png", FilterMode::Linear).await;
        self.ic_flow = try_tex("ui/ui_icon_flow.png", FilterMode::Linear).await;
        self.ic_expense = try_tex("ui/ui_icon_expense.png", FilterMode::Linear).await;
        self.ic_calendar = try_tex("ui/ui_icon_calendar.png", FilterMode::Linear).await;
        self.ic_market = try_tex("ui/ui_icon_market.png", FilterMode::Linear).await;
        self.ic_portfolio = try_tex("ui/ui_icon_portfolio.png", FilterMode::Linear).await;
        self.ic_events = try_tex("ui/ui_icon_events.png", FilterMode::Linear).await;
        self.ic_trophy = try_tex("ui/ui_icon_trophy.png", FilterMode::Linear).await;
        self.ic_wheel = try_tex("ui/ui_icon_wheel.png", FilterMode::Linear).await;
        self.ic_bank = try_tex("ui/ui_icon_bank.png", FilterMode::Linear).await;
        self.badge_flagship = try_tex("ui/ui_badge_flagship.png", FilterMode::Linear).await;
        self.trap_car = try_tex("ui/ui_trap_car.png", FilterMode::Linear).await;
        self.trap_vacation = try_tex("ui/ui_trap_vacation.png", FilterMode::Linear).await;
    }

    async fn load_characters_loose(&mut self) {
        self.hero_front = try_tex("placeholders/char_hero_front.png", FilterMode::Linear).await;
        self.hero_back = match try_tex("characters/char_hero_back.png", FilterMode::Linear).await {
            Some(t) => Some(t),
            None => try_tex("placeholders/char_hero_back.png", FilterMode::Linear).await,
        };
        self.hero_happy = try_tex("characters/char_hero_happy.png", FilterMode::Linear).await;
        self.hero_rich = try_tex("characters/char_hero_rich.png", FilterMode::Linear).await;
        self.hero_worried = try_tex("characters/char_hero_worried.png", FilterMode::Linear).await;
        self.hero_bankrupt = try_tex("characters/char_hero_bankrupt.png", FilterMode::Linear).await;
        self.arch = [
            match try_tex("characters/char_rival_business.png", FilterMode::Linear).await {
                Some(t) => Some(t),
                None => try_tex("placeholders/char_archetype_business.png", FilterMode::Linear).await,
            },
            match try_tex("characters/char_rival_coder.png", FilterMode::Linear).await {
                Some(t) => Some(t),
                None => try_tex("placeholders/char_archetype_coder.png", FilterMode::Linear).await,
            },
            match try_tex("characters/char_rival_tycoon.png", FilterMode::Linear).await {
                Some(t) => Some(t),
                None => try_tex("placeholders/char_archetype_tycoon.png", FilterMode::Linear).await,
            },
            match try_tex("characters/char_rival_teacher.png", FilterMode::Linear).await {
                Some(t) => Some(t),
                None => try_tex("placeholders/char_archetype_teacher.png", FilterMode::Linear).await,
            },
            match try_tex("characters/char_rival_farmer.png", FilterMode::Linear).await {
                Some(t) => Some(t),
                None => try_tex("placeholders/char_archetype_farmer.png", FilterMode::Linear).await,
            },
        ];
        self.realtor = try_tex("characters/char_npc_realtor.png", FilterMode::Linear).await;
        self.monty = try_tex("characters/char_npc_monty.png", FilterMode::Linear).await;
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
            self.rect(0.0, 0.0, super::W, super::H, fallback);
        }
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
