//! Счётчик кадров-заглушка. Игровой цикл его не вызывает: ни draw, ни порядок UI не меняются.
#![allow(dead_code)]

/// Локальный счётчик. Пока его никто не создаёт, рендер идёт как раньше.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameCounter {
    frames: u64,
}

impl FrameCounter {
    pub fn new() -> Self {
        Self { frames: 0 }
    }

    /// Плюс один кадр. Не вызывает macroquad и не батчит примитивы.
    pub fn note_frame(&mut self) {
        self.frames = self.frames.saturating_add(1);
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }
}
