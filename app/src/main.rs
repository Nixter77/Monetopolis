//! «Монетополис» — играбельный прототип. Точка входа macroquad; вся экономика — в rdg_core (src/lib.rs).
mod ui;

use macroquad::prelude::*;
use ui::{
    app::App, audio::Audio, font_warm_key, sprites::Sprites, storage, warmup_font, Gfx, View,
    FONT_WARM_SIZES,
};

const FONT: &[u8] = include_bytes!("../../assets/fonts/font_main_bold.ttf");

fn window_conf() -> Conf {
    Conf {
        window_title: "Монетополис".to_owned(),
        window_width: 1280,
        window_height: 720,
        high_dpi: true,
        ..Default::default()
    }
}

fn draw_splash(font: &Font, v: View) {
    clear_background(ui::pal::BG);
    let g_load = Gfx {
        v,
        font: font.clone(),
        mouse: Vec2::ZERO,
        clicked: false,
        shake: Vec2::ZERO,
        colorblind: false,
    };
    g_load.text_c("МОНЕТОПОЛИС", ui::W / 2.0, 310.0, 40.0, ui::pal::GOLD);
    g_load.text_c("Загрузка ресурсов…", ui::W / 2.0, 370.0, 20.0, ui::pal::CREAM);
}

#[macroquad::main(window_conf)]
async fn main() {
    let font = load_ttf_font_from_bytes(FONT).expect("шрифт");
    let v0 = View::current();
    // Полный набор глифов и кеглей до первого next_frame — иначе на Chromium DPR 2
    // атлас шрифта растёт посреди кадра и miniquad биндит уже удалённую текстуру.
    warmup_font(&font, v0, FONT_WARM_SIZES);
    let mut last_warm = font_warm_key(v0);

    let mut audio = Audio::blank();
    audio.start_critical();
    let mut sprites = Sprites::blank();
    sprites.start_boot();

    // Держим заставку на экране, пока критический звук и boot-атласы качаются (без чёрных кадров).
    loop {
        audio.poll();
        sprites.poll();
        draw_splash(&font, View::current());
        next_frame().await;
        if audio.critical_ready() && sprites.boot_ready() {
            break;
        }
    }

    let data = rdg_core::GameData::load_embedded().expect("data/*.json");
    storage::notify_ready();
    audio.start_rest();

    let mut app = App::new(data, audio, sprites);
    let mut g = Gfx {
        v: View::current(),
        font,
        mouse: Vec2::ZERO,
        clicked: false,
        shake: Vec2::ZERO,
        colorblind: app.settings.colorblind,
    };
    loop {
        g.v = View::current();
        let warm = font_warm_key(g.v);
        if warm != last_warm {
            warmup_font(&g.font, g.v, FONT_WARM_SIZES);
            last_warm = warm;
        }
        if app.screen != ui::app::Screen::Title {
            app.sprites.request_scene_backgrounds();
        }
        app.sprites.poll();
        app.audio.poll();
        g.mouse = g.v.mouse();
        g.clicked = is_mouse_button_pressed(MouseButton::Left);
        g.colorblind = app.settings.colorblind;
        app.frame(&mut g);
        next_frame().await;
    }
}
