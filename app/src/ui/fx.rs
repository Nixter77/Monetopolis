//! Подсветка чисел и всплывающие ± (GDD §5.2), 3D-монетки покупки, монетный дождь, тряска.
use super::{pal, Gfx};
use macroquad::prelude::*;

/// Число с count-up и вспышкой цвета по знаку изменения.
pub struct Flash { pub shown: f64, pub target: f64, from: f64, t_change: f64, pub dir: f64, flash_t: f64, pub count_ms: f64 }

impl Flash {
    pub fn new(v: f64) -> Flash { Flash { shown: v, target: v, from: v, t_change: -10.0, dir: 0.0, flash_t: -10.0, count_ms: 400.0 } }
    /// threshold — доля от |значения|, ниже которой не мигаем (анти-шум)
    pub fn set(&mut self, v: f64, threshold: f64) {
        if v == self.target { return; }
        let d = v - self.target;
        let now = get_time();
        if d.abs() >= (self.target.abs() * threshold).max(1.0) { self.dir = d.signum(); self.flash_t = now; }
        self.from = self.shown; self.target = v; self.t_change = now;
    }
    pub fn update(&mut self) {
        let k = ((get_time() - self.t_change) * 1000.0 / self.count_ms).clamp(0.0, 1.0);
        let e = 1.0 - (1.0 - k).powi(3); // ease-out-cubic
        self.shown = self.from + (self.target - self.from) * e;
    }
    /// (цвет, масштаб) — 250 мс «подскок», 600 мс удержание, 500 мс возврат к нейтральному
    pub fn style(&self, neutral: Color, cb: bool) -> (Color, f32) {
        let a = (get_time() - self.flash_t) as f32;
        if a > 1.35 || self.dir == 0.0 { return (neutral, 1.0); }
        let c = if self.dir > 0.0 { pal::gain_c(cb) } else { pal::loss_c(cb) };
        let scale = if a < 0.25 { 1.0 + 0.15 * (a / 0.25 * std::f32::consts::PI).sin() } else { 1.0 };
        let col = if a < 0.85 { c } else {
            let k = (a - 0.85) / 0.5;
            Color::new(c.r + (neutral.r - c.r) * k, c.g + (neutral.g - c.g) * k, c.b + (neutral.b - c.b) * k, 1.0)
        };
        (col, scale)
    }
}

pub struct Popup { pub text: String, pub x: f32, pub y: f32, pub born: f64, pub positive: bool, pub big: bool }

pub struct Fx {
    pub popups: Vec<Popup>,
    pub coins: Vec<(Vec2, Vec2, f64)>,
    pub shake_enabled: bool,
    shake_until: f64,
    vignette_until: f64,
    pub rain_until: f64,
}

