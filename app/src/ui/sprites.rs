//! Спрайты, фоны и UI-иконки: грузятся асинхронно из assets/sprites/ (не раздувают wasm).
use super::{pal, Gfx};
use macroquad::prelude::*;
use rdg_core::model::Look;
use rdg_core::rivals;
use std::collections::HashMap;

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
    /// Имя файла без пути (`bld_t1_lemonade`) или id актива (`t1_shoe_shine`) → текстура.
    bld_named: HashMap<String, Texture2D>,
}

/// 64 уникальных спрайта новых покупок (не входят в массивы `bld_t1`…`bld_t8`).
const EXTRA_BUILDING_SPRITES: &[&str] = &[
    "bld_t1_shoe_shine",
    "bld_t1_flower_stall",
    "bld_t1_corn_cart",
    "bld_t1_newspaper",
    "bld_t1_key_copy",
    "bld_t1_bubble_tea",
    "bld_t1_ice_cream",
    "bld_t1_phone_booth",
    "bld_t2_garage",
    "bld_t2_loft",
    "bld_t2_attic",
    "bld_t2_one_room",
    "bld_t2_workshop",
    "bld_t2_garden_house",
    "bld_t2_townhouse",
    "bld_t2_mini_market",
    "bld_t3_barber",
    "bld_t3_gym",
    "bld_t3_pet",
    "bld_t3_bakery",
    "bld_t3_coworking",
    "bld_t3_auto_service",
    "bld_t3_sushi",
    "bld_t3_guest_house",
    "bld_t4_townhouses",
    "bld_t4_warehouse",
    "bld_t4_office_tower",
    "bld_t4_clinic",
    "bld_t4_supermarket",
    "bld_t4_hotel_boutique",
    "bld_t4_cinema",
    "bld_t4_fitness_chain",
    "bld_t5_furniture",
    "bld_t5_textile",
    "bld_t5_dairy",
    "bld_t5_cement",
    "bld_t5_auto_parts",
    "bld_t5_pharma",
    "bld_t5_glass",
    "bld_t5_print",
    "bld_t6_wind",
    "bld_t6_data_center",
    "bld_t6_rail",
    "bld_t6_cold_chain",
    "bld_t6_shipyard",
    "bld_t6_agro_hold",
    "bld_t6_mining",
    "bld_t6_refinery",
    "bld_t7_insure",
    "bld_t7_exchange",
    "bld_t7_media",
    "bld_t7_satellite",
    "bld_t7_highspeed",
    "bld_t7_seaport_hub",
    "bld_t7_hydro",
    "bld_t7_grid",
    "bld_t8_obolia",
    "bld_t8_kassara",
    "bld_t8_nomalia",
    "bld_t8_chekania",
    "bld_t8_aversia",
    "bld_t8_kladria",
    "bld_t8_pfuggia",
    "bld_t8_reversia",
];

async fn try_tex(rel: &str) -> Option<Texture2D> {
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
            t.set_filter(FilterMode::Linear);
            return Some(t);
        }
    }
    None
}

