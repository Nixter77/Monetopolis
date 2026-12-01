//! UI-слой (только macroquad). Всё рисуется в логических координатах 1280×720 и масштабируется
//! под окно с сохранением 16:9 (letterbox). GDD §4: база 640×360 ×2 = 1280×720.
pub mod app;
pub mod audio;
pub mod batch;
pub mod fx;
pub mod sprites;
pub mod storage;

use macroquad::prelude::*;

pub const W: f32 = 1280.0;
pub const H: f32 = 720.0;

/// Палитра из STYLE_GUIDE / GDD §7.2 + режим для дальтоников (GDD §5.1).
#[allow(dead_code)]
pub mod pal {
    use macroquad::prelude::Color;
    const fn hex(h: u32) -> Color { Color::new(((h >> 16) & 255) as f32 / 255.0, ((h >> 8) & 255) as f32 / 255.0, (h & 255) as f32 / 255.0, 1.0) }
    pub const INK: Color = hex(0x2B2D42);
    pub const PANEL: Color = hex(0x3D405B);
    pub const NAVY_DEEP: Color = hex(0x172236);
    pub const NAVY_HUD: Color = hex(0x1E2B44);
    pub const CREAM: Color = hex(0xF4F1DE);
    pub const PAPER: Color = hex(0xFFFDF5);
    pub const PAPER_WARM: Color = hex(0xFDF6E3);
    pub const PAPER_SHADE: Color = hex(0xEFE3C8);
    pub const WHITE: Color = hex(0xFFFFFF);
    pub const MUTED: Color = hex(0x8D99AE);
    pub const CONCRETE: Color = hex(0xC9CED6);
    pub const GOLD: Color = hex(0xF2C14E);
    pub const GOLD_DARK: Color = hex(0xD4941E);
    pub const BILLS: Color = hex(0x81B29A);
    pub const BLUE: Color = hex(0x3A86FF);
    pub const BLUE_DARK: Color = hex(0x22577A);
    pub const SKIN: Color = hex(0xF2CC8F);
    pub const BRICK: Color = hex(0xE07A5F);
    pub const PURPLE: Color = hex(0x8338EC);
    pub const GAIN: Color = hex(0x2DC653);
    pub const GAIN_DARK: Color = hex(0x1A8F3A);
    pub const GAIN_GLOW: Color = hex(0xB7F7C8);
    pub const LOSS: Color = hex(0xE63946);
    pub const LOSS_DARK: Color = hex(0xA4161A);
    pub const LOSS_GLOW: Color = hex(0xFFB3B8);
    pub const CB_GAIN_GLOW: Color = hex(0xB3D4FF);
    pub const CB_LOSS_GLOW: Color = hex(0xFFD1C4);
    pub const BG: Color = hex(0x121826);
    pub const RIM_LIGHT: Color = Color::new(1.0, 1.0, 1.0, 0.22);
    pub const RIM_DARK: Color = Color::new(0.08, 0.10, 0.18, 0.24);
    pub fn tier(t: u8) -> Color { match t { 1 | 2 => CONCRETE, 3 | 4 => BILLS, 5 | 6 => BLUE, 7 => GOLD, _ => PURPLE } }
    pub fn signed(x: f64) -> Color { if x > 0.0 { GAIN } else if x < 0.0 { LOSS } else { MUTED } }
    pub fn gain_c(cb: bool) -> Color { if cb { BLUE } else { GAIN } }
    pub fn loss_c(cb: bool) -> Color { if cb { BRICK } else { LOSS } }
    pub fn gain_glow_c(cb: bool) -> Color { if cb { CB_GAIN_GLOW } else { GAIN_GLOW } }
    pub fn loss_glow_c(cb: bool) -> Color { if cb { CB_LOSS_GLOW } else { LOSS_GLOW } }
    pub fn signed_c(x: f64, cb: bool) -> Color { if x > 0.0 { gain_c(cb) } else if x < 0.0 { loss_c(cb) } else { MUTED } }
}

