//! Главный игровой экран: городская доска, здания, HUD, соперники и рейтинг улицы.
use super::{
    bottom_rects, draw_star_pip, input, menu_rect, month_short_ru, pause_rect, skip_rect,
    speed_rect, wrap, App, Screen, UiCmd, SPEEDS,
};
use crate::ui::fx::modal_pop;
use crate::ui::{pal, truncate_str, Gfx, H, W};
use macroquad::prelude::*;
use rdg_core::format::{money, money_short, pct, signed};
use rdg_core::State;

/// 12 площадок в центральной части доски (не перекрывают пруд вверху-справа и деревья по краям).
pub(super) fn board_pad(i: usize) -> Vec2 {
    const PADS: [(f32, f32); 12] = [
        (345.0, 535.0),
        (490.0, 540.0),
        (635.0, 540.0),
        (780.0, 535.0),
        (345.0, 415.0),
        (490.0, 410.0),
        (635.0, 415.0),
        (780.0, 410.0),
        (375.0, 295.0),
        (520.0, 285.0),
        (660.0, 285.0),
        (825.0, 305.0),
    ];
    let p = PADS[i % PADS.len()];
    vec2(p.0, p.1)
}

impl App {
    pub(super) fn draw_chip(
        &self,
        g: &Gfx,
        x: f32,
        y: f32,
        w: f32,
        icon: Option<&Texture2D>,
        icon_col: Color,
        border: Color,
        label: &str,
        value: &str,
        vcol: Color,
        arrow_dir: i8,
        value_scale: f32,
    ) {
        g.hud_capsule(x, y, w, 70.0, border);
        g.draw_icon(icon, x + 10.0, y + 19.0, 32.0, icon_col);
        g.text(label, x + 46.0, y + 11.0, 11.0, pal::CONCRETE);
        let size = 20.0 * value_scale;
        g.text(value, x + 46.0, y + 38.0 - size * 0.45, size, vcol);
        if arrow_dir != 0 {
            let vx = x + 46.0 + g.text_w(value, size) + 5.0;
            if vx + 12.0 < x + w - 4.0 {
                g.draw_arrow_v(vx, y + 33.0, arrow_dir > 0, vcol);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_building(
        &self,
        g: &Gfx,
        cx: f32,
        foot: f32,
        kind: &str,
        tier: u8,
        level: u8,
        name: &str,
        cf: f64,
        vacant: bool,
        crisis: bool,
        boom: bool,
        leased: bool,
        locked: bool,
        can_upgrade: bool,
        pop: f32,
        now: f64,
    ) -> bool {
        let cb = g.colorblind;
        let bob = if pop >= 1.0 {
            (now * 1.5 + cx as f64 * 0.017).sin() as f32 * 1.7
        } else {
            0.0
        };
        let foot = foot - bob;
        let sc = if pop < 1.0 {
            let u = pop - 1.0;
            (1.0 + 2.2 * u * u * u + 1.2 * u * u).max(0.35)
        } else {
            1.0
        };
        let lvl_sc = 1.0 + (level.saturating_sub(1) as f32) * 0.035;
        let base_h = ((104.0 + (tier as f32) * 3.5) * lvl_sc).min(138.0) * sc;
        let hover_box = g.hover(cx - 58.0, foot - base_h - 14.0, 116.0, base_h + 44.0);
        let h = base_h * if hover_box { 1.06 } else { 1.0 };

        let lvl_base_col = match level {
            1 => Color { a: 0.16, ..pal::CONCRETE },
            2 | 3 => Color { a: 0.34, ..pal::BILLS },
            4 => Color { a: 0.40, ..pal::BLUE },
            _ => Color { a: 0.52, ..pal::GOLD },
        };
        let plot_w = 104.0 * sc;
        g.panel_r(
            cx - plot_w * 0.5,
            foot - 11.0,
            plot_w,
            22.0,
            10.0,
            Color { a: 0.24, ..pal::INK },
        );
        g.panel_r(cx - plot_w * 0.5 + 2.0, foot - 9.5, plot_w - 4.0, 19.0, 9.0, lvl_base_col);

        if pop < 1.0 {
            let r = 18.0 + pop * 36.0;
            g.panel_r(
                cx - r,
                foot - 10.0,
                r * 2.0,
                20.0,
                10.0,
                Color { a: (1.0 - pop) * 0.45, ..pal::GOLD },
            );
        }
        if level >= 5 && pop >= 1.0 {
            let pulse = (now * 2.4 + cx as f64 * 0.03).sin() as f32 * 0.14 + 0.34;
            g.panel_r(
                cx - 56.0,
                foot - 12.0,
                112.0,
                24.0,
                12.0,
                Color { a: pulse, ..pal::GOLD },
            );
        }
        if hover_box {
            g.panel_r(
                cx - 50.0,
                foot - 10.0,
                100.0,
                20.0,
                10.0,
                Color { a: 0.45, ..pal::GOLD },
            );
        }

        // Контактная тень батчится в одном draw_quads со спрайтом без смены текстуры.
        let (tex, tint) = self.building_look(kind, tier);
        if let Some(tex) = tex {
            g.draw_sprite_bottom_tint(tex, cx, foot, h, 0.28, tint);
        } else {
            let bw = 72.0 * sc;
            g.panel_r(
                cx - 48.0 * sc,
                foot - 7.0,
                96.0 * sc,
                14.0,
                7.0,
                Color { a: 0.35, ..pal::INK },
            );
            g.panel(cx - bw * 0.5, foot - h, bw, h, pal::tier(tier));
        }

        // Тёплый свет окон на доходных зданиях T4..T7
        if self.fx.quality > 0 && !vacant && cf > 0.0 && pop >= 1.0 && (4..=7).contains(&tier) {
            let glow = (now * 2.1 + cx as f64 * 0.13).sin() as f32 * 0.15 + 0.42;
            let wc = Color { a: glow, ..pal::GOLD };
            g.rect(cx - 11.0 * sc, foot - h * 0.48, 6.0 * sc, 7.0 * sc, wc);
            g.rect(cx + 5.0 * sc, foot - h * 0.48, 6.0 * sc, 7.0 * sc, wc);
        }

        // оживление заводов (T5 и нефтехим T6) — поднимающийся дымок
        if (tier == 5 || kind == "t6_petrochem") && !vacant {
            for k in 0..3 {
                let ph = ((now * 0.9 + k as f64 * 0.33).fract()) as f32;
                let dy = ph * 28.0;
                g.circle(
                    cx - 12.0 + (ph * 6.0).sin() * 4.0,
                    foot - h - dy,
                    5.5 - ph * 2.5,
                    Color { a: (1.0 - ph) * 0.55, ..pal::WHITE },
                );
            }
        }
        // праздничное сияние у Стран (T8)
        if tier == 8 && !vacant && pop >= 1.0 {
            let phase = ((now * 2.5 + cx as f64 * 0.07).sin() as f32 * 0.5 + 0.5).clamp(0.2, 1.0);
            draw_star_pip(
                g,
                cx - 34.0,
                foot - h * 0.72,
                4.5 + phase * 2.5,
                Color { a: phase, ..pal::GOLD },
            );
            draw_star_pip(
                g,
                cx + 34.0,
                foot - h * 0.72,
                4.5 + (1.0 - phase) * 2.5,
                Color { a: 0.9, ..pal::GOLD },
            );
        }

        // золотая звёздочка-блик над доходными зданиями и вторая искра у Флагманов (Ур. 5)
        if cf > 0.0 && !vacant && pop >= 1.0 {
            let phase = (now * 1.9 + cx as f64 * 0.05).sin() as f32;
            if phase > 0.35 {
                let a = ((phase - 0.35) / 0.65).clamp(0.0, 1.0);
                let sx = cx + 28.0;
                let sy = foot - h * 0.78;
                let sz = 5.0 * a + 2.0;
                let col = Color { a: a * 0.9, ..pal::GOLD };
                g.line(sx - sz, sy, sx + sz, sy, 2.0, col);
                g.line(sx, sy - sz, sx, sy + sz, 2.0, col);
            }
            if level >= 5 {
                let p2 = (now * 2.3 + cx as f64 * 0.09 + 1.6).sin() as f32;
                if p2 > 0.2 {
                    let a = ((p2 - 0.2) / 0.8).clamp(0.0, 1.0);
                    let sx = cx - 28.0;
                    let sy = foot - h * 0.68;
                    draw_star_pip(g, sx, sy, 4.5 + a * 3.0, Color { a: a * 0.95, ..pal::GOLD });
                }
            }
        }

        if level >= 5 && !vacant && pop >= 1.0 {
            if let Some(crown) = &self.sprites.badge_flagship {
                let bob_c = (now * 3.0 + cx as f64 * 0.05).sin() as f32 * 2.5;
                g.texture(crown, cx - 14.0, foot - h - 30.0 + bob_c, 28.0, 28.0);
            }
        }

        // статус-бейдж над зданием + бейдж уровня
        let badge_y = if level >= 5 { foot - h - 48.0 } else { foot - h - 22.0 };
        if vacant {
            g.chip_pill("ВАКАНС.", cx - 34.0, badge_y, 10.0, pal::PANEL, pal::CONCRETE);
        } else if crisis {
            g.chip_pill("КРИЗИС", cx - 32.0, badge_y, 10.0, pal::loss_c(cb), pal::WHITE);
        } else if boom {
            g.chip_pill("БУМ", cx - 20.0, badge_y, 10.0, pal::gain_c(cb), pal::WHITE);
        } else if leased {
            g.chip_pill("АРЕНДА", cx - 28.0, badge_y, 10.0, pal::BILLS, pal::WHITE);
        }
        if level >= 2 {
            let lcol = if level >= 5 { pal::GOLD } else { pal::gain_glow_c(cb) };
            g.chip(&format!("Ур.{level}"), cx - 50.0, foot - h * 0.88, 10.0, lcol);
            let n = level.min(5) as usize;
            let start_sx = cx - (n as f32 - 1.0) * 5.0;
            for k in 0..n {
                draw_star_pip(
                    g,
                    start_sx + k as f32 * 10.0,
                    foot - 5.0,
                    if level >= 5 { 4.2 } else { 3.4 },
                    pal::GOLD,
                );
            }
        }
        if locked {
            g.draw_lock(cx + 34.0, foot - h * 0.72, 15.0, pal::GOLD);
        }
        if can_upgrade && pop >= 1.0 {
            let pulse = (now * 4.2 + cx as f64 * 0.04).sin() as f32 * 0.5 + 0.5;
            let ux = cx + 38.0;
            let uy = foot - h * 0.88 - pulse * 2.5;
            g.circle(ux, uy, 12.5, pal::INK);
            g.circle(ux, uy, 10.5, if pulse > 0.6 { pal::GOLD } else { pal::gain_c(cb) });
            let acol = if pulse > 0.6 { pal::INK } else { pal::PAPER };
            g.tri(
                vec2(ux, uy - 6.0),
                vec2(ux - 5.5, uy + 1.5),
                vec2(ux + 5.5, uy + 1.5),
                acol,
            );
            g.rect(ux - 2.0, uy + 1.0, 4.0, 5.0, acol);
        }

        // подпись и глянцевая пилюля доходности
        let short = truncate_str(name, 18);
        let nw = g.text_w(short, 11.0) + 20.0;
        if level >= 5 {
            g.panel_r(cx - nw * 0.5 - 2.0, foot - 1.0, nw + 4.0, 19.0, 8.0, pal::GOLD);
        }
        g.panel_r(
            cx - nw * 0.5,
            foot + 1.0,
            nw,
            15.0,
            7.0,
            Color { a: 0.90, ..pal::NAVY_DEEP },
        );
        g.circle(cx - nw * 0.5 + 8.0, foot + 8.5, 3.0, pal::tier(tier));
        g.text(
            short,
            cx - nw * 0.5 + 14.0,
            foot + 2.0,
            11.0,
            if level >= 5 { pal::GOLD } else { pal::CREAM },
        );
        let cf_str = format!("{}/мес", signed(cf));
        let cw = g.text_w(&cf_str, 11.0) + 16.0;
        let pill_fill = if cf > 0.5 {
            pal::gain_c(cb)
        } else if cf < -0.5 {
            pal::loss_c(cb)
        } else {
            pal::PANEL
        };
        g.chip_pill(&cf_str, cx - cw * 0.5, foot + 17.0, 11.0, pill_fill, pal::WHITE);
        hover_box
    }

    pub(super) fn draw_main(&mut self, g: &Gfx) {
        let now = get_time();
        self.appear.retain(|(_, t)| now - t < 1.0);

        let overlay_open = self.modal_layer_open();
        let cb = g.colorblind;

        if let Some(s) = &self.s {
            let pages = ((s.assets.len().max(1) - 1) / 12) + 1;
            if self.board_page >= pages {
                self.board_page = pages - 1;
            }
            let target = if !s.p.free {
                s.exit_progress().min(1.0) as f32
            } else if s.max_tier >= 8 {
                let win_n = self.d.bal.rules.win_countries.max(1);
                let hold_need = self.d.bal.rules.win_hold_ticks.max(1);
                let have = s.countries();
                if have >= win_n {
                    (s.countries_hold as f32 / hold_need as f32).min(1.0)
                } else {
                    (have as f32 / win_n as f32).min(1.0)
                }
            } else {
                let next = (s.max_tier + 1).min(8);
                let need = self.d.tier(next).unlock_nw;
                (s.net_worth() / need).clamp(0.0, 1.0) as f32
            };
            if (target - self.bar_prog_shown).abs() > 0.6 || (target - self.bar_prog_shown).abs() < 0.002 {
                self.bar_prog_shown = target;
            } else {
                let dt = get_frame_time().min(0.1);
                self.bar_prog_shown += (target - self.bar_prog_shown) * (dt * 10.0).min(1.0);
            }
        }

        let mut cmds: Vec<UiCmd> = Vec::new();
        {
            let Some(s) = self.s.as_ref() else { return };

            // полноэкранный фон доски с эволюцией по max_tier
            let bg = if s.max_tier <= 2 {
                self.sprites.bg_meadow.as_ref()
            } else if s.max_tier <= 4 {
                self.sprites.bg_street.as_ref()
            } else {
                self.sprites.bg_city.as_ref()
            };
            g.draw_bg(bg, Color::from_hex(0x6BAA5A));
            crate::ui::fx::draw_tier_vignette(g, s.max_tier);

            // живой мир: плывущие облачка, кризисный дождь, налоговые каникулы
            if self.fx.quality > 0 {
                for c in 0..5 {
                    let speed = 5.5 + c as f64 * 1.3;
                    let cx = ((now * speed + c as f64 * 280.0) as f32 % (W + 260.0)) - 130.0;
                    let cy = 148.0 + (c % 3) as f32 * 16.0 + (now * 0.6 + c as f64).sin() as f32 * 4.0;
                    let puff = 18.0 + (c % 3) as f32 * 6.0;
                    let a = 0.10 + (c % 2) as f32 * 0.06;
                    g.circle(cx, cy, puff, Color { a, ..pal::WHITE });
                    g.circle(cx + puff, cy - 5.0, puff + 4.0, Color { a, ..pal::WHITE });
                    g.circle(cx + puff * 2.0, cy + 3.0, puff * 0.8, Color { a, ..pal::WHITE });
                }
            }
            if s.ev.crisis_left > 0 {
                g.rect(0.0, 140.0, W, 476.0, Color::new(0.08, 0.14, 0.28, 0.16));
                let drops = if self.fx.quality > 0 { 28 } else { 12 };
                for i in 0..drops {
                    let rx = ((i as f32 * 47.0) + (now * 110.0) as f32) % W;
                    let ry = 144.0 + (((now * 460.0) as f32 + i as f32 * 83.0) % 460.0);
                    g.line(rx, ry, rx - 6.0, ry + 18.0, 1.5, Color::new(0.72, 0.85, 1.0, 0.35));
                }
            } else if s.t < s.ev.tax_until {
                g.rect_line(2.0, 144.0, W - 4.0, 470.0, 3.0, Color { a: 0.45, ..pal::GOLD });
            }
            self.fx.draw_world_ambience(g, s.t, s.p.free, s.ev.crisis_left > 0, now);
            g.vignette_v(0.0, 96.0, 0.42, 0.0);

            // --- верхний HUD ---
            g.ribbon_logo(
                18.0,
                8.0,
                210.0,
                70.0,
                "МОНЕТОПОЛИС",
                if s.rivals.is_empty() { "одиночный забег" } else { "улица соперников" },
            );

            let (cc, cscale) = self.fl[0].style(pal::GOLD, cb);
            let cf = s.last.cashflow;
            let exp = s.last.expenses.max(s.lv());
            let nw = s.net_worth();
            let cash_dir = if self.fl[0].dir > 0.0 { 1 } else if self.fl[0].dir < 0.0 { -1 } else { 0 };
            let cf_dir = if cf > 0.5 { 1 } else if cf < -0.5 { -1 } else { 0 };
            self.draw_chip(
                g,
                236.0,
                8.0,
                188.0,
                self.sprites.ic_coin.as_ref(),
                pal::GOLD,
                pal::GOLD,
                "ДЕНЬГИ",
                &money_short(self.fl[0].shown),
                cc,
                cash_dir,
                cscale,
            );
            self.draw_chip(
                g,
                432.0,
                8.0,
                188.0,
                self.sprites.ic_flow.as_ref(),
                pal::signed_c(cf, cb),
                pal::signed_c(cf, cb),
                "ПОТОК",
                &format!("{}/мес", signed(cf)),
                pal::signed_c(cf, cb),
                cf_dir,
                1.0,
            );
            self.draw_chip(
                g,
                628.0,
                8.0,
                168.0,
                self.sprites.ic_expense.as_ref(),
                pal::loss_c(cb),
                pal::loss_c(cb),
                "РАСХОДЫ",
                &format!("{}/мес", money_short(exp)),
                pal::loss_glow_c(cb),
                0,
                1.0,
            );

            // Чип ЧС со спарклайном (нулевые аллокации по срезу истории)
            g.hud_capsule(804.0, 8.0, 174.0, 70.0, pal::BILLS);
            g.text("ЧИСТ. СТОИМ.", 816.0, 14.0, 11.0, pal::CONCRETE);
            g.text(&money_short(nw), 816.0, 28.0, 18.0, pal::CREAM);
            let hlen = s.history.len();
            if hlen >= 2 {
                let pts = &s.history[hlen.saturating_sub(24)..];
                let mut mn = f64::INFINITY;
                let mut mx = f64::NEG_INFINITY;
                for h in pts {
                    mn = mn.min(h.nw);
                    mx = mx.max(h.nw);
                }
                let span = (mx - mn).max(1.0);
                let ref_nw = pts.get(pts.len().saturating_sub(13)).map(|h| h.nw).unwrap_or(pts[0].nw);
                let scol = if nw >= ref_nw { pal::gain_c(cb) } else { pal::loss_c(cb) };
                for i in 1..pts.len() {
                    let x1 = 816.0 + (i - 1) as f32 / (pts.len() - 1) as f32 * 148.0;
                    let x2 = 816.0 + i as f32 / (pts.len() - 1) as f32 * 148.0;
                    let y1 = 68.0 - ((pts[i - 1].nw - mn) / span) as f32 * 15.0;
                    let y2 = 68.0 - ((pts[i].nw - mn) / span) as f32 * 15.0;
                    g.line(x1, y1, x2, y2, 2.2, scol);
                }
            }

            // Дата + полоска тика месяца + ТОП + Пауза
            g.hud_capsule(984.0, 8.0, 114.0, 70.0, pal::BLUE);
            g.draw_icon(self.sprites.ic_calendar.as_ref(), 992.0, 18.0, 24.0, pal::BLUE);
            g.text(&format!("Мес. {}", s.t), 1020.0, 18.0, 16.0, pal::CREAM);
            g.text(&format!("{} · г.{}", month_short_ru(s.t), s.t / 12 + 1), 1020.0, 40.0, 12.0, pal::CONCRETE);
            g.panel_r(994.0, 62.0, 94.0, 4.0, 2.0, pal::INK);
            if self.paused {
                g.panel_r(994.0, 62.0, 94.0, 4.0, 2.0, pal::GOLD_DARK);
            } else if self.fast_skip {
                let sw = 28.0 + ((now * 160.0) as f32 % 66.0);
                g.panel_r(994.0, 62.0, sw.min(94.0), 4.0, 2.0, pal::GOLD);
            } else {
                let step = (self.d.bal.speeds_sec_per_tick[self.speed] as f32).max(0.01);
                let tf = (self.acc / step).clamp(0.0, 1.0);
                g.panel_r(994.0, 62.0, (94.0 * tf).max(4.0), 4.0, 2.0, pal::gain_c(cb));
            }

            if g.cartoon_button(
                "ТОП",
                self.sprites.ic_trophy.as_ref(),
                1104.0,
                10.0,
                82.0,
                62.0,
                !overlay_open && !s.rivals.is_empty(),
                pal::PAPER,
                if self.show_board { pal::GOLD } else { pal::BLUE },
                pal::INK,
            ) {
                cmds.push(UiCmd::PlayClick(0.7));
                cmds.push(UiCmd::ToggleBoard(!self.show_board));
            }
            let pause = pause_rect();
            if g.cartoon_button(
                if self.paused { "ПУСК" } else { "ПАУЗА" },
                None,
                pause.x,
                pause.y,
                pause.w,
                pause.h,
                !overlay_open,
                if self.paused { pal::GOLD } else { pal::BLUE_DARK },
                pal::GOLD,
                if self.paused { pal::INK } else { pal::WHITE },
            ) {
                cmds.push(UiCmd::PlayClick(0.7));
                cmds.push(UiCmd::TogglePause);
            }
            if !overlay_open {
                self.veil_if_down(g, pause, 0.0);
            }

            // полоска скоростей и «До события»
            for (i, sp_lbl) in SPEEDS.iter().enumerate() {
                let r = speed_rect(i);
                let en = !overlay_open && self.speed_enabled(i);
                let active = self.speed == i && !self.paused && !self.fast_skip;
                if g.button(
                    sp_lbl,
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    en,
                    if active { pal::BLUE } else { Color { a: 0.88, ..pal::NAVY_DEEP } },
                ) {
                    cmds.push(UiCmd::PlayClick(0.6));
                    cmds.push(UiCmd::SetSpeed(i));
                }
            }
            if !overlay_open && is_mouse_button_down(MouseButton::Left) {
                let speeds = [speed_rect(0), speed_rect(1), speed_rect(2), speed_rect(3)];
                let p = g.mouse - g.shake;
                if let Some(i) = input::resolve(&speeds, p.x, p.y, 0.0) {
                    if self.speed_enabled(i) {
                        let r = speeds[i];
                        self.veil_rect(g, r.x, r.y, r.w, r.h);
                    }
                }
            }
            let skip = skip_rect();
            if g.button(
                "До события »",
                skip.x,
                skip.y,
                skip.w,
                skip.h,
                !overlay_open,
                if self.fast_skip { pal::GOLD } else { pal::BLUE_DARK },
            ) {
                cmds.push(UiCmd::PlayClick(0.6));
                cmds.push(UiCmd::ToggleFastSkip);
            }
            let menu = menu_rect();
            if g.button("Меню", menu.x, menu.y, menu.w, menu.h, !overlay_open, pal::NAVY_DEEP) {
                cmds.push(UiCmd::PlayClick(0.6));
                cmds.push(UiCmd::SetScreen(Screen::Menu));
            }
            let opps = self.main_opportunities(s);
            for (k, (act, lbl, col)) in opps.into_iter().enumerate() {
                if g.button(&lbl, 656.0 + k as f32 * 108.0, 83.0, 104.0, 22.0, !overlay_open, col) {
                    cmds.push(UiCmd::TriggerOpp(act));
                }
            }

            // бар крысиных бегов / империи с плавной интерполяцией
            if !s.p.free {
                let raw_prog = s.exit_progress().min(1.0) as f32;
                g.progress_bar(
                    18.0,
                    109.0,
                    962.0,
                    30.0,
                    self.bar_prog_shown,
                    if raw_prog >= 1.0 { pal::gain_c(cb) } else { pal::GOLD_DARK },
                    pal::GOLD_DARK,
                    now,
                );
                g.circle(34.0, 124.0, 14.0, pal::INK);
                g.circle(34.0, 124.0, 12.0, pal::NAVY_HUD);
                g.draw_icon(self.sprites.ic_wheel.as_ref(), 22.0, 112.0, 24.0, pal::GOLD);
                let gap = (s.lv() - s.last.passive_test).max(0.0);
                g.text(
                    &format!(
                        "Крысиные бега: пассив {} из {} · до выхода {}/мес",
                        money(s.last.passive_test.max(0.0)),
                        money(s.lv()),
                        money(gap)
                    ),
                    56.0,
                    116.0,
                    14.0,
                    pal::WHITE,
                );
                for k in 0..3u32 {
                    let px = 834.0 + k as f32 * 14.0;
                    g.circle(px, 124.0, 5.5, pal::INK);
                    g.circle(px, 124.0, 4.0, if k < s.p.exit_streak { pal::gain_c(cb) } else { pal::PANEL });
                }
            } else {
                let next = (s.max_tier + 1).min(8);
                let win_n = self.d.bal.rules.win_countries.max(1);
                let hold_need = self.d.bal.rules.win_hold_ticks.max(1);
                let t = if s.max_tier >= 8 {
                    let have = s.countries();
                    if have >= win_n {
                        format!("Страны {have}/{win_n} · удержание {} из {hold_need}", s.countries_hold)
                    } else {
                        format!("Страны {have}/{win_n} · удержание начнётся с {win_n}")
                    }
                } else {
                    format!(
                        "Империя: до тира {} «{}» — {}",
                        next,
                        self.d.tier(next).name,
                        money_short(s.net_worth())
                    )
                };
                g.progress_bar(18.0, 109.0, 962.0, 30.0, self.bar_prog_shown, pal::PURPLE, pal::PURPLE, now);
                g.text(&t, 32.0, 116.0, 14.0, pal::WHITE);
            }

            let mut px = 18.0f32;
            if s.t < s.ev.salary_pause_until {
                px += g.chip_pill(&format!("Без зарплаты: {} мес.", s.ev.salary_pause_until - s.t), px, 146.0, 13.0, pal::loss_c(cb), pal::WHITE) + 8.0;
            }
            if s.t < s.ev.tax_until {
                px += g.chip_pill(&format!("Налог ×{:.1}: {} мес.", s.ev.tax_mult, s.ev.tax_until - s.t), px, 146.0, 13.0, pal::GOLD_DARK, pal::WHITE) + 8.0;
            }
            if s.t < s.ev.loan_discount_until {
                px += g.chip_pill(&format!("Скидка −{:.0}%: {} мес.", s.ev.loan_discount * 100.0, s.ev.loan_discount_until - s.t), px, 146.0, 13.0, pal::gain_c(cb), pal::WHITE) + 8.0;
            }
            let recover = s.assets.iter().map(|a| a.crisis_left_recover).max().unwrap_or(0);
            if recover > 0 {
                let msg = if s.ev.crisis_left > 0 {
                    format!("Доход ниже ещё {} мес. · возврат {recover} мес.", s.ev.crisis_left)
                } else {
                    format!("Возврат цены ещё {recover} мес.")
                };
                g.chip_pill(&msg, px, 146.0, 13.0, pal::NAVY_HUD, pal::GOLD);
            }
            g.text_r(&format!("Слоты {}/{}", s.assets.len(), s.slots(&self.d)), 968.0, 116.0, 14.0, pal::CREAM);

            // пагинация улицы (по 12 активов)
            let pages = ((s.assets.len().max(1) - 1) / 12) + 1;
            let page = self.board_page.min(pages - 1);
            let start = page * 12;
            let on_page = s.assets.len().saturating_sub(start).min(12);

            // три квартальные улицы под рядами зданий + живой трафик
            for row_y in [292.0f32, 413.0, 538.0] {
                g.panel_r(286.0, row_y - 11.0, 600.0, 22.0, 10.0, Color { a: 0.20, ..pal::INK });
                g.panel_r(292.0, row_y - 6.0, 588.0, 12.0, 6.0, Color { a: 0.14, ..pal::PAPER_SHADE });
            }
            self.fx.draw_street_traffic(g, on_page, s.max_tier, self.city_t);

            // активы игрока на доске (сверху-вниз по рядам)
            let mut visible: Vec<(usize, &rdg_core::model::Owned, Vec2)> = s.assets.iter()
                .enumerate()
                .skip(start)
                .take(12)
                .map(|(idx, a)| (idx, a, board_pad(idx - start)))
                .collect();
            visible.sort_by(|a, b| a.2.y.total_cmp(&b.2.y));

            let mut hovered_asset: Option<(usize, Vec2)> = None;
            for (idx, a, p) in visible {
                let pop = self
                    .appear
                    .iter()
                    .find(|(id, _)| *id == a.id)
                    .map(|(_, t)| ((now - t) / 0.35).clamp(0.0, 1.0) as f32)
                    .unwrap_or(1.0);
                if pop <= 0.0 {
                    continue;
                }
                let def = self.d.asset_def(&a.kind);
                let name = def.map(|d| d.name.as_str()).unwrap_or("?");
                let boom = a.timers.iter().any(|t| t.lucky && t.until > s.t);
                let leased = a.lease_until > s.t;
                let locked = s.t < a.locked_until;
                let can_up = s.can_upgrade(&self.d, a.id).is_ok();
                let hov = self.draw_building(
                    g,
                    p.x,
                    p.y,
                    &a.kind,
                    a.tier,
                    a.level,
                    name,
                    a.last_cf,
                    a.last_vacant,
                    s.ev.crisis_left > 0,
                    boom,
                    leased,
                    locked,
                    can_up,
                    pop,
                    now,
                );
                if hov && !overlay_open {
                    hovered_asset = Some((idx, p));
                    if g.clicked {
                        cmds.push(UiCmd::InspectAsset(a.id));
                        cmds.push(UiCmd::PlayClick(0.7));
                    }
                }
            }

            // пустой слот [+] или 1-клик освобождения слота
            if s.assets.len() >= s.slots(&self.d) && on_page < 12 {
                let p = board_pad(on_page);
                let hov = !overlay_open && g.hover(p.x - 78.0, p.y - 58.0, 156.0, 64.0);
                g.cartoon_panel(
                    p.x - 78.0,
                    p.y - 58.0,
                    156.0,
                    64.0,
                    if hov { pal::BLUE_DARK } else { pal::INK },
                    if hov { pal::BLUE } else { pal::GOLD },
                );
                g.text_c("Слоты полные", p.x, p.y - 50.0, 13.0, pal::GOLD);
                g.text_c("Продать мелкий?", p.x, p.y - 32.0, 12.0, pal::CREAM);
                g.text_c("Клик — освободить", p.x, p.y - 16.0, 11.5, pal::gain_glow_c(cb));
                if hov && g.clicked {
                    cmds.push(UiCmd::PlayClick(0.7));
                    if let Some((wid, _, _)) = self.weakest_sellable(s) {
                        cmds.push(UiCmd::OpenSell(wid));
                    } else {
                        cmds.push(UiCmd::SetPortTab(0));
                        cmds.push(UiCmd::SetScreen(Screen::Portfolio));
                    }
                }
            } else if on_page < 12 && s.assets.len() < s.slots(&self.d) {
                let p = board_pad(on_page);
                let hov = !overlay_open && g.hover(p.x - 32.0, p.y - 54.0, 64.0, 60.0);
                let pulse = (now * 3.0).sin() as f32 * 0.15 + 0.85;
                g.cartoon_panel(
                    p.x - 30.0,
                    p.y - 52.0,
                    60.0,
                    52.0,
                    if hov { pal::BLUE_DARK } else { Color { a: 0.85 * pulse, ..pal::INK } },
                    pal::GOLD,
                );
                g.text_c("+", p.x, p.y - 46.0, 26.0, pal::GOLD);
                g.text_c("Купить", p.x, p.y - 20.0, 11.0, pal::CREAM);
                if hov && g.clicked {
                    cmds.push(UiCmd::PlayClick(0.7));
                    cmds.push(UiCmd::OpenMarket { tier: None, sel: None, traps: false });
                }
            }

            if pages > 1 {
                if g.button("<", 256.0, 566.0, 34.0, 30.0, !overlay_open && page > 0, pal::INK) {
                    cmds.push(UiCmd::SetBoardPage(page - 1));
                }
                g.panel(296.0, 566.0, 74.0, 30.0, pal::INK);
                g.text_c(&format!("{}/{}", page + 1, pages), 333.0, 572.0, 15.0, pal::CREAM);
                if g.button(">", 376.0, 566.0, 34.0, 30.0, !overlay_open && page + 1 < pages, pal::INK) {
                    cmds.push(UiCmd::SetBoardPage(page + 1));
                }
            }
            if s.assets.len() >= s.slots(&self.d) && on_page >= 12 {
                g.text("Слоты полные. Продайте мелкий, чтобы взять крупнее.", 430.0, 572.0, 14.0, pal::GOLD);
            }

            // туториал первых минут
            if !self.settings.tutorial_done {
                let msg = if s.assets.is_empty() {
                    "Совет: нажмите «РЫНОК» (или M) и купите первый ларёк!"
                } else if !s.p.free && s.assets.len() <= 2 {
                    "Кликните по зданию на карте, чтобы улучшить его! Цель — пассив > расходов 3 мес."
                } else {
                    ""
                };
                if !msg.is_empty() {
                    g.cartoon_panel(256.0, 152.0, 628.0, 40.0, pal::INK, pal::GOLD);
                    g.text(msg, 272.0, 164.0, 14.0, pal::GOLD);
                    if g.button("Ок", 836.0, 158.0, 36.0, 28.0, !overlay_open, pal::BLUE) {
                        cmds.push(UiCmd::DismissTutorial);
                    }
                }
            }

            // ховер-тултип актива
            if let Some((idx, p)) = hovered_asset {
                let a = &s.assets[idx];
                let nm = self.d.asset_def(&a.kind).map(|d| d.name.as_str()).unwrap_or("?");
                let tx = (p.x - 115.0).clamp(256.0, 720.0);
                let ty = (p.y - 168.0).max(150.0);
                let max_lvl = self.d.max_upgrade_level();
                let up_ok = s.can_upgrade(&self.d, a.id).is_ok();
                g.cartoon_panel(tx, ty, 248.0, 82.0, pal::INK, pal::GOLD);
                g.text(
                    &format!("T{} · Ур.{}/{} · {}", a.tier, a.level, max_lvl, truncate_str(nm, 15)),
                    tx + 12.0,
                    ty + 10.0,
                    13.0,
                    pal::GOLD,
                );
                g.text(
                    &format!("Цена: {} · ДП: {}/мес", money_short(a.value), signed(a.last_cf)),
                    tx + 12.0,
                    ty + 32.0,
                    12.0,
                    pal::CREAM,
                );
                let st = if a.level >= max_lvl {
                    "Флагман · клик для управления"
                } else if up_ok {
                    "Клик — улучшить и управлять"
                } else {
                    "Клик — карточка объекта"
                };
                g.text(st, tx + 12.0, ty + 53.0, 12.0, if up_ok { pal::GOLD } else { pal::MUTED });
            }

            // герой на переднем плане слева с мягким дыханием и живым статусом
            let bob = (now * 2.2).sin() as f32 * 2.5;
            let card_warn = s.p.card > 0.5 * s.card_limit(&self.d).max(1.0);
            let (hero_lbl, hero_col) = if s.p.free {
                ("Свобода!", pal::GOLD)
            } else if card_warn {
                ("Долг карты!", pal::loss_glow_c(cb))
            } else {
                ("Это вы", pal::GOLD)
            };
            g.character(self.sprites.hero_back.as_ref(), 138.0, 584.0 + bob, 366.0);
            g.cartoon_panel(58.0, 582.0, 160.0, 32.0, pal::INK, hero_col);
            g.text_c(hero_lbl, 138.0, 590.0, 15.0, hero_col);

            // соперники справа
            self.draw_rivals_panel(g, s, overlay_open, &mut cmds);

            // нижняя навигация
            g.vignette_v(600.0, 120.0, 0.0, 0.44);
            let nav = bottom_rects();
            if g.cartoon_button(
                "РЫНОК",
                self.sprites.ic_market.as_ref(),
                nav[0].x,
                nav[0].y,
                nav[0].w,
                nav[0].h,
                !overlay_open,
                pal::PAPER_WARM,
                pal::gain_c(cb),
                pal::INK,
            ) {
                cmds.push(UiCmd::PlayClick(0.7));
                cmds.push(UiCmd::OpenMarket { tier: None, sel: None, traps: false });
            }
            if s.market.iter().any(|l| l.special && l.tier <= s.max_tier) {
                g.chip_pill(
                    "-25%",
                    nav[0].x + nav[0].w - 64.0,
                    nav[0].y - 10.0,
                    11.0,
                    pal::gain_c(cb),
                    pal::WHITE,
                );
            }
            if g.cartoon_button(
                "ПОРТФЕЛЬ",
                self.sprites.ic_portfolio.as_ref(),
                nav[1].x,
                nav[1].y,
                nav[1].w,
                nav[1].h,
                !overlay_open,
                pal::PAPER_WARM,
                pal::BLUE,
                pal::INK,
            ) {
                cmds.push(UiCmd::PlayClick(0.7));
                cmds.push(UiCmd::SetPortTab(0));
                cmds.push(UiCmd::SetScreen(Screen::Portfolio));
            }
            if g.cartoon_button(
                "СОБЫТИЯ",
                self.sprites.ic_events.as_ref(),
                nav[2].x,
                nav[2].y,
                nav[2].w,
                nav[2].h,
                !overlay_open,
                pal::PAPER_WARM,
                pal::GOLD_DARK,
                pal::INK,
            ) {
                cmds.push(UiCmd::PlayClick(0.7));
                cmds.push(UiCmd::SetScreen(Screen::Events));
                cmds.push(UiCmd::ClearUnread);
            }
            if self.unread > 0 {
                g.circle(940.0, 638.0, 14.0, pal::INK);
                g.circle(940.0, 638.0, 12.0, pal::loss_c(cb));
                g.text_c(&format!("{}", self.unread.min(99)), 940.0, 630.0, 13.0, pal::WHITE);
            }

            g.panel_r(970.0, 632.0, 294.0, 72.0, 16.0, Color { a: 0.86, ..pal::INK });
            g.panel_r(972.0, 634.0, 290.0, 68.0, 14.0, Color { a: 0.88, ..pal::NAVY_DEEP });
            g.text(
                if self.audio.muted {
                    "Звук выкл (N)"
                } else if self.audio.loaded == 0 {
                    "Звук недоступен"
                } else {
                    "Звук вкл (N)"
                },
                988.0,
                642.0,
                13.5,
                pal::CREAM,
            );
            g.text_r(
                &format!("Ст.{} · Инф.{}", pct(s.m.base), pct(s.m.pi)),
                1250.0,
                643.0,
                11.5,
                pal::GOLD,
            );
            g.text(
                if self.paused {
                    "ПАУЗА (пробел)"
                } else if self.fast_skip {
                    "Промотка до события..."
                } else {
                    "Пробел — пауза · F — промот · U — улучш."
                },
                988.0,
                666.0,
                12.0,
                if self.paused || self.fast_skip { pal::GOLD } else { pal::CONCRETE },
            );
            if !self.save_ok {
                g.text("Сохранение недоступно", 988.0, 686.0, 12.0, pal::loss_glow_c(cb));
            }

            if self.show_board {
                self.draw_leaderboard(g, s, now, &mut cmds);
            }
        }
        self.exec_cmds(cmds);
    }

    fn draw_rivals_panel(&self, g: &Gfx, s: &State, overlay_open: bool, cmds: &mut Vec<UiCmd>) {
        if s.rivals.is_empty() {
            g.cartoon_panel(986.0, 148.0, 280.0, 96.0, pal::INK, pal::BILLS);
            g.text("Режим «Только я»", 1006.0, 170.0, 17.0, pal::CREAM);
            g.text("Соперники отключены", 1006.0, 198.0, 14.0, pal::MUTED);
            return;
        }
        let rows = s.leaderboard();
        let h = (456.0 / s.rivals.len().max(1) as f32).min(114.0);
        for (i, r) in s.rivals.iter().enumerate() {
            let y = 146.0 + i as f32 * (h + 4.0);
            let hov = !overlay_open && g.hover(986.0, y, 280.0, h - 2.0);
            let rank = rows.iter().position(|x| x.rival_index == Some(i)).map(|p| p + 1).unwrap_or(i + 1);
            let arch = rdg_core::rivals::archetype_of(&r.look);
            let arch_col = match arch {
                "business" => pal::PURPLE,
                "coder" => pal::BLUE,
                "tycoon" => pal::GOLD_DARK,
                "teacher" => pal::BILLS,
                _ => pal::BRICK,
            };
            let border = if rank == 1 { pal::GOLD } else { arch_col };
            g.cartoon_panel(
                986.0,
                y,
                280.0,
                h - 2.0,
                if hov { pal::BLUE_DARK } else { pal::NAVY_DEEP },
                border,
            );
            g.panel_r(1078.0, y + 7.0, 180.0, 22.0, 7.0, arch_col);

            g.circle(1036.0, y + h * 0.52, (h * 0.36).min(36.0), pal::INK);
            g.circle(1036.0, y + h * 0.52, (h * 0.36).min(36.0) - 2.0, pal::NAVY_HUD);
            let foot = y + h - 10.0;
            g.character(self.sprites.rival(&r.look), 1036.0, foot, (h - 18.0).clamp(50.0, 88.0));

            let rank_fill = match rank { 1 => pal::GOLD, 2 => pal::CONCRETE, _ => pal::BLUE };
            let rank_txt = if rank <= 2 { pal::INK } else { pal::WHITE };
            g.circle(1002.0, y + 18.0, 12.0, pal::INK);
            g.circle(1002.0, y + 18.0, 10.0, rank_fill);
            g.text_c(&format!("{rank}"), 1002.0, y + 10.0, 12.0, rank_txt);

            g.text(&r.name, 1084.0, y + 10.0, 14.0, if arch == "teacher" { pal::INK } else { pal::WHITE });
            g.text(
                rdg_core::rivals::personality_name(&r.personality).as_str(),
                1084.0,
                y + 34.0,
                12.0,
                pal::CONCRETE,
            );
            let distressed = !r.bankrupt && s.rival_ask_mult(&self.d, r) < 1.0;
            let st = if r.bankrupt {
                "банкрот"
            } else if distressed {
                "распродажа -8%"
            } else if r.p.free {
                "на свободе"
            } else {
                "в бегах"
            };
            g.text(
                &format!("{} · {}", money_short(r.net_worth()), st),
                1084.0,
                y + 54.0,
                13.0,
                if r.bankrupt { pal::loss_glow_c(g.colorblind) } else if distressed { pal::gain_glow_c(g.colorblind) } else { pal::GOLD },
            );
            if h >= 84.0 && !r.bankrupt {
                let (frac, pcol) = if r.p.free {
                    let f = if r.max_tier >= 8 {
                        (r.assets.iter().filter(|a| a.tier == 8).count() as f32 / 3.0).min(1.0)
                    } else {
                        r.max_tier as f32 / 8.0
                    };
                    (f, pal::PURPLE)
                } else {
                    ((r.last.passive_test / r.lv().max(1.0)).clamp(0.0, 1.0) as f32, pal::GOLD)
                };
                g.panel_r(1084.0, y + h - 18.0, 170.0, 8.0, 4.0, pal::INK);
                if frac > 0.02 {
                    g.panel_r(1085.0, y + h - 17.0, (168.0 * frac).max(6.0), 6.0, 3.0, pcol);
                }
            }
            if hov && g.clicked {
                cmds.push(UiCmd::OpenRivalDossier(i));
            }
            if let Some(sp) = &r.speech {
                if s.t.saturating_sub(sp.t) <= 4 && !sp.text.is_empty() {
                    let lines = wrap(g, &sp.text, 13.0, 218.0);
                    let bw = lines.iter().map(|l| g.text_w(l, 13.0)).fold(0.0f32, f32::max) + 24.0;
                    let bh = (lines.len() as f32 * 16.0 + 14.0).max(34.0);
                    g.speech_bubble(986.0 - bw - 14.0, y + 8.0, bw, bh, true);
                    for (li, line) in lines.iter().enumerate() {
                        g.text(line, 986.0 - bw - 2.0, y + 15.0 + li as f32 * 16.0, 13.0, pal::INK);
                    }
                }
            }
        }
    }

    fn draw_leaderboard(&self, g: &Gfx, s: &State, now: f64, cmds: &mut Vec<UiCmd>) {
        let cb = g.colorblind;
        let (alpha, dy) = modal_pop((now - self.overlay_t) as f32);
        g.rect(0.0, 0.0, W, H, Color { a: 0.65 * alpha, ..pal::BG });
        g.cartoon_panel_alpha(176.0, 74.0 + dy, 928.0, 562.0, pal::INK, pal::GOLD, alpha);
        g.text_c_outlined("РЕЙТИНГ УЛИЦЫ", W / 2.0, 92.0 + dy, 30.0, pal::GOLD, pal::INK);
        let hint = !self.settings.board_hint_done;
        if hint {
            g.panel_r(200.0, 128.0 + dy, 880.0, 36.0, 8.0, pal::NAVY_DEEP);
            g.text("Место считают по чистой стоимости. Карточка справа или клавиша R.", 216.0, 136.0 + dy, 15.0, pal::CREAM);
            if g.button("Понятно", 968.0, 132.0 + dy, 96.0, 28.0, true, pal::BLUE) {
                cmds.push(UiCmd::DismissBoardHint);
            }
        }
        let head_y = (if hint { 174.0 } else { 146.0 }) + dy;
        let row0 = (if hint { 198.0 } else { 172.0 }) + dy;
        let budget = if hint { 320.0 } else { 360.0 };
        g.text("место", 210.0, head_y, 14.0, pal::MUTED);
        g.text("игрок", 300.0, head_y, 14.0, pal::MUTED);
        g.text("характер", 560.0, head_y, 14.0, pal::MUTED);
        g.text("чистая стоимость", 760.0, head_y, 14.0, pal::MUTED);
        g.text("пассив / мес", 960.0, head_y, 14.0, pal::MUTED);
        let rows = s.leaderboard();
        let row_h = (budget / rows.len().max(1) as f32).min(64.0);
        for (k, row) in rows.iter().enumerate() {
            let y = row0 + k as f32 * (row_h + 6.0);
            let rhov = !row.is_player && g.hover(200.0, y, 880.0, row_h);
            g.panel_r(
                200.0,
                y,
                880.0,
                row_h,
                10.0,
                if row.is_player { pal::BLUE_DARK } else if rhov { pal::NAVY_HUD } else { pal::PANEL },
            );
            if rhov && g.clicked {
                if let Some(ri) = row.rival_index {
                    cmds.push(UiCmd::ToggleBoard(false));
                    cmds.push(UiCmd::OpenRivalDossier(ri));
                    return;
                }
            }
            g.text(&format!("{}", k + 1), 220.0, y + row_h * 0.28, 22.0, pal::GOLD);
            if row.is_player {
                g.character(self.sprites.hero_mood(row.free, false, row.bankrupt), 340.0, y + row_h - 2.0, row_h - 6.0);
            } else {
                g.character(self.sprites.rival(&row.look), 340.0, y + row_h - 2.0, row_h - 6.0);
            }
            g.text(&row.name, 390.0, y + 8.0, 18.0, pal::CREAM);
            let st = if row.bankrupt { "банкрот" } else if row.free { "свобода" } else { "крысиные бега" };
            g.text(st, 390.0, y + 32.0, 13.0, pal::MUTED);
            g.text(
                &if row.is_player { "Вы".into() } else { rdg_core::rivals::personality_name(&row.personality) },
                560.0,
                y + 9.0,
                15.0,
                pal::CONCRETE,
            );
            let port_assets: &[rdg_core::model::Owned] = if row.is_player {
                &s.assets
            } else if let Some(ri) = row.rival_index {
                &s.rivals[ri].assets
            } else {
                &[]
            };
            let summary = if let Some(best) = port_assets
                .iter()
                .max_by(|a, b| a.tier.cmp(&b.tier).then(a.level.cmp(&b.level)).then(a.value.total_cmp(&b.value)))
            {
                let bname = self.d.asset_def(&best.kind).map(|x| x.name.as_str()).unwrap_or("");
                format!(
                    "{} акт. · T{} Ур.{} {}",
                    port_assets.len(),
                    best.tier,
                    best.level,
                    truncate_str(bname, 12)
                )
            } else {
                "Пока без активов".into()
            };
            g.text(&summary, 560.0, y + 32.0, 12.0, pal::MUTED);
            g.text(&money(row.nw), 760.0, y + 18.0, 17.0, pal::GOLD);
            g.text(&format!("{}/мес", signed(row.passive)), 960.0, y + 18.0, 15.0, pal::signed_c(row.passive, cb));
        }
        if g.cartoon_button("Закрыть", None, W / 2.0 - 120.0, 566.0 + dy, 240.0, 48.0, true, pal::PAPER, pal::BLUE, pal::INK) {
            cmds.push(UiCmd::PlayClick(0.7));
            cmds.push(UiCmd::ToggleBoard(false));
        }
    }
}
