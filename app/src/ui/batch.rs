//! Квады одной текстуры уходят одним `draw_mesh`. Буфер не живёт между вызовами:
//! rect и текст в других модулях должны остаться поверх уже нарисованного спрайта.
//! Счётчик считает сдачи и смены текстуры, чтобы кадр можно было сверить без догадок.

use macroquad::models::{draw_mesh, Mesh, Vertex};
use macroquad::prelude::*;
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    pub draws: u32,
    pub quads: u32,
    pub switches: u32,
}

#[derive(Default)]
struct DrawMeter {
    draws: u32,
    quads: u32,
    switches: u32,
    last: Option<u64>,
    open: bool,
}

impl DrawMeter {
    fn begin(&mut self) {
        *self = Self { open: true, ..Self::default() };
    }

    fn note(&mut self, tex: u64, quads: u32) {
        if !self.open {
            self.begin();
        }
        self.draws = self.draws.saturating_add(1);
        self.quads = self.quads.saturating_add(quads);
        if self.last != Some(tex) {
            self.switches = self.switches.saturating_add(1);
            self.last = Some(tex);
        }
    }

    fn end(&mut self) -> FrameStats {
        self.open = false;
        FrameStats { draws: self.draws, quads: self.quads, switches: self.switches }
    }
}

thread_local! {
    static METER: RefCell<DrawMeter> = RefCell::new(DrawMeter::default());
    static LAST: Cell<FrameStats> = const { Cell::new(FrameStats { draws: 0, quads: 0, switches: 0 }) };
}

pub fn begin_frame() {
    METER.with(|m| m.borrow_mut().begin());
}

pub fn end_frame() -> FrameStats {
    METER.with(|m| {
        let stats = m.borrow_mut().end();
        debug_assert!(stats.switches <= stats.draws.saturating_add(stats.quads));
        LAST.with(|slot| slot.set(stats));
        stats
    })
}

pub(crate) fn record(tex_key: u64, quads: u32) {
    METER.with(|m| m.borrow_mut().note(tex_key, quads));
}

#[derive(Clone, Copy)]
pub struct Quad {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub src: Option<Rect>,
    pub color: Color,
}

fn tex_key(id: miniquad::TextureId) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

/// Одна сдача GPU. `src` в пикселях атласа; `None` — вся текстура.
pub fn draw_quads(tex: &Texture2D, quads: &[Quad]) {
    let mut vertices = Vec::with_capacity(quads.len() * 4);
    let mut indices = Vec::with_capacity(quads.len() * 6);
    let tw = tex.width().max(1.0);
    let th = tex.height().max(1.0);
    for q in quads {
        if q.w.abs() < f32::EPSILON || q.h.abs() < f32::EPSILON {
            continue;
        }
        let (sx, sy, sw, sh) = match q.src {
            Some(r) => (r.x, r.y, r.w, r.h),
            None => (0.0, 0.0, tw, th),
        };
        let u0 = sx / tw;
        let v0 = sy / th;
        let u1 = (sx + sw) / tw;
        let v1 = (sy + sh) / th;
        let base = vertices.len() as u16;
        vertices.push(Vertex::new(q.x, q.y, 0.0, u0, v0, q.color));
        vertices.push(Vertex::new(q.x + q.w, q.y, 0.0, u1, v0, q.color));
        vertices.push(Vertex::new(q.x + q.w, q.y + q.h, 0.0, u1, v1, q.color));
        vertices.push(Vertex::new(q.x, q.y + q.h, 0.0, u0, v1, q.color));
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    if vertices.is_empty() {
        return;
    }
    record(tex_key(tex.raw_miniquad_id()), (vertices.len() / 4) as u32);
    draw_mesh(&Mesh { vertices, indices, texture: Some(tex.clone()) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_meter_counts_a_switch_only_on_a_new_texture() {
        begin_frame();
        record(1, 2);
        record(1, 1);
        record(9, 1);
        let stats = end_frame();
        assert_eq!(stats.draws, 3);
        assert_eq!(stats.quads, 4);
        assert_eq!(stats.switches, 2);
    }
}