impl Default for Fx {
    fn default() -> Self {
        Fx { popups: vec![], coins: vec![], shake_enabled: true, shake_until: 0.0, vignette_until: 0.0, rain_until: 0.0 }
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

fn draw_spinning_coin(g: &Gfx, coin_tex: Option<&Texture2D>, x: f32, y: f32, sz: f32, phase: f32) {
    let spin_w = sz * phase.cos().abs().max(0.28);
    if let Some(tex) = coin_tex {
        g.texture(tex, x - spin_w * 0.5, y - sz * 0.5, spin_w, sz);
    } else {
        g.circle(x, y, sz * 0.48, pal::GOLD_DARK);
        g.circle(x - 1.0, y - 1.0, sz * 0.38, pal::GOLD);
    }
}

impl Fx {
    pub fn popup(&mut self, text: String, x: f32, y: f32, positive: bool, big: bool) {
        let now = get_time();
        // анти-спам: ≤ 8 живых на область, интервал ≥ 14 px, джиттер ±12 px
        let near: Vec<&Popup> = self.popups.iter().filter(|p| (p.x - x).abs() < 120.0 && (p.y - y).abs() < 60.0).collect();
        if near.len() >= 8 { return; }
        let jitter = ((now * 977.0).fract() as f32 - 0.5) * 24.0;
        let dy = near.iter().filter(|p| now - p.born < 0.3).count() as f32 * 14.0;
        self.popups.push(Popup { text, x: x + jitter, y: y + dy, born: now, positive, big });
    }
    pub fn coins(&mut self, from: Vec2, to: Vec2) {
        let now = get_time();
        for i in 0..8 { self.coins.push((from + vec2(i as f32 * 3.0, 0.0), to, now + i as f64 * 0.04)); }
    }
    pub fn big_loss(&mut self) {
        let now = get_time();
        if self.shake_enabled { self.shake_until = now + 0.3; }
        self.vignette_until = now + 0.4;
    }
    pub fn big_gain(&mut self) { self.rain_until = get_time() + 1.4; }
    pub fn shake(&self) -> Vec2 {
        let now = get_time();
        if self.shake_enabled && now < self.shake_until {
            let amp = ((self.shake_until - now) / 0.3).clamp(0.0, 1.0) as f32 * 4.0;
            vec2((now * 90.0).sin() as f32 * amp, (now * 70.0).cos() as f32 * amp)
        } else { Vec2::ZERO }
    }
    pub fn draw(&mut self, g: &Gfx, coin_tex: Option<&Texture2D>) {
        let now = get_time();
        let cb = g.colorblind;
        self.popups.retain(|p| now - p.born < 1.1);
        for p in &self.popups {
            let a = (now - p.born) as f32;
            let k = 1.0 - (1.0 - (a / 1.1).clamp(0.0, 1.0)).powi(3);
            let alpha = if a > 0.7 { 1.0 - (a - 0.7) / 0.4 } else { 1.0 };
            let pop = popup_scale(a);
            let size = (if p.big { 24.0 } else { 16.0 }) * pop;
            let c = if p.positive { pal::gain_c(cb) } else { pal::loss_c(cb) };
            let w = g.text_w(&p.text, size) + 10.0;
            let y = p.y - 40.0 * k;
            g.panel(p.x - w / 2.0, y, w, size + 6.0, Color { a: alpha * 0.9, ..pal::INK });
            g.text_c(&p.text, p.x, y + 3.0, size, Color { a: alpha, ..c });
        }
        self.coins.retain(|c| now - c.2 < 0.78);
        for (idx, (from, to, start)) in self.coins.iter().enumerate() {
            if now < *start { continue; }
            let raw = ((now - start) / 0.68).clamp(0.0, 1.0) as f32;
            let k = 1.0 - (1.0 - raw).powi(3);
            let arc = (k * std::f32::consts::PI).sin();
            let p = *from + (*to - *from) * k + vec2((idx as f32 - 3.5) * 6.0 * arc, -110.0 * arc);
            let sz = 18.0 * (1.0 - 0.35 * k);
            draw_spinning_coin(g, coin_tex, p.x, p.y, sz, k * 12.0 + idx as f32);
            if raw > 0.86 {
                let a = (1.0 - raw) / 0.14;
                g.circle(to.x, to.y, 10.0 + (1.0 - a) * 16.0, Color { a: a * 0.45, ..pal::GOLD });
            }
        }
        if now < self.rain_until {
            let life = ((self.rain_until - now) / 1.4).clamp(0.0, 1.0) as f32;
            let n = (24.0 * life).ceil() as i32;
            for i in 0..n {
                let sway = (now as f32 * 2.4 + i as f32 * 0.7).sin() * 14.0;
                let x = ((i as f32 * 53.0) + sway) % super::W;
                let y = (((now * 360.0) as f32 + i as f32 * 97.0) % 760.0) - 40.0;
                draw_spinning_coin(g, coin_tex, x, y, 16.0 + (i % 3) as f32 * 3.0, (now * 6.0) as f32 + i as f32);
            }
        }
        if now < self.vignette_until {
            g.rect(0.0, 0.0, super::W, super::H, Color { a: 0.12, ..pal::loss_c(cb) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::popup_scale;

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
}