/// Преобразование логических координат в экранные.
#[derive(Clone, Copy)]
pub struct View { pub s: f32, pub ox: f32, pub oy: f32, pub dpi: f32 }

impl View {
    pub fn current() -> View {
        let (sw, sh) = (screen_width(), screen_height());
        let s = (sw / W).min(sh / H).max(0.0001);
        View { s, ox: (sw - W * s) * 0.5, oy: (sh - H * s) * 0.5, dpi: screen_dpi_scale() }
    }
    pub fn mouse(&self) -> Vec2 { let (x, y) = mouse_position(); vec2((x - self.ox) / self.s, (y - self.oy) / self.s) }
}

/// Обрезает строку не более чем до `max_chars` символов без аллокаций в куче.
pub fn truncate_str(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

pub struct Gfx {
    pub v: View,
    pub font: Font,
    pub mouse: Vec2,
    pub clicked: bool,
    pub shake: Vec2,
    pub colorblind: bool,
}

impl Gfx {
    fn tx(&self, x: f32) -> f32 { self.v.ox + (x + self.shake.x) * self.v.s }
    fn ty(&self, y: f32) -> f32 { self.v.oy + (y + self.shake.y) * self.v.s }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color) { draw_rectangle(self.tx(x), self.ty(y), w * self.v.s, h * self.v.s, c); }
    pub fn rect_line(&self, x: f32, y: f32, w: f32, h: f32, th: f32, c: Color) { draw_rectangle_lines(self.tx(x), self.ty(y), w * self.v.s, h * self.v.s, th * self.v.s, c); }
    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, th: f32, c: Color) { draw_line(self.tx(x1), self.ty(y1), self.tx(x2), self.ty(y2), th * self.v.s, c); }
    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color) { draw_circle(self.tx(x), self.ty(y), r * self.v.s, c); }
    pub fn tri(&self, a: Vec2, b: Vec2, c: Vec2, col: Color) { draw_triangle(vec2(self.tx(a.x), self.ty(a.y)), vec2(self.tx(b.x), self.ty(b.y)), vec2(self.tx(c.x), self.ty(c.y)), col); }

    /// Векторная стрелка вверх/вниз (в шрифте нет треугольных глифов).
    pub fn draw_arrow_v(&self, x: f32, y: f32, up: bool, c: Color) {
        if up { self.tri(vec2(x, y + 10.0), vec2(x + 11.0, y + 10.0), vec2(x + 5.5, y), c); }
        else { self.tri(vec2(x, y), vec2(x + 11.0, y), vec2(x + 5.5, y + 10.0), c); }
    }

    /// Векторный замок (эмодзи замка нет в подмножестве шрифта).
    pub fn draw_lock(&self, x: f32, y: f32, s: f32, c: Color) {
        self.rect_line(x + s * 0.22, y, s * 0.56, s * 0.48, (s * 0.14).max(1.5), c);
        self.rect(x + s * 0.1, y + s * 0.38, s * 0.8, s * 0.56, c);
        self.circle(x + s * 0.5, y + s * 0.64, (s * 0.1).max(1.5), pal::INK);
    }

    /// Скруглённая плашка.
    pub fn panel(&self, x: f32, y: f32, w: f32, h: f32, fill: Color) {
        self.panel_r(x, y, w, h, 8.0, fill);
    }

    pub fn panel_r(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, fill: Color) {
        let r = radius.min(h / 2.0).min(w / 2.0);
        if r <= 0.5 { self.rect(x, y, w, h, fill); return; }
        if fill.a >= 0.99 {
            self.rect(x + r, y, w - 2.0 * r, h, fill);
            self.rect(x, y + r, w, h - 2.0 * r, fill);
            for (cx, cy) in [(x + r, y + r), (x + w - r, y + r), (x + r, y + h - r), (x + w - r, y + h - r)] { self.circle(cx, cy, r, fill); }
            return;
        }
        // Неперекрывающиеся прямоугольники и четверть-круги по LUT: ноль тригонометрии и артефактов при alpha < 1.0
        if r <= 2.5 {
            self.rect(x, y, w, h, fill);
            return;
        }
        const ARC4: [(f32, f32); 5] = [
            (1.0, 0.0),
            (0.9238795, 0.38268343),
            (0.70710677, 0.70710677),
            (0.38268343, 0.9238795),
            (0.0, 1.0),
        ];
        self.rect(x + r, y, w - 2.0 * r, h, fill);
        self.rect(x, y + r, r, h - 2.0 * r, fill);
        self.rect(x + w - r, y + r, r, h - 2.0 * r, fill);
        let corners = [
            (x + r, y + r, -1.0f32, -1.0f32, true),
            (x + w - r, y + r, 1.0, -1.0, false),
            (x + w - r, y + h - r, 1.0, 1.0, true),
            (x + r, y + h - r, -1.0, 1.0, false),
        ];
        for (cx, cy, sx, sy, straight) in corners {
            for s in 0..4 {
                let (u0, v0) = ARC4[s];
                let (u1, v1) = ARC4[s + 1];
                let (dx0, dy0) = if straight { (u0 * sx, v0 * sy) } else { (v0 * sx, u0 * sy) };
                let (dx1, dy1) = if straight { (u1 * sx, v1 * sy) } else { (v1 * sx, u1 * sy) };
                self.tri(
                    vec2(cx, cy),
                    vec2(cx + dx0 * r, cy + dy0 * r),
                    vec2(cx + dx1 * r, cy + dy1 * r),
                    fill,
                );
            }
        }
    }

    /// Мягкая вертикальная виньетка (5 плавных полос без жёсткого прямоугольного шва).
    pub fn vignette_v(&self, y: f32, h: f32, top_a: f32, bot_a: f32) {
        let steps = 5;
        let sh = h / steps as f32;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32;
            let a = top_a + (bot_a - top_a) * t;
            if a > 0.01 {
                self.rect(0.0, y + i as f32 * sh, W, sh + 0.5, Color { a, ..pal::BG });
            }
        }
    }

    /// Сочная мультяшная плашка с тенью, толстым контуром #2B2D42, цветной окантовкой и лёгким бликом.
    pub fn cartoon_panel(&self, x: f32, y: f32, w: f32, h: f32, fill: Color, border: Color) {
        self.cartoon_panel_alpha(x, y, w, h, fill, border, 1.0);
    }

    /// Как `cartoon_panel`, но тень, контур, заливка и блик умножаются на `alpha`.
    pub fn cartoon_panel_alpha(&self, x: f32, y: f32, w: f32, h: f32, fill: Color, border: Color, alpha: f32) {
        let a = alpha.clamp(0.0, 1.0);
        if a < 0.01 { return; }
        let mul = |c: Color| Color { a: c.a * a, ..c };
        self.panel_r(x + 2.0, y + 4.0, w, h, 16.0, mul(Color { a: 0.34, ..pal::INK }));
        self.panel_r(x, y, w, h, 16.0, mul(pal::INK));
        self.panel_r(x + 2.0, y + 2.0, w - 4.0, h - 4.0, 14.0, mul(border));
        self.panel_r(x + 4.5, y + 4.5, w - 9.0, h - 9.0, 11.5, mul(fill));
        if w > 36.0 && h > 28.0 && fill.a >= 0.85 {
            let top_a = (if (fill.r + fill.g + fill.b) > 1.8 { 0.42 } else { 0.12 }) * a;
            self.panel_r(x + 12.0, y + 6.5, w - 24.0, 4.0, 2.0, Color::new(1.0, 1.0, 1.0, top_a));
            self.panel_r(x + 12.0, y + h - 8.5, w - 24.0, 3.0, 1.5, Color::new(0.08, 0.10, 0.18, 0.14 * a));
        }
    }

    /// Глянцевая HUD-капсула верхнего бара в стиле концепта `main_screen.jpg`.
    pub fn hud_capsule(&self, x: f32, y: f32, w: f32, h: f32, border: Color) {
        self.panel_r(x + 1.5, y + 3.5, w, h, 16.0, Color { a: 0.36, ..pal::INK });
        self.panel_r(x, y, w, h, 16.0, pal::INK);
        self.panel_r(x + 2.0, y + 2.0, w - 4.0, h - 4.0, 14.0, border);
        self.panel_r(x + 4.5, y + 4.5, w - 9.0, h - 9.0, 11.5, pal::NAVY_DEEP);
        self.panel_r(x + 10.0, y + 6.5, w - 20.0, 4.5, 2.2, Color::new(1.0, 1.0, 1.0, 0.12));
    }

    /// Гладкий прогресс-бар в капсуле с бегущим бликом.
    pub fn progress_bar(&self, x: f32, y: f32, w: f32, h: f32, frac: f32, fill: Color, border: Color, now: f64) {
        let r = (h * 0.5).clamp(6.0, 16.0);
        self.panel_r(x, y + 2.0, w, h, r, Color { a: 0.32, ..pal::INK });
        self.panel_r(x, y, w, h, r, pal::INK);
        self.panel_r(x + 2.0, y + 2.0, w - 4.0, h - 4.0, (r - 2.0).max(4.0), border);
        self.panel_r(x + 4.0, y + 4.0, w - 8.0, h - 8.0, (r - 4.0).max(3.0), pal::NAVY_DEEP);
        let fw = ((w - 8.0) * frac.clamp(0.0, 1.0)).max(if frac > 0.01 { (r * 1.4).min(w - 8.0) } else { 0.0 });
        if fw > 2.0 {
            let fr = (r - 4.0).max(3.0);
            self.panel_r(x + 4.0, y + 4.0, fw, h - 8.0, fr, fill);
            if fw > 14.0 {
                self.panel_r(x + 8.0, y + 5.5, fw - 12.0, ((h - 8.0) * 0.32).clamp(2.5, 5.0), 2.0, Color::new(1.0, 1.0, 1.0, 0.24));
            }
            if fw > 36.0 {
                let sw = 24.0;
                let sheen_x = x + 4.0 + ((now * 110.0) as f32 % (fw - sw).max(1.0));
                self.panel_r(sheen_x, y + 5.5, sw, ((h - 8.0) * 0.36).clamp(3.0, 6.0), 2.5, Color::new(1.0, 1.0, 1.0, 0.32));
            }
        }
    }

    /// Комикс-облачко с хвостиком к говорящему.
    pub fn speech_bubble(&self, x: f32, y: f32, w: f32, h: f32, tail_right: bool) {
        self.panel_r(x + 2.0, y + 3.0, w, h, 12.0, Color { a: 0.25, ..pal::INK });
        self.panel_r(x, y, w, h, 12.0, pal::INK);
        self.panel_r(x + 2.5, y + 2.5, w - 5.0, h - 5.0, 10.0, pal::PAPER);
        let ty = y + (h * 0.5).clamp(14.0, h - 14.0);
        if tail_right {
            self.tri(vec2(x + w - 2.0, ty - 7.0), vec2(x + w - 2.0, ty + 7.0), vec2(x + w + 10.0, ty + 2.0), pal::INK);
            self.tri(vec2(x + w - 4.0, ty - 5.0), vec2(x + w - 4.0, ty + 5.0), vec2(x + w + 6.0, ty + 1.5), pal::PAPER);
        } else {
            self.tri(vec2(x + 2.0, ty - 7.0), vec2(x + 2.0, ty + 7.0), vec2(x - 10.0, ty + 2.0), pal::INK);
            self.tri(vec2(x + 4.0, ty - 5.0), vec2(x + 4.0, ty + 5.0), vec2(x - 6.0, ty + 1.5), pal::PAPER);
        }
    }

    /// Золотая лента-логотип «МОНЕТОПОЛИС» с хвостами-флажками и искрами (в духе `main_screen.jpg`).
    pub fn ribbon_logo(&self, x: f32, y: f32, w: f32, h: f32, title: &str, sub: &str) {
        let mid_y = y + h * 0.5;
        // левый и правый хвосты ленты
        self.tri(vec2(x - 16.0, y + 10.0), vec2(x + 12.0, y + 10.0), vec2(x - 7.0, mid_y), pal::GOLD_DARK);
        self.tri(vec2(x - 7.0, mid_y), vec2(x + 12.0, y + 10.0), vec2(x + 12.0, y + h - 8.0), pal::GOLD_DARK);
        self.tri(vec2(x - 16.0, y + h - 8.0), vec2(x + 12.0, y + h - 8.0), vec2(x - 7.0, mid_y), pal::GOLD_DARK);
        self.tri(vec2(x + w + 16.0, y + 10.0), vec2(x + w - 12.0, y + 10.0), vec2(x + w + 7.0, mid_y), pal::GOLD_DARK);
        self.tri(vec2(x + w + 7.0, mid_y), vec2(x + w - 12.0, y + 10.0), vec2(x + w - 12.0, y + h - 8.0), pal::GOLD_DARK);
        self.tri(vec2(x + w + 16.0, y + h - 8.0), vec2(x + w - 12.0, y + h - 8.0), vec2(x + w + 7.0, mid_y), pal::GOLD_DARK);
        self.cartoon_panel(x, y, w, h, pal::PAPER_WARM, pal::GOLD);
        for (sx, sy) in [(x + 11.0, y + 11.0), (x + w - 11.0, y + 11.0)] {
            self.tri(vec2(sx, sy - 5.0), vec2(sx + 2.2, sy), vec2(sx - 2.2, sy), pal::GOLD);
            self.tri(vec2(sx, sy + 5.0), vec2(sx - 2.2, sy), vec2(sx + 2.2, sy), pal::GOLD);
            self.tri(vec2(sx - 5.0, sy), vec2(sx, sy - 2.2), vec2(sx, sy + 2.2), pal::GOLD);
            self.tri(vec2(sx + 5.0, sy), vec2(sx, sy + 2.2), vec2(sx, sy - 2.2), pal::GOLD);
        }
        self.text_c_outlined(title, x + w * 0.5, y + 11.0, 21.0, pal::GOLD, pal::INK);
        self.text_c(sub, x + w * 0.5, y + 40.0, 12.0, pal::PANEL);
    }

    pub fn text_w(&self, s: &str, size: f32) -> f32 {
        let (fs, sc) = text_raster(size, self.v.s, self.v.dpi);
        measure_text(s, Some(&self.font), fs, sc).width / self.v.s
    }

    /// Текст: (x, y) — левый верхний угол строки. Растр — только из прогретого набора кеглей.
    pub fn text(&self, s: &str, x: f32, y: f32, size: f32, c: Color) {
        let (fs, sc) = text_raster(size, self.v.s, self.v.dpi);
        draw_text_ex(s, self.tx(x), self.ty(y + size * 0.82), TextParams { font: Some(&self.font), font_size: fs, font_scale: sc, color: c, ..Default::default() });
    }
    pub fn text_c(&self, s: &str, cx: f32, y: f32, size: f32, c: Color) { let w = self.text_w(s, size); self.text(s, cx - w / 2.0, y, size, c); }
    pub fn text_r(&self, s: &str, rx: f32, y: f32, size: f32, c: Color) { let w = self.text_w(s, size); self.text(s, rx - w, y, size, c); }
    pub fn kv_row(&self, xl: f32, xr: f32, y: f32, size: f32, k: &str, v: &str, kc: Color, vc: Color) {
        self.text(k, xl, y, size, kc);
        self.text_r(v, xr, y, size, vc);
    }

    /// Текст с чёткой мультяшной обводкой.
    pub fn text_outlined(&self, s: &str, x: f32, y: f32, size: f32, c: Color, outline: Color) {
        let d = (size * 0.08).clamp(1.2, 3.0);
        for (ox, oy) in [(-d, 0.0), (d, 0.0), (0.0, -d), (0.0, d), (-d, -d), (d, -d), (-d, d), (d, d)] {
            self.text(s, x + ox, y + oy, size, outline);
        }
        self.text(s, x, y, size, c);
    }
    pub fn text_c_outlined(&self, s: &str, cx: f32, y: f32, size: f32, c: Color, outline: Color) {
        let w = self.text_w(s, size);
        self.text_outlined(s, cx - w / 2.0, y, size, c, outline);
    }

    /// Число на «плашке числа» #2B2D42 (GDD §5.1: цветные числа только на тёмной плашке).
    pub fn chip(&self, s: &str, x: f32, y: f32, size: f32, c: Color) -> f32 {
        let w = self.text_w(s, size) + 12.0;
        self.panel_r(x, y, w, size + 8.0, (size + 8.0) * 0.45, pal::INK);
        self.text(s, x + 6.0, y + 4.0, size, c);
        w
    }

    /// Глянцевый бейдж-пилюля с тёмным контуром (для плавающих доходов `+$320/мес` и тегов).
    pub fn chip_pill(&self, s: &str, x: f32, y: f32, size: f32, fill: Color, text_col: Color) -> f32 {
        let w = self.text_w(s, size) + 16.0;
        let h = size + 9.0;
        let r = h * 0.5;
        self.panel_r(x, y + 1.5, w, h, r, Color { a: 0.35, ..pal::INK });
        self.panel_r(x, y, w, h, r, pal::INK);
        self.panel_r(x + 1.5, y + 1.5, w - 3.0, h - 3.0, (r - 1.5).max(3.0), fill);
        if w > 18.0 {
            self.panel_r(x + 5.0, y + 2.5, w - 10.0, (h * 0.28).clamp(2.5, 5.0), 2.0, Color::new(1.0, 1.0, 1.0, 0.25));
        }
        self.text(s, x + 8.0, y + 4.0, size, text_col);
        w
    }

    /// Попадание в прямоугольник макета. Картинка сдвинута на `shake`, курсор нет.
