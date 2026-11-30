//! Хит-тест ввода: расширение зоны касания без сдвига визуального rect и отсев карточек за кадром.
//! Геометрия чистая, чтобы её можно было проверять без окна macroquad.

/// На сколько логических пикселей жирнее кликабельная зона, чем нарисованная кнопка.
pub const PAD: f32 = 8.0;

/// Карточка дальше этого поля за пределами 720p не строится и не участвует в хите.
pub const CULL_MARGIN: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Полуоткрытый прямоугольник, как `macroquad::math::Rect::contains`.
pub fn contains(r: HitRect, px: f32, py: f32) -> bool {
    px >= r.x && px < r.x + r.w && py >= r.y && py < r.y + r.h
}

pub fn hit_padded(x: f32, y: f32, w: f32, h: f32, px: f32, py: f32, pad: f32) -> bool {
    contains(HitRect { x: x - pad, y: y - pad, w: w + pad * 2.0, h: h + pad * 2.0 }, px, py)
}

/// Сначала точное попадание в визуальный rect (он важнее соседнего «запаса»).
/// Иначе ближайший центр среди rect, в чей запас попала точка.
pub fn resolve(rects: &[HitRect], px: f32, py: f32, pad: f32) -> Option<usize> {
    if let Some(i) = rects.iter().position(|r| contains(*r, px, py)) {
        return Some(i);
    }
    let mut best: Option<(usize, f32)> = None;
    for (i, r) in rects.iter().enumerate() {
        if !hit_padded(r.x, r.y, r.w, r.h, px, py, pad) {
            continue;
        }
        let dx = px - (r.x + r.w * 0.5);
        let dy = py - (r.y + r.h * 0.5);
        let d = dx * dx + dy * dy;
        if best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// Далеко за логическим кадром: такие карточки не рисуем и не хит-тестим.
pub fn far_offscreen(y: f32, h: f32, view_h: f32, margin: f32) -> bool {
    y + h < -margin || y > view_h + margin
}

/// Верх карточки витрины. `scroll` сдвигает список, не меняя шаг сетки.
pub fn market_card_y(row: usize, row_step: f32, scroll: f32) -> f32 {
    152.0 + row as f32 * row_step - scroll
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slop_is_eight_logical_px_and_visual_rect_stays() {
        assert_eq!(PAD, 8.0);
        let (x, y, w, h) = (100.0, 200.0, 40.0, 20.0);
        assert!(contains(HitRect { x, y, w, h }, 100.0, 200.0));
        assert!(!contains(HitRect { x, y, w, h }, 99.0, 210.0));
        // 8 px левее визуального края — ещё попадание, 9 px — уже нет.
        assert!(hit_padded(x, y, w, h, 92.0, 210.0, PAD));
        assert!(!hit_padded(x, y, w, h, 91.0, 210.0, PAD));
        assert!(hit_padded(x, y, w, h, 139.0, 219.0, PAD));
        assert!(!hit_padded(x, y, w, h, 148.0, 210.0, PAD));
    }

    #[test]
    fn visual_hit_beats_neighbor_slop() {
        // Щель 12 px, как у карточек витрины: запас 8 px перекрывается, визуал — нет.
        let rects = [
            HitRect { x: 20.0, y: 152.0, w: 250.0, h: 168.0 },
            HitRect { x: 282.0, y: 152.0, w: 250.0, h: 168.0 },
        ];
        assert_eq!(resolve(&rects, 270.0, 200.0, PAD), Some(0));
        assert_eq!(resolve(&rects, 282.0, 200.0, PAD), Some(1));
        // Точка в щели ближе к левой карточке.
        assert_eq!(resolve(&rects, 274.0, 200.0, PAD), Some(0));
        assert_eq!(resolve(&rects, 278.0, 200.0, PAD), Some(1));
    }

    #[test]
    fn bottom_bar_gap_does_not_double_hit() {
        let rects = [
            HitRect { x: 36.0, y: 632.0, w: 290.0, h: 72.0 },
            HitRect { x: 348.0, y: 632.0, w: 290.0, h: 72.0 },
        ];
        assert_eq!(resolve(&rects, 326.0, 660.0, PAD), Some(0));
        assert_eq!(resolve(&rects, 348.0, 660.0, PAD), Some(1));
        assert_eq!(resolve(&rects, 337.0, 660.0, PAD), None);
    }

    #[test]
    fn showcase_rows_on_screen_and_scrolled_rows_culled() {
        let card_h = 168.0;
        let row_step = 176.0;
        for row in 0..2 {
            let y = market_card_y(row, row_step, 0.0);
            assert!(!far_offscreen(y, card_h, 720.0, CULL_MARGIN), "row {row} y={y}");
            assert!(y >= 0.0 && y + card_h <= 720.0);
        }
        let gone = market_card_y(0, row_step, 900.0);
        assert!(far_offscreen(gone, card_h, 720.0, CULL_MARGIN));
        assert!(far_offscreen(800.0, 112.0, 720.0, CULL_MARGIN));
        assert!(!far_offscreen(680.0, 30.0, 720.0, CULL_MARGIN));
    }
}
