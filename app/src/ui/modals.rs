//! Модальные окна и оверлеи: события, похищение лота, продажа, погашение, рефинансирование,
//! инспектор актива, досье соперника, выход из бегов, победа и банкротство.
use super::{draw_star_pip, draw_sun_rays, hit_at, hr, input, line_color, money_short, wrap, App, UiCmd};
use crate::ui::audio::Sfx;
use crate::ui::fx::modal_pop;
use crate::ui::{pal, truncate_str, Gfx, H, W};
use macroquad::prelude::*;
use rdg_core::data::{Effect, EventKind};
use rdg_core::economy::{Action, ActionError};
use rdg_core::format::{money, pct, signed};

impl App {
    pub(super) fn activate_top_overlay(&mut self, p: Vec2) -> bool {
        if self.s.as_ref().map(|s| s.bankrupt).unwrap_or(false) { return self.try_bankrupt(p); }
        if self.escape_modal.is_some() { return self.try_escape(p); }
        if self.won_modal { return self.try_won(p); }
        if self.s.as_ref().map(|s| s.pending.is_some()).unwrap_or(false) { return self.try_event(p); }
        if self.snatch.is_some() { return self.try_snatch(p); }
        if self.sell_confirm.is_some() { return self.try_sell(p); }
        if self.repay_modal.is_some() { return self.try_repay(p); }
        if self.refi_confirm.is_some() { return self.try_refi(p); }
        if self.inspect_asset.is_some() { return self.try_inspect_close(p); }
        if self.inspect_rival.is_some() { return self.try_rival_close(p); }
        if self.show_board { return self.try_board(p); }
        false
    }

