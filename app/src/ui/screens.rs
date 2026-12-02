//! Вспомогательные экраны: заставка, выбор профессии, рынок, портфель, журнал событий и меню.
use super::{
    back_rect, buy_rect, draw_star_pip, draw_sun_rays, hr, input, line_color, listing_yield,
    money_short, wrap, App, Screen, UiCmd,
};
use crate::ui::audio::Sfx;
use crate::ui::{pal, truncate_str, Gfx, H, W};
use macroquad::prelude::*;
use rdg_core::data::EventKind;
use rdg_core::economy::{trap_monthly_payment, Action, ActionError};
use rdg_core::format::{money, pct, signed};
use std::borrow::Cow;

impl App {
    pub(super) fn header(&self, g: &Gfx, title: &str, cmds: &mut Vec<UiCmd>) {
        g.rect(0.0, 0.0, W, 58.0, pal::NAVY_DEEP);
        g.rect(0.0, 56.0, W, 2.5, pal::GOLD_DARK);
        let back = back_rect();
        let p = g.mouse - g.shake;
        if g.button("« Назад", back.x, back.y, back.w, back.h, true, pal::PANEL)
            || (g.clicked && super::hit_at(p, back, input::PAD))
        {
            cmds.push(UiCmd::LeaveToMain);
        }
        g.text_outlined(title, 156.0, 14.0, 25.0, pal::WHITE, pal::INK);
        let Some(s) = self.s.as_ref() else { return };
        let w1 = g.chip_pill(&format!("Кэш {}", money(s.p.cash)), 812.0, 14.0, 16.0, pal::NAVY_HUD, pal::GOLD);
        let x2 = (812.0 + w1 + 10.0).max(1010.0);
        let w2 = g.chip_pill(&format!("Слоты {}/{}", s.assets.len(), s.slots(&self.d)), x2, 14.0, 16.0, pal::NAVY_HUD, pal::CREAM);
        g.chip_pill(&format!("Мес. {}", s.t), x2 + w2 + 10.0, 14.0, 16.0, pal::BLUE_DARK, pal::WHITE);
    }

    pub(super) fn draw_title(&mut self, g: &Gfx) {
        let now = get_time();
        g.draw_bg(self.sprites.bg_title.as_ref(), pal::BG);
        g.rect(0.0, 646.0, W, 74.0, Color { a: 0.62, ..pal::BG });

        draw_sun_rays(g, 224.0, 480.0, 260.0, now, Color { a: 0.14, ..pal::GOLD });
        let bob = (now * 2.4).sin() as f32 * 3.0;
        g.character(
            self.sprites.hero_happy.as_ref().or(self.sprites.hero_front.as_ref()),
            224.0,
            668.0 + bob,
            336.0,
        );

        g.text_c_outlined("МОНЕТОПОЛИС", W / 2.0, 66.0, 74.0, pal::GOLD, pal::INK);
        g.panel_r(W / 2.0 - 300.0, 154.0, 600.0, 40.0, 18.0, Color { a: 0.85, ..pal::INK });
        g.text_c("от ларька с лимонадом до владения странами", W / 2.0, 163.0, 22.0, pal::PAPER);

        if !self.started {
            let pulse = (now * 3.0).sin() as f32 * 0.15 + 0.85;
            g.cartoon_panel(W / 2.0 - 210.0, 314.0, 420.0, 64.0, pal::INK, pal::GOLD);
            g.text_c("Нажмите, чтобы начать", W / 2.0, 333.0, 26.0, Color { a: pulse, ..pal::PAPER });
            if g.clicked || is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                self.started = true;
                self.audio.play(Sfx::UiClick, 0.8);
            }
            return;
        }

