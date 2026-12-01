//! Подсветка чисел и всплывающие ± (GDD §5.2), монетки покупки, дождь, пыль, тряска.
//! Переход экрана и контактная тень — несколько квадов, без попиксельного света.
use super::{pal, Gfx};
use macroquad::prelude::*;

/// Число с count-up и вспышкой цвета по знаку изменения.
pub struct Flash {
    pub shown: f64,
    pub target: f64,
    from: f64,
    t_change: f64,
    pub dir: f64,
    flash_t: f64,
    pub count_ms: f64,
}

impl Flash {
    pub fn new(v: f64) -> Flash {
        Flash {
            shown: v,
            target: v,
            from: v,
            t_change: -10.0,
            dir: 0.0,
            flash_t: -10.0,
            count_ms: 400.0,
        }
    }
    /// threshold — доля от |значения|, ниже которой не мигаем (анти-шум)
    pub fn set(&mut self, v: f64, threshold: f64) {
        if v == self.target {
            return;
        }
        let d = v - self.target;
        let now = get_time();
        if d.abs() >= (self.target.abs() * threshold).max(1.0) {
            self.dir = d.signum();
            self.flash_t = now;
        }
        self.from = self.shown;
        self.target = v;
        self.t_change = now;
    }
    pub fn update(&mut self) {
        let k = ((get_time() - self.t_change) * 1000.0 / self.count_ms).clamp(0.0, 1.0);
        let e = 1.0 - (1.0 - k).powi(3); // ease-out-cubic
        self.shown = self.from + (self.target - self.from) * e;
    }
    /// (цвет, масштаб) — 250 мс «подскок», 600 мс удержание, 500 мс возврат к нейтральному
    pub fn style(&self, neutral: Color, cb: bool) -> (Color, f32) {
        let a = (get_time() - self.flash_t) as f32;
        if a > 1.35 || self.dir == 0.0 {
            return (neutral, 1.0);
        }
        let c = if self.dir > 0.0 {
            pal::gain_c(cb)
        } else {
            pal::loss_c(cb)
        };
        let scale = if a < 0.25 {
            1.0 + 0.15 * (a / 0.25 * std::f32::consts::PI).sin()
        } else {
            1.0
        };
        let col = if a < 0.85 {
            c
        } else {
            let k = (a - 0.85) / 0.5;
            Color::new(
                c.r + (neutral.r - c.r) * k,
                c.g + (neutral.g - c.g) * k,
                c.b + (neutral.b - c.b) * k,
                1.0,
            )
        };
        (col, scale)
    }
}

pub struct Popup {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub born: f64,
    pub positive: bool,
    pub big: bool,
}

/// Дождь монет + пыль при качестве > 0. Сумма ≤ прежних 24 спрайтов дождя.
const RAIN_COINS_FULL: i32 = 16;
const DUST_FULL: i32 = 6;
const MAX_SPARKS: usize = 40;
/// Крышка перехода. Ровно четверть секунды, не дольше.
const TRANSITION_SEC: f32 = 0.25;
const CONTACT_SHADOW_A: f32 = 0.35;

#[derive(Clone, Copy)]
pub struct Spark {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub born: f64,
    pub life: f32,
    pub sz: f32,
    pub col: Color,
    pub ribbon: bool,
}

pub struct Fx {
    pub popups: Vec<Popup>,
    pub coins: Vec<(Vec2, Vec2, f64)>,
    pub sparks: Vec<Spark>,
    pub shake_enabled: bool,
    /// 0 — минимум (без дождя и пыли). Любое другое значение — полный декор.
    /// Дефолт 1: полный кадр это единицы квадов, не сотни. Снаружи можно не знать.
    pub quality: u8,
    shake_until: f64,
    vignette_until: f64,
    pub rain_until: f64,
    transition_until: f64,
    /// 1 на кадре, который открыл переход: клик этого кадра его не гасит.
    transition_frames: u8,
}

impl Default for Fx {
    fn default() -> Self {
        Fx {
            popups: vec![],
            coins: vec![],
            sparks: vec![],
            shake_enabled: true,
            quality: 1,
            shake_until: 0.0,
            vignette_until: 0.0,
            rain_until: 0.0,
            transition_until: 0.0,
            transition_frames: 0,
        }
    }
}