pub fn hover(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
    Rect::new(x, y, w, h).contains(self.mouse - self.shake)
}

    /// Сочная мультяшная кнопка с опциональной иконкой (для нижней панели и главных CTA).
    pub fn cartoon_button(&self, label: &str, icon: Option<&Texture2D>, x: f32, y: f32, w: f32, h: f32, enabled: bool, fill: Color, border: Color, text_col: Color) -> bool {
        let hov = enabled && self.hover(x, y, w, h);
        let down = hov && is_mouse_button_down(MouseButton::Left);
        let dy = if down { 2.5 } else if hov { -2.0 } else { 0.0 };
        let b = if enabled { border } else { pal::MUTED };
        let f = if enabled { fill } else { pal::CONCRETE };
        let tc = if enabled { text_col } else { pal::PANEL };
        let r = (h * 0.36).clamp(12.0, 24.0);
        self.panel_r(x, y + 5.0, w, h, r, pal::INK);
        self.panel_r(x, y + dy, w, h, r, pal::INK);
        self.panel_r(x + 2.0, y + 2.0 + dy, w - 4.0, h - 4.0, (r - 2.0).max(8.0), b);
        self.panel_r(x + 4.5, y + 4.5 + dy, w - 9.0, h - 9.0, (r - 4.5).max(6.0), f);
        if w > 40.0 && h > 22.0 && enabled {
            self.panel_r(x + 14.0, y + 6.5 + dy, w - 28.0, (h * 0.22).clamp(4.0, 11.0), 4.0, Color::new(1.0, 1.0, 1.0, 0.28));
        }
        let icon_sz = if w < 110.0 { (h * 0.42).clamp(18.0, 26.0) } else { (h * 0.60).clamp(22.0, 42.0) };
        let gap = if w < 110.0 { 4.0 } else { 10.0 };
        let mut size = (h * 0.42).clamp(13.0, 24.0);
        let avail = if icon.is_some() { (w - icon_sz - gap - 18.0).max(16.0) } else { w - 18.0 };
        while size > 11.0 && self.text_w(label, size) > avail { size -= 1.0; }
        if let Some(ic) = icon {
            let tw = self.text_w(label, size);
            let total = icon_sz + gap + tw;
            let sx = x + (w - total) * 0.5;
            self.texture(ic, sx, y + (h - icon_sz) * 0.5 + dy, icon_sz, icon_sz);
            self.text(label, sx + icon_sz + gap, y + (h - size) * 0.5 - 1.0 + dy, size, tc);
        } else {
            self.text_c(label, x + w * 0.5, y + (h - size) * 0.5 - 1.0 + dy, size, tc);
        }
        hov && self.clicked
    }

    /// Кнопка с контуром, бликом и 3D-бортиком: возвращает true при клике. Неактивная — серая и не кликается.
    pub fn button(&self, label: &str, x: f32, y: f32, w: f32, h: f32, enabled: bool, accent: Color) -> bool {
        let hov = enabled && self.hover(x, y, w, h);
        let down = hov && is_mouse_button_down(MouseButton::Left);
        let dy = if down { 1.5 } else if hov { -1.0 } else { 0.0 };
        let base = if !enabled { pal::MUTED } else { accent };
        let r = (h * 0.28).clamp(5.0, 10.0);
        self.panel_r(x, y + 2.5, w, h, r, pal::INK);
        self.panel_r(x, y + dy, w, h, r, pal::INK);
        self.panel_r(x + 1.5, y + 1.5 + dy, w - 3.0, h - 3.0, (r - 1.5).max(3.5), base);
        if w > 32.0 && h > 16.0 && enabled {
            self.panel_r(x + 6.0, y + 3.0 + dy, w - 12.0, (h * 0.26).clamp(3.0, 7.0), 2.5, Color::new(1.0, 1.0, 1.0, 0.18));
        }
        let tc = if base == pal::GOLD || base == pal::CONCRETE || base == pal::CREAM || base == pal::PAPER || base == pal::PAPER_WARM || base == pal::GAIN_GLOW || base == pal::CB_GAIN_GLOW { pal::INK } else { pal::WHITE };
        let mut size = (h * 0.45).clamp(13.0, 24.0);
        while size > 11.0 && self.text_w(label, size) > w - 14.0 { size -= 1.0; }
        self.text_c(label, x + w / 2.0, y + (h - size) / 2.0 - 1.0 + dy, size, tc);
        hov && self.clicked
    }
}