        let cont_t = self.s.as_ref().filter(|s| !s.bankrupt).map(|s| s.t);
        let mut y = 296.0;
        if let Some(t) = cont_t {
            if g.cartoon_button(
                &format!("Продолжить (месяц {t})"),
                self.sprites.ic_coin.as_ref(),
                W / 2.0 - 210.0,
                y,
                420.0,
                64.0,
                true,
                pal::PAPER,
                pal::gain_c(g.colorblind),
                pal::INK,
            ) {
                self.audio.play(Sfx::UiClick, 0.7);
                self.screen = Screen::Main;
                self.sync_flashes(true);
            }
            y += 82.0;
        }
        if g.cartoon_button(
            "Новая игра",
            self.sprites.ic_market.as_ref(),
            W / 2.0 - 210.0,
            y,
            420.0,
            64.0,
            true,
            pal::PAPER,
            pal::BLUE,
            pal::INK,
        ) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Profession;
        }
        if self.settings.wins_count > 0 || self.settings.best_escape_t.is_some() || self.settings.best_nw >= 10_000.0 {
            let esc = self.settings.best_escape_t.map(|t| format!("мес. {t}")).unwrap_or_else(|| "—".into());
            let rec = format!(
                "Побед: {} · Лучший выход: {esc} · Рекорд ЧС: {}",
                self.settings.wins_count,
                money_short(self.settings.best_nw)
            );
            g.cartoon_panel(W / 2.0 - 310.0, 584.0, 620.0, 44.0, pal::NAVY_DEEP, pal::GOLD_DARK);
            g.text_c(&rec, W / 2.0, 597.0, 15.0, pal::GOLD);
        }
        g.text_c(
            "Игра вдохновлена идеями книги «Богатый папа, бедный папа»; не связана с автором и правообладателями.",
            W / 2.0,
            678.0,
            14.0,
            pal::CREAM,
        );
    }

    pub(super) fn draw_profession(&mut self, g: &Gfx) {
        g.draw_bg(self.sprites.bg_title.as_ref(), pal::PANEL);
        g.vignette_v(0.0, H, 0.56, 0.72);
        g.text_c_outlined("Кем вы работаете?", W / 2.0, 32.0, 42.0, pal::GOLD, pal::INK);
        g.text_c("Профессия задаёт зарплату, расходы и порог выхода из крысиных бегов", W / 2.0, 88.0, 19.0, pal::CREAM);
        g.character(self.sprites.hero_happy.as_ref().or(self.sprites.hero_front.as_ref()), 108.0, 138.0, 108.0);

        let mut picked_id: Option<String> = None;
        for (i, p) in self.d.bal.professions.iter().enumerate() {
            let x = 70.0 + i as f32 * 390.0;
            let border = match p.id.as_str() {
                "teacher" => pal::GOLD,
                "courier" => pal::BILLS,
                _ => pal::BLUE,
            };
            g.cartoon_panel(x, 144.0, 360.0, 416.0, pal::PAPER_WARM, border);
            g.panel_r(x + 6.0, 150.0, 348.0, 48.0, 10.0, border);
            g.text_c_outlined(&p.name, x + 180.0, 158.0, 28.0, pal::WHITE, pal::INK);
            let (tag, tcol) = match p.id.as_str() {
                "courier" => ("ХАРДКОР (1)", pal::BRICK),
                "teacher" => ("КЛАССИКА (2)", pal::GOLD_DARK),
                _ => ("СТАРТ+ (3)", pal::BLUE),
            };
            g.chip_pill(tag, x + 124.0, 204.0, 12.0, tcol, pal::WHITE);
            let net = p.salary - self.d.salary_tax(p.salary);
            let rows = [
                ("Зарплата (брутто)", money(p.salary)),
                ("На руки", money(net)),
                ("Жизнь в месяц", money(p.living)),
                ("Свободно в месяц", money(net - p.living)),
                ("Стартовый кэш", money(p.cash)),
                ("Выход: пассив >=", money(p.living)),
            ];
            for (j, (k, v)) in rows.iter().enumerate() {
                let y = 238.0 + j as f32 * 39.0;
                if j % 2 == 0 {
                    g.panel_r(x + 16.0, y - 5.0, 328.0, 30.0, 6.0, pal::PAPER_SHADE);
                }
                g.kv_row(x + 26.0, x + 334.0, y, 17.0, k, v, pal::PANEL, if j == 3 { pal::GAIN_DARK } else { pal::INK });
            }
            if g.cartoon_button(
                "Выбрать",
                None,
                x + 36.0,
                492.0,
                288.0,
                52.0,
                true,
                border,
                pal::INK,
                if border == pal::GOLD { pal::INK } else { pal::WHITE },
            ) {
                picked_id = Some(p.id.clone());
            }
        }
        if let Some(id) = picked_id {
            self.audio.play(Sfx::UiClick, 0.8);
            self.new_game(&id);
            return;
        }
        g.cartoon_panel(290.0, 574.0, 700.0, 58.0, pal::NAVY_DEEP, pal::BILLS);
        g.text("Соперники:", 314.0, 593.0, 19.0, pal::CREAM);
        for (k, (cnt, lbl)) in [(0usize, "Только я"), (3, "3"), (4, "4"), (5, "5")].iter().enumerate() {
            let bx = 446.0 + k as f32 * 130.0;
            let active = self.settings.rivals_count == *cnt;
            if g.button(lbl, bx, 585.0, 118.0, 36.0, true, if active { pal::GOLD } else { pal::BLUE_DARK }) {
                self.audio.play(Sfx::UiClick, 0.6);
                self.settings.rivals_count = *cnt;
                self.save_settings();
            }
        }
        if g.button("« Назад", W / 2.0 - 80.0, 650.0, 160.0, 42.0, true, pal::MUTED) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.screen = Screen::Title;
        }
    }

    pub(super) fn draw_market(&mut self, g: &Gfx) {
        if self.s.is_none() { return; }
        let cb = g.colorblind;
        let now = get_time();
        self.ensure_market_idxs();
        let cards = self.visible_market_cards();

        g.draw_bg(self.sprites.bg_market.as_ref(), pal::PANEL);
        g.rect(0.0, 56.0, W, H - 56.0, Color { a: 0.48, ..pal::BG });

        let mut cmds: Vec<UiCmd> = Vec::new();
        let refresh = self.s.as_ref().unwrap().ticks_to_refresh(&self.d);
        self.header(g, &format!("РЫНОК · обновится через {refresh} мес."), &mut cmds);

        let mut clear_buy_anim = false;
        {
            let Some(s) = self.s.as_ref() else { return };

            for t in 1..=8u8 {
                let x = 16.0 + (t - 1) as f32 * 132.0;
                let open = t <= s.max_tier;
                let lbl = if open { format!("T{t}") } else { format!("  T{t}") };
                let col = if self.market_tier == t && !self.market_traps {
                    pal::GOLD
                } else if open {
                    pal::BLUE
                } else {
                    pal::BLUE_DARK
                };
                if g.button(&lbl, x, 64.0, 124.0, 38.0, true, col) {
                    cmds.push(UiCmd::PlayClick(0.6));
                    cmds.push(UiCmd::SetMarketTier(t));
                }
                if !open {
                    g.draw_lock(x + 28.0, 74.0, 16.0, pal::CONCRETE);
                }
            }
            if g.button("Потребление", 1072.0, 64.0, 192.0, 38.0, true, if self.market_traps { pal::GOLD } else { pal::BRICK }) {
                cmds.push(UiCmd::PlayClick(0.6));
                cmds.push(UiCmd::SetMarketTraps(true));
            }

            if self.market_traps {
                self.draw_traps_inner(g, &mut cmds);
            } else {
                crate::ui::fx::draw_tier_vignette(g, self.market_tier);
                let tc = self.d.tier(self.market_tier);

                // полосатый навес рынка
                g.panel_r(20.0, 113.0, 780.0, 12.0, 6.0, Color { a: 0.32, ..pal::INK });
                for k in 0..16 {
                    let col = if k % 2 == 0 { pal::GAIN_DARK } else { pal::PAPER_WARM };
                    let ax = 20.0 + k as f32 * 48.75;
                    g.panel_r(ax, 106.0, 48.75, 16.0, 7.0, pal::INK);
                    g.panel_r(ax + 1.5, 107.0, 45.75, 13.5, 6.0, col);
                }
                g.panel_r(20.0, 123.0, 780.0, 24.0, 6.0, pal::NAVY_DEEP);
                g.text(
                    &format!(
                        "Т{} · {} · доход {}/мес · кредит до {:.0}% · налог {:.0}%",
                        tc.tier,
                        tc.name,
                        pct(tc.noi_rate),
                        tc.max_ltv * 100.0,
                        tc.tax * 100.0
                    ),
                    28.0,
                    126.0,
                    14.0,
                    pal::CREAM,
                );

                for (k, slbl) in ["Тир", "Цена", "Доход%", "NOI"].iter().enumerate() {
                    if g.button(
                        slbl,
                        820.0 + k as f32 * 82.0,
                        113.0,
                        78.0,
                        26.0,
                        true,
                        if self.market_sort == k as u8 { pal::GOLD } else { pal::INK },
                    ) {
                        cmds.push(UiCmd::PlayClick(0.5));
                        cmds.push(UiCmd::SetMarketSort(k as u8));
                    }
                }
                if g.button(
                    "По карману",
                    1150.0,
                    113.0,
                    114.0,
                    26.0,
                    true,
                    if self.market_affordable_only { pal::GOLD } else { pal::BLUE_DARK },
                ) {
                    cmds.push(UiCmd::PlayClick(0.55));
                    cmds.push(UiCmd::ToggleMarketAffordable);
                }

                if self.market_tier > s.max_tier {
                    g.cartoon_panel(20.0, 156.0, 780.0, 210.0, pal::INK, pal::loss_c(cb));
                    g.draw_lock(48.0, 178.0, 26.0, pal::loss_glow_c(cb));
                    g.text("Тир закрыт", 86.0, 176.0, 30.0, pal::loss_glow_c(cb));
                    let cond = if tc.requires_free {
                        format!("Нужно: выйти из крысиных бегов и чистая стоимость >= {}", money(tc.unlock_nw))
                    } else {
                        format!("Нужно: чистая стоимость >= {}", money(tc.unlock_nw))
                    };
                    g.text(&cond, 48.0, 226.0, 20.0, pal::CREAM);
                    g.text(
                        &format!(
                            "Сейчас: {}{}",
                            money(s.net_worth()),
                            if tc.requires_free && !s.p.free { " · ещё в крысиных бегах" } else { "" }
                        ),
                        48.0,
                        262.0,
                        18.0,
                        pal::CONCRETE,
                    );
                    let prog = (s.net_worth() / tc.unlock_nw.max(1.0)).clamp(0.0, 1.0) as f32;
                    g.panel(48.0, 302.0, 720.0, 20.0, pal::PANEL);
                    g.rect(50.0, 304.0, 716.0 * prog, 16.0, pal::GOLD);
                } else {
                    let med = {
                        let mut r: Vec<f64> = self.market_idxs.iter().map(|&i| listing_yield(&self.d, &s.market[i])).collect();
                        r.sort_by(f64::total_cmp);
                        r.get(r.len() / 2).copied().unwrap_or(1.0)
                    };
                    let compact = self.market_idxs.len() > 6;
                    let prects: Vec<input::HitRect> = cards.iter().map(|c| hr(c.x, c.y, c.w, c.h)).collect();
                    let pointer = g.mouse - g.shake;
                    let winner = input::resolve(&prects, pointer.x, pointer.y, input::PAD);
                    let down = is_mouse_button_down(MouseButton::Left);
                    for (ki, c) in cards.iter().enumerate() {
                        let i = c.index;
                        let l = &s.market[i];
                        let (cx, cy, card_h) = (c.x, c.y, c.h);
                        let hov = g.hover(cx, cy, c.w, card_h);
                        let pressed = down && winner == Some(ki);
                        let sel = self.market_sel == Some(i);
                        let can_sel = s.can_buy(&self.d, i, self.loan_frac);
                        let can_cash = if self.loan_frac > 0.0 && can_sel.is_err() {
                            Some(s.can_buy(&self.d, i, 0.0))
                        } else {
                            None
                        };
                        let sp_pulse = l.special && (now * 3.5).sin() > 0.0;
                        let border = if sel {
                            pal::GOLD
                        } else if hov {
                            pal::BLUE
                        } else if can_sel.is_ok() {
                            pal::gain_c(cb)
                        } else if sp_pulse {
                            pal::GOLD
                        } else {
                            pal::tier(l.tier)
                        };
                        let fill = if sel { Color::from_hex(0xFFF3C4) } else { pal::PAPER };
                        g.cartoon_panel(cx, cy - if hov && !pressed { 2.0 } else { 0.0 }, 250.0, card_h, fill, border);

                        let def_name = self.asset_label(&l.kind);
                        let icon_sz = if compact { 48.0 } else { 76.0 };
                        let (tex, tint) = self.building_look(&l.kind, l.tier);
                        if let Some(tex) = tex {
                            g.draw_sprite_bottom_tint(tex, cx + 44.0, cy + 16.0 + icon_sz, icon_sz, 0.16, tint);
                        } else {
                            g.rect(cx + 14.0, cy + 18.0, icon_sz * 0.7, icon_sz * 0.7, pal::tier(l.tier));
                        }
                        if l.special {
                            draw_star_pip(g, cx + 234.0, cy + 16.0, 5.5, pal::GOLD);
                        }

                        for (j, line) in wrap(g, &def_name, if compact { 14.0 } else { 16.0 }, 152.0).iter().take(2).enumerate() {
                            g.text(line, cx + 84.0, cy + 14.0 + j as f32 * 18.0, if compact { 14.0 } else { 16.0 }, pal::INK);
                        }

                        let price_y = if compact { cy + 56.0 } else { cy + 84.0 };
                        g.draw_icon(self.sprites.ic_coin.as_ref(), cx + 84.0, price_y + 1.0, 22.0, pal::GOLD);
                        g.text(&money(l.ask), cx + 110.0, price_y, if compact { 18.0 } else { 21.0 }, pal::INK);

                        let rate = listing_yield(&self.d, l);
                        let rcol = if rate > med + 1e-12 {
                            pal::gain_c(cb)
                        } else if rate < med - 1e-12 {
                            pal::loss_c(cb)
                        } else {
                            pal::CREAM
                        };
                        g.chip(&format!("{}/мес · {}/год", pct(rate), pct(rate * 12.0)), cx + 10.0, price_y + 30.0, 11.0, rcol);
                        let qcol = if l.quality >= 1.04 {
                            pal::GOLD
                        } else if l.quality <= 0.95 {
                            pal::loss_glow_c(cb)
                        } else {
                            pal::CONCRETE
                        };
                        g.chip(&format!("Кач. {:.0}%", l.quality * 100.0), cx + 168.0, price_y + 30.0, 11.0, qcol);
                        if !compact {
                            if l.special {
                                g.chip(&format!("−{:.0}% ВЫГОДНО", (1.0 - l.ask / l.market_value) * 100.0), cx + 12.0, cy + 136.0, 11.0, pal::gain_c(cb));
                                if let Ok(q) = &can_sel {
                                    g.chip(&format!("{}/мес", signed(q.cashflow)), cx + 148.0, cy + 136.0, 11.0, pal::signed_c(q.cashflow, cb));
                                }
                            } else {
                                match (&can_sel, &can_cash) {
                                    (Ok(q), _) => {
                                        g.chip(&format!("Доступно · {}/мес", signed(q.cashflow)), cx + 12.0, cy + 136.0, 11.0, pal::gain_c(cb));
                                    }
                                    (Err(_), Some(Ok(qc))) => {
                                        g.chip(&format!("За кэш · {}/мес", signed(qc.cashflow)), cx + 12.0, cy + 136.0, 11.0, pal::BLUE);
                                    }
                                    (Err(ActionError::NoSlots | ActionError::NotEnoughCash { .. }), _) => {
                                        let trade = s.best_trade_in(&self.d, i, self.loan_frac)
                                            .or_else(|| (self.loan_frac > 0.0).then(|| s.best_trade_in(&self.d, i, 0.0)).flatten());
                                        if let Some(tq) = trade {
                                            g.chip(&format!("Трейд-ин · {}/мес", signed(tq.cf_delta)), cx + 12.0, cy + 136.0, 11.0, pal::GOLD);
                                        } else if let Err(ActionError::NotEnoughCash { need }) = &can_sel {
                                            g.chip(&format!("Ещё {}", money_short(*need)), cx + 12.0, cy + 136.0, 11.0, pal::CONCRETE);
                                        } else {
                                            g.chip("Слоты полные", cx + 12.0, cy + 136.0, 11.0, pal::GOLD);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        if pressed {
                            self.veil_rect(g, cx, cy, 250.0, card_h);
                        }
                        if g.clicked && winner == Some(ki) {
                            cmds.push(UiCmd::FocusListing(i));
                        }
                    }
                    if self.market_idxs.is_empty() {
                        g.cartoon_panel(20.0, 154.0, 780.0, 80.0, pal::INK, pal::MUTED);
                        let empty_msg = if self.market_affordable_only {
                            "Нет лотов по карману в этом тире — отключите фильтр «По карману»."
                        } else {
                            "Объявления по этому тиру разобраны — новые появятся через несколько месяцев."
                        };
                        g.text(empty_msg, 36.0, 184.0, 16.0, pal::CONCRETE);
                    }
                }

                // прилавок NPC-агента и реакция героя внизу слева
                g.cartoon_panel(20.0, 514.0, 780.0, 192.0, Color::from_hex(0x23293E), pal::GOLD_DARK);
                g.rect(25.0, 646.0, 770.0, 55.0, Color::from_hex(0x6E492F));
                g.rect(25.0, 646.0, 770.0, 7.0, Color::from_hex(0x8D6242));
                let bob = (now * 2.1).sin() as f32 * 2.0;
                if let Some(tex) = &self.sprites.realtor {
                    g.draw_sprite_bottom(tex, 96.0, 652.0 + bob, 132.0, 0.25);
                } else {
                    g.character(None, 96.0, 652.0, 122.0);
                }
                g.panel(44.0, 662.0, 104.0, 24.0, pal::INK);
                g.text_c("АГЕНТ", 96.0, 666.0, 14.0, pal::GOLD);
                g.text("Пока вы здесь, соперники стоят. На улице они снова покупают.", 166.0, 678.0, 15.0, pal::CREAM);

                let bubble_lines = wrap(g, &self.realtor_line, 15.0, 270.0);
                g.speech_bubble(166.0, 532.0, 298.0, 96.0, false);
                for (li, line) in bubble_lines.iter().take(4).enumerate() {
                    g.text(line, 180.0, 544.0 + li as f32 * 20.0, 15.0, pal::INK);
                }

                if let Some((bought_name, at)) = &self.market_buy_anim {
                    let age = (now - *at) as f32;
                    if age < 2.0 {
                        let u = (age / 0.2).clamp(0.0, 1.0);
                        let pop = if age < 0.2 { 0.82 + 0.18 * u + 0.08 * (u * std::f32::consts::PI).sin() } else { 1.0 };
                        let oa = if age > 1.6 { ((2.0 - age) / 0.4).clamp(0.0, 1.0) } else { 1.0 };
                        let pw = 188.0 * pop;
                        let ph = 70.0 * pop;
                        let px = 570.0 - pw * 0.5;
                        let py = 577.0 - ph * 0.5;
                        g.cartoon_panel_alpha(px, py, pw, ph, pal::gain_c(cb), pal::PAPER, oa);
                        g.text_c_outlined("+1 АКТИВ!", 570.0, py + 9.0, 21.0 * pop, Color { a: oa, ..pal::WHITE }, Color { a: oa, ..pal::INK });
                        g.text_c(truncate_str(bought_name, 20), 570.0, py + 41.0, 12.0, Color { a: oa, ..pal::INK });
                        let rise = (1.0 - (age / 0.28).clamp(0.0, 1.0)) * 16.0;
                        g.character(
                            self.sprites.hero_rich.as_ref().or(self.sprites.hero_happy.as_ref()).or(self.sprites.hero_front.as_ref()),
                            728.0,
                            668.0 + bob - rise,
                            146.0,
                        );
                    } else {
                        clear_buy_anim = true;
                    }
                } else {
                    g.character(self.sprites.hero_mood(s.p.free, s.p.card > 0.0, false), 728.0, 668.0 + bob, 138.0);
                    g.text_c("Выбирайте с умом", 574.0, 668.0, 15.0, pal::CREAM);
                    if self.market_tier <= s.max_tier {
                        let scout = s.can_scout(&self.d, self.market_tier);
                        let fee = s.scout_fee(&self.d, self.market_tier).unwrap_or(50.0);
                        if g.cartoon_button(
                            &format!("Новые лоты · {}", money_short(fee)),
                            None,
                            478.0,
                            548.0,
                            198.0,
                            44.0,
                            scout.is_ok(),
                            pal::PAPER_WARM,
                            pal::GOLD,
                            pal::INK,
                        ) {
                            cmds.push(UiCmd::Act(Action::ScoutMarket { tier: self.market_tier }));
                        }
                        g.text_c("Поиск у агента (G)", 577.0, 600.0, 12.0, pal::CONCRETE);
                    }
                }

                // правая панель расчёта
                g.cartoon_panel(820.0, 148.0, 444.0, 558.0, pal::INK, pal::BLUE);
                if let Some(i) = self.market_sel.filter(|&i| i < s.market.len()) {
                    let l = &s.market[i];
                    let def_name = self.asset_label(&l.kind);
                    let upkeep_share = self.d.asset_def(&l.kind).map(|d| d.upkeep_share).unwrap_or(0.3);
                    let (tex, tint) = self.building_look(&l.kind, l.tier);
                    if let Some(tex) = tex {
                        g.draw_sprite_bottom_tint(tex, 854.0, 198.0, 40.0, 0.14, tint);
                    }
                    g.text(truncate_str(&def_name, 28), 884.0, 158.0, 20.0, pal::GOLD);
                    g.text(&format!("T{} · Кач. {:.0}% · двойной клик — купить", l.tier, l.quality * 100.0), 884.0, 182.0, 12.0, pal::CONCRETE);
                    if let Ok(q) = s.quote_buy(&self.d, i, self.loan_frac) {
                        let gross = q.noi / (1.0 - upkeep_share);
                        let mut y = 208.0;
                        for (lbl, val, col) in [
                            ("Цена", money(l.ask), pal::GOLD),
                            ("Доход / Содержание", format!("{} / {}", money_short(gross), money_short(gross - q.noi)), pal::CREAM),
                            ("NOI в месяц", format!("{} (кач. {:.0}%)", money(q.noi), l.quality * 100.0), pal::gain_c(cb)),
                            ("Ставка по кредиту (фикс.)", pct(q.rate), pal::CREAM),
                        ] {
                            g.kv_row(844.0, 1244.0, y, 16.0, lbl, &val, pal::CONCRETE, col);
                            y += 25.0;
                        }
                        if q.max_loan > 0.0 {
                            g.text("Кредит:", 844.0, y, 16.0, pal::CONCRETE);
                            for (k, f) in [0.0, 0.25, 0.5, 0.75, 1.0].iter().enumerate() {
                                let bx = 930.0 + k as f32 * 64.0;
                                if g.button(&format!("{:.0}%", f * 100.0), bx, y - 4.0, 58.0, 30.0, true, if (self.loan_frac - f).abs() < 1e-9 { pal::BLUE } else { pal::BLUE_DARK }) {
                                    cmds.push(UiCmd::PlayClick(0.5));
                                    cmds.push(UiCmd::SetLoanFrac(*f));
                                }
                            }
                        } else {
                            g.text("Кредит на этот тир не выдают", 844.0, y, 16.0, pal::MUTED);
                        }
                        let mut y = y + 36.0;
                        let mut row = |k: &str, v: String, c: Color| {
                            g.kv_row(844.0, 1244.0, y, 15.5, k, &v, pal::CONCRETE, c);
                            y += 23.0;
                        };
                        row("Сумма кредита", money(q.loan), pal::CREAM);
                        row("Проценты в месяц", signed(-q.interest), pal::loss_c(cb));
                        row("Налог в месяц", signed(-q.tax), pal::loss_c(cb));
                        row("Свои деньги + сбор 3%", money(q.cash_needed), pal::GOLD);
                        row("Пассив изменится", format!("{}/мес", signed(q.cashflow)), pal::signed_c(q.cashflow, cb));
                        row("Слоты", format!("{} » {}", s.assets.len(), s.assets.len() + 1), pal::CREAM);
                        row(
                            "Долговая нагрузка (ЛДН)",
                            format!("{:.0}% из 70%", q.dsr_after * 100.0),
                            if q.dsr_after <= 0.70 + 1e-9 { pal::gain_c(cb) } else { pal::loss_c(cb) },
                        );
                        if l.lock > self.d.bal.rules.sell_lock_ticks {
                            row("Продать можно через", format!("{} мес.", l.lock), pal::loss_glow_c(cb));
                        }
                        let (roi_lbl, roi_col) = if q.cashflow > 0.5 && q.cash_needed > 1.0 {
                            let coc = (q.cashflow * 12.0) / q.cash_needed;
                            let pb = q.cash_needed / q.cashflow;
                            (format!("{}/год (~{:.0} мес.)", pct(coc), pb), pal::GOLD)
                        } else {
                            ("Отриц. поток".into(), pal::loss_glow_c(cb))
                        };
                        row("ROI на кэш / окуп.", roi_lbl, roi_col);
                        if !s.p.free && q.cashflow > 0.5 {
                            let gap = (s.lv() - s.last.passive_test).max(1.0);
                            let (free_lbl, free_col) = if s.last.passive_test + q.cashflow >= s.lv() {
                                ("ВЫХОД ИЗ БЕГОВ!".into(), pal::GOLD)
                            } else {
                                let share = (q.cashflow / gap * 100.0).min(999.0);
                                (format!("Покроет {share:.0}% остатка"), pal::gain_glow_c(cb))
                            };
                            row("До свободы", free_lbl, free_col);
                        }

                        let can = s.can_buy(&self.d, i, self.loan_frac);
                        if matches!(can, Err(ActionError::NoSlots | ActionError::NotEnoughCash { .. })) {
                            let trade = s.best_trade_in(&self.d, i, self.loan_frac).map(|q| (q, self.loan_frac))
                                .or_else(|| (self.loan_frac > 0.0).then(|| s.best_trade_in(&self.d, i, 0.0).map(|q| (q, 0.0))).flatten());
                            if let Some((tq, tf)) = trade {
                                let wnm = s.asset(tq.sell_id)
                                    .map(|a| truncate_str(&self.asset_label(&a.kind), 12).to_string())
                                    .unwrap_or_default();
                                let cash_tag = if tf == 0.0 && self.loan_frac > 0.0 { " (кэш)" } else { "" };
                                let tlbl = if tq.net_cash_needed > 0.5 {
                                    format!("Трейд-ин «{wnm}»{cash_tag}: допл. {} ({}/м)", money_short(tq.net_cash_needed), signed(tq.cf_delta))
                                } else {
                                    format!("Трейд-ин «{wnm}»{cash_tag}: +{} в кэш ({}/м)", money_short(-tq.net_cash_needed), signed(tq.cf_delta))
                                };
                                if g.button(&tlbl, 844.0, 592.0, 396.0, 36.0, true, pal::gain_c(cb)) {
                                    cmds.push(UiCmd::TradeInListing { sell_id: tq.sell_id, listing: i, loan_frac: tf });
                                }
                            } else if matches!(can, Err(ActionError::NoSlots)) {
                                if let Some((wid, wnm, proc)) = self.weakest_sellable(s) {
                                    if g.button(&format!("Освободить слот: {wnm} ({})", signed(proc)), 844.0, 594.0, 396.0, 34.0, true, pal::GOLD) {
                                        cmds.push(UiCmd::PlayClick(0.6));
                                        cmds.push(UiCmd::OpenSell(wid));
                                    }
                                }
                            }
                        }
                        let label = match &can {
                            Ok(q) => format!("КУПИТЬ за {}", money(q.cash_needed)),
                            Err(e) => e.text(),
                        };
                        let buy = buy_rect();
                        let pointer = g.mouse - g.shake;
                        let buy_hit = g.cartoon_button(&label, self.sprites.ic_coin.as_ref(), buy.x, buy.y, buy.w, buy.h, can.is_ok(), pal::PAPER, pal::gain_c(cb), pal::INK)
                            || (can.is_ok() && g.clicked && super::hit_at(pointer, buy, input::PAD));
                        if can.is_ok() {
                            self.veil_if_down(g, buy, input::PAD);
                        }
                        if buy_hit {
                            cmds.push(UiCmd::BuyListing(i));
                        }
                    } else {
                        g.text("Не удалось рассчитать покупку.", 848.0, 212.0, 18.0, pal::MUTED);
                    }
                } else {
                    g.text("Выберите объявление слева", 848.0, 178.0, 20.0, pal::MUTED);
                }
            }
        }
        if clear_buy_anim {
            self.market_buy_anim = None;
        }
        self.exec_cmds(cmds);
    }

    fn draw_traps_inner(&self, g: &Gfx, cmds: &mut Vec<UiCmd>) {
        let cb = g.colorblind;
        g.cartoon_panel(20.0, 112.0, 1240.0, 38.0, pal::INK, pal::BRICK);
        g.text("Лавка соблазнов: потребительские покупки — это ПАССИВЫ. Они забирают деньги каждый месяц.", 36.0, 122.0, 18.0, pal::loss_glow_c(cb));
        for (k, tr) in self.d.bal.traps.iter().enumerate() {
            let x = 20.0 + k as f32 * 440.0;
            g.cartoon_panel(x, 164.0, 420.0, 336.0, pal::PAPER, pal::BRICK);
            g.chip("ПАССИВ!", x + 318.0, 178.0, 13.0, pal::loss_glow_c(cb));
            g.text(&tr.name, x + 24.0, 180.0, 22.0, pal::INK);
            let trap_tex = if tr.id == "car" { self.sprites.trap_car.as_ref() } else { self.sprites.trap_vacation.as_ref() };
            if let Some(tex) = trap_tex {
                g.draw_sprite_bottom(tex, x + 78.0, 278.0, if tr.id == "car" { 66.0 } else { 74.0 }, 0.18);
            } else if tr.id == "car" {
                g.panel_r(x + 24.0, 222.0, 96.0, 44.0, 10.0, pal::LOSS);
                g.panel_r(x + 42.0, 208.0, 56.0, 22.0, 8.0, pal::CREAM);
                g.circle(x + 44.0, 268.0, 11.0, pal::INK);
                g.circle(x + 100.0, 268.0, 11.0, pal::INK);
            } else {
                g.circle(x + 68.0, 240.0, 28.0, pal::GOLD);
                g.panel_r(x + 24.0, 256.0, 96.0, 16.0, 8.0, pal::BLUE);
            }
            g.text(&format!("Цена {}", money(tr.price)), x + 150.0, 226.0, 21.0, pal::INK);
            if tr.loan_ticks > 0 {
                let pay = trap_monthly_payment(tr);
                g.text(&format!("В кредит: {}/мес × {} мес.", money(pay), tr.loan_ticks), x + 24.0, 294.0, 17.0, pal::PANEL);
                g.chip(&format!("Расходы {}/мес", signed(-(pay + tr.upkeep))), x + 24.0, 326.0, 16.0, pal::loss_glow_c(cb));
                g.text(&format!("Дешевеет на {:.1}% в месяц", tr.depreciation * 100.0), x + 24.0, 366.0, 16.0, pal::LOSS_DARK);
                g.text("Доход не растёт. Расходы растут.", x + 24.0, 414.0, 15.0, pal::loss_c(cb));
            } else {
                g.chip("Разовая трата, актива не остаётся", x + 24.0, 310.0, 15.0, pal::loss_glow_c(cb));
                g.text("Разовый расход. Доход не растёт.", x + 24.0, 414.0, 15.0, pal::loss_c(cb));
            }
            g.text(&format!("+{} «Статуса» (только косметика)", tr.status), x + 24.0, 388.0, 16.0, pal::PANEL);
            if g.cartoon_button("Купить всё-таки", None, x + 24.0, 436.0, 372.0, 46.0, true, pal::CREAM, pal::BRICK, pal::INK) {
                cmds.push(UiCmd::Act(Action::BuyTrap { trap_id: tr.id.clone() }));
            }
        }
        g.speech_bubble(20.0, 524.0, 1020.0, 68.0, false);
        g.text("Дядя Монти: «Богатые покупают активы. Бедные — расходы. Средний класс — пассивы, думая, что это активы».", 40.0, 540.0, 16.0, pal::INK);
        g.text("Пока вы здесь, соперники стоят. На улице они снова покупают.", 40.0, 564.0, 15.0, pal::PANEL);
        g.character(self.sprites.monty.as_ref(), 1164.0, 636.0, 164.0);
    }

    pub(super) fn draw_portfolio(&mut self, g: &Gfx) {
        if self.s.is_none() { return; }
        let cb = g.colorblind;
        let now = get_time();
        let sub_dy = (1.0 - ((now - self.sub_anim_t) as f32 / 0.14).clamp(0.0, 1.0)).powi(2) * 6.0;
        g.draw_bg(self.sprites.bg_street.as_ref(), pal::PANEL);
        g.rect(0.0, 56.0, W, H - 56.0, Color { a: 0.80, ..pal::BG });

        let mut cmds: Vec<UiCmd> = Vec::new();
        self.header(g, "ПОРТФЕЛЬ", &mut cmds);
        {
            let Some(s) = self.s.as_ref() else { return };
            let tab_icons = [
                self.sprites.ic_portfolio.as_ref(),
                self.sprites.ic_flow.as_ref(),
                self.sprites.ic_bank.as_ref().or(self.sprites.ic_coin.as_ref()),
            ];
            for (k, name) in ["Активы", "Фин. отчёт", "Банк"].iter().enumerate() {
                let active = self.port_tab == k as u8;
                if g.cartoon_button(
                    name,
                    tab_icons[k],
                    16.0 + k as f32 * 182.0,
                    62.0,
                    172.0,
                    42.0,
                    true,
                    if active { pal::PAPER } else { pal::BLUE_DARK },
                    if active { pal::GOLD } else { pal::BLUE },
                    if active { pal::INK } else { pal::WHITE },
                ) {
                    cmds.push(UiCmd::PlayClick(0.6));
                    cmds.push(UiCmd::SetPortTab(k as u8));
                }
            }
            if !s.rivals.is_empty() {
                let rows = s.leaderboard();
                let my_rank = rows.iter().position(|r| r.is_player).unwrap_or(0) + 1;
                let cmp = if my_rank == 1 {
                    format!("Вы #1 из {} · Лидер улицы!", rows.len())
                } else {
                    format!("Вы #{} из {} · Лидер: {} ({})", my_rank, rows.len(), rows[0].name, money_short(rows[0].nw))
                };
                g.cartoon_panel(576.0, 62.0, 688.0, 40.0, pal::INK, pal::GOLD_DARK);
                g.text(&cmp, 594.0, 74.0, 16.0, if my_rank == 1 { pal::gain_glow_c(cb) } else { pal::GOLD });
            }

            match self.port_tab {
                0 => {
                    let modal_open = self.sell_confirm.is_some() || self.repay_modal.is_some() || self.refi_confirm.is_some() || self.inspect_asset.is_some();
                    g.text("Тир:", 16.0, 114.0, 14.0, pal::MUTED);
                    if g.button("Все", 54.0, 108.0, 48.0, 26.0, !modal_open, if self.port_tier_filter == 0 { pal::GOLD } else { pal::INK }) {
                        cmds.push(UiCmd::SetPortFilter(0));
                    }
                    for t in 1..=s.max_tier.min(8) {
                        let bx = 108.0 + (t - 1) as f32 * 44.0;
                        if g.button(&format!("T{t}"), bx, 108.0, 40.0, 26.0, !modal_open, if self.port_tier_filter == t { pal::GOLD } else { pal::INK }) {
                            cmds.push(UiCmd::SetPortFilter(t));
                        }
                    }
                    g.text("Сорт.:", 696.0, 114.0, 14.0, pal::MUTED);
                    for (k, slbl) in ["Порядок", "Тир", "Уровень", "Цена", "ДП/мес"].iter().enumerate() {
                        if g.button(slbl, 748.0 + k as f32 * 102.0, 108.0, 96.0, 26.0, !modal_open, if self.port_sort == k as u8 { pal::GOLD } else { pal::INK }) {
                            cmds.push(UiCmd::SetPortSort(k as u8));
                        }
                    }

                    for (c, x) in [("Актив", 20.0), ("Тир", 308.0), ("Ур.", 354.0), ("Стоимость", 412.0), ("Кредит", 514.0), ("Ставка", 614.0), ("ДП / мес", 690.0)] {
                        g.text(c, x, 144.0, 15.0, pal::MUTED);
                    }
                    g.text("Действия (Shift+Улучш. — сразу)", 796.0, 144.0, 13.0, pal::MUTED);

                    let mut filtered: Vec<&rdg_core::model::Owned> = s.assets.iter()
                        .filter(|a| self.port_tier_filter == 0 || a.tier == self.port_tier_filter)
                        .collect();
                    match self.port_sort {
                        1 => filtered.sort_by(|a, b| b.tier.cmp(&a.tier).then(b.value.total_cmp(&a.value))),
                        2 => filtered.sort_by(|a, b| b.level.cmp(&a.level).then(b.value.total_cmp(&a.value))),
                        3 => filtered.sort_by(|a, b| b.value.total_cmp(&a.value)),
                        4 => filtered.sort_by(|a, b| b.last_cf.total_cmp(&a.last_cf)),
                        _ => {}
                    }
                    if filtered.is_empty() {
                        g.text("Активов по фильтру нет. Покупки — на Рынке (M).", 20.0, 184.0, 20.0, pal::CONCRETE);
                    }
                    let wheel = mouse_wheel().1;
                    let max_scroll = filtered.len().saturating_sub(15);
                    let mut p_scroll = self.port_scroll.min(max_scroll);
                    if !modal_open && wheel < 0.0 && p_scroll < max_scroll { p_scroll += 1; cmds.push(UiCmd::SetPortScroll(p_scroll)); }
                    if !modal_open && wheel > 0.0 && p_scroll > 0 { p_scroll -= 1; cmds.push(UiCmd::SetPortScroll(p_scroll)); }
                    let max_lvl = self.d.max_upgrade_level();
                    for (r, a) in filtered.iter().enumerate().skip(p_scroll).take(15) {
                        let y = 168.0 + (r - p_scroll) as f32 * 32.0;
                        let name = self.d.asset_def(&a.kind).map(|d| d.name.as_str()).unwrap_or("");
                        let row_hov = !modal_open && g.hover(16.0, y - 2.0, 774.0, 30.0);
                        let row_bg = if row_hov { pal::BLUE_DARK } else if r % 2 == 0 { pal::INK } else { Color { a: 0.90, ..pal::PANEL } };
                        g.panel_r(16.0, y - 2.0, 1248.0, 30.0, 6.0, row_bg);
                        if row_hov && g.clicked {
                            cmds.push(UiCmd::PlayClick(0.6));
                            cmds.push(UiCmd::InspectAsset(a.id));
                        }
                        let (tex, tint) = self.building_look(&a.kind, a.tier);
                        if let Some(tex) = tex {
                            g.texture_tint(tex, 20.0, y, 26.0, 26.0, tint);
                        }
                        g.text(truncate_str(name, 22), 52.0, y + 3.0, 17.0, pal::CREAM);
                        g.text(&format!("T{}", a.tier), 308.0, y + 3.0, 17.0, pal::tier(a.tier));
                        let lvl_col = if a.level >= max_lvl { pal::GOLD } else if a.level >= 2 { pal::gain_glow_c(cb) } else { pal::MUTED };
                        g.text(&format!("Ур.{}", a.level), 354.0, y + 3.0, 16.0, lvl_col);
                        g.text(&money_short(a.value), 412.0, y + 3.0, 17.0, pal::CREAM);
                        g.text(&money_short(a.loan), 514.0, y + 3.0, 17.0, if a.loan > 0.0 { pal::loss_glow_c(cb) } else { pal::MUTED });
                        g.text(&if a.loan > 0.0 { pct(a.rate) } else { "—".into() }, 614.0, y + 3.0, 16.0, pal::CONCRETE);
                        g.text(&signed(a.last_cf), 690.0, y + 3.0, 17.0, pal::signed_c(a.last_cf, cb));

                        let up_ready = s.can_upgrade(&self.d, a.id).is_ok();
                        let up_lbl = if a.level >= max_lvl { "Флагман" } else { "Улучш." };
                        let up_col = if a.level >= max_lvl { pal::GOLD } else if up_ready { pal::gain_c(cb) } else { pal::BLUE_DARK };
                        if g.button(up_lbl, 796.0, y + 1.0, 104.0, 24.0, !modal_open, up_col) {
                            if up_ready && (is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift)) {
                                cmds.push(UiCmd::Act(Action::Upgrade { asset_id: a.id }));
                            } else {
                                cmds.push(UiCmd::PlayClick(0.6));
                                cmds.push(UiCmd::InspectAsset(a.id));
                            }
                        }
                        let locked = s.t < a.locked_until;
                        if g.button(if locked { "блок" } else { "Продать" }, 906.0, y + 1.0, 96.0, 24.0, !modal_open && !locked, pal::BRICK) {
                            cmds.push(UiCmd::PlayClick(0.6));
                            cmds.push(UiCmd::OpenSell(a.id));
                        }
                        if a.loan > 0.0 && g.button("Погасить", 1008.0, y + 1.0, 114.0, 24.0, !modal_open && s.p.cash > 1.0, pal::BLUE) {
                            cmds.push(UiCmd::PlayClick(0.6));
                            cmds.push(UiCmd::OpenRepay(a.id));
                        }
                        let refi = s.refi_amount(&self.d, a);
                        if refi >= 1.0 && g.button("Рефин.", 1128.0, y + 1.0, 122.0, 24.0, !modal_open, pal::GOLD) {
                            cmds.push(UiCmd::PlayClick(0.6));
                            cmds.push(UiCmd::OpenRefi(a.id));
                        }
                    }
                    g.cartoon_panel(16.0, 658.0, 1248.0, 48.0, pal::INK, pal::BLUE_DARK);
                    g.text(
                        &format!(
                            "Итого стоимость {} · Долг {} · ПД {}/мес · Слоты {}/{}",
                            money(s.total_asset_value()),
                            money(s.total_asset_debt()),
                            signed(s.last.passive),
                            s.assets.len(),
                            s.slots(&self.d)
                        ),
                        30.0,
                        673.0,
                        17.0,
                        pal::CREAM,
                    );
                    let best_up = s.assets.iter().filter(|a| s.can_upgrade(&self.d, a.id).is_ok()).max_by_key(|a| (a.tier, a.level, a.id)).map(|a| a.id);
                    if let Some(uid) = best_up {
                        if g.button("Улучшить лучший", 1004.0, 666.0, 244.0, 32.0, !modal_open, pal::gain_c(cb)) {
                            cmds.push(UiCmd::PlayClick(0.6));
                            cmds.push(UiCmd::InspectAsset(uid));
                        }
                    } else if let Some((_, rid)) = s.assets.iter().filter_map(|a| {
                        let amt = s.refi_amount(&self.d, a);
                        if amt >= 100.0 { Some((amt, a.id)) } else { None }
                    }).max_by(|a, b| a.0.total_cmp(&b.0)) {
                        if g.button("Рефин. лучший", 1004.0, 666.0, 244.0, 32.0, !modal_open, pal::GOLD) {
                            cmds.push(UiCmd::PlayClick(0.6));
                            cmds.push(UiCmd::OpenRefi(rid));
                        }
                    }
                }
                1 => {
                    let l = s.last;
                    g.cartoon_panel(16.0, 118.0 + sub_dy, 616.0, 302.0, pal::NAVY_DEEP, pal::gain_c(cb));
                    g.cartoon_panel(648.0, 118.0 + sub_dy, 616.0, 302.0, pal::NAVY_DEEP, pal::loss_c(cb));
                    g.panel_r(24.0, 124.0 + sub_dy, 600.0, 36.0, 8.0, Color { a: 0.25, ..pal::gain_c(cb) });
                    g.panel_r(656.0, 124.0 + sub_dy, 600.0, 36.0, 8.0, Color { a: 0.25, ..pal::loss_c(cb) });
                    g.text("ДОХОДЫ / мес", 36.0, 132.0 + sub_dy, 20.0, pal::gain_glow_c(cb));
                    g.text("РАСХОДЫ / мес", 668.0, 132.0 + sub_dy, 20.0, pal::loss_glow_c(cb));
                    let gross = if s.p.free || s.t < s.ev.salary_pause_until { 0.0 } else { s.p.salary };
                    let inc = [("Зарплата (нетто)", l.salary_net), ("Пассивный доход", l.passive)];
                    let liab: f64 = s.lv() - s.p.living - s.p.child_cost;
                    let exp = [("Налог на зарплату (уже вычтен)", self.d.salary_tax(gross)), ("Жизнь", s.p.living), ("Ребёнок", s.p.child_cost), ("Потребкредиты", liab), ("Проценты по карте", l.card_interest)];
                    for (k, (n, v)) in inc.iter().enumerate() {
                        g.kv_row(36.0, 612.0, 174.0 + sub_dy + k as f32 * 30.0, 18.0, n, &money(*v), pal::CONCRETE, pal::CREAM);
                    }

                    // график динамики Пассивный доход vs Расходы (нулевые аллокации)
                    g.panel_r(36.0, 240.0 + sub_dy, 576.0, 126.0, 8.0, pal::INK);
                    g.text("Динамика: Пассивный доход", 48.0, 246.0 + sub_dy, 12.0, pal::gain_c(cb));
                    g.text("vs Расходы", 246.0, 246.0 + sub_dy, 12.0, pal::loss_c(cb));
                    let hlen = s.history.len();
                    if hlen >= 2 {
                        let pts = &s.history[hlen.saturating_sub(60)..];
                        let mut mx = 1.0f64;
                        for h in pts {
                            mx = mx.max(h.passive.max(0.0)).max(h.expenses.max(0.0));
                        }
                        mx = (mx * 1.1).max(1.0);
                        g.text_r(&money_short(mx), 600.0, 246.0 + sub_dy, 11.0, pal::MUTED);
                        let (gx, gy, gw, gh) = (48.0, 266.0 + sub_dy, 552.0, 88.0);
                        g.line(gx, gy + gh * 0.5, gx + gw, gy + gh * 0.5, 1.0, Color { a: 0.18, ..pal::MUTED });
                        g.line(gx, gy + gh, gx + gw, gy + gh, 1.0, Color { a: 0.25, ..pal::MUTED });
                        let fill_col = Color { a: 0.14, ..pal::gain_c(cb) };
                        for i in 1..pts.len() {
                            let x1 = gx + (i - 1) as f32 / (pts.len() - 1) as f32 * gw;
                            let x2 = gx + i as f32 / (pts.len() - 1) as f32 * gw;
                            let py1 = gy + gh - (pts[i - 1].passive.max(0.0) / mx) as f32 * gh;
                            let py2 = gy + gh - (pts[i].passive.max(0.0) / mx) as f32 * gh;
                            let ey1 = gy + gh - (pts[i - 1].expenses.max(0.0) / mx) as f32 * gh;
                            let ey2 = gy + gh - (pts[i].expenses.max(0.0) / mx) as f32 * gh;
                            g.tri(vec2(x1, gy + gh), vec2(x1, py1), vec2(x2, py2), fill_col);
                            g.tri(vec2(x1, gy + gh), vec2(x2, py2), vec2(x2, gy + gh), fill_col);
                            g.line(x1, ey1, x2, ey2, 2.0, pal::loss_c(cb));
                            g.line(x1, py1, x2, py2, 2.5, pal::gain_c(cb));
                        }
                        let last_py = gy + gh - (pts.last().unwrap().passive.max(0.0) / mx) as f32 * gh;
                        g.circle(gx + gw, last_py, 4.0, pal::GOLD);
                        if g.hover(gx, gy, gw, gh) {
                            let p = g.mouse - g.shake;
                            let frac = ((p.x - gx) / gw).clamp(0.0, 1.0);
                            let hi = ((frac * (pts.len() - 1) as f32).round() as usize).min(pts.len() - 1);
                            let pt = &pts[hi];
                            let hx = gx + hi as f32 / (pts.len() - 1) as f32 * gw;
                            let hpy = gy + gh - (pt.passive.max(0.0) / mx) as f32 * gh;
                            let hey = gy + gh - (pt.expenses.max(0.0) / mx) as f32 * gh;
                            g.line(hx, gy, hx, gy + gh, 1.2, Color { a: 0.65, ..pal::GOLD });
                            g.circle(hx, hpy, 4.0, pal::gain_glow_c(cb));
                            g.circle(hx, hey, 3.5, pal::loss_glow_c(cb));
                            let tip = format!("Мес. {}: ПД {} · Расх. {} · ЧС {}", pt.t, money_short(pt.passive), money_short(pt.expenses), money_short(pt.nw));
                            let tw = g.text_w(&tip, 11.0) + 16.0;
                            let tx = (hx - tw * 0.5).clamp(40.0, 608.0 - tw);
                            g.chip_pill(&tip, tx, gy - 2.0, 11.0, pal::NAVY_HUD, pal::CREAM);
                        }
                    } else {
                        g.text("График появится после 2 месяцев игры", 48.0, 296.0 + sub_dy, 14.0, pal::MUTED);
                    }
                    g.kv_row(36.0, 612.0, 380.0 + sub_dy, 20.0, "ИТОГО", &money(l.salary_net + l.passive), pal::CREAM, pal::gain_c(cb));
                    for (k, (n, v)) in exp.iter().enumerate() {
                        g.kv_row(668.0, 1244.0, 174.0 + sub_dy + k as f32 * 30.0, 18.0, n, &money(*v), pal::CONCRETE, pal::CREAM);
                    }
                    g.kv_row(668.0, 1244.0, 380.0 + sub_dy, 20.0, "ИТОГО РАСХОДЫ", &money(l.expenses + l.card_interest), pal::CREAM, pal::loss_c(cb));

                    g.cartoon_panel(16.0, 428.0 + sub_dy, 616.0, 146.0, pal::NAVY_DEEP, pal::BLUE);
                    g.cartoon_panel(648.0, 428.0 + sub_dy, 616.0, 146.0, pal::NAVY_DEEP, pal::BRICK);
                    g.text("АКТИВЫ", 36.0, 438.0 + sub_dy, 19.0, pal::gain_glow_c(cb));
                    g.text("ПАССИВЫ", 668.0, 438.0 + sub_dy, 19.0, pal::loss_glow_c(cb));
                    let carv: f64 = s.p.liabilities.iter().map(|x| x.value).sum();
                    let carb: f64 = s.p.liabilities.iter().map(|x| x.balance).sum();
                    let a_rows = [("Кэш", s.p.cash), ("Недвижимость и бизнес", s.total_asset_value()), ("Машина и вещи", carv)];
                    let p_rows = [("Кредиты по активам", s.total_asset_debt()), ("Кредитная карта", s.p.card), ("Потребкредиты", carb)];
                    for (k, (n, v)) in a_rows.iter().enumerate() {
                        g.kv_row(36.0, 612.0, 470.0 + sub_dy + k as f32 * 28.0, 17.5, n, &money(*v), pal::CONCRETE, pal::CREAM);
                    }
                    for (k, (n, v)) in p_rows.iter().enumerate() {
                        g.kv_row(668.0, 1244.0, 470.0 + sub_dy + k as f32 * 28.0, 17.5, n, &money(*v), pal::CONCRETE, pal::CREAM);
                    }
                    let milestones = [
                        ("T1 Ларьки", s.stats.first_tier_t[1]),
                        ("T2 Жильё", s.stats.first_tier_t[2]),
                        ("T3 Бизнес", s.stats.first_tier_t[3]),
                        ("Свобода", s.stats.escaped_t),
                        ("T4 Сети", s.stats.first_tier_t[4]),
                        ("T5 Заводы", s.stats.first_tier_t[5]),
                        ("T6 Корп.", s.stats.first_tier_t[6]),
                        ("T7 Инфра", s.stats.first_tier_t[7]),
                        ("Победа", s.stats.won_t),
                    ];
                    let mut seen_next = false;
                    for (mi, (lbl, mt)) in milestones.iter().enumerate() {
                        let mx = 16.0 + mi as f32 * 139.5;
                        let my = 582.0 + sub_dy;
                        let is_next = mt.is_none() && !seen_next;
                        if is_next { seen_next = true; }
                        let border = if mt.is_some() { pal::GOLD } else if is_next { pal::BLUE } else { pal::PANEL };
                        let fill = if mt.is_some() { pal::NAVY_HUD } else { pal::INK };
                        g.cartoon_panel(mx, my, 132.0, 44.0, fill, border);
                        g.text_c(lbl, mx + 66.0, my + 7.0, 12.0, if mt.is_some() { pal::GOLD } else if is_next { pal::CREAM } else { pal::MUTED });
                        let st = match mt {
                            Some(t) => format!("мес. {t}"),
                            None if is_next => "след. цель".into(),
                            None => "—".into(),
                        };
                        g.text_c(&st, mx + 66.0, my + 24.0, 11.0, if mt.is_some() { pal::gain_glow_c(cb) } else if is_next { pal::BLUE } else { pal::MUTED });
                    }
                    let cf = l.cashflow;
                    g.text(&format!("ДЕНЕЖНЫЙ ПОТОК: {} в месяц · ЧИСТАЯ СТОИМОСТЬ {}", signed(cf), money(s.net_worth())), 20.0, 640.0, 21.0, pal::signed_c(cf, cb));
                    if !s.p.free {
                        g.text(
                            &format!(
                                "Пассив {} − расходы {} = {}  (до выхода из крысиных бегов)",
                                money(l.passive_test),
                                money(s.lv()),
                                signed(l.passive_test - s.lv())
                            ),
                            20.0,
                            672.0,
                            17.0,
                            pal::CONCRETE,
                        );
                    }
                }
                _ => {
                    let card_lim = s.card_limit(&self.d).max(1.0);
                    let card_frac = (s.p.card / card_lim).clamp(0.0, 1.0) as f32;
                    let dsr = s.total_interest() / (s.dsr_capacity(&self.d, 0.0) / 0.7).max(1.0);
                    let dsr_frac = (dsr / 0.70).clamp(0.0, 1.0) as f32;
                    g.cartoon_panel(16.0, 120.0, 1248.0, 294.0, pal::NAVY_DEEP, pal::GOLD);
                    let rows = [
                        ("Кредитная карта: долг", money(s.p.card)),
                        ("Лимит карты (3 × расходы)", money(s.card_limit(&self.d))),
                        ("Ставка по карте", "2,4% в месяц (28,8% годовых)".to_string()),
                        ("Ключевая ставка / инфляция", format!("{} / {}", pct(s.m.base), pct(s.m.pi))),
                        ("Проценты по всем кредитам активов", format!("{}/мес", money(s.total_interest()))),
                        ("Долговая нагрузка (ЛДН)", format!("{:.0}% из 70%", dsr * 100.0)),
                    ];
                    for (k, (n, v)) in rows.iter().enumerate() {
                        g.kv_row(36.0, 1244.0, 136.0 + k as f32 * 30.0, 18.0, n, v, pal::CONCRETE, pal::CREAM);
                    }
                    g.text(&format!("Кредитная карта: {:.0}% лимита", card_frac * 100.0), 36.0, 322.0, 14.0, pal::CREAM);
                    g.progress_bar(36.0, 344.0, 560.0, 24.0, card_frac, if card_frac > 0.7 { pal::loss_c(cb) } else { pal::GOLD }, pal::BLUE, now);
                    g.text(&format!("Загрузка ЛДН: {:.0}% из 70%", dsr * 100.0), 640.0, 322.0, 14.0, pal::CREAM);
                    g.progress_bar(640.0, 344.0, 600.0, 24.0, dsr_frac, if dsr_frac > 0.85 { pal::loss_c(cb) } else { pal::gain_c(cb) }, pal::GOLD_DARK, now);
                    if s.p.card >= 0.5 {
                        let half = (s.p.card * 0.5).min(s.p.cash);
                        let full = s.p.card.min(s.p.cash);
                        if g.button(&format!("Погасить 50% ({})", money_short(half)), 36.0, 376.0, 272.0, 28.0, half >= 0.5, pal::BLUE) {
                            cmds.push(UiCmd::Act(Action::PayCard { amount: half }));
                        }
                        if g.button(&format!("Погасить карту ({})", money_short(full)), 320.0, 376.0, 276.0, 28.0, full >= 0.5, pal::gain_c(cb)) {
                            cmds.push(UiCmd::Act(Action::PayCard { amount: full }));
                        }
                    } else {
                        g.text("Долгов по карте нет — проценты не капают", 36.0, 378.0, 14.0, pal::gain_glow_c(cb));
                    }
                    let best_rep = s.assets.iter()
                        .filter_map(|a| s.quote_reprice(&self.d, a.id).ok().map(|q| (a, q)))
                        .max_by(|x, y| x.1.monthly_saved.total_cmp(&y.1.monthly_saved));
                    if let Some((ra, rq)) = best_rep {
                        let nm = self.d.asset_def(&ra.kind).map(|d| d.name.as_str()).unwrap_or("");
                        if g.button(
                            &format!("Ставка ниже: {} » {} (+{}/м)", truncate_str(nm, 10), pct(rq.new_rate), money_short(rq.monthly_saved)),
                            640.0,
                            376.0,
                            340.0,
                            28.0,
                            s.p.cash >= rq.fee,
                            pal::gain_c(cb),
                        ) {
                            cmds.push(UiCmd::Act(Action::RepriceLoan { asset_id: ra.id }));
                        }
                    }
                    if let Some(best) = s.assets.iter().filter(|a| a.loan >= 1.0).max_by(|a, b| a.rate.total_cmp(&b.rate)) {
                        let nm = self.d.asset_def(&best.kind).map(|d| d.name.as_str()).unwrap_or("");
                        let (bx, bw) = if best_rep.is_some() { (990.0, 254.0) } else { (640.0, 380.0) };
                        if g.button(
                            &format!("Погасить дорогой ({} · {})", truncate_str(nm, 12), pct(best.rate)),
                            bx,
                            376.0,
                            bw,
                            28.0,
                            s.p.cash >= 1.0,
                            pal::BLUE,
                        ) {
                            cmds.push(UiCmd::PlayClick(0.6));
                            cmds.push(UiCmd::OpenRepay(best.id));
                        }
                    }

                    g.text(&format!("Реальная стоимость вашего долга дешевеет на ~{}/мес из-за инфляции", pct(s.m.pi / 12.0)), 20.0, 424.0 + sub_dy, 18.0, pal::gain_glow_c(cb));
                    if s.t < s.ev.loan_discount_until {
                        g.text(
                            &format!(
                                "Льготный кредит: −{:.0} п.п. на следующий кредит до месяца {}",
                                s.ev.loan_discount * 100.0,
                                s.ev.loan_discount_until
                            ),
                            20.0,
                            452.0 + sub_dy,
                            18.0,
                            pal::gain_c(cb),
                        );
                    }
                    let mut y = 482.0;
                    g.text("Потребительские кредиты:", 20.0, y, 20.0, pal::CREAM);
                    y += 32.0;
                    if s.p.liabilities.is_empty() {
                        g.text("нет — так держать", 40.0, y, 18.0, pal::MUTED);
                    }
                    for (idx, l) in s.p.liabilities.iter().enumerate() {
                        g.text(
                            &format!(
                                "{}: стоимость {}, долг {}, платёж {}/мес, ост. {} мес.",
                                l.name,
                                money(l.value),
                                money(l.balance),
                                money(if l.left > 0 { l.payment } else { 0.0 }),
                                l.left
                            ),
                            40.0,
                            y,
                            17.0,
                            if l.left > 0 { pal::loss_glow_c(cb) } else { pal::gain_glow_c(cb) },
                        );
                        if l.left > 0 && l.balance >= 0.5
                            && g.button(
                                &format!("Закрыть за {} (−{}/м)", money_short(l.balance), money_short(l.payment)),
                                916.0,
                                y - 3.0,
                                330.0,
                                26.0,
                                s.p.cash >= l.balance,
                                pal::gain_c(cb),
                            )
                        {
                            cmds.push(UiCmd::Act(Action::PayLiability { index: idx }));
                        }
                        y += 30.0;
                    }
                    g.text("Погашение и рефинансирование — на вкладке «Активы» (кнопки у каждого актива).", 20.0, 666.0, 16.0, pal::MUTED);
                }
            }
        }
        self.exec_cmds(cmds);
    }

    pub(super) fn draw_events(&mut self, g: &Gfx) {
        if self.s.is_none() { return; }
        let cb = g.colorblind;
        let sub_dy = (1.0 - ((get_time() - self.sub_anim_t) as f32 / 0.14).clamp(0.0, 1.0)).powi(2) * 6.0;
        g.draw_bg(self.sprites.bg_street.as_ref(), pal::PANEL);
        g.rect(0.0, 56.0, W, H - 56.0, Color { a: 0.80, ..pal::BG });

        let mut cmds: Vec<UiCmd> = Vec::new();
        self.header(g, "СОБЫТИЯ · журнал", &mut cmds);
        {
            let Some(s) = self.s.as_ref() else { return };
            let (mut c_cr, mut c_lk, mut c_lf) = (0usize, 0usize, 0usize);
            for e in &s.ev.log {
                match self.d.event(&e.id).map(|x| x.kind).unwrap_or(EventKind::Life) {
                    EventKind::Crisis => c_cr += 1,
                    EventKind::Lucky => c_lk += 1,
                    EventKind::Life => c_lf += 1,
                }
            }
            let filters = [
                format!("Все ({})", s.ev.log.len()),
                format!("Кризисы ({c_cr})"),
                format!("Удачи ({c_lk})"),
                format!("Жизнь ({c_lf})"),
            ];
            for (k, lbl) in filters.iter().enumerate() {
                if g.button(lbl, 16.0 + k as f32 * 164.0, 64.0, 154.0, 34.0, true, if self.events_filter == k as u8 { pal::GOLD } else { pal::BLUE }) {
                    cmds.push(UiCmd::PlayClick(0.55));
                    cmds.push(UiCmd::SetEventsFilter(k as u8));
                }
            }
            let filtered: Vec<_> = s.ev.log.iter().rev().filter(|e| {
                let kind = self.d.event(&e.id).map(|x| x.kind).unwrap_or(EventKind::Life);
                match self.events_filter {
                    1 => kind == EventKind::Crisis,
                    2 => kind == EventKind::Lucky,
                    3 => kind == EventKind::Life,
                    _ => true,
                }
            }).collect();
            if filtered.is_empty() {
                g.text("Событий по фильтру пока не было.", 20.0, 118.0 + sub_dy, 20.0, pal::CONCRETE);
            }
            let wheel = mouse_wheel().1;
            let max_scroll = filtered.len().saturating_sub(18);
            let mut e_scroll = self.events_scroll.min(max_scroll);
            if wheel < 0.0 && e_scroll < max_scroll { e_scroll += 1; cmds.push(UiCmd::SetEventsScroll(e_scroll)); }
            if wheel > 0.0 && e_scroll > 0 { e_scroll -= 1; cmds.push(UiCmd::SetEventsScroll(e_scroll)); }
            for (k, e) in filtered.iter().skip(e_scroll).take(18).enumerate() {
                let y = 110.0 + sub_dy + k as f32 * 33.0;
                let ev = self.d.event(&e.id);
                let (col, tag) = match ev.map(|x| x.kind) {
                    Some(EventKind::Crisis) => (pal::loss_c(cb), "КРИЗИС"),
                    Some(EventKind::Lucky) => (pal::gain_c(cb), "УДАЧА"),
                    _ => (pal::BLUE, "ЖИЗНЬ"),
                };
                g.panel_r(16.0, y, 1248.0, 29.0, 6.0, Color { a: 0.90, ..pal::INK });
                g.rect(18.0, y + 2.0, 8.0, 25.0, col);
                g.text(&format!("Мес. {}", e.t), 34.0, y + 5.0, 16.0, pal::MUTED);
                g.chip_pill(tag, 122.0, y + 4.0, 11.0, col, pal::WHITE);
                g.text(ev.map(|x| x.title.as_str()).unwrap_or(""), 214.0, y + 5.0, 17.0, pal::CREAM);
                let msg: Cow<'_, str> = match e.lines.len() {
                    0 => Cow::Borrowed(""),
                    1 => Cow::Borrowed(e.lines[0].as_str()),
                    _ => Cow::Owned(e.lines.join("; ")),
                };
                g.text(&msg, 548.0, y + 5.0, 16.0, line_color(&msg, cb));
            }
        }
        self.exec_cmds(cmds);
    }

    pub(super) fn draw_menu(&mut self, g: &Gfx) {
        let cb = g.colorblind;
        g.draw_bg(self.sprites.bg_title.as_ref(), pal::PANEL);
        g.rect(0.0, 0.0, W, H, Color { a: 0.72, ..pal::BG });
        g.cartoon_panel(300.0, 62.0, 680.0, 596.0, pal::INK, pal::GOLD);
        g.text_c_outlined("ПАУЗА И НАСТРОЙКИ", W / 2.0, 80.0, 28.0, pal::GOLD, pal::INK);
        if g.cartoon_button("Продолжить", None, 360.0, 126.0, 560.0, 50.0, true, pal::PAPER, pal::gain_c(cb), pal::INK) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Main;
        }

        g.text(&format!("Громкость мастер: {:.0}%", self.settings.master * 100.0), 360.0, 194.0, 18.0, pal::CREAM);
        if g.button("−", 740.0, 188.0, 44.0, 32.0, true, pal::BLUE_DARK) {
            self.settings.master = (self.settings.master - 0.1).max(0.0);
            self.save_settings();
            self.audio.play(Sfx::UiClick, 0.7);
        }
        g.panel(792.0, 194.0, 80.0, 20.0, pal::PANEL);
        g.rect(794.0, 196.0, 76.0 * self.settings.master, 16.0, pal::GOLD);
        if g.button("+", 878.0, 188.0, 44.0, 32.0, true, pal::BLUE_DARK) {
            self.settings.master = (self.settings.master + 0.1).min(1.0);
            self.save_settings();
            self.audio.play(Sfx::UiClick, 0.7);
        }

        g.text(&format!("Громкость эффектов: {:.0}%", self.settings.sfx_vol * 100.0), 360.0, 238.0, 18.0, pal::CREAM);
        if g.button("−", 740.0, 232.0, 44.0, 32.0, true, pal::BLUE_DARK) {
            self.settings.sfx_vol = (self.settings.sfx_vol - 0.1).max(0.0);
            self.save_settings();
            self.audio.play(Sfx::UiClick, 0.7);
        }
        g.panel(792.0, 238.0, 80.0, 20.0, pal::PANEL);
        g.rect(794.0, 240.0, 76.0 * self.settings.sfx_vol, 16.0, pal::GOLD);
        if g.button("+", 878.0, 232.0, 44.0, 32.0, true, pal::BLUE_DARK) {
            self.settings.sfx_vol = (self.settings.sfx_vol + 0.1).min(1.0);
            self.save_settings();
            self.audio.play(Sfx::UiClick, 0.7);
        }

        if g.button(if self.settings.muted { "Звук: выкл (N)" } else { "Звук: вкл (N)" }, 360.0, 280.0, 270.0, 42.0, true, pal::BLUE) {
            self.settings.muted = !self.settings.muted;
            self.save_settings();
        }
        if g.button(
            if self.settings.colorblind { "Дальтоникам: синий/оранж." } else { "Цвета: классические" },
            650.0,
            280.0,
            270.0,
            42.0,
            true,
            if self.settings.colorblind { pal::GOLD } else { pal::BLUE_DARK },
        ) {
            self.settings.colorblind = !self.settings.colorblind;
            self.save_settings();
            self.audio.play(Sfx::UiClick, 0.6);
        }
        if g.button(
            if self.settings.shake { "Тряска экрана: вкл" } else { "Тряска экрана: выкл" },
            360.0,
            332.0,
            270.0,
            38.0,
            true,
            pal::BLUE_DARK,
        ) {
            self.settings.shake = !self.settings.shake;
            self.save_settings();
            self.audio.play(Sfx::UiClick, 0.6);
        }
        if g.button(
            if self.settings.fx_quality > 0 { "Декор: макс" } else { "Декор: эко (быстро)" },
            650.0,
            332.0,
            270.0,
            38.0,
            true,
            if self.settings.fx_quality == 0 { pal::GOLD } else { pal::BLUE_DARK },
        ) {
            self.settings.fx_quality = if self.settings.fx_quality > 0 { 0 } else { 1 };
            self.save_settings();
            self.audio.play(Sfx::UiClick, 0.6);
        }

        if g.button("Экспорт сохранения", 360.0, 384.0, 270.0, 42.0, self.s.is_some(), pal::GOLD) {
            if let Some(s) = &self.s {
                let code = rdg_core::save::export_code(s);
                if crate::ui::storage::prompt_export(&code) {
                    self.toast("Код сохранения готов", true);
                } else {
                    self.toast("Не удалось экспортировать", false);
                }
            }
        }
        if g.button("Импорт сохранения", 650.0, 384.0, 270.0, 42.0, true, pal::BLUE) {
            if let Some(code) = crate::ui::storage::prompt_import() {
                match rdg_core::save::import_code(&code) {
                    Ok(st) => {
                        self.s = Some(st);
                        self.persist();
                        self.sync_flashes(true);
                        self.toast("Сохранение загружено!", true);
                        self.screen = Screen::Main;
                        return;
                    }
                    Err(_) => self.toast("Неверный или повреждённый код", false),
                }
            }
        }

        if !self.confirm_new {
            if g.button("Новая игра…", 360.0, 442.0, 560.0, 46.0, true, pal::BRICK) {
                self.confirm_new = true;
            }
        } else {
            g.text_c("Текущий забег будет удалён", W / 2.0, 434.0, 15.0, pal::loss_glow_c(cb));
            if g.button("Да, новая игра", 360.0, 456.0, 270.0, 42.0, true, pal::loss_c(cb)) {
                self.confirm_new = false;
                crate::ui::storage::remove(rdg_core::save::SAVE_KEY);
                self.s = None;
                self.screen = Screen::Profession;
                return;
            }
            if g.button("Отмена", 650.0, 456.0, 270.0, 42.0, true, pal::MUTED) {
                self.confirm_new = false;
            }
        }
        if g.button("На заставку", 360.0, 504.0, 560.0, 46.0, true, pal::MUTED) {
            self.screen = Screen::Title;
        }
        g.text_c(
            "Пробел — пауза · F — промотка · 1–4 — скорость · U — улучш. · Tab — вкладки · N — звук",
            W / 2.0,
            574.0,
            13.0,
            pal::MUTED,
        );
        g.text_c("Автосохранение после каждого месяца и действия", W / 2.0, 600.0, 13.0, pal::MUTED);
    }
}
