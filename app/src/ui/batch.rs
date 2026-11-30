//! Счётчик смен текстуры за кадр. Сами draw идут через `Gfx::texture_tint`,
//! который уже рисует кадр из атласа (не 1×1-прокси), поэтому здания одного
//! тира попадают в один bind. Этот модуль только считает переключения.

#![allow(dead_code)]

use std::cell::Cell;

thread_local! {
    static LAST: Cell<u64> = const { Cell::new(u64::MAX) };
    static SWITCHES: Cell<u32> = const { Cell::new(0) };
    static FRAMES: Cell<u64> = const { Cell::new(0) };
    static LAST_SWITCHES: Cell<u32> = const { Cell::new(0) };
}

/// Сообщить, какая текстура реально ушла в `draw_texture_ex`.
pub fn note_texture(id: u64) {
    LAST.with(|last| {
        if last.get() != id {
            last.set(id);
            SWITCHES.with(|s| s.set(s.get().saturating_add(1)));
        }
    });
}

/// Закрыть кадр. Возвращает число смен текстуры в нём.
pub fn end_frame() -> u32 {
    let n = SWITCHES.with(|s| {
        let n = s.get();
        s.set(0);
        n
    });
    LAST.with(|last| last.set(u64::MAX));
    LAST_SWITCHES.with(|s| s.set(n));
    FRAMES.with(|f| f.set(f.get().saturating_add(1)));
    n
}

pub fn frames() -> u64 {
    FRAMES.with(|f| f.get())
}

pub fn last_switches() -> u32 {
    LAST_SWITCHES.with(|s| s.get())
}

/// Старый API: кто ещё держит `FrameCounter`, получает те же глобальные цифры.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameCounter {
    frames: u64,
}

impl FrameCounter {
    pub fn new() -> Self {
        Self { frames: frames() }
    }

    pub fn note_frame(&mut self) {
        end_frame();
        self.frames = frames();
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }
}