/// Масштаб ±popup в первые 0.16 с: старт 0.72, пик около 1.06, на границе ровно 1.0.
fn popup_scale(age: f32) -> f32 {
    if age < 0.16 {
        let u = (age / 0.16).clamp(0.0, 1.0);
        0.72 + 0.28 * u + 0.20 * (u * std::f32::consts::PI).sin()
    } else {
        1.0
    }
}

/// Плавное всплытие модального окна за 140 мс: `(alpha, dy)`. После 0.14 с ровно `(1.0, 0.0)`.
pub fn modal_pop(age: f32) -> (f32, f32) {
    if age <= 0.0 {
        (0.0, 12.0)
    } else if age < 0.14 {
        let u = (age / 0.14).clamp(0.0, 1.0);
        let e = 1.0 - (1.0 - u).powi(3);
        (e, 12.0 * (1.0 - e))
    } else {
        (1.0, 0.0)
    }
}

fn fancy(quality: u8) -> bool {
    quality != 0
}

fn rain_coin_count(quality: u8, life: f32) -> i32 {
    if !fancy(quality) {
        0
    } else {
        (RAIN_COINS_FULL as f32 * life.clamp(0.0, 1.0)).ceil() as i32
    }
}

fn dust_count(quality: u8, raining: bool) -> i32 {
    if !fancy(quality) || !raining {
        0
    } else {
        DUST_FULL
    }
}

/// Переход ещё на экране. На кадре открытия клик не гасит: его уже съел UI выше,
/// а следующий клик считает переход пропущенным.
fn cover_on(age: f32, opening: bool, clicked: bool) -> bool {
    age >= 0.0 && age < TRANSITION_SEC && (opening || !clicked)
}

fn draw_spinning_coin(
    g: &Gfx,
    coin_tex: Option<&Texture2D>,
    x: f32,
    y: f32,
    sz: f32,
    phase: f32,
    alpha: f32,
    fancy_draw: bool,
) {
    if alpha < 0.04 {
        return;
    }
    let spin_w = sz * phase.cos().abs().max(0.28);
    if fancy_draw {
        if let Some(tex) = coin_tex {
            g.texture_tint(
                tex,
                x - spin_w * 0.5,
                y - sz * 0.5,
                spin_w,
                sz,
                Color::new(1.0, 1.0, 1.0, alpha),
            );
            return;
        }
        g.circle(
            x,
            y,
            sz * 0.48,
            Color {
                a: alpha,
                ..pal::GOLD_DARK
            },
        );
        g.circle(
            x - 1.0,
            y - 1.0,
            sz * 0.38,
            Color {
                a: alpha,
                ..pal::GOLD
            },
        );
    } else {
        // Один квад, не веер круга: минимум дешевле спрайта.
        g.rect(
            x - sz * 0.35,
            y - sz * 0.28,
            sz * 0.7,
            sz * 0.56,
            Color {
                a: alpha,
                ..pal::GOLD
            },
        );
    }
}

fn paint_transition(g: &Gfx, age: f32) {
    let u = (1.0 - age / TRANSITION_SEC).clamp(0.0, 1.0);
    let band = 22.0 * u;
    if band >= 0.5 {
        let ink = Color {
            a: 0.45 * u,
            ..pal::INK
        };
        g.rect(0.0, 0.0, band, super::H, ink);
        g.rect(super::W - band, 0.0, band, super::H, ink);
    }
    g.rect(
        0.0,
        0.0,
        super::W,
        3.0,
        Color {
            a: 0.28 * u,
            ..pal::GOLD
        },
    );
}