/// Кегли, которыми рисует UI (по возрастанию). Любой запрошенный размер округляется вверх
/// до одного из них, `font_scale` добирает точный размер. Так атлас шрифта не растёт после прогрева.
pub const FONT_WARM_SIZES: &[u16] = &[
    10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 26, 27, 28, 30, 32, 34, 40, 42, 72, 74,
];

/// Начиная с этого кегля — только заголовки: кириллица, цифры и простая пунктуация.
pub const FONT_WARM_BIG_MIN: u16 = 40;

/// Глифы, которые реально встречаются в UI и данных: кириллица, латиница, цифры, знаки (T1…T8, 8×, «»).
pub const FONT_WARM_SAMPLE: &str = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюяABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.,+-−×$%/:·•—…«»()!#;<=>?[]_{}~§–∞";

/// Для крупных кеглей (заголовки, титул): без латиницы и редких знаков — иначе атлас раздувается.
pub const FONT_WARM_SAMPLE_BIG: &str = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя0123456789.,+-−×$%:—–…«»()!? ";

/// Физические размеры глифов (пиксели растра). Мало корзин — атлас остаётся ≤ 2048.
/// `draw_text_ex` умножает font_size на DPR, поэтому в TextParams идёт phys/dpi.
pub const FONT_PHYS_SIZES: &[u16] = &[13, 16, 20, 24, 28, 36, 48, 64];