impl Sprites {
    pub async fn load() -> Sprites {
        let mut s = Sprites {
            hero_front: try_tex("placeholders/char_hero_front.png").await,
            hero_back: match try_tex("characters/char_hero_back.png").await {
                Some(t) => Some(t),
                None => try_tex("placeholders/char_hero_back.png").await,
            },
            hero_happy: try_tex("characters/char_hero_happy.png").await,
            hero_rich: try_tex("characters/char_hero_rich.png").await,
            hero_worried: try_tex("characters/char_hero_worried.png").await,
            hero_bankrupt: try_tex("characters/char_hero_bankrupt.png").await,
            arch: [
                match try_tex("characters/char_rival_business.png").await {
                    Some(t) => Some(t),
                    None => try_tex("placeholders/char_archetype_business.png").await,
                },
                match try_tex("characters/char_rival_coder.png").await {
                    Some(t) => Some(t),
                    None => try_tex("placeholders/char_archetype_coder.png").await,
                },
                match try_tex("characters/char_rival_tycoon.png").await {
                    Some(t) => Some(t),
                    None => try_tex("placeholders/char_archetype_tycoon.png").await,
                },
                match try_tex("characters/char_rival_teacher.png").await {
                    Some(t) => Some(t),
                    None => try_tex("placeholders/char_archetype_teacher.png").await,
                },
                match try_tex("characters/char_rival_farmer.png").await {
                    Some(t) => Some(t),
                    None => try_tex("placeholders/char_archetype_farmer.png").await,
                },
            ],
            realtor: try_tex("characters/char_npc_realtor.png").await,
            monty: try_tex("characters/char_npc_monty.png").await,
            bg_title: try_tex("backgrounds/bg_title.png").await,
            bg_meadow: try_tex("backgrounds/bg_board_meadow.png").await,
            bg_street: try_tex("backgrounds/bg_board_street.png").await,
            bg_city: try_tex("backgrounds/bg_board_city.png").await,
            bg_market: try_tex("backgrounds/bg_market.png").await,
            bld_t1: [
                try_tex("buildings/bld_t1_lemonade.png").await,
                try_tex("buildings/bld_t1_coffee_cart.png").await,
                try_tex("buildings/bld_t1_donut_kiosk.png").await,
                try_tex("buildings/bld_t1_scooters.png").await,
            ],
            bld_t2: [
                try_tex("buildings/bld_t2_room.png").await,
                try_tex("buildings/bld_t2_studio.png").await,
                try_tex("buildings/bld_t2_flat.png").await,
                try_tex("buildings/bld_t2_shop.png").await,
            ],
            bld_t3: [
                try_tex("buildings/bld_t3_cafe.png").await,
                try_tex("buildings/bld_t3_carwash.png").await,
                try_tex("buildings/bld_t3_laundry.png").await,
                try_tex("buildings/bld_t3_hostel.png").await,
            ],
            bld_t4: [
                try_tex("buildings/bld_t4_apartments8.png").await,
                try_tex("buildings/bld_t4_office_floor.png").await,
                try_tex("buildings/bld_t4_mall.png").await,
                try_tex("buildings/bld_t4_bakery_chain.png").await,
            ],
            bld_t5: [
                try_tex("buildings/bld_t5_packaging.png").await,
                try_tex("buildings/bld_t5_plastics.png").await,
                try_tex("buildings/bld_t5_food_plant.png").await,
                try_tex("buildings/bld_t5_electronics.png").await,
            ],
            bld_t6: [
                try_tex("buildings/bld_t6_solar.png").await,
                try_tex("buildings/bld_t6_seaport.png").await,
                try_tex("buildings/bld_t6_logistics.png").await,
                try_tex("buildings/bld_t6_petrochem.png").await,
            ],
            bld_t7: [
                try_tex("buildings/bld_t7_bank.png").await,
                try_tex("buildings/bld_t7_telecom.png").await,
                try_tex("buildings/bld_t7_airport.png").await,
                try_tex("buildings/bld_t7_energy.png").await,
            ],
            bld_t8: [
                try_tex("buildings/bld_t8_monetia.png").await,
                try_tex("buildings/bld_t8_groshia.png").await,
                try_tex("buildings/bld_t8_dukatia.png").await,
                try_tex("buildings/bld_t8_taleria.png").await,
            ],
            bld_tiers: [
                try_tex("buildings/bld_t2.png").await,
                try_tex("buildings/bld_t3.png").await,
                try_tex("buildings/bld_t4.png").await,
                try_tex("buildings/bld_t5.png").await,
                try_tex("buildings/bld_t6.png").await,
                try_tex("buildings/bld_t7.png").await,
                try_tex("buildings/bld_t8.png").await,
            ],
            ic_coin: try_tex("ui/ui_icon_coin.png").await,
            ic_flow: try_tex("ui/ui_icon_flow.png").await,
            ic_expense: try_tex("ui/ui_icon_expense.png").await,
            ic_calendar: try_tex("ui/ui_icon_calendar.png").await,
            ic_market: try_tex("ui/ui_icon_market.png").await,
            ic_portfolio: try_tex("ui/ui_icon_portfolio.png").await,
            ic_events: try_tex("ui/ui_icon_events.png").await,
            ic_trophy: try_tex("ui/ui_icon_trophy.png").await,
            ic_wheel: try_tex("ui/ui_icon_wheel.png").await,
            ic_bank: try_tex("ui/ui_icon_bank.png").await,
            badge_flagship: try_tex("ui/ui_badge_flagship.png").await,
            trap_car: try_tex("ui/ui_trap_car.png").await,
            trap_vacation: try_tex("ui/ui_trap_vacation.png").await,
            bld_named: HashMap::new(),
        };
        s.index_buildings();
        for name in EXTRA_BUILDING_SPRITES {
            if let Some(tex) = try_tex(&format!("buildings/{name}.png")).await {
                s.bld_named.insert((*name).to_string(), tex.clone());
                if let Some(id) = name.strip_prefix("bld_") {
                    s.bld_named.insert(id.to_string(), tex);
                }
            }
        }
        s
    }