/// Эллипс `#2B2D42` α 35% под зданием. `w` — полная ширина в логических пикселях.
/// Один `draw_ellipse` (веер), не свет по пикселям. Вызов — `docs/VFX_HOOKS.md`.
#[allow(dead_code)] // хук координатора: app.rs этот поток не меняет
pub fn draw_contact_shadow(g: &Gfx, x: f32, y: f32, w: f32) {
    let w = w.max(4.0);
    let s = g.v.s;
    // Та же формула, что у приватного Gfx::tx/ty, чтобы тень ехала вместе со shake.
    let sx = g.v.ox + (x + g.shake.x) * s;
    let sy = g.v.oy + (y + g.shake.y) * s;
    draw_ellipse(
        sx,
        sy,
        w * 0.5 * s,
        (w * 0.16).max(2.0) * s,
        0.0,
        Color {
            a: CONTACT_SHADOW_A,
            ..pal::INK
        },
    );
}

/// Кромка цветом `pal::tier` (два прямоугольника). Новых имён тиров нет, экономику не читает.
#[allow(dead_code)] // хук координатора: вешать в draw_main / draw_market, см. VFX_HOOKS.md
pub fn draw_tier_vignette(g: &Gfx, tier: u8) {
    let c = pal::tier(tier.clamp(1, 8));
    g.rect(0.0, 0.0, super::W, 72.0, Color { a: 0.11, ..c });
    g.rect(0.0, 0.0, super::W, 3.0, Color { a: 0.28, ..c });
    g.rect(0.0, super::H - 56.0, super::W, 56.0, Color { a: 0.09, ..c });
}