fn snap_phys(want: f32) -> u16 {
    for &sz in FONT_PHYS_SIZES {
        if want <= sz as f32 * 1.04 {
            return sz;
        }
    }
    FONT_PHYS_SIZES[FONT_PHYS_SIZES.len() - 1]
}

/// (font_size для macroquad, font_scale): растр из FONT_PHYS_SIZES, видимый размер = size·s.
pub fn text_raster(size: f32, s: f32, dpi: f32) -> (u16, f32) {
    let dpi = if dpi > 0.25 { dpi } else { 1.0 };
    let s = if s > 0.0001 { s } else { 1.0 };
    let want = (size.max(1.0) * s * dpi).max(1.0);
    let phys = snap_phys(want) as f32;
    let fs = (phys / dpi).round().max(1.0) as u16;
    let scale = (size.max(1.0) * s) / fs as f32;
    (fs, scale)
}

pub fn warmup_font(font: &Font, _v: View, _sizes: &[u16]) {
    let dpi = screen_dpi_scale();
    // Все физические корзины, от крупных к мелким. measure_text сам умножит на DPI.
    for &phys in FONT_PHYS_SIZES.iter().rev() {
        let fs = (phys as f32 / dpi).round().max(1.0) as u16;
        let sample = if phys >= FONT_WARM_BIG_MIN { FONT_WARM_SAMPLE_BIG } else { FONT_WARM_SAMPLE };
        let _ = measure_text(sample, Some(font), fs, 1.0);
    }
}