    fn index_buildings(&mut self) {
        let named: [(&str, Option<&Texture2D>); 39] = [
            ("bld_t1_lemonade", self.bld_t1[0].as_ref()),
            ("bld_t1_coffee_cart", self.bld_t1[1].as_ref()),
            ("bld_t1_donut_kiosk", self.bld_t1[2].as_ref()),
            ("bld_t1_scooters", self.bld_t1[3].as_ref()),
            ("bld_t2_room", self.bld_t2[0].as_ref()),
            ("bld_t2_studio", self.bld_t2[1].as_ref()),
            ("bld_t2_flat", self.bld_t2[2].as_ref()),
            ("bld_t2_shop", self.bld_t2[3].as_ref()),
            ("bld_t3_cafe", self.bld_t3[0].as_ref()),
            ("bld_t3_carwash", self.bld_t3[1].as_ref()),
            ("bld_t3_laundry", self.bld_t3[2].as_ref()),
            ("bld_t3_hostel", self.bld_t3[3].as_ref()),
            ("bld_t4_apartments8", self.bld_t4[0].as_ref()),
            ("bld_t4_office_floor", self.bld_t4[1].as_ref()),
            ("bld_t4_mall", self.bld_t4[2].as_ref()),
            ("bld_t4_bakery_chain", self.bld_t4[3].as_ref()),
            ("bld_t5_packaging", self.bld_t5[0].as_ref()),
            ("bld_t5_plastics", self.bld_t5[1].as_ref()),
            ("bld_t5_food_plant", self.bld_t5[2].as_ref()),
            ("bld_t5_electronics", self.bld_t5[3].as_ref()),
            ("bld_t6_solar", self.bld_t6[0].as_ref()),
            ("bld_t6_seaport", self.bld_t6[1].as_ref()),
            ("bld_t6_logistics", self.bld_t6[2].as_ref()),
            ("bld_t6_petrochem", self.bld_t6[3].as_ref()),
            ("bld_t7_bank", self.bld_t7[0].as_ref()),
            ("bld_t7_telecom", self.bld_t7[1].as_ref()),
            ("bld_t7_airport", self.bld_t7[2].as_ref()),
            ("bld_t7_energy", self.bld_t7[3].as_ref()),
            ("bld_t8_monetia", self.bld_t8[0].as_ref()),
            ("bld_t8_groshia", self.bld_t8[1].as_ref()),
            ("bld_t8_dukatia", self.bld_t8[2].as_ref()),
            ("bld_t8_taleria", self.bld_t8[3].as_ref()),
            ("bld_t2", self.bld_tiers[0].as_ref()),
            ("bld_t3", self.bld_tiers[1].as_ref()),
            ("bld_t4", self.bld_tiers[2].as_ref()),
            ("bld_t5", self.bld_tiers[3].as_ref()),
            ("bld_t6", self.bld_tiers[4].as_ref()),
            ("bld_t7", self.bld_tiers[5].as_ref()),
            ("bld_t8", self.bld_tiers[6].as_ref()),
        ];
        for (key, tex) in named {
            if let Some(tex) = tex {
                self.bld_named.insert(key.to_string(), tex.clone());
            }
        }
        // исходные id активов совпадают со стемом спрайта
        let aliases: [(&str, &str); 32] = [
            ("t1_lemonade", "bld_t1_lemonade"),
            ("t1_coffee_cart", "bld_t1_coffee_cart"),
            ("t1_donut_kiosk", "bld_t1_donut_kiosk"),
            ("t1_scooters", "bld_t1_scooters"),
            ("t2_room", "bld_t2_room"),
            ("t2_studio", "bld_t2_studio"),
            ("t2_flat", "bld_t2_flat"),
            ("t2_shop", "bld_t2_shop"),
            ("t3_cafe", "bld_t3_cafe"),
            ("t3_carwash", "bld_t3_carwash"),
            ("t3_laundry", "bld_t3_laundry"),
            ("t3_hostel", "bld_t3_hostel"),
            ("t4_apartments8", "bld_t4_apartments8"),
            ("t4_office_floor", "bld_t4_office_floor"),
            ("t4_mall", "bld_t4_mall"),
            ("t4_bakery_chain", "bld_t4_bakery_chain"),
            ("t5_packaging", "bld_t5_packaging"),
            ("t5_plastics", "bld_t5_plastics"),
            ("t5_food_plant", "bld_t5_food_plant"),
            ("t5_electronics", "bld_t5_electronics"),
            ("t6_solar", "bld_t6_solar"),
            ("t6_seaport", "bld_t6_seaport"),
            ("t6_logistics", "bld_t6_logistics"),
            ("t6_petrochem", "bld_t6_petrochem"),
            ("t7_bank", "bld_t7_bank"),
            ("t7_telecom", "bld_t7_telecom"),
            ("t7_airport", "bld_t7_airport"),
            ("t7_energy", "bld_t7_energy"),
            ("t8_monetia", "bld_t8_monetia"),
            ("t8_groshia", "bld_t8_groshia"),
            ("t8_dukatia", "bld_t8_dukatia"),
            ("t8_taleria", "bld_t8_taleria"),
        ];
        for (id, sprite) in aliases {
            if let Some(tex) = self.bld_named.get(sprite).cloned() {
                self.bld_named.insert(id.to_string(), tex);
            }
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
        let i = rivals::ARCHETYPES
            .iter()
            .position(|&n| n == name)
            .unwrap_or(0);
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
        draw_texture_ex(
            tex,
            self.tx(x),
            self.ty(y),
            tint,
            DrawTextureParams {
                dest_size: Some(vec2(w * self.v.s, h * self.v.s)),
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
        let aspect = if tex.height() > 0.0 {
            tex.width() / tex.height()
        } else {
            1.0
        };
        let w = h * aspect;
        let x = cx - w * 0.5;
        let y = foot_y - h;
        if shadow_alpha > 0.0 {
            self.panel(
                cx - w * 0.34,
                foot_y - 7.0,
                w * 0.68,
                14.0,
                Color {
                    a: shadow_alpha,
                    ..pal::INK
                },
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
            Color {
                a: 0.28,
                ..pal::INK
            },
        );
        self.panel(
            cx - w * 0.28,
            foot_y - h * 0.52,
            w * 0.56,
            h * 0.48,
            pal::BLUE,
        );
        self.circle(cx, y + h * 0.28, h * 0.22, pal::INK);
        self.circle(cx, y + h * 0.30, h * 0.19, pal::SKIN);
        (x, y, w, h)
    }
}