impl Fx {
    pub fn popup(&mut self, text: String, x: f32, y: f32, positive: bool, big: bool) {
        let now = get_time();
        // анти-спам: ≤ 8 живых на область, интервал ≥ 14 px, джиттер ±12 px
        let near: Vec<&Popup> = self
            .popups
            .iter()
            .filter(|p| (p.x - x).abs() < 120.0 && (p.y - y).abs() < 60.0)
            .collect();
        if near.len() >= 8 {
            return;
        }
        let jitter = ((now * 977.0).fract() as f32 - 0.5) * 24.0;
        let dy = near.iter().filter(|p| now - p.born < 0.3).count() as f32 * 14.0;
        self.popups.push(Popup {
            text,
            x: x + jitter,
            y: y + dy,
            born: now,
            positive,
            big,
        });
    }
    pub fn coins(&mut self, from: Vec2, to: Vec2) {
        let now = get_time();
        for i in 0..8 {
            self.coins
                .push((from + vec2(i as f32 * 3.0, 0.0), to, now + i as f64 * 0.04));
        }
    }
    pub fn big_loss(&mut self) {
        let now = get_time();
        if self.shake_enabled {
            self.shake_until = now + 0.3;
        }
        self.vignette_until = now + 0.4;
    }
    pub fn big_gain(&mut self) {
        self.rain_until = get_time() + 1.4;
    }
    fn push_burst_at(&mut self, cx: f32, cy: f32, col: Color, count: usize, now: f64) {
        if !fancy(self.quality) || count == 0 {
            return;
        }
        let n = count.min(12);
        for i in 0..n {
            let ang = (i as f32 / n as f32) * std::f32::consts::TAU + (i % 2) as f32 * 0.25;
            let spd = 68.0 + ((i * 37) % 55) as f32;
            let c = if i % 3 == 0 { pal::PAPER } else { col };
            self.sparks.push(Spark {
                x: cx,
                y: cy,
                vx: ang.cos() * spd,
                vy: ang.sin() * spd * 0.72 - 48.0,
                born: now,
                life: 0.55,
                sz: 4.5 + (i % 3) as f32 * 1.5,
                col: c,
                ribbon: false,
            });
        }
        if self.sparks.len() > MAX_SPARKS {
            let excess = self.sparks.len() - MAX_SPARKS;
            self.sparks.drain(0..excess);
        }
    }
    pub fn burst(&mut self, cx: f32, cy: f32, col: Color, count: usize) {
        self.push_burst_at(cx, cy, col, count, get_time());
    }
    fn push_celebrate_at(&mut self, now: f64) {
        self.rain_until = now + 1.4;
        if !fancy(self.quality) {
            return;
        }
        const CONF: [Color; 5] = [pal::GOLD, pal::GAIN, pal::BLUE, pal::PURPLE, pal::PAPER];
        for i in 0..24 {
            let x = 220.0 + (i as f32 * 36.5) % 840.0;
            let y = -10.0 + ((i * 19) % 70) as f32;
            let sway = if i % 2 == 0 { 1.0 } else { -1.0 } * (22.0 + (i % 4) as f32 * 12.0);
            self.sparks.push(Spark {
                x,
                y,
                vx: sway,
                vy: 145.0 + (i % 5) as f32 * 28.0,
                born: now + (i % 6) as f64 * 0.04,
                life: 1.3,
                sz: 6.0 + (i % 3) as f32 * 2.0,
                col: CONF[i % CONF.len()],
                ribbon: true,
            });
        }
        if self.sparks.len() > MAX_SPARKS {
            let excess = self.sparks.len() - MAX_SPARKS;
            self.sparks.drain(0..excess);
        }
    }
    pub fn celebrate(&mut self) {
        self.push_celebrate_at(get_time());
    }
    /// Мягкие солнечные лучи и сезонные частицы на пейзаже (бесплатно по текстурам).
    pub fn draw_world_ambience(&self, g: &Gfx, month: u32, free: bool, crisis: bool, now: f64) {
        if !fancy(self.quality) || crisis {
            return;
        }
        let ray_a = if free { 0.055 } else { 0.035 };
        for i in 0..3 {
            let sway = (now * 0.4 + i as f64 * 1.1).sin() as f32 * 24.0;
            let bx = 240.0 + i as f32 * 230.0 + sway;
            g.tri(
                vec2(90.0, 0.0),
                vec2(bx, 580.0),
                vec2(bx + 115.0, 580.0),
                Color { a: ray_a, ..pal::GOLD },
            );
        }
        // Мягкие блики на горизонте/пруду
        for i in 0..3 {
            let phase = ((now * 1.4 + i as f64 * 1.9).sin() as f32 * 0.5 + 0.5).clamp(0.0, 1.0);
            let sx = 760.0 + i as f32 * 56.0 + (now as f32 * 6.0 + i as f32 * 2.0).sin() * 6.0;
            let sy = 178.0 + (i % 2) as f32 * 9.0;
            g.rect(sx, sy, 14.0 + phase * 12.0, 2.0, Color { a: 0.14 + 0.18 * phase, ..pal::CREAM });
        }
        let season = (month % 12) as u8;
        for i in 0..8 {
            let seed_x = 210.0 + ((i * 97) % 740) as f32;
            let drift = (now as f32 * 0.9 + i as f32 * 0.8).sin() * 14.0;
            match season {
                0 | 1 | 11 => {
                    let y = 150.0 + ((now as f32 * 24.0 + i as f32 * 53.0) % 410.0);
                    let a = 0.24 + (i % 2) as f32 * 0.12;
                    g.circle(seed_x + drift, y, 2.2 + (i % 2) as f32, Color { a, ..pal::WHITE });
                }
                2..=4 => {
                    let y = 150.0 + ((now as f32 * 20.0 + i as f32 * 61.0) % 410.0);
                    let a = 0.24 + (i % 2) as f32 * 0.10;
                    g.rect(seed_x + drift, y, 4.0, 3.0, Color::new(1.0, 0.86, 0.90, a));
                }
                5..=7 => {
                    let y = 560.0 - ((now as f32 * 18.0 + i as f32 * 57.0) % 400.0);
                    let pulse = (now as f32 * 2.2 + i as f32).sin() * 0.5 + 0.5;
                    g.circle(seed_x + drift * 0.6, y, 2.0 + pulse * 1.5, Color { a: 0.16 + 0.18 * pulse, ..pal::GOLD });
                }
                _ => {
                    let y = 150.0 + ((now as f32 * 26.0 + i as f32 * 59.0) % 410.0);
                    let col = if i % 2 == 0 { pal::BRICK } else { pal::GOLD_DARK };
                    g.rect(seed_x + drift, y, 5.0, 3.0, Color { a: 0.28, ..col });
                }
            }
        }
    }
    /// Мини-трафик на квартальных улицах (только на заселённых рядах, 0 текстур).
    pub fn draw_street_traffic(&self, g: &Gfx, asset_count: usize, max_tier: u8, city_t: f64) {
        if !fancy(self.quality) || asset_count == 0 {
            return;
        }
        const ROWS: [(usize, f32, f32); 3] = [(1, 538.0, 1.0), (5, 413.0, -1.0), (9, 292.0, 1.0)];
        for (ri, &(need, ry, dir)) in ROWS.iter().enumerate() {
            if asset_count < need {
                continue;
            }
            let cars = if asset_count >= need + 3 { 2 } else { 1 };
            for ci in 0..cars {
                let span = 560.0f32;
                let raw = ((city_t * (38.0 + ri as f64 * 7.0) + (ci * 280 + ri * 110) as f64) % span as f64) as f32;
                let cx = if dir > 0.0 { 306.0 + raw } else { 866.0 - raw };
                let edge_a = ((raw / 36.0).min((span - raw) / 36.0)).clamp(0.0, 1.0);
                let vip = max_tier >= 6 && ci == 0;
                let body = if vip { pal::GOLD } else if (ri + ci) % 2 == 0 { pal::BLUE } else { pal::BRICK };
                let w = if vip { 22.0 } else { 16.0 };
                let a88 = 0.88 * edge_a;
                g.panel_r(cx - w * 0.5, ry - 6.0, w, 7.0, 3.0, Color { a: a88, ..body });
                g.rect(cx - w * 0.25, ry - 9.5, w * 0.5, 4.0, Color { a: 0.86 * edge_a, ..if vip { pal::CREAM } else { pal::PAPER } });
                let fx = if dir > 0.0 { cx + w * 0.5 - 2.0 } else { cx - w * 0.5 - 1.0 };
                g.rect(fx, ry - 4.5, 3.0, 2.5, Color { a: 0.92 * edge_a, ..if vip { pal::GOLD } else { pal::CREAM } });
                g.circle(cx - w * 0.28, ry + 1.0, 2.0, Color { a: 0.9 * edge_a, ..pal::INK });
                g.circle(cx + w * 0.28, ry + 1.0, 2.0, Color { a: 0.9 * edge_a, ..pal::INK });
            }
        }
    }
    /// Короткий переход. Рисовать его уже умеет `draw` (его зовут каждый кадр).
    /// Клик после кадра открытия гасит остаток и не забирает событие у UI.
    #[allow(dead_code)] // хук координатора при смене Screen, см. VFX_HOOKS.md
    pub fn begin_transition(&mut self) {
        self.transition_until = get_time() + f64::from(TRANSITION_SEC);
        self.transition_frames = 1;
    }
    pub fn shake(&self) -> Vec2 {
        let now = get_time();
        if self.shake_enabled && now < self.shake_until {
            let amp = ((self.shake_until - now) / 0.3).clamp(0.0, 1.0) as f32 * 4.0;
            vec2(
                (now * 90.0).sin() as f32 * amp,
                (now * 70.0).cos() as f32 * amp,
            )
        } else {
            Vec2::ZERO
        }
    }
    pub fn draw(&mut self, g: &Gfx, coin_tex: Option<&Texture2D>) {
        let now = get_time();
        let cb = g.colorblind;
        let fancy_draw = fancy(self.quality);
        self.popups.retain(|p| now - p.born < 1.1);
        for p in &self.popups {
            let a = (now - p.born) as f32;
            let k = 1.0 - (1.0 - (a / 1.1).clamp(0.0, 1.0)).powi(3);
            let alpha = if a > 0.7 { 1.0 - (a - 0.7) / 0.4 } else { 1.0 };
            let pop = popup_scale(a);
            let size = (if p.big { 24.0 } else { 16.0 }) * pop;
            let c = if p.positive {
                pal::gain_c(cb)
            } else {
                pal::loss_c(cb)
            };
            let w = g.text_w(&p.text, size) + 10.0;
            let y = p.y - 40.0 * k;
            g.panel(
                p.x - w / 2.0,
                y,
                w,
                size + 6.0,
                Color {
                    a: alpha * 0.9,
                    ..pal::INK
                },
            );
            g.text_c(&p.text, p.x, y + 3.0, size, Color { a: alpha, ..c });
        }
        self.coins.retain(|c| now - c.2 < 0.78);
        for (idx, (from, to, start)) in self.coins.iter().enumerate() {
            if now < *start {
                continue;
            }
            let raw = ((now - start) / 0.68).clamp(0.0, 1.0) as f32;
            let k = 1.0 - (1.0 - raw).powi(3);
            let arc = (k * std::f32::consts::PI).sin();
            let p = *from + (*to - *from) * k + vec2((idx as f32 - 3.5) * 6.0 * arc, -110.0 * arc);
            let sz = 18.0 * (1.0 - 0.35 * k);
            let alpha = if raw < 0.08 {
                raw / 0.08
            } else if raw > 0.9 {
                ((1.0 - raw) / 0.1).clamp(0.0, 1.0)
            } else {
                1.0
            };
            draw_spinning_coin(
                g,
                coin_tex,
                p.x,
                p.y,
                sz,
                k * 12.0 + idx as f32,
                alpha,
                fancy_draw,
            );
            if fancy_draw && raw > 0.82 {
                let a = (1.0 - raw) / 0.18;
                let rad = 7.0 + (1.0 - a) * 16.0;
                g.rect(
                    to.x - rad,
                    to.y + 2.0,
                    rad * 2.0,
                    3.5,
                    Color {
                        a: a * 0.32,
                        ..pal::INK
                    },
                );
            }
        }
        self.sparks.retain(|s| now - s.born < f64::from(s.life));
        for s in &self.sparks {
            if now < s.born {
                continue;
            }
            let age = (now - s.born) as f32;
            let k = (age / s.life).clamp(0.0, 1.0);
            let alpha = if k > 0.65 { (1.0 - k) / 0.35 } else { 1.0 };
            if s.ribbon {
                let px = s.x + s.vx * age + (age * 7.0 + s.x * 0.03).sin() * 12.0;
                let py = s.y + s.vy * age;
                let w = s.sz * ((age * 8.0 + s.x).cos().abs().max(0.35));
                g.rect(px - w * 0.5, py, w, s.sz * 0.65, Color { a: alpha, ..s.col });
            } else {
                let px = s.x + s.vx * age;
                let py = s.y + s.vy * age + 120.0 * age * age;
                let sz = s.sz * (1.0 - 0.35 * k);
                let c = Color { a: alpha, ..s.col };
                g.tri(vec2(px, py - sz), vec2(px + sz * 0.7, py), vec2(px - sz * 0.7, py), c);
                g.tri(vec2(px, py + sz), vec2(px - sz * 0.7, py), vec2(px + sz * 0.7, py), c);
            }
        }
        if now < self.rain_until {
            let life = ((self.rain_until - now) / 1.4).clamp(0.0, 1.0) as f32;
            let n = rain_coin_count(self.quality, life);
            for i in 0..n {
                let sway = (now as f32 * 2.4 + i as f32 * 0.7).sin() * 14.0;
                let x = ((i as f32 * 53.0) + sway) % super::W;
                let y = (((now * 360.0) as f32 + i as f32 * 97.0) % 760.0) - 40.0;
                let edge =
                    ((y + 40.0) / 70.0).clamp(0.0, 1.0) * ((super::H - y) / 90.0).clamp(0.0, 1.0);
                draw_spinning_coin(
                    g,
                    coin_tex,
                    x,
                    y,
                    16.0 + (i % 3) as f32 * 3.0,
                    (now * 6.0) as f32 + i as f32,
                    life * edge,
                    fancy_draw,
                );
            }
            let dust_n = dust_count(self.quality, true);
            for i in 0..dust_n {
                let x = (i as f32 * 211.0 + now as f32 * 36.0) % super::W;
                let y = ((now as f32 * 70.0 + i as f32 * 130.0) % (super::H + 16.0)) - 8.0;
                let a = 0.22 * life * (0.55 + (i % 3) as f32 * 0.15);
                let col = if i % 2 == 0 { pal::CONCRETE } else { pal::GOLD };
                g.rect(x, y, 3.0 + (i % 2) as f32, 2.0, Color { a, ..col });
            }
        }
        if now < self.vignette_until {
            g.rect(
                0.0,
                0.0,
                super::W,
                super::H,
                Color {
                    a: 0.12,
                    ..pal::loss_c(cb)
                },
            );
        }
        if now < self.transition_until {
            let age = (f64::from(TRANSITION_SEC) - (self.transition_until - now)) as f32;
            let opening = self.transition_frames <= 1;
            let clicked = is_mouse_button_pressed(MouseButton::Left);
            if cover_on(age, opening, clicked) {
                paint_transition(g, age);
                self.transition_frames = self.transition_frames.saturating_add(1);
            } else {
                self.transition_until = 0.0;
                self.transition_frames = 0;
            }
        } else {
            self.transition_frames = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        cover_on, dust_count, modal_pop, popup_scale, rain_coin_count, CONTACT_SHADOW_A, DUST_FULL,
        RAIN_COINS_FULL, TRANSITION_SEC,
    };

    #[test]
    fn modal_pop_settles_cleanly_at_140ms() {
        assert_eq!(modal_pop(-0.1), (0.0, 12.0));
        let (a_mid, dy_mid) = modal_pop(0.07);
        assert!(a_mid > 0.5 && a_mid < 1.0, "alpha {a_mid}");
        assert!(dy_mid > 0.0 && dy_mid < 6.0, "dy {dy_mid}");
        assert_eq!(modal_pop(0.14), (1.0, 0.0));
        assert_eq!(modal_pop(1.5), (1.0, 0.0));
    }

    #[test]
    fn popup_scale_lands_on_one_without_a_jump() {
        let start = popup_scale(0.0);
        assert!((start - 0.72).abs() < 1e-4, "start {start}");
        let mid = popup_scale(0.08);
        assert!(mid > 1.02, "peak {mid}");
        let edge = popup_scale(0.159);
        assert!((edge - 1.0).abs() < 0.03, "edge {edge}");
        assert_eq!(popup_scale(0.16), 1.0);
        assert_eq!(popup_scale(0.5), 1.0);
    }

    #[test]
    fn full_quality_rain_is_cheaper_than_the_old_24_and_not_hundreds() {
        assert!(TRANSITION_SEC <= 0.25);
        assert!((CONTACT_SHADOW_A - 0.35).abs() < 1e-6);
        let full = rain_coin_count(1, 1.0) + dust_count(1, true);
        assert_eq!(rain_coin_count(1, 1.0), RAIN_COINS_FULL);
        assert_eq!(dust_count(1, true), DUST_FULL);
        assert!(full <= 24, "rain+dust {full}");
        assert!(full < 100);
        assert_eq!(rain_coin_count(0, 1.0), 0);
        assert_eq!(dust_count(0, true), 0);
        assert_eq!(dust_count(1, false), 0);
        // Ненулевое качество не множит частицы: 2 == полный набор, не «вдвое».
        assert_eq!(rain_coin_count(2, 1.0), RAIN_COINS_FULL);
        assert_eq!(rain_coin_count(1, 0.0), 0);
    }

    #[test]
    fn transition_lasts_at_most_250ms_and_yields_after_the_opening_click() {
        assert!(cover_on(0.0, true, true), "клик кадра открытия не гасит");
        assert!(cover_on(0.2, false, false));
        assert!(
            !cover_on(0.2, false, true),
            "следующий клик уже обработан выше"
        );
        assert!(!cover_on(0.25, false, false));
        assert!(!cover_on(-0.01, true, false));
    }

    #[test]
    fn sparks_respect_quality_and_cap() {
        let mut fx = super::Fx::default();
        fx.quality = 0;
        fx.push_burst_at(100.0, 100.0, super::pal::GOLD, 12, 1.0);
        fx.push_celebrate_at(1.0);
        assert!(fx.sparks.is_empty(), "quality 0 не рождает частицы");

        fx.quality = 1;
        fx.push_burst_at(100.0, 100.0, super::pal::GOLD, 12, 1.0);
        assert_eq!(fx.sparks.len(), 12);
        fx.push_celebrate_at(1.0);
        fx.push_celebrate_at(1.0);
        assert!(fx.sparks.len() <= super::MAX_SPARKS, "len {}", fx.sparks.len());
    }
}