/// Ключ прогрева: смена DPR меняет font_size в TextParams (phys/dpi).
pub fn font_warm_key(_v: View) -> u64 {
    let dpi = screen_dpi_scale();
    dpi.to_bits() as u64
}

#[cfg(test)]
mod font_warm_tests {
    use super::*;

    #[test]
    fn any_size_maps_to_a_warmed_raster_size() {
        for &(s, dpi) in &[(1.0f32, 1.0f32), (1.0, 2.0), (0.83, 2.0), (1.37, 1.0), (0.61, 3.0), (2.4, 1.0)] {
            let warmed: Vec<u16> = FONT_PHYS_SIZES.iter().map(|&phys| (phys as f32 / dpi).round().max(1.0) as u16).collect();
            let mut k = 8.0f32;
            while k < 90.0 {
                let (fs, sc) = text_raster(k, s, dpi);
                assert!(warmed.contains(&fs), "кегль {k} при s={s} dpi={dpi} даёт непрогретый растр {fs}");
                let shown = fs as f32 * sc;
                assert!((shown - k * s).abs() < 0.02, "видимый размер {shown} ≠ {}", k * s);
                k += 0.37;
            }
        }
    }

    #[test]
    fn raster_stays_on_physical_buckets() {
        for &(s, dpi) in &[(1.0f32, 2.0f32), (0.9, 2.0), (1.0, 1.0), (1.2, 1.0)] {
            for &sz in FONT_WARM_SIZES {
                let (fs, _) = text_raster(sz as f32, s, dpi);
                let raster_px = (fs as f32 * dpi).round() as u16;
                assert!(FONT_PHYS_SIZES.contains(&raster_px), "растр {raster_px} не из FONT_PHYS_SIZES (sz={sz} s={s} dpi={dpi})");
            }
        }
    }

