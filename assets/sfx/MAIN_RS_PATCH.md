# Патч `app/src/main.rs` (координатор)

Поток 7 файл `main.rs` не коммитит. Вставить только загрузку звука. Спрайты, шрифт, экономику, `REPLAY_FNV` не трогать.

`app.audio` уже `pub` (`app/src/ui/app.rs`). Отдельный патч `app.rs` не нужен.

Пока этой правки нет, бинарь зовёт `Audio::load()` — это по-прежнему все 10 WAV. Игра не немеет.

## Контракт

- `Audio::load_critical()` — только `sfx_ui_click.wav` (2248 байт, `wc -c`).
- `Audio::load_rest(&mut self) -> bool` — **один** ещё не загруженный файл за `await`. Уже загруженный клик пропускается. `true` значит «больше нечего»; следующий вызов ничего не читает.
- Не вызывать `load_rest` в цикле до входа в игровой кадр: это снова заблокирует титул девятью декодами.
- Декод жест не требует. Жест нужен только чтобы Safari снял `suspended` с `AudioContext` (`SAFARI_UNLOCK.md`). `load_rest` стартовать сразу после первого кадра титула, не ждать клик.

На wasm `macroquad::audio::load_sound` сам крутит `next_frame`, пока `decodeAudioData` не положит буфер. Один короткий WAV — обычно один такой кадр. Пачка из девяти до `app.frame` титул не рисует и съедает клики.

## Сейчас (`app/src/main.rs`, строки 21–47)

```rust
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
```

Узкое место: `let audio = Audio::load().await;` на строке 34 — все 10 декодов (271652 байт) до титула.

## Замена этого блока

`load_critical` — после отрисовки заставки в буфер и до первого `next_frame`, который отдаём сами. На wasm `load_sound` может показать эту заставку изнутри декода клика; остальные девять файлов в этот момент не читаются.

```rust
#[macroquad::main(window_conf)]
async fn main() {
    let font = load_ttf_font_from_bytes(FONT).expect("шрифт");
    let v0 = View::current();
    warmup_font(&font, v0);
    // заставка. Звук до первого кадра — только клик UI, не все 10 WAV.
    clear_background(ui::pal::BG);
    let g_load = Gfx { v: v0, font: font.clone(), mouse: Vec2::ZERO, clicked: false, shake: Vec2::ZERO, colorblind: false };
    g_load.text_c("МОНЕТОПОЛИС", ui::W / 2.0, 310.0, 40.0, ui::pal::GOLD);
    g_load.text_c("Загрузка ресурсов…", ui::W / 2.0, 370.0, 20.0, ui::pal::CREAM);
    let audio = Audio::load_critical().await;
    next_frame().await;

    let data = rdg_core::GameData::load_embedded().expect("data/*.json");
    let sprites = Sprites::load().await;
    storage::notify_ready();

    let mut app = App::new(data, audio, sprites);
    let mut g = Gfx { v: View::current(), font, mouse: Vec2::ZERO, clicked: false, shake: Vec2::ZERO, colorblind: app.settings.colorblind };
    let mut sfx_rest_done = false;
    loop {
        g.v = View::current();
        g.mouse = g.v.mouse();
        g.clicked = is_mouse_button_pressed(MouseButton::Left);
        g.colorblind = app.settings.colorblind;
        app.frame(&mut g);
        next_frame().await;
        // Первый кадр титула уже на экране. Дальше — один файл за итерацию.
        if !sfx_rest_done {
            sfx_rest_done = app.audio.load_rest().await;
        }
    }
}
```

`Sprites::load().await` по-прежнему стоит до цикла. Это не звук; перенос спрайтов — заявка потока 2, не этого патча.

## Чего не делать

- Не заменять `load_critical` + покадровый `load_rest` на один `Audio::load().await` перед циклом.
- Не ждать девять `load_rest` до `App::new`: титул снова встанет на декодах.
- Не добавлять вторую HTML-кнопку ради звука. Клик «Нажмите, чтобы начать» уже есть на титуле.