    fn try_bankrupt(&mut self, p: Vec2) -> bool {
        let rects = [hr(350.0, 450.0, 270.0, 52.0), hr(660.0, 450.0, 270.0, 52.0)];
        let Some(i) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false; };
        self.exec_cmd(UiCmd::BankruptAction { new_game: i == 0 });
        true
    }

    fn try_escape(&mut self, p: Vec2) -> bool {
        let Some(at) = self.escape_modal else { return false; };
        if get_time() - at <= 0.6 { return false; }
        if !hit_at(p, hr(420.0, 518.0, 440.0, 58.0), input::PAD) { return false; }
        self.escape_modal = None;
        true
    }

    fn try_won(&mut self, p: Vec2) -> bool {
        if !self.won_modal { return false; }
        let rects = [hr(280.0, 536.0, 320.0, 54.0), hr(680.0, 536.0, 320.0, 54.0)];
        let Some(i) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false; };
        self.exec_cmd(UiCmd::CloseWon { new_game: i == 1 });
        true
    }

    fn try_event(&mut self, p: Vec2) -> bool {
        if get_time() - self.modal_t <= 0.6 { return false; }
        let Some(pe) = self.s.as_ref().and_then(|s| s.pending.as_ref()) else { return false; };
        let pe_id = pe.id.clone();
        let needs_choice = pe.needs_choice;
        let Some(ev) = self.d.event(&pe_id) else { return false; };
        if needs_choice {
            let Some(ch) = ev.choice.as_ref() else { return false; };
            let rects = [hr(300.0, 532.0, 320.0, 56.0), hr(660.0, 532.0, 320.0, 56.0)];
            let Some(i) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false; };
            let accept = i == 0;
            let opens = accept && ch.accept.iter().any(|e| matches!(e, Effect::OpenMarket));
            self.exec_cmd(UiCmd::ResolvePending { accept, opens_market: opens, id: pe_id });
            true
        } else {
            if !hit_at(p, hr(490.0, 532.0, 300.0, 56.0), input::PAD) { return false; }
            self.exec_cmd(UiCmd::DismissPending { id: pe_id });
            true
        }
    }

    fn try_snatch(&mut self, p: Vec2) -> bool {
        if self.snatch.is_none() { return false; }
        if !hit_at(p, hr(490.0, 430.0, 300.0, 56.0), input::PAD) { return false; }
        self.snatch = None;
        self.audio.play(Sfx::UiClick, 0.7);
        true
    }

    fn try_sell(&mut self, p: Vec2) -> bool {
        let Some(id) = self.sell_confirm else { return false; };
        if self.s.as_ref().and_then(|s| s.asset(id)).is_none() {
            self.sell_confirm = None;
            return true;
        }
        if !Rect::new(340.0, 210.0, 600.0, 310.0).contains(p) {
            self.sell_confirm = None;
            return true;
        }
        let rects = [hr(364.0, 448.0, 260.0, 48.0), hr(656.0, 448.0, 260.0, 48.0)];
        let Some(i) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false; };
        if i == 0 { self.act(Action::Sell { asset_id: id }); }
        self.sell_confirm = None;
        true
    }

    fn try_repay(&mut self, p: Vec2) -> bool {
        let Some(id) = self.repay_modal else { return false; };
        let Some((loan, cash)) = self.s.as_ref().and_then(|s| s.asset(id).map(|a| (a.loan, s.p.cash))) else {
            self.repay_modal = None;
            return true;
        };
        if !Rect::new(360.0, 220.0, 560.0, 260.0).contains(p) {
            self.repay_modal = None;
            return true;
        }
        let max_pay = loan.min(cash);
        let rects = [hr(384.0, 326.0, 160.0, 48.0), hr(556.0, 326.0, 160.0, 48.0), hr(728.0, 326.0, 160.0, 48.0)];
        if let Some(i) = input::resolve(&rects, p.x, p.y, 0.0) {
            let amt = max_pay * [0.25_f64, 0.50, 1.0][i];
            if amt >= 1.0 {
                self.act(Action::Repay { asset_id: id, amount: amt });
                self.repay_modal = None;
            }
            return true;
        }
        if hit_at(p, hr(510.0, 404.0, 260.0, 46.0), 0.0) {
            self.repay_modal = None;
            return true;
        }
        false
    }

    fn try_refi(&mut self, p: Vec2) -> bool {
        let Some(id) = self.refi_confirm else { return false; };
        let status = self.s.as_ref().and_then(|s| s.asset(id).map(|a| s.refi_amount(&self.d, a)));
        let Some(amt) = status else {
            self.refi_confirm = None;
            return true;
        };
        if amt < 1.0 {
            self.refi_confirm = None;
            return true;
        }
        if !Rect::new(340.0, 210.0, 600.0, 300.0).contains(p) {
            self.refi_confirm = None;
            return true;
        }
        let rects = [hr(364.0, 434.0, 260.0, 48.0), hr(656.0, 434.0, 260.0, 48.0)];
        let Some(i) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false; };
        if i == 0 { self.act(Action::Refinance { asset_id: id }); }
        self.refi_confirm = None;
        true
    }

    fn try_inspect_close(&mut self, p: Vec2) -> bool {
        if self.inspect_asset.is_none() { return false; }
        if get_time() - self.inspect_opened_at <= 0.12 { return false; }
        let outside = !Rect::new(250.0, 100.0, 780.0, 520.0).contains(p);
        let x = hit_at(p, hr(982.0, 114.0, 34.0, 34.0), input::PAD);
        let close = hit_at(p, hr(884.0, 516.0, 124.0, 46.0), 0.0);
        if !outside && !x && !close { return false; }
        self.audio.play(Sfx::UiClick, 0.6);
        self.inspect_asset = None;
        true
    }

    fn try_rival_close(&mut self, p: Vec2) -> bool {
        if self.inspect_rival.is_none() { return false; }
        if get_time() - self.inspect_rival_at <= 0.12 { return false; }
        let outside = !Rect::new(210.0, 96.0, 860.0, 528.0).contains(p);
        let x = hit_at(p, hr(1024.0, 110.0, 34.0, 34.0), input::PAD);
        let close = hit_at(p, hr(860.0, 556.0, 186.0, 46.0), 0.0);
        if !outside && !x && !close { return false; }
        self.audio.play(Sfx::UiClick, 0.6);
        self.inspect_rival = None;
        true
    }

    fn try_board(&mut self, p: Vec2) -> bool {
        if !Rect::new(176.0, 74.0, 928.0, 562.0).contains(p) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.show_board = false;
            return true;
        }
        if !self.settings.board_hint_done && hit_at(p, hr(968.0, 132.0, 96.0, 28.0), 0.0) {
            self.settings.board_hint_done = true;
            self.save_settings();
            return true;
        }
        if hit_at(p, hr(W / 2.0 - 120.0, 566.0, 240.0, 48.0), input::PAD) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.show_board = false;
            return true;
        }
        false
    }

    pub(super) fn draw_modals(&mut self, g: &Gfx) {
        let cb = g.colorblind;
        let now = get_time();
        let mut cmds: Vec<UiCmd> = Vec::new();
        {
            let Some(s) = self.s.as_ref() else { return };

            if s.bankrupt {
                let (alpha, dy) = modal_pop((now - self.overlay_t) as f32);
                g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
                g.cartoon_panel_alpha(270.0, 170.0 + dy, 740.0, 360.0, pal::INK, pal::loss_c(cb), alpha);
                g.panel_r(276.0, 176.0 + dy, 728.0, 54.0, 10.0, pal::loss_c(cb));
                g.text_c_outlined("БАНКРОТСТВО", W / 2.0, 188.0 + dy, 30.0, pal::WHITE, pal::INK);
                g.character(self.sprites.hero_mood(false, false, true), 346.0, 412.0 + dy, 150.0);
                for (k, l) in wrap(
                    g,
                    "Кредитная карта превысила лимит, активы проданы со скидкой 15%. Совет: держите подушку не меньше двух месячных расходов и не берите пассивы в кредит.",
                    19.0,
                    540.0,
                ).iter().enumerate() {
                    g.text(l, 424.0, 250.0 + dy + k as f32 * 28.0, 19.0, pal::CREAM);
                }
                if g.cartoon_button("Новый забег", None, 350.0, 450.0 + dy, 270.0, 52.0, true, pal::PAPER, pal::gain_c(cb), pal::INK) {
                    cmds.push(UiCmd::BankruptAction { new_game: true });
                }
                if g.button("На заставку", 660.0, 450.0 + dy, 270.0, 52.0, true, pal::MUTED) {
                    cmds.push(UiCmd::BankruptAction { new_game: false });
                }
            } else if let Some(at) = self.escape_modal {
                let (alpha, dy) = modal_pop((now - at) as f32);
                g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
                draw_sun_rays(g, W / 2.0, 300.0 + dy, 340.0, now, Color { a: 0.14 * alpha, ..pal::GOLD });
                g.cartoon_panel_alpha(220.0, 120.0 + dy, 840.0, 480.0, pal::INK, pal::gain_c(cb), alpha);
                g.panel_r(226.0, 126.0 + dy, 828.0, 56.0, 10.0, pal::gain_c(cb));
                g.text_c_outlined("ВЫ ВЫРВАЛИСЬ ИЗ КРЫСИНЫХ БЕГОВ!", W / 2.0, 138.0 + dy, 27.0, pal::WHITE, pal::INK);
                g.character(self.sprites.hero_mood(true, false, false), 316.0, 424.0 + dy, 196.0);

                let anim = ((now - at) * 1.4).clamp(0.0, 1.0) as f32;
                let split = anim * 18.0;
                g.circle(960.0 - split, 280.0 + dy, 34.0, pal::GOLD_DARK);
                g.circle(960.0 + split, 280.0 + dy, 34.0, pal::GOLD_DARK);
                g.circle(960.0, 280.0 + dy, 22.0, pal::INK);
                if let Some(tex) = &self.sprites.ic_wheel {
                    g.texture(tex, 928.0, 248.0 + dy, 64.0, 64.0);
                }
                g.text_c("СВОБОДА!", 960.0, 326.0 + dy, 16.0, pal::GOLD);

                let lines = [
                    format!("Месяц {} · пассив {} покрыл расходы {}", s.t, money(s.last.passive_test), money(s.lv())),
                    format!("Зарплаты больше нет. Выходное пособие {}", signed(self.d.bal.rules.severance_lv * s.lv())),
                    "Бонус внимания: +10% к доходу всех активов".to_string(),
                    if self.speed >= 3 {
                        "Скорость 8× остаётся. Тиры 4–8 открыты.".to_string()
                    } else if self.speed >= 2 {
                        "Скорость 4× остаётся. Тиры 4–8 открыты, 8× доступна.".to_string()
                    } else {
                        "Время само встало на 2×. Тиры 4–8 открыты, 4× и 8× доступны.".to_string()
                    },
                ];
                for (k, l) in lines.iter().enumerate() {
                    for (j, wl) in wrap(g, l, 19.0, 480.0).iter().enumerate() {
                        g.text(wl, 404.0, 210.0 + dy + k as f32 * 54.0 + j as f32 * 24.0, 19.0, if k == 0 { pal::gain_glow_c(cb) } else { pal::CREAM });
                    }
                }
                if let Some(best) = self.settings.best_escape_t {
                    g.text_c(&format!("Личный рекорд выхода: мес. {best}"), W / 2.0, 484.0 + dy, 15.0, pal::GOLD);
                }
                if g.cartoon_button("ПРОДОЛЖИТЬ » СВОБОДА", self.sprites.ic_trophy.as_ref(), 420.0, 518.0 + dy, 440.0, 58.0, now - at > 0.6, pal::PAPER, pal::gain_c(cb), pal::INK) {
                    cmds.push(UiCmd::DismissEscape);
                }
            } else if self.won_modal {
                let (alpha, dy) = modal_pop((now - self.overlay_t) as f32);
                g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
                draw_sun_rays(g, W / 2.0, 260.0 + dy, 360.0, now, Color { a: 0.16 * alpha, ..pal::GOLD });
                g.cartoon_panel_alpha(200.0, 96.0 + dy, 880.0, 528.0, pal::INK, pal::PURPLE, alpha);
                g.panel_r(206.0, 102.0 + dy, 868.0, 56.0, 10.0, pal::PURPLE);
                g.text_c_outlined("ХОЗЯИН МИРА", W / 2.0, 114.0 + dy, 32.0, pal::WHITE, pal::INK);
                let top3 = s.leaderboard();
                let spots = [(640.0, 288.0, 54.0, 1), (450.0, 312.0, 36.0, 2), (830.0, 322.0, 26.0, 3)];
                for (idx, row) in top3.iter().take(3).enumerate() {
                    let (px, py, ph, place) = spots[idx];
                    let py = py + dy;
                    let tex = if row.is_player { self.sprites.hero_mood(true, false, false) } else { self.sprites.rival(&row.look) };
                    g.character(tex, px, py, 94.0);
                    g.panel(px - 66.0, py, 132.0, ph, if row.is_player { pal::GOLD } else { pal::BLUE_DARK });
                    g.text_c(&format!("#{place} {}", row.name.split_whitespace().next().unwrap_or(&row.name)), px, py + 8.0, 14.0, if row.is_player { pal::INK } else { pal::CREAM });
                }
                let st = &s.stats;
                let place = if s.rivals.is_empty() {
                    "Соперников не было. Место только ваше.".to_string()
                } else {
                    let n = top3.iter().position(|r| r.is_player).map(|i| i + 1).unwrap_or(1);
                    format!("Ваше место: {n} из {}.", top3.len())
                };
                let lines = [
                    format!("Три страны удержаны 12 месяцев · месяц {} (год {})", s.t, s.t / 12 + 1),
                    format!("Чистая стоимость {} · пик {}", money(s.net_worth()), money_short(st.peak_nw)),
                    format!("Выход из бегов: месяц {} · событий: {} · вынужденных продаж: {}", st.escaped_t.unwrap_or(0), st.events_seen, st.forced_sales),
                    place,
                ];
                for (k, l) in lines.iter().enumerate() {
                    g.text_c(l, W / 2.0, 384.0 + dy + k as f32 * 28.0, 18.0, pal::CREAM);
                }
                g.text_c(
                    &format!("Всего побед: {} · Рекорд победы: мес. {}", self.settings.wins_count.max(1), self.settings.best_win_t.unwrap_or(s.t)),
                    W / 2.0,
                    502.0 + dy,
                    15.0,
                    pal::GOLD,
                );
                if g.cartoon_button("Продолжить песочницу", None, 280.0, 536.0 + dy, 320.0, 54.0, true, pal::PAPER, pal::gain_c(cb), pal::INK) {
                    cmds.push(UiCmd::CloseWon { new_game: false });
                }
                if g.cartoon_button("Новый забег", None, 680.0, 536.0 + dy, 320.0, 54.0, true, pal::PAPER, pal::BLUE, pal::INK) {
                    cmds.push(UiCmd::CloseWon { new_game: true });
                }
            } else if let Some(pe) = s.pending.as_ref() {
                if let Some(ev) = self.d.event(&pe.id) {
                    let (alpha, dy) = modal_pop((now - self.modal_t) as f32);
                    g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
                    let (head, tag) = match ev.kind {
                        EventKind::Crisis => (pal::loss_c(cb), "КРИЗИС"),
                        EventKind::Lucky => (pal::gain_c(cb), "УДАЧА"),
                        EventKind::Life => (pal::BLUE, "ЖИЗНЬ"),
                    };
                    g.cartoon_panel_alpha(220.0, 108.0 + dy, 840.0, 504.0, pal::INK, head, alpha);
                    g.panel_r(226.0, 114.0 + dy, 828.0, 56.0, 10.0, head);
                    g.text_outlined(&ev.title.to_uppercase(), 248.0, 126.0 + dy, 26.0, pal::WHITE, pal::INK);
                    g.text_r(tag, 1032.0, 130.0 + dy, 18.0, pal::WHITE);

                    let ev_hero = match ev.kind {
                        EventKind::Crisis => self.sprites.hero_worried.as_ref(),
                        EventKind::Lucky => self.sprites.hero_rich.as_ref(),
                        EventKind::Life => self.sprites.hero_happy.as_ref(),
                    }.or(self.sprites.hero_front.as_ref());
                    g.character(ev_hero, 304.0, 398.0 + dy, 176.0);

                    let mut y = 188.0 + dy;
                    for l in wrap(g, &ev.text, 20.0, 640.0) {
                        g.text(&l, 386.0, y, 20.0, pal::CREAM);
                        y += 28.0;
                    }
                    y += 8.0;
                    for l in &pe.lines {
                        g.chip(l, 386.0, y, 18.0, line_color(l, cb));
                        y += 34.0;
                    }
                    if pe.needs_choice {
                        g.text("Решите сами — от выбора зависит результат.", 386.0, y + 4.0, 16.0, pal::MUTED);
                        y += 28.0;
                    }
                    if let Some(a) = &ev.advice {
                        if !s.ev.advice_seen.iter().any(|id| id == &ev.id) {
                            let box_y = (y + 6.0).min(452.0 + dy);
                            let alines = wrap(g, &format!("Дядя Монти: «{a}»"), 15.0, 580.0);
                            let box_h = (alines.len() as f32 * 20.0 + 18.0).max(56.0);
                            g.panel_r(386.0, box_y, 650.0, box_h, 8.0, Color { a: 0.72, ..pal::PANEL });
                            if let Some(m) = &self.sprites.monty {
                                g.draw_sprite_bottom(m, 414.0, box_y + box_h - 4.0, 48.0, 0.0);
                            }
                            let tx = if self.sprites.monty.is_some() { 446.0 } else { 398.0 };
                            for (li, l) in alines.iter().take(3).enumerate() {
                                g.text(l, tx, box_y + 9.0 + li as f32 * 20.0, 15.0, pal::GOLD);
                            }
                        }
                    }
                    if pe.id == "C1" && !s.rivals.is_empty() {
                        let mut rx = 248.0;
                        for r in s.rivals.iter().take(3) {
                            if let Some(sp) = &r.speech {
                                let msg = format!("{}: «{}»", r.name.split_whitespace().next().unwrap_or(&r.name), sp.text);
                                g.chip(&msg, rx, 476.0 + dy, 12.0, pal::CONCRETE);
                                rx += g.text_w(&msg, 12.0) + 20.0;
                                if rx > 880.0 { break; }
                            }
                        }
                    }

                    let ready = now - self.modal_t > 0.6;
                    if pe.needs_choice {
                        if let Some(ch) = &ev.choice {
                            if g.cartoon_button(&ch.accept_label, None, 300.0, 532.0 + dy, 320.0, 56.0, ready, pal::PAPER, pal::gain_c(cb), pal::INK) {
                                let opens = ch.accept.iter().any(|e| matches!(e, Effect::OpenMarket));
                                cmds.push(UiCmd::ResolvePending { accept: true, opens_market: opens, id: pe.id.clone() });
                            }
                            if g.button(&ch.decline_label, 660.0, 532.0 + dy, 320.0, 56.0, ready, pal::MUTED) {
                                cmds.push(UiCmd::ResolvePending { accept: false, opens_market: false, id: pe.id.clone() });
                            }
                        }
                    } else if g.cartoon_button("ПОНЯТНО", None, 490.0, 532.0 + dy, 300.0, 56.0, ready, pal::PAPER, pal::BLUE, pal::INK) {
                        cmds.push(UiCmd::DismissPending { id: pe.id.clone() });
                    }
                } else {
                    cmds.push(UiCmd::Act(Action::ResolveEvent { accept: false }));
                }
            } else if let Some((name, what)) = &self.snatch {
                let (alpha, dy) = modal_pop((now - self.overlay_t) as f32);
                g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
                g.cartoon_panel_alpha(250.0, 180.0 + dy, 780.0, 340.0, pal::INK, pal::BRICK, alpha);
                g.panel_r(256.0, 186.0 + dy, 768.0, 52.0, 10.0, pal::BRICK);
                g.text_c_outlined("ЛОТ УЖЕ ЗАБРАЛИ", W / 2.0, 198.0 + dy, 26.0, pal::WHITE, pal::INK);
                let msg = format!("{name} купил(а) «{what}», пока вы на него смотрели. Этого объявления больше нет.");
                for (k, l) in wrap(g, &msg, 20.0, 680.0).iter().enumerate() {
                    g.text(l, 280.0, 270.0 + dy + k as f32 * 28.0, 20.0, pal::CREAM);
                }
                g.text("Время на паузе. Пробел запустит его снова.", 280.0, 390.0 + dy, 16.0, pal::MUTED);
                if g.cartoon_button("Понятно", None, 490.0, 430.0 + dy, 300.0, 56.0, true, pal::PAPER, pal::BRICK, pal::INK) {
                    cmds.push(UiCmd::PlayClick(0.7));
                    cmds.push(UiCmd::DismissSnatch);
                }
            } else if let Some(id) = self.sell_confirm {
                if let Some(a) = s.asset(id) {
                    let (alpha, dy) = modal_pop((now - self.overlay_t) as f32);
                    let q = s.quote_sell(&self.d, a);
                    g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
                    g.cartoon_panel_alpha(340.0, 210.0 + dy, 600.0, 310.0, pal::INK, pal::GOLD, alpha);
                    let nm = self.d.asset_def(&a.kind).map(|d| d.name.as_str()).unwrap_or("");
                    g.text(&format!("Продать «{}»?", nm), 364.0, 228.0 + dy, 22.0, pal::CREAM);
                    let rows = [
                        ("Рыночная стоимость", q.value),
                        ("Сбор 3%", -q.fee),
                        ("Остаток кредита", -q.loan),
                        ("Налог на прирост", -q.gain_tax),
                    ];
                    for (k, (n, v)) in rows.iter().enumerate() {
                        g.kv_row(364.0, 916.0, 270.0 + dy + k as f32 * 30.0, 18.0, n, &money(*v), pal::CONCRETE, pal::signed_c(*v, cb));
                    }
                    g.kv_row(364.0, 916.0, 396.0 + dy, 20.0, "На руки", &money(q.proceeds), pal::CREAM, pal::signed_c(q.proceeds, cb));
                    if g.button("Продать", 364.0, 448.0 + dy, 260.0, 48.0, true, pal::BRICK) {
                        cmds.push(UiCmd::Act(Action::Sell { asset_id: id }));
                        cmds.push(UiCmd::CloseSell);
                    }
                    if g.button("Отмена", 656.0, 448.0 + dy, 260.0, 48.0, true, pal::MUTED) {
                        cmds.push(UiCmd::CloseSell);
                    }
                } else {
                    cmds.push(UiCmd::CloseSell);
                }
            } else if let Some(id) = self.repay_modal {
                if let Some(a) = s.asset(id) {
                    let (alpha, dy) = modal_pop((now - self.overlay_t) as f32);
                    let max_pay = a.loan.min(s.p.cash);
                    g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
                    g.cartoon_panel_alpha(360.0, 220.0 + dy, 560.0, 260.0, pal::INK, pal::BLUE, alpha);
                    let nm = self.d.asset_def(&a.kind).map(|d| d.name.as_str()).unwrap_or("");
                    g.text(&format!("Погасить кредит: {nm}"), 384.0, 238.0 + dy, 21.0, pal::CREAM);
                    g.text(&format!("Долг {} · Кэш {}", money(a.loan), money(s.p.cash)), 384.0, 274.0 + dy, 18.0, pal::CONCRETE);
                    for (k, (frac, lbl)) in [(0.25, "25%"), (0.50, "50%"), (1.0, "Всё")].iter().enumerate() {
                        let amt = max_pay * frac;
                        let bx = 384.0 + k as f32 * 172.0;
                        if g.button(&format!("{lbl} ({})", money_short(amt)), bx, 326.0 + dy, 160.0, 48.0, amt >= 1.0, pal::BLUE) {
                            cmds.push(UiCmd::Act(Action::Repay { asset_id: id, amount: amt }));
                            cmds.push(UiCmd::CloseRepay);
                        }
                    }
                    if g.button("Отмена", 510.0, 404.0 + dy, 260.0, 46.0, true, pal::MUTED) {
                        cmds.push(UiCmd::CloseRepay);
                    }
                } else {
                    cmds.push(UiCmd::CloseRepay);
                }
            } else if let Some(id) = self.refi_confirm {
                if let Some(a) = s.asset(id) {
                    let amt = s.refi_amount(&self.d, a);
                    if amt < 1.0 {
                        cmds.push(UiCmd::CloseRefi);
                    } else {
                        let (alpha, dy) = modal_pop((now - self.overlay_t) as f32);
                        let new_rate = s.loan_rate(&self.d, a.tier);
                        let net = amt * 0.98;
                        let old_i = a.loan * a.rate / 12.0;
                        let new_i = (a.loan + amt) * new_rate / 12.0;
                        g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
                        g.cartoon_panel_alpha(340.0, 210.0 + dy, 600.0, 300.0, pal::INK, pal::GOLD, alpha);
                        g.text("Рефинансирование (cash-out)", 364.0, 228.0 + dy, 22.0, pal::GOLD);
                        let rows = [
                            ("Увеличение кредита", money(amt), pal::CREAM),
                            ("Комиссия 2%", signed(-(amt * 0.02)), pal::loss_c(cb)),
                            ("На руки (кэш)", signed(net), pal::gain_c(cb)),
                            ("Ставка / % в месяц", format!("{} ({}/мес вместо {})", pct(new_rate), money_short(new_i), money_short(old_i)), pal::CONCRETE),
                        ];
                        for (k, (n, v, c)) in rows.iter().enumerate() {
                            g.kv_row(364.0, 916.0, 272.0 + dy + k as f32 * 32.0, 18.0, n, v, pal::CONCRETE, *c);
                        }
                        if g.button("Подтвердить", 364.0, 434.0 + dy, 260.0, 48.0, true, pal::GOLD) {
                            cmds.push(UiCmd::Act(Action::Refinance { asset_id: id }));
                            cmds.push(UiCmd::CloseRefi);
                        }
                        if g.button("Отмена", 656.0, 434.0 + dy, 260.0, 48.0, true, pal::MUTED) {
                            cmds.push(UiCmd::CloseRefi);
                        }
                    }
                } else {
                    cmds.push(UiCmd::CloseRefi);
                }
            } else if let Some(id) = self.inspect_asset {
                self.draw_asset_inspector_inner(g, s, id, now, &mut cmds);
            } else if let Some(ri) = self.inspect_rival {
                self.draw_rival_dossier_inner(g, s, ri, now, &mut cmds);
            }
        }
        self.exec_cmds(cmds);
    }

    fn draw_rival_dossier_inner(&self, g: &Gfx, s: &rdg_core::State, ri: usize, now: f64, cmds: &mut Vec<UiCmd>) {
        let Some(r) = s.rivals.get(ri) else {
            cmds.push(UiCmd::CloseRivalDossier);
            return;
        };
        let cb = g.colorblind;
        let (alpha, dy) = modal_pop((now - self.inspect_rival_at) as f32);
        let ready = now - self.inspect_rival_at > 0.12;
        let rows = s.leaderboard();
        let rank = rows.iter().position(|x| x.rival_index == Some(ri)).map(|p| p + 1).unwrap_or(ri + 1);
        let arch_col = match rdg_core::rivals::archetype_of(&r.look) {
            "business" => pal::PURPLE,
            "coder" => pal::BLUE,
            "tycoon" => pal::GOLD_DARK,
            "teacher" => pal::BILLS,
            _ => pal::BRICK,
        };
        let border = if rank == 1 { pal::GOLD } else { arch_col };

        g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
        g.cartoon_panel_alpha(210.0, 96.0 + dy, 860.0, 528.0, pal::NAVY_DEEP, border, alpha);
        g.panel_r(216.0, 102.0 + dy, 848.0, 52.0, 10.0, if rank == 1 { pal::GOLD_DARK } else { pal::BLUE_DARK });
        g.text_outlined(&format!("#{rank} {}", r.name), 232.0, 114.0 + dy, 23.0, pal::WHITE, pal::INK);
        if s.rivals.len() > 1 {
            if g.button("<", 660.0, 110.0 + dy, 30.0, 34.0, ready, pal::BLUE) {
                cmds.push(UiCmd::OpenRivalDossier((ri + s.rivals.len() - 1) % s.rivals.len()));
                return;
            }
            if g.button(">", 694.0, 110.0 + dy, 30.0, 34.0, ready, pal::BLUE) {
                cmds.push(UiCmd::OpenRivalDossier((ri + 1) % s.rivals.len()));
                return;
            }
        }
        g.text(&rdg_core::rivals::personality_name(&r.personality), 736.0, 118.0 + dy, 16.0, pal::GOLD);
        if g.button("X", 1024.0, 110.0 + dy, 34.0, 34.0, ready, pal::BRICK) {
            cmds.push(UiCmd::PlayClick(0.6));
            cmds.push(UiCmd::CloseRivalDossier);
            return;
        }

        // Левый профиль соперника
        g.cartoon_panel(232.0, 168.0 + dy, 270.0, 372.0, pal::PAPER_WARM, border);
        g.character(self.sprites.rival(&r.look), 367.0, 302.0 + dy, 126.0);
        let prof_nm = self.d.bal.professions.iter().find(|p| p.id == r.profession).map(|p| p.name.as_str()).unwrap_or(&r.profession);
        let st_txt = if r.bankrupt {
            "Банкрот".to_string()
        } else if r.p.free {
            "Свободный полёт".to_string()
        } else {
            format!("В бегах (серия {}/3)", r.p.exit_streak)
        };
        let debt: f64 = r.assets.iter().map(|a| a.loan).sum::<f64>() + r.p.card;
        let info = [
            ("Профессия", prof_nm.to_string(), pal::INK),
            ("Статус", st_txt, if r.bankrupt { pal::LOSS_DARK } else { pal::PANEL }),
            ("Кэш", money_short(r.p.cash), pal::INK),
            ("Долги", money_short(debt), if debt > 0.5 { pal::LOSS_DARK } else { pal::gain_c(cb) }),
            ("Пассив", format!("{}/мес", signed(r.last.passive)), pal::signed_c(r.last.passive, cb)),
            ("Чист. стоим.", money_short(r.net_worth()), pal::GOLD_DARK),
        ];
        for (k, (lbl, val, col)) in info.iter().enumerate() {
            g.kv_row(246.0, 488.0, 320.0 + dy + k as f32 * 26.0, 14.0, lbl, val, pal::PANEL, *col);
        }
        let diff = r.net_worth() - s.net_worth();
        let d_lbl = if diff > 100.0 {
            format!("Выше вас на {}", money_short(diff))
        } else if diff < -100.0 {
            format!("Ниже вас на {}", money_short(-diff))
        } else {
            "Почти вровень с вами".into()
        };
        g.chip_pill(&d_lbl, 248.0, 488.0 + dy, 13.0, if diff > 100.0 { pal::loss_c(cb) } else { pal::gain_c(cb) }, pal::WHITE);

        // Правый блок: портфель (топ-6 зданий без клонирования Owned) и реплика
        g.cartoon_panel(518.0, 168.0 + dy, 528.0, 372.0, pal::NAVY_HUD, pal::BLUE_DARK);
        g.text(&format!("Портфель: {} акт. · открыт T{}", r.assets.len(), r.max_tier), 536.0, 180.0 + dy, 17.0, pal::GOLD);
        let mult = s.rival_ask_mult(&self.d, r);
        let (dlbl, dcol) = if mult < 1.0 {
            ("-8% РАСПРОДАЖА", pal::gain_c(cb))
        } else if mult < 1.10 {
            ("+2% КРИЗИС", pal::GOLD_DARK)
        } else {
            ("+18% ВЫКУП", pal::BLUE)
        };
        if !r.bankrupt {
            g.chip_pill(dlbl, 886.0, 176.0 + dy, 11.0, dcol, pal::WHITE);
        }
        if let Some(sp) = &r.speech {
            if !sp.text.is_empty() {
                g.text(&format!("«{}»", truncate_str(&sp.text, 50)), 536.0, 203.0 + dy, 13.0, pal::CONCRETE);
            }
        }
        let mut sorted: Vec<&rdg_core::model::Owned> = r.assets.iter().collect();
        sorted.sort_by(|a, b| b.tier.cmp(&a.tier).then(b.level.cmp(&a.level)).then(b.value.total_cmp(&a.value)));
        let pages = sorted.len().div_ceil(6).max(1);
        let page = self.rival_page.min(pages - 1);
        let page_items: Vec<&rdg_core::model::Owned> = sorted.iter().copied().skip(page * 6).take(6).collect();
        let sel_id = self.rival_sel_asset
            .filter(|id| page_items.iter().any(|a| a.id == *id))
            .or_else(|| page_items.first().map(|a| a.id));
        if sorted.is_empty() {
            g.text("Пока не купил(а) ни одного актива", 536.0, 260.0 + dy, 17.0, pal::MUTED);
        } else {
            for (k, a) in page_items.iter().enumerate() {
                let cx = 534.0 + (k % 3) as f32 * 168.0;
                let cy = 226.0 + dy + (k / 3) as f32 * 134.0;
                let is_sel = sel_id == Some(a.id);
                let fill = if is_sel { Color::from_hex(0xFFF3C4) } else { pal::PAPER };
                let cbord = if is_sel { pal::GOLD } else { pal::tier(a.tier) };
                g.cartoon_panel(cx, cy, 160.0, 126.0, fill, cbord);
                if ready && !r.bankrupt && g.hover(cx, cy, 160.0, 126.0) && g.clicked {
                    cmds.push(UiCmd::PlayClick(0.55));
                    cmds.push(UiCmd::SelectRivalAsset(a.id));
                }
                let (tex, tint) = self.building_look(&a.kind, a.tier);
                if let Some(tex) = tex {
                    g.draw_sprite_bottom_tint(tex, cx + 80.0, cy + 62.0, 48.0, 0.15, tint);
                }
                g.chip(&format!("T{} Ур.{}", a.tier, a.level), cx + 8.0, cy + 7.0, 10.0, if a.level >= 5 { pal::GOLD } else { pal::CREAM });
                let nm = self.asset_label(&a.kind);
                g.text_c(truncate_str(&nm, 15), cx + 80.0, cy + 69.0, 12.5, pal::INK);
                g.text_c(&format!("{} · {}/м", money_short(a.value), signed(a.last_cf)), cx + 80.0, cy + 91.0, 11.5, pal::signed_c(a.last_cf, cb));
            }
        }

        let frac = if self.rival_loan { 1.0 } else { 0.0 };
        let deal_q = if !r.bankrupt {
            sel_id.and_then(|aid| s.quote_rival_buy(&self.d, r.id, aid, frac).ok().map(|q| (aid, q)))
        } else {
            None
        };
        if let Some((aid, q)) = &deal_q {
            let nm = sorted.iter().find(|a| a.id == *aid).map(|a| self.asset_label(&a.kind)).unwrap_or_default();
            g.text(
                &format!(
                    "Выкуп «{}»: цена {} · свои {} · поток {}/мес",
                    truncate_str(&nm, 14),
                    money_short(q.ask),
                    money_short(q.cash_needed),
                    signed(q.cashflow)
                ),
                534.0,
                504.0 + dy,
                13.0,
                pal::CREAM,
            );
        }
        if pages > 1 {
            if g.button("<", 936.0, 498.0 + dy, 28.0, 28.0, ready && page > 0, pal::BLUE) {
                cmds.push(UiCmd::PlayClick(0.55));
                cmds.push(UiCmd::RivalPage(page - 1));
            }
            g.text_c(&format!("{}/{}", page + 1, pages), 986.0, 505.0 + dy, 13.0, pal::CREAM);
            if g.button(">", 1008.0, 498.0 + dy, 28.0, 28.0, ready && page + 1 < pages, pal::BLUE) {
                cmds.push(UiCmd::PlayClick(0.55));
                cmds.push(UiCmd::RivalPage(page + 1));
            }
        }

        if g.button("Рейтинг (R)", 232.0, 556.0 + dy, 184.0, 46.0, ready, pal::BLUE) {
            cmds.push(UiCmd::PlayClick(0.6));
            cmds.push(UiCmd::CloseRivalDossier);
            cmds.push(UiCmd::ToggleBoard(true));
        }
        if g.button(if self.rival_loan { "В кредит" } else { "За кэш" }, 424.0, 556.0 + dy, 96.0, 46.0, ready && !r.bankrupt, if self.rival_loan { pal::BLUE } else { pal::BLUE_DARK }) {
            cmds.push(UiCmd::PlayClick(0.55));
            cmds.push(UiCmd::ToggleRivalLoan);
        }
        if let Some(aid) = sel_id.filter(|_| !r.bankrupt) {
            let can_res = s.can_rival_buy(&self.d, r.id, aid, frac);
            match can_res {
                Ok(q) => {
                    if g.cartoon_button(
                        &format!("Выкупить за {} ({}/м)", money_short(q.cash_needed), signed(q.cashflow)),
                        None,
                        528.0,
                        556.0 + dy,
                        324.0,
                        46.0,
                        ready,
                        pal::PAPER,
                        pal::gain_c(cb),
                        pal::INK,
                    ) {
                        cmds.push(UiCmd::BuyRivalAsset { rival_id: r.id, asset_id: aid });
                    }
                }
                Err(e) => {
                    let _ = g.button(&e.text(), 528.0, 556.0 + dy, 324.0, 46.0, false, pal::MUTED);
                }
            }
        } else {
            let _ = g.button("Нет активов для выкупа", 528.0, 556.0 + dy, 324.0, 46.0, false, pal::MUTED);
        }
        if g.button("Закрыть", 860.0, 556.0 + dy, 186.0, 46.0, ready, pal::MUTED) {
            cmds.push(UiCmd::PlayClick(0.6));
            cmds.push(UiCmd::CloseRivalDossier);
        }
    }

    fn draw_asset_inspector_inner(&self, g: &Gfx, s: &rdg_core::State, id: u32, now: f64, cmds: &mut Vec<UiCmd>) {
        let Some(a) = s.asset(id) else {
            cmds.push(UiCmd::CloseInspectAsset);
            return;
        };
        let cb = g.colorblind;
        let (alpha, dy) = modal_pop((now - self.inspect_opened_at) as f32);
        let ready = now - self.inspect_opened_at > 0.06;
        let max_lvl = self.d.max_upgrade_level();
        let Some(def) = self.d.asset_def(&a.kind) else { return };
        let stage = self.d.upgrade_stage(a.level);

        g.rect(0.0, 0.0, W, H, Color { a: 0.62 * alpha, ..pal::BG });
        g.cartoon_panel_alpha(250.0, 100.0 + dy, 780.0, 520.0, pal::NAVY_DEEP, if a.level >= max_lvl { pal::GOLD } else { pal::BLUE }, alpha);
        g.panel_r(256.0, 106.0 + dy, 768.0, 54.0, 10.0, if a.level >= max_lvl { pal::GOLD_DARK } else { pal::BLUE_DARK });
        let mut tx = 276.0;
        if a.level >= max_lvl {
            if let Some(crown) = &self.sprites.badge_flagship {
                g.texture(crown, 272.0, 117.0 + dy, 32.0, 32.0);
                tx = 310.0;
            }
        }
        g.text_outlined(&format!("T{} · {}", a.tier, truncate_str(&def.name, 18)), tx, 118.0 + dy, 22.0, pal::WHITE, pal::INK);
        if s.assets.len() > 1 {
            if g.button("<", 618.0, 114.0 + dy, 30.0, 34.0, ready, pal::BLUE) {
                cmds.push(UiCmd::CycleInspectAsset(-1));
                return;
            }
            if g.button(">", 652.0, 114.0 + dy, 30.0, 34.0, ready, pal::BLUE) {
                cmds.push(UiCmd::CycleInspectAsset(1));
                return;
            }
        }
        g.text(&format!("Ур. {}/{} · {}", a.level, max_lvl, stage.name), 692.0, 122.0 + dy, 15.0, pal::GOLD);
        for k in 0..max_lvl as usize {
            draw_star_pip(g, 894.0 + k as f32 * 15.0, 132.0 + dy, 5.5, if k < a.level as usize { pal::GOLD } else { Color { a: 0.25, ..pal::CREAM } });
        }
        if g.button("X", 982.0, 114.0 + dy, 34.0, 34.0, ready, pal::BRICK) {
            cmds.push(UiCmd::PlayClick(0.6));
            cmds.push(UiCmd::CloseInspectAsset);
            return;
        }

        // Левый блок — витрина объекта
        g.cartoon_panel(274.0, 172.0 + dy, 224.0, 256.0, pal::PAPER_WARM, if a.level >= max_lvl { pal::GOLD } else { pal::BLUE });
        if s.t < a.lease_until {
            g.chip_pill(&format!("Аренда {} мес.", a.lease_until - s.t), 284.0, 180.0 + dy, 11.0, pal::BILLS, pal::WHITE);
        }
        if a.level >= max_lvl {
            g.panel_r(304.0, 286.0 + dy, 164.0, 28.0, 14.0, Color { a: 0.45, ..pal::GOLD });
        }
        let (tex, tint) = self.building_look(&a.kind, a.tier);
        if let Some(tex) = tex {
            g.draw_sprite_bottom_tint(tex, 386.0, 304.0 + dy, 132.0, 0.28, tint);
        }
        g.text(&format!("Качество: {:.0}%", a.quality * 100.0), 290.0, 326.0 + dy, 15.0, pal::INK);
        g.text(&format!("Владение: {} мес.", s.t.saturating_sub(a.bought_t)), 290.0, 350.0 + dy, 15.0, pal::PANEL);
        g.text(
            &if a.loan > 0.0 { format!("Долг: {} ({})", money_short(a.loan), pct(a.rate)) } else { "Без кредита".into() },
            290.0,
            374.0 + dy,
            14.0,
            if a.loan > 0.0 { pal::LOSS_DARK } else { pal::gain_c(cb) },
        );
        g.text(&format!("Нал. база: {}", money_short(a.basis)), 290.0, 398.0 + dy, 14.0, pal::PANEL);

        // Правый блок — сравнение «Было » Станет» или сводка Флагмана
        g.cartoon_panel(512.0, 172.0 + dy, 496.0, 256.0, Color { a: 0.96, ..pal::PANEL }, pal::GOLD_DARK);
        match s.quote_upgrade(&self.d, id) {
            Ok(q) => {
                let next_st = self.d.upgrade_stage(q.to_level);
                g.text(&format!("Улучшение: Ур.{} » Ур.{} ({})", q.from_level, q.to_level, next_st.name), 530.0, 184.0 + dy, 18.0, pal::GOLD);
                let mut y = 216.0 + dy;
                let pb = if q.payback_months.is_finite() { format!("~{:.0} мес.", q.payback_months) } else { "—".into() };
                for (lbl, v, col) in [
                    ("NOI / мес", format!("{} » {}", money_short(q.noi_before), money_short(q.noi_after)), pal::gain_glow_c(cb)),
                    ("Чистый поток", format!("{} » {}/мес", signed(q.cf_before), signed(q.cf_after)), pal::signed_c(q.cf_after, cb)),
                    ("Оценка актива", format!("{} » {}", money_short(q.value_before), money_short(q.value_after)), pal::GOLD),
                    ("Риск простоя", format!("{:.1}% » {:.1}%", q.vacancy_before * 100.0, q.vacancy_after * 100.0), pal::CREAM),
                    ("Удар кризиса", format!("{:.0}% » {:.0}%", q.crisis_sens_before * 100.0, q.crisis_sens_after * 100.0), pal::CREAM),
                    ("Окупаемость", pb, pal::CONCRETE),
                ] {
                    g.line(530.0, y + 22.0, 990.0, y + 22.0, 1.0, Color { a: 0.14, ..pal::WHITE });
                    g.kv_row(530.0, 990.0, y, 16.0, lbl, &v, pal::CONCRETE, col);
                    y += 28.0;
                }
                if q.refi_after >= 1.0 {
                    g.chip(&format!("BRRRR: рефин. +{}", money_short(q.refi_after * 0.98)), 530.0, 392.0 + dy, 13.0, pal::GOLD);
                }
                let gain = q.cf_after - q.cf_before;
                if !s.p.free && gain > 0.5 {
                    let gap = (s.lv() - s.last.passive_test).max(1.0);
                    let msg = if s.last.passive_test + gain >= s.lv() {
                        "Выводит из бегов!".into()
                    } else {
                        format!("К свободе: +{:.0}%", (gain / gap * 100.0).min(999.0))
                    };
                    let cw = g.text_w(&msg, 12.5) + 12.0;
                    g.chip(&msg, 990.0 - cw, 392.0 + dy, 12.5, pal::gain_glow_c(cb));
                }
            }
            Err(_) => {
                g.text("МАКСИМАЛЬНЫЙ УРОВЕНЬ — ФЛАГМАН", 530.0, 186.0 + dy, 18.0, pal::GOLD);
                let noi_now = s.noi_calc(&self.d, a);
                let vac_now = def.vacancy * self.d.upgrade_vac_mult(a.level);
                let sens_now = def.crisis_sens * self.d.upgrade_crisis_mult(a.level);
                let mut y = 224.0 + dy;
                for (lbl, v, col) in [
                    ("Текущий NOI / мес", money_short(noi_now), pal::gain_glow_c(cb)),
                    ("Чистый поток", format!("{}/мес", signed(a.last_cf)), pal::signed_c(a.last_cf, cb)),
                    ("Оценка актива", money(a.value), pal::GOLD),
                    ("Риск простоя", format!("{:.1}% (минимум)", vac_now * 100.0), pal::CREAM),
                    ("Щит от кризиса", format!("{:.0}% удара", sens_now * 100.0), pal::gain_glow_c(cb)),
                ] {
                    g.kv_row(530.0, 990.0, y, 17.0, lbl, &v, pal::CONCRETE, col);
                    y += 32.0;
                }
                if let Ok(rq) = s.quote_reprice(&self.d, id) {
                    g.kv_row(
                        530.0,
                        990.0,
                        y,
                        15.0,
                        "Перекредитование",
                        &format!("{} » {} (сбор {})", pct(rq.old_rate), pct(rq.new_rate), money_short(rq.fee)),
                        pal::CONCRETE,
                        pal::gain_glow_c(cb),
                    );
                }
            }
        }

        let can_up = s.can_upgrade(&self.d, id);
        let up_label = match &can_up {
            Ok(q) => format!("УЛУЧШИТЬ ДО УР.{} за {}", q.to_level, money(q.cost)),
            Err(ActionError::MaxLevel) => "МАКСИМАЛЬНЫЙ УРОВЕНЬ (ФЛАГМАН)".into(),
            Err(e) => e.text(),
        };
        if g.cartoon_button(&up_label, self.sprites.ic_coin.as_ref(), 274.0, 442.0 + dy, 734.0, 56.0, ready && can_up.is_ok(), pal::PAPER, pal::gain_c(cb), pal::INK) {
            cmds.push(UiCmd::Act(Action::Upgrade { asset_id: id }));
        }

        let locked = s.t < a.locked_until;
        let refi_amt = s.refi_amount(&self.d, a);
        let reprice = s.quote_reprice(&self.d, id).ok();
        let lease_q = s.quote_lease(&self.d, id).ok();
        if g.button("Погасить", 274.0, 516.0 + dy, 126.0, 46.0, ready && a.loan > 0.0 && s.p.cash > 1.0, pal::BLUE) {
            cmds.push(UiCmd::PlayClick(0.6));
            cmds.push(UiCmd::CloseInspectAsset);
            cmds.push(UiCmd::OpenRepay(id));
        }
        if refi_amt >= 1.0 {
            if g.button(&format!("Рефин. (+{})", money_short(refi_amt * 0.98)), 408.0, 516.0 + dy, 168.0, 46.0, ready, pal::GOLD) {
                cmds.push(UiCmd::PlayClick(0.6));
                cmds.push(UiCmd::CloseInspectAsset);
                cmds.push(UiCmd::OpenRefi(id));
            }
        } else if let Some(rq) = reprice {
            if g.button(
                &format!("Ставка » {} (+{}/м)", pct(rq.new_rate), money_short(rq.monthly_saved)),
                408.0,
                516.0 + dy,
                168.0,
                46.0,
                ready && s.p.cash >= rq.fee,
                pal::gain_c(cb),
            ) {
                cmds.push(UiCmd::Act(Action::RepriceLoan { asset_id: id }));
            }
        } else {
            let _ = g.button("Рефин.", 408.0, 516.0 + dy, 168.0, 46.0, false, pal::GOLD);
        }
        if s.t < a.lease_until {
            let _ = g.button(&format!("Аренда {}м", a.lease_until - s.t), 584.0, 516.0 + dy, 166.0, 46.0, false, pal::BILLS);
        } else if let Some(lq) = lease_q {
            if g.button(
                &format!("Контракт {}", money_short(lq.fee)),
                584.0,
                516.0 + dy,
                166.0,
                46.0,
                ready && s.p.cash >= lq.fee,
                pal::gain_c(cb),
            ) {
                cmds.push(UiCmd::Act(Action::SignLease { asset_id: id }));
            }
        }
        if g.button(if locked { "Блок" } else { "Продать" }, 758.0, 516.0 + dy, 118.0, 46.0, ready && !locked, pal::BRICK) {
            cmds.push(UiCmd::PlayClick(0.6));
            cmds.push(UiCmd::CloseInspectAsset);
            cmds.push(UiCmd::OpenSell(id));
        }
        if g.button("Закрыть", 884.0, 516.0 + dy, 124.0, 46.0, ready, pal::MUTED) {
            cmds.push(UiCmd::PlayClick(0.6));
            cmds.push(UiCmd::CloseInspectAsset);
        }
        if s.t < a.lease_until {
            g.text_c(&format!("Якорный арендатор: 0% простоя и +8% дохода ещё {} мес.", a.lease_until - s.t), 640.0, 574.0 + dy, 13.0, pal::gain_glow_c(cb));
        } else if let Some(lq) = lease_q {
            let payback = if lq.payback_months.is_finite() {
                format!(", окуп. {:.0} мес.", lq.payback_months.ceil())
            } else {
                String::new()
            };
            g.text_c(
                &format!("Контракт (L): 24 мес. без простоя и +8% NOI (+{}/мес{}, блок продажи 12 мес.)", money_short((lq.cf_after - lq.cf_before).max(0.0)), payback),
                640.0,
                574.0 + dy,
                13.0,
                pal::CONCRETE,
            );
        }
    }
}