    #[test]
    fn only_a_handful_of_raster_sizes() {
        for &(s, dpi) in &[(1.0f32, 1.0f32), (1.0, 2.0), (1.0, 3.0), (0.7, 2.0)] {
            let mut set = std::collections::BTreeSet::new();
            let mut k = 8.0f32;
            while k < 90.0 {
                set.insert(text_raster(k, s, dpi).0);
                k += 0.5;
            }
            assert!(set.len() <= FONT_PHYS_SIZES.len(), "слишком много растров {set:?}");
        }
    }

    #[test]
    fn font_warm_sample_covers_latin_digits_and_ui_symbols() {
        for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789T8×!#;<=>?[]_{}~§–∞«»".chars() {
            assert!(FONT_WARM_SAMPLE.contains(c), "в прогреве нет глифа {c:?}");
        }
    }

    #[test]
    fn truncate_str_handles_empty_ascii_and_cyrillic() {
        assert_eq!(truncate_str("", 5), "");
        assert_eq!(truncate_str("abc", 0), "");
        assert_eq!(truncate_str("abc", 3), "abc");
        assert_eq!(truncate_str("abcde", 3), "abc");
        assert_eq!(truncate_str("Монетополис", 6), "Монето");
        assert_eq!(truncate_str("Монетополис", 11), "Монетополис");
        assert_eq!(truncate_str("Монетополис", 20), "Монетополис");
    }
}
