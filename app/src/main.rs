//! «Монетополис» — играбельный прототип. Точка входа macroquad; вся экономика — в rdg_core (src/lib.rs).
mod ui;

use macroquad::prelude::*;
use ui::{app::App, audio::Audio, sprites::Sprites, storage, Gfx, View};

const FONT: &[u8] = include_bytes!("../../assets/fonts/font_main_bold.ttf");

fn window_conf() -> Conf {
    Conf { window_title: "Монетополис".to_owned(), window_width: 1280, window_height: 720, high_dpi: true, ..Default::default() }
}

/// Кегли из прежнего списка, кроме 40 и 20 (их меряет заставка). По два за кадр в цикле `main`.
const FONT_WARM_REST: &[u16] = &[
    10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 21, 22, 23, 24, 26, 27, 28, 30, 32, 34, 42, 72, 74,
];

fn warmup_font(font: &Font, v: View, sizes: &[u16]) {
    let sample = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя0123456789.,+-−×$%/:·•—…«»()";
    for &sz in sizes {
        let fs = ((sz as f32) * v.s).round().max(1.0) as u16;
        let _ = measure_text(sample, Some(font), fs, 1.0);
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let font = load_ttf_font_from_bytes(FONT).expect("шрифт");
    let v0 = View::current();
    // Первый кадр — только кегли заставки. Остальное не раздувает атлас до next_frame.
    warmup_font(&font, v0, &[40, 20]);
    // заставка «загрузка», пока грузятся звуки и спрайты
    clear_background(ui::pal::BG);
    let g_load = Gfx { v: v0, font: font.clone(), mouse: Vec2::ZERO, clicked: false, shake: Vec2::ZERO, colorblind: false };
    g_load.text_c("МОНЕТОПОЛИС", ui::W / 2.0, 310.0, 40.0, ui::pal::GOLD);
    g_load.text_c("Загрузка ресурсов…", ui::W / 2.0, 370.0, 20.0, ui::pal::CREAM);
    // До первого кадра — только клик UI. Остальные 9 WAV догружает цикл, по одному.
    let audio = Audio::load_critical().await;
    next_frame().await;

    let data = rdg_core::GameData::load_embedded().expect("data/*.json");
    // Титул: фон титула, UI, герой. Здания и фоны доски — после ухода с титула.
    let sprites = Sprites::load_boot().await;
    storage::notify_ready();

    let mut app = App::new(data, audio, sprites);
    let mut g = Gfx { v: View::current(), font, mouse: Vec2::ZERO, clicked: false, shake: Vec2::ZERO, colorblind: app.settings.colorblind };
    // Индекс прогрева — локальные переменные цикла, не поле App. Letterbox считает View::current.
    let mut font_warm_i = 0usize;
    let mut sfx_rest_done = false;
    loop {
        g.v = View::current();
        if app.screen != ui::app::Screen::Title {
            app.sprites.ensure_scene_backgrounds().await;
        }
        app.sprites.pump().await;
        if font_warm_i < FONT_WARM_REST.len() {
            let end = (font_warm_i + 2).min(FONT_WARM_REST.len());
            warmup_font(&g.font, g.v, &FONT_WARM_REST[font_warm_i..end]);
            font_warm_i = end;
        }
        g.mouse = g.v.mouse();
        g.clicked = is_mouse_button_pressed(MouseButton::Left);
        g.colorblind = app.settings.colorblind;
        app.frame(&mut g);
        next_frame().await;
        if !sfx_rest_done {
            sfx_rest_done = app.audio.load_rest().await;
        }
    }
}
