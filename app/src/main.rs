//! «Монетополис» — играбельный прототип. Точка входа macroquad; вся экономика — в rdg_core (src/lib.rs).
mod ui;

use macroquad::prelude::*;
use ui::{app::App, audio::Audio, sprites::Sprites, storage, Gfx, View};

const FONT: &[u8] = include_bytes!("../../assets/fonts/font_main_bold.ttf");

fn window_conf() -> Conf {
    Conf { window_title: "Монетополис".to_owned(), window_width: 1280, window_height: 720, high_dpi: true, ..Default::default() }
}

fn warmup_font(font: &Font, v: View) {
    let sample = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя0123456789.,+-−×$%/:·•—…«»()";
    for sz in [10u16, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 26, 27, 28, 30, 32, 34, 40, 42, 72, 74] {
        let fs = ((sz as f32) * v.s).round().max(1.0) as u16;
        let _ = measure_text(sample, Some(font), fs, 1.0);
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let font = load_ttf_font_from_bytes(FONT).expect("шрифт");
    let v0 = View::current();
    warmup_font(&font, v0);
    // заставка «загрузка», пока грузятся звуки и спрайты
    clear_background(ui::pal::BG);
    let g_load = Gfx { v: v0, font: font.clone(), mouse: Vec2::ZERO, clicked: false, shake: Vec2::ZERO, colorblind: false };
    g_load.text_c("МОНЕТОПОЛИС", ui::W / 2.0, 310.0, 40.0, ui::pal::GOLD);
    g_load.text_c("Загрузка ресурсов…", ui::W / 2.0, 370.0, 20.0, ui::pal::CREAM);
    next_frame().await;

    let data = rdg_core::GameData::load_embedded().expect("data/*.json");
    let audio = Audio::load().await;
    let sprites = Sprites::load().await;
    storage::notify_ready();

    let mut app = App::new(data, audio, sprites);
    let mut g = Gfx { v: View::current(), font, mouse: Vec2::ZERO, clicked: false, shake: Vec2::ZERO, colorblind: app.settings.colorblind };
    loop {
        g.v = View::current();
        g.mouse = g.v.mouse();
        g.clicked = is_mouse_button_pressed(MouseButton::Left);
        g.colorblind = app.settings.colorblind;
        app.frame(&mut g);
        next_frame().await;
    }
}
