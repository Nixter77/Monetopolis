//! Приложение: машина экранов (GDD §4.1), игровой цикл с фиксированным тиком, реакции на Notice.
use super::audio::{Audio, Sfx};
use super::fx::{Flash, Fx};
use super::sprites::Sprites;
use super::{pal, storage, Gfx, H, W};
use macroquad::prelude::*;

#[path = "input.rs"]
mod input;
use rdg_core::data::EventKind;
use rdg_core::economy::{trap_monthly_payment, Action, ActionError, Notice};
use rdg_core::format::{money, money_short, pct, signed};
use rdg_core::model::Listing;
use rdg_core::{save, GameData, State};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen { Title, Profession, Main, Market, Portfolio, Events, Menu }

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub muted: bool,
    pub master: f32,
    pub sfx_vol: f32,
    pub colorblind: bool,
    pub shake: bool,
    pub tutorial_done: bool,
    /// Первая подсказка рейтинга уже закрыта.
    #[serde(default)]
    pub board_hint_done: bool,
    pub rivals_count: usize,
    pub best_escape_t: Option<u32>,
    pub best_win_t: Option<u32>,
    pub best_nw: f64,
    pub wins_count: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            muted: false, master: 0.7, sfx_vol: 1.0, colorblind: false, shake: true,
            tutorial_done: false, board_hint_done: false, rivals_count: 4,
            best_escape_t: None, best_win_t: None, best_nw: 0.0, wins_count: 0,
        }
    }
}

pub struct App {
    pub d: GameData,
    pub s: Option<State>,
    pub screen: Screen,
    prev_screen: Screen,
    pub settings: Settings,
    speed: usize,
    paused: bool,
    fast_skip: bool,
    acc: f32,
    pub audio: Audio,
    fx: Fx,
    fl: [Flash; 4], // кэш, ПД, ЛР, ЧС
    board_page: usize,
    market_tier: u8,
    market_sel: Option<usize>,
    /// Объявление в момент выбора, не то, что позже лежит по тому же индексу.
    watched: Option<Listing>,
    /// Кто и что забрал с витрины, пока игрок смотрел это объявление.
    snatch: Option<(String, String)>,
    market_traps: bool,
    market_sort: u8,
    /// Сдвиг витрины. При 6 объявлениях тира предел 0 — раскладка 1280×720 не едет.
    market_scroll: f32,
    market_key_cached: Option<u64>,
    market_idxs: Vec<usize>,
    last_card_click: Option<(usize, f64)>,
    market_buy_anim: Option<(String, f64)>,
    realtor_line: String,
    loan_frac: f64,
    port_tab: u8,
    port_scroll: usize,
    port_tier_filter: u8,
    port_sort: u8,
    inspect_asset: Option<u32>,
    inspect_opened_at: f64,
    inspect_rival: Option<usize>,
    inspect_rival_at: f64,
    city_t: f64,
    sell_confirm: Option<u32>,
    repay_modal: Option<u32>,
    refi_confirm: Option<u32>,
    events_filter: u8,
    events_scroll: usize,
    confirm_new: bool,
    toast: Option<(String, f64, bool)>,
    banner: Option<(String, String, f64, Color)>,
    modal_t: f64,
    escape_modal: Option<f64>,
    won_modal: bool,
    appear: Vec<(u32, f64)>,
    agg: (f64, u32),
    unread: u32,
    save_ok: bool,
    save_dirty: bool,
    settings_dirty: bool,
    /// Сколько кадров реакции подряд сейв откладывался. На втором пишем всё равно.
    save_hold: u8,
    started: bool,
    show_board: bool,
    pub sprites: Sprites,
}

const SPEEDS: [&str; 4] = ["1×", "2×", "4×", "8×"];

fn wrap(g: &Gfx, text: &str, size: f32, maxw: f32) -> Vec<String> {
    let mut lines = vec![];
    let mut cur = String::new();
    for w in text.split_whitespace() {
        let cand = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
        if g.text_w(&cand, size) > maxw && !cur.is_empty() { lines.push(std::mem::take(&mut cur)); cur = w.to_string(); } else { cur = cand; }
    }
    if !cur.is_empty() { lines.push(cur); }
    lines
}

fn line_color(l: &str, cb: bool) -> Color {
    if l.contains('−') { pal::loss_glow_c(cb) } else if l.contains('+') { pal::gain_glow_c(cb) } else { pal::CREAM }
}

fn hr(x: f32, y: f32, w: f32, h: f32) -> input::HitRect { input::HitRect { x, y, w, h } }

fn hit_at(p: Vec2, r: input::HitRect, pad: f32) -> bool {
    input::hit_padded(r.x, r.y, r.w, r.h, p.x, p.y, pad)
}

fn speed_rect(i: usize) -> input::HitRect { hr(236.0 + i as f32 * 52.0, 83.0, 48.0, 22.0) }
fn skip_rect() -> input::HitRect { hr(444.0, 83.0, 124.0, 22.0) }
fn menu_rect() -> input::HitRect { hr(574.0, 83.0, 74.0, 22.0) }
fn pause_rect() -> input::HitRect { hr(1192.0, 10.0, 74.0, 62.0) }
fn back_rect() -> input::HitRect { hr(16.0, 9.0, 120.0, 40.0) }
fn buy_rect() -> input::HitRect { hr(844.0, 636.0, 396.0, 56.0) }
fn bottom_rects() -> [input::HitRect; 3] {
    [hr(36.0, 632.0, 290.0, 72.0), hr(348.0, 632.0, 290.0, 72.0), hr(660.0, 632.0, 290.0, 72.0)]
}

fn listing_yield(d: &GameData, l: &Listing) -> f64 {
    d.tier(l.tier).noi_rate * l.quality * l.market_value / l.ask
}

fn listing_noi(d: &GameData, l: &Listing) -> f64 {
    d.tier(l.tier).noi_rate * l.quality * l.market_value
}

fn market_fingerprint(tier: u8, sort: u8, s: &State) -> u64 {
    let mut h = (u64::from(tier) << 8) | u64::from(sort);
    for l in &s.market {
        h = h.wrapping_mul(0x100000001b3).wrapping_add(l.ask.to_bits() ^ (u64::from(l.tier) << 40) ^ l.quality.to_bits());
        for b in l.kind.bytes() { h = h.wrapping_mul(0x100000001b3).wrapping_add(u64::from(b)); }
    }
    h
}

/// (высота карточки, шаг ряда). Совпадает с прежней сеткой: 6 лотов — 2 ряда, больше — 3.
fn market_card_pitch(n: usize) -> (f32, f32) {
    if n > 6 { (112.0, 118.0) } else { (168.0, 176.0) }
}

fn market_max_scroll(n: usize) -> f32 {
    let shown = n.min(9);
    if shown == 0 { return 0.0; }
    let (_, row_step) = market_card_pitch(n);
    let rows = ((shown - 1) / 3) + 1;
    (input::market_card_y(rows, row_step, 0.0) - 514.0).max(0.0)
}

struct CardSlot { index: usize, x: f32, y: f32, w: f32, h: f32 }

#[derive(Clone, Copy)]
enum OppAction {
    PayCard,
    SpecialDeal { listing: usize, tier: u8 },
    UpgradeBest { asset_id: u32 },
    RefinanceBest { asset_id: u32 },
}

fn month_short_ru(t: u32) -> &'static str {
    const M: [&str; 12] = ["Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек"];
    M[(t % 12) as usize]
}

fn input_reaction(g: &Gfx) -> bool {
    if g.clicked { return true; }
    const KEYS: [KeyCode; 17] = [
        KeyCode::N, KeyCode::Escape, KeyCode::Space, KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4,
        KeyCode::M, KeyCode::P, KeyCode::B, KeyCode::E, KeyCode::L, KeyCode::R, KeyCode::U, KeyCode::Enter,
        KeyCode::Left, KeyCode::Right,
    ];
    KEYS.iter().any(|k| is_key_pressed(*k))
}

/// 12 площадок в центральной части доски (не перекрывают пруд вверху-справа и деревья по краям).
fn board_pad(i: usize) -> Vec2 {
    const PADS: [(f32, f32); 12] = [
        (345.0, 535.0), (490.0, 540.0), (635.0, 540.0), (780.0, 535.0),
        (345.0, 415.0), (490.0, 410.0), (635.0, 415.0), (780.0, 410.0),
        (375.0, 295.0), (520.0, 285.0), (660.0, 285.0), (825.0, 305.0),
    ];
    let p = PADS[i % PADS.len()];
    vec2(p.0, p.1)
}

fn draw_star_pip(g: &Gfx, cx: f32, cy: f32, r: f32, col: Color) {
    g.tri(vec2(cx, cy - r), vec2(cx + r * 0.42, cy), vec2(cx - r * 0.42, cy), col);
    g.tri(vec2(cx, cy + r), vec2(cx - r * 0.42, cy), vec2(cx + r * 0.42, cy), col);
    g.tri(vec2(cx - r, cy), vec2(cx, cy - r * 0.42), vec2(cx, cy + r * 0.42), col);
    g.tri(vec2(cx + r, cy), vec2(cx, cy + r * 0.42), vec2(cx, cy - r * 0.42), col);
}

fn draw_sun_rays(g: &Gfx, cx: f32, cy: f32, radius: f32, now: f64, col: Color) {
    let base = (now * 0.25) as f32;
    for i in 0..10 {
        let a1 = base + i as f32 * std::f32::consts::TAU / 10.0;
        let a2 = a1 + 0.22;
        g.tri(
            vec2(cx, cy),
            vec2(cx + a1.cos() * radius, cy + a1.sin() * radius),
            vec2(cx + a2.cos() * radius, cy + a2.sin() * radius),
            col,
        );
    }
}

impl App {
    pub fn new(d: GameData, mut audio: Audio, sprites: Sprites) -> App {
        let s = storage::get(save::SAVE_KEY).and_then(|raw| save::from_str(&raw).ok());
        let settings: Settings = storage::get(save::SETTINGS_KEY)
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        audio.muted = settings.muted;
        audio.master = settings.master.clamp(0.0, 1.0);
        audio.sfx_vol = settings.sfx_vol.clamp(0.0, 1.0);
        let mut fx = Fx::default();
        fx.shake_enabled = settings.shake;
        let mut a = App {
            d, s, screen: Screen::Title, prev_screen: Screen::Title, settings, speed: 0, paused: false, fast_skip: false, acc: 0.0,
            audio, fx, fl: [Flash::new(0.0), Flash::new(0.0), Flash::new(0.0), Flash::new(0.0)],
            board_page: 0, market_tier: 1, market_sel: None, watched: None, snatch: None, market_traps: false, market_sort: 0,
            market_scroll: 0.0, market_key_cached: None, market_idxs: Vec::new(), last_card_click: None,
            market_buy_anim: None, realtor_line: "Выбирайте активы с зелёной доходностью!".into(),
            loan_frac: 1.0, port_tab: 0, port_scroll: 0, port_tier_filter: 0, port_sort: 0,
            inspect_asset: None, inspect_opened_at: 0.0,
            inspect_rival: None, inspect_rival_at: 0.0, city_t: 0.0,
            sell_confirm: None, repay_modal: None, refi_confirm: None, events_filter: 0, events_scroll: 0,
            confirm_new: false, toast: None, banner: None, modal_t: 0.0, escape_modal: None, won_modal: false,
            appear: vec![], agg: (0.0, 0), unread: 0, save_ok: true, save_dirty: false, settings_dirty: false, save_hold: 0,
            started: false, show_board: false, sprites,
        };
        a.sync_flashes(true);
        a
    }

    fn save_settings(&mut self) {
        self.audio.muted = self.settings.muted;
        self.audio.master = self.settings.master.clamp(0.0, 1.0);
        self.audio.sfx_vol = self.settings.sfx_vol.clamp(0.0, 1.0);
        self.fx.shake_enabled = self.settings.shake;
        self.settings_dirty = true;
        if let Ok(json) = serde_json::to_string(&self.settings) {
            storage::stash(save::SETTINGS_KEY, &json);
        }
    }

    fn sync_flashes(&mut self, snap: bool) {
        let Some(s) = &self.s else { return };
        let vals = [s.p.cash - s.p.card, s.last.passive, s.last.expenses.max(s.lv()), s.net_worth()];
        let th = [0.0005, 0.005, 0.005, 0.0025];
        for i in 0..4 { if snap { self.fl[i] = Flash::new(vals[i]); } else { self.fl[i].set(vals[i], th[i]); } }
    }

    fn persist(&mut self) {
        self.save_dirty = true;
        if let Some(s) = &self.s {
            storage::stash(save::SAVE_KEY, &save::to_string(s));
        }
    }

    /// Запись на диск / localStorage. На кадре нажатия откладывается, чтобы клик успел нарисоваться.
    fn flush_storage(&mut self, reaction: bool) {
        if !self.save_dirty && !self.settings_dirty { return; }
        if reaction {
            self.save_hold = self.save_hold.saturating_add(1);
            if self.save_hold < 2 { return; }
        }
        self.save_hold = 0;
        if self.settings_dirty {
            self.settings_dirty = false;
            if let Ok(json) = serde_json::to_string(&self.settings) {
                let _ = storage::set(save::SETTINGS_KEY, &json);
            }
        }
        if self.save_dirty {
            self.save_dirty = false;
            if let Some(s) = &self.s {
                self.save_ok = storage::set(save::SAVE_KEY, &save::to_string(s));
            }
        }
    }

    fn toast(&mut self, t: impl Into<String>, good: bool) { self.toast = Some((t.into(), get_time(), good)); }

    fn act(&mut self, a: Action) -> bool {
        let Some(s) = &mut self.s else { return false };
        match s.apply(&self.d, a) {
            Ok(n) => { self.handle(n); self.persist(); self.sync_flashes(false); true }
            Err(e) => { self.toast(e.text(), false); self.audio.play(Sfx::Loss, 0.4); false }
        }
    }

    fn slot_pos(&self, asset_id: u32) -> Vec2 {
        let Some(s) = &self.s else { return vec2(640.0, 380.0) };
        let idx = s.assets.iter().position(|a| a.id == asset_id).unwrap_or(0);
        board_pad(idx % 12)
    }

    /// Реакция на уведомления ядра: звуки, всплывающие числа, модалки.
    fn handle(&mut self, notices: Vec<Notice>) {
        let cash_pos = vec2(260.0, 82.0);
        for n in notices {
            let (cash, speed) = { let s = self.s.as_ref().unwrap(); (s.p.cash, self.speed) };
            match n {
                Notice::TickCash { delta } => {
                    self.check_records(false, false);
                    if delta >= 1.0f64.max(0.005 * cash) { self.audio.play(Sfx::Gain, Audio::gain_volume(delta, cash)); }
                    if delta <= -(1.0f64.max(0.01 * cash)) { self.audio.play(Sfx::Loss, 0.8); }
                    if delta < 0.0 && cash > 0.0 && delta <= -0.2 * (cash - delta) { self.fx.big_loss(); }
                    if speed <= 1 && !self.fast_skip {
                        let start = self.board_page * 12;
                        let items: Vec<(u32, f64)> = self.s.as_ref().unwrap().assets.iter().map(|a| (a.id, a.last_cf)).collect();
                        for (i, (id, cf)) in items.into_iter().enumerate() {
                            if i < start || i >= start + 12 || cf.abs() < 1.0 { continue; }
                            let p = self.slot_pos(id);
                            self.fx.popup(signed(cf), p.x, p.y - 76.0, cf > 0.0, false);
                        }
                    } else {
                        self.agg.0 += delta; self.agg.1 += 1;
                        if self.agg.1 >= 3 {
                            let (sum, k) = self.agg;
                            self.fx.popup(format!("{} (×{k})", signed(sum)), cash_pos.x + 80.0, cash_pos.y + 30.0, sum >= 0.0, false);
                            self.agg = (0.0, 0);
                        }
                    }
                }
                Notice::Bought { asset_id, cash_spent, .. } => {
                    self.audio.play(Sfx::Buy, 1.0);
                    self.audio.play_later(Sfx::NewAsset, 0.15, 0.9);
                    let to = self.slot_pos(asset_id);
                    self.fx.coins(cash_pos, to);
                    self.fx.burst(to.x, to.y - 48.0, pal::GOLD, 10);
                    self.fx.popup(signed(-cash_spent), cash_pos.x + 80.0, cash_pos.y + 30.0, false, cash_spent >= 0.05 * cash.max(1.0));
                    self.appear.push((asset_id, get_time() + 0.15));
                    if let Some(s) = &self.s {
                        if let Some(a) = s.asset(asset_id) {
                            let nm = self.d.asset_def(&a.kind).map(|d| d.name.clone()).unwrap_or_default();
                            self.market_buy_anim = Some((nm, get_time()));
                            self.realtor_line = "Отличная сделка! Пусть приносит доход!".into();
                        }
                        self.board_page = s.assets.len().saturating_sub(1) / 12;
                    }
                }
                Notice::Sold { proceeds, .. } => {
                    self.audio.play(Sfx::Sell, 0.9);
                    self.fx.popup(signed(proceeds), cash_pos.x + 80.0, cash_pos.y + 30.0, proceeds >= 0.0, true);
                }
                Notice::Upgraded { asset_id, new_level, cost, .. } => {
                    self.audio.play(Sfx::BuildUpgrade, 1.0);
                    let to = self.slot_pos(asset_id);
                    self.fx.coins(cash_pos, to);
                    self.fx.burst(to.x, to.y - 54.0, pal::GOLD, 10);
                    self.fx.popup(signed(-cost), cash_pos.x + 80.0, cash_pos.y + 30.0, false, true);
                    self.fx.popup(format!("Ур. {new_level}!"), to.x, to.y - 84.0, true, new_level >= self.d.max_upgrade_level());
                    self.appear.push((asset_id, get_time()));
                    if new_level >= self.d.max_upgrade_level() {
                        self.fx.celebrate();
                        if let Some(s) = &self.s {
                            if let Some(a) = s.asset(asset_id) {
                                let nm = self.d.asset_def(&a.kind).map(|d| d.name.clone()).unwrap_or_default();
                                self.toast(format!("«{nm}» стал Флагманом (Ур. {new_level})!"), true);
                                self.banner = Some(("НОВЫЙ ФЛАГМАН (УР. 5)!".into(), format!("«{nm}» на пике доходности"), get_time(), pal::GOLD));
                            }
                        }
                    }
                }
                Notice::Refinanced { cash_out, .. } => {
                    self.audio.play(Sfx::Gain, 0.9);
                    self.fx.popup(signed(cash_out), cash_pos.x + 80.0, cash_pos.y + 30.0, true, true);
                }
                Notice::Repaid { amount, .. } => {
                    self.audio.play(Sfx::Buy, 0.65);
                    self.fx.popup(signed(-amount), cash_pos.x + 80.0, cash_pos.y + 30.0, false, false);
                }
                Notice::CardPaid { amount } => {
                    self.audio.play(Sfx::Gain, 0.85);
                    self.fx.popup(format!("Карта −{}", money_short(amount)), cash_pos.x + 80.0, cash_pos.y + 30.0, true, false);
                    self.toast(format!("Долг по карте снижен на {}", money(amount)), true);
                }
                Notice::TrapBought { cash_spent, trap_id } => {
                    self.audio.play(Sfx::Buy, 1.0);
                    if cash_spent > 0.0 { self.fx.popup(signed(-cash_spent), cash_pos.x + 80.0, cash_pos.y + 30.0, false, true); }
                    if trap_id == "car" { self.toast("Машина куплена в кредит: расходы выросли на ~747 $/мес. Это пассив!", false); }
                }
                Notice::Event { id, modal, kind, cash_delta } => {
                    if modal {
                        self.fast_skip = false;
                        self.modal_t = get_time();
                        match kind {
                            EventKind::Crisis => self.audio.play(Sfx::Crisis, 0.95),
                            EventKind::Lucky => { self.audio.play(Sfx::Lucky, 0.95); self.fx.big_gain(); }
                            EventKind::Life => {
                                if cash_delta < -0.5 { self.audio.play(Sfx::Loss, 0.9); } else { self.audio.play(Sfx::Gain, 0.8); }
                            }
                        }
                    } else {
                        self.unread += 1;
                    }
                    if cash_delta < -0.5 {
                        if !modal { self.audio.play(Sfx::Loss, 0.85); }
                        self.fx.popup(signed(cash_delta), cash_pos.x + 80.0, cash_pos.y + 30.0, false, true);
                    } else if cash_delta > 0.5 {
                        if !modal { self.audio.play(Sfx::Gain, 0.9); }
                        self.fx.popup(signed(cash_delta), cash_pos.x + 80.0, cash_pos.y + 30.0, true, true);
                    }
                    if id == "C1" { self.fx.big_loss(); }
                }
                Notice::ForcedSale { kind, proceeds } => {
                    self.fast_skip = false;
                    self.audio.play(Sfx::Loss, 1.0);
                    let name = self.d.asset_def(&kind).map(|a| a.name.clone()).unwrap_or(kind);
                    self.toast(format!("Карта превысила лимит: {name} продан(а) за 85% ({})", signed(proceeds)), false);
                    self.fx.big_loss();
                }
                Notice::TierUnlocked { tier } => {
                    self.fast_skip = false;
                    self.audio.play_later(Sfx::BuildUpgrade, 0.05, 1.0);
                    self.fx.celebrate();
                    let tname = self.d.tier(tier).name.clone();
                    self.toast(format!("Открыт тир {tier}: {tname}"), true);
                    self.banner = Some((format!("ОТКРЫТ ТИР {tier}!"), tname, get_time(), pal::PURPLE));
                }
                Notice::Escaped { .. } => {
                    self.fast_skip = false;
                    if self.speed < 1 { self.speed = 1; } // D-1 C: после выхода авто-2×, не 4×
                    self.escape_modal = Some(get_time());
                    self.audio.play(Sfx::Escape, 1.0);
                    self.fx.celebrate();
                    if self.check_records(true, false) {
                        let t = self.s.as_ref().map(|s| s.t).unwrap_or(0);
                        self.banner = Some(("НОВЫЙ РЕКОРД ВЫХОДА!".into(), format!("Свобода за {t} мес."), get_time(), pal::GOLD));
                    }
                }
                Notice::Won => {
                    self.fast_skip = false;
                    self.won_modal = true;
                    self.audio.play(Sfx::Escape, 1.0);
                    self.fx.celebrate();
                    self.check_records(false, true);
                }
                Notice::Bankrupt => {
                    self.fast_skip = false;
                    self.audio.play(Sfx::Crisis, 1.0);
                }
                Notice::RivalBought { name, kind, ask, quality } => {
                    let mine = self.watched.as_ref().is_some_and(|l| l.kind == kind && l.ask == ask && l.quality == quality);
                    let nm = self.d.asset_def(&kind).map(|a| a.name.clone()).unwrap_or(kind);
                    if mine {
                        self.fast_skip = false;
                        self.paused = true;
                        self.snatch = Some((name, nm));
                        self.select_listing(None);
                        self.audio.play(Sfx::Loss, 0.85);
                    } else {
                        self.toast(format!("{name} купил(а): {nm}"), true);
                        self.audio.play(Sfx::Buy, 0.45);
                    }
                }
                Notice::RivalUpgraded { name, kind, level } => {
                    let nm = self.d.asset_def(&kind).map(|a| a.name.clone()).unwrap_or(kind);
                    self.toast(format!("{name} улучшил(а) {nm} » Ур.{level}"), true);
                    self.audio.play(Sfx::BuildUpgrade, 0.45);
                }
                Notice::RivalSpeech { .. } => {}
                Notice::RivalEscaped { name } => {
                    self.toast(format!("{name} вырвался(ась) из крысиных бегов!"), true);
                    self.banner = Some(("СОПЕРНИК НА СВОБОДЕ!".into(), format!("{name} вырвался(ась) из бегов"), get_time(), pal::BLUE));
                    self.audio.play(Sfx::Gain, 0.75);
                }
                Notice::RivalBankrupt { name } => {
                    self.toast(format!("{name} — банкрот"), false);
                    self.audio.play(Sfx::Loss, 0.65);
                }
            }
        }
    }

    fn streak_marks(&self) -> (u32, u32) {
        self.s.as_ref().map(|s| (s.p.exit_streak, s.countries_hold)).unwrap_or((0, 0))
    }

    /// Серия выхода и удержание стран сбрасываются в ядре без звука. Здесь говорим об этом и стопаем промотку.
    fn note_breaks(&mut self, prev: (u32, u32)) {
        let Some((free, streak, won, hold)) = self.s.as_ref().map(|s| (s.p.free, s.p.exit_streak, s.won, s.countries_hold)) else { return };
        if !free && prev.0 > 0 && streak == 0 {
            self.fast_skip = false;
            self.toast("Месяц сорван, серия с начала", false);
        }
        if !won && prev.1 > 0 && hold == 0 {
            self.fast_skip = false;
            let n = self.d.bal.rules.win_countries;
            let months = self.d.bal.rules.win_hold_ticks;
            self.banner = Some(("УДЕРЖАНИЕ СОРВАНО".into(), format!("Нужны {n} страны {months} месяцев подряд"), get_time(), pal::BRICK));
            self.audio.play(Sfx::Loss, 0.8);
        }
    }

    /// Выбор лота: снимок объявления фиксируется здесь и не обновляется, когда витрина сдвигается.
    fn select_listing(&mut self, i: Option<usize>) {
        self.market_sel = i;
        self.watched = i.and_then(|i| self.s.as_ref().and_then(|s| s.market.get(i).cloned()));
        if i.is_none() { self.last_card_click = None; }
    }

    fn time_runs(&self) -> bool {
        let Some(s) = &self.s else { return false };
        self.screen == Screen::Main && !self.paused && !self.show_board && self.inspect_asset.is_none() && self.inspect_rival.is_none()
            && self.sell_confirm.is_none() && self.repay_modal.is_none() && self.refi_confirm.is_none()
            && s.pending.is_none() && self.escape_modal.is_none() && !self.won_modal && self.snatch.is_none() && !s.bankrupt
    }

    fn new_game(&mut self, prof: &str) {
        let seed = (macroquad::miniquad::date::now() * 1000.0) as u64;
        self.s = Some(State::with_rivals(&self.d, prof, seed, self.settings.rivals_count));
        self.speed = 0; self.paused = false; self.fast_skip = false; self.acc = 0.0;
        self.board_page = 0; self.port_scroll = 0; self.events_scroll = 0; self.unread = 0;
        self.market_tier = 1; self.select_listing(None); self.snatch = None; self.show_board = false;
        self.inspect_asset = None; self.inspect_rival = None; self.sell_confirm = None; self.repay_modal = None; self.refi_confirm = None;
        self.banner = None;
        self.market_buy_anim = None; self.realtor_line = "Выбирайте активы с зелёной доходностью!".into();
        self.escape_modal = None; self.won_modal = false;
        self.market_scroll = 0.0;
        self.market_key_cached = None;
        self.last_card_click = None;
        self.sync_flashes(true);
        self.persist();
        self.screen = Screen::Main;
    }

    /// Тик до отрисовки только если этот кадр не реакция на жест: сейв и лишние вспышки не задерживают нажатие.
    fn step_clock(&mut self, run_ticks: bool) {
        if !self.time_runs() {
            self.fast_skip = false;
            for f in &mut self.fl { f.update(); }
            return;
        }
        // Время симуляции копится всегда, в том числе на кадре клика. Иначе каждый
        // ввод терял get_frame_time и игра «отставала». Откладываем только тики.
        if !self.fast_skip {
            self.acc += get_frame_time().min(0.25);
        }
        if !run_ticks {
            for f in &mut self.fl { f.update(); }
            return;
        }
        let free = self.s.as_ref().unwrap().p.free;
        if self.speed == 3 && !free && self.d.bal.fast_speed_requires_free { self.speed = 2; }
        if self.fast_skip {
            let mut guard = 0;
            while guard < 4 && self.fast_skip && self.time_runs() {
                guard += 1;
                let marks = self.streak_marks();
                let n = self.s.as_mut().unwrap().tick(&self.d);
                self.handle(n);
                self.note_breaks(marks);
                self.persist();
            }
        } else {
            let step = self.d.bal.speeds_sec_per_tick[self.speed] as f32;
            let mut guard = 0;
            while self.acc >= step && guard < 4 && self.time_runs() {
                self.acc -= step;
                guard += 1;
                let marks = self.streak_marks();
                let n = self.s.as_mut().unwrap().tick(&self.d);
                self.handle(n);
                self.note_breaks(marks);
                self.persist();
            }
        }
        for f in &mut self.fl { f.count_ms = if self.speed >= 2 || self.fast_skip { 150.0 } else { 400.0 }; }
        self.sync_flashes(false);
        for f in &mut self.fl { f.update(); }
    }

    fn veil_rect(&self, g: &Gfx, x: f32, y: f32, w: f32, h: f32) {
        g.rect(x + 3.0, y + 3.0, (w - 6.0).max(0.0), (h - 6.0).max(0.0), Color { a: 0.20, ..pal::INK });
        g.rect(x + 3.0, y + h - 7.0, (w - 6.0).max(0.0), 4.0, Color { a: 0.45, ..pal::INK });
    }

    fn veil_if_down(&self, g: &Gfx, r: input::HitRect, pad: f32) {
        if !is_mouse_button_down(MouseButton::Left) { return; }
        let p = g.mouse - g.shake;
        if hit_at(p, r, pad) { self.veil_rect(g, r.x, r.y, r.w, r.h); }
    }

    fn modal_layer_open(&self) -> bool {
        let pending = self.s.as_ref().map(|s| s.pending.is_some() || s.bankrupt).unwrap_or(false);
        pending || self.escape_modal.is_some() || self.won_modal || self.snatch.is_some()
            || self.sell_confirm.is_some() || self.repay_modal.is_some() || self.refi_confirm.is_some()
            || self.inspect_asset.is_some() || self.inspect_rival.is_some() || self.show_board
    }

    fn leave_to_main(&mut self) {
        self.audio.play(Sfx::UiClick, 0.7);
        self.screen = Screen::Main;
        self.sell_confirm = None;
        self.repay_modal = None;
        self.refi_confirm = None;
    }

    fn focus_listing(&mut self, i: usize) {
        let now = get_time();
        let double = self.market_sel == Some(i)
            && self.last_card_click.is_some_and(|(prev, at)| prev == i && now - at < 0.42);
        if double {
            let can_ok = self.s.as_ref().is_some_and(|s| s.can_buy(&self.d, i, self.loan_frac).is_ok());
            self.last_card_click = None;
            if can_ok {
                if self.act(Action::Buy { listing: i, loan_frac: self.loan_frac }) {
                    self.select_listing(None);
                }
                return;
            }
        }
        let Some(l) = self.s.as_ref().and_then(|s| s.market.get(i).cloned()) else { return; };
        let rate = listing_yield(&self.d, &l);
        let name = self.asset_label(&l.kind);
        self.audio.play(Sfx::UiClick, 0.55);
        self.market_sel = Some(i);
        self.watched = Some(l);
        self.loan_frac = 1.0;
        self.last_card_click = Some((i, now));
        self.realtor_line = format!("{}: доходность {} в год.", name, pct(rate * 12.0));
    }

    fn check_records(&mut self, escaped_now: bool, won_now: bool) -> bool {
        let Some(s) = &self.s else { return false; };
        let t = s.t;
        let peak = s.net_worth().max(s.stats.peak_nw);
        let mut dirty = false;
        let mut new_best = false;
        if peak > self.settings.best_nw * 1.02 + 500.0 || ((escaped_now || won_now) && peak > self.settings.best_nw) {
            self.settings.best_nw = peak;
            dirty = true;
        }
        if escaped_now && self.settings.best_escape_t.map_or(true, |b| t < b) {
            self.settings.best_escape_t = Some(t);
            dirty = true;
            new_best = true;
        }
        if won_now {
            self.settings.wins_count = self.settings.wins_count.saturating_add(1);
            dirty = true;
            if self.settings.best_win_t.map_or(true, |b| t < b) {
                self.settings.best_win_t = Some(t);
                new_best = true;
            }
        }
        if dirty { self.save_settings(); }
        new_best
    }

    fn weakest_sellable(&self, s: &State) -> Option<(u32, String, f64)> {
        let a = s.assets.iter()
            .filter(|a| s.t >= a.locked_until)
            .min_by(|a, b| a.tier.cmp(&b.tier).then(a.level.cmp(&b.level)).then(a.value.total_cmp(&b.value)))?;
        let nm: String = self.asset_label(&a.kind).chars().take(16).collect();
        let proc = s.quote_sell(&self.d, a).proceeds;
        Some((a.id, nm, proc))
    }

    fn open_rival_dossier(&mut self, ri: usize) {
        let tiers: Vec<u8> = self.s.as_ref()
            .and_then(|s| s.rivals.get(ri))
            .map(|r| r.assets.iter().map(|a| a.tier).collect())
            .unwrap_or_default();
        for t in tiers { self.sprites.queue_tier(t); }
        self.inspect_rival = Some(ri);
        self.inspect_rival_at = get_time();
        self.audio.play(Sfx::UiClick, 0.7);
    }

    fn cycle_inspected_asset(&mut self, dir: isize) {
        let Some(id) = self.inspect_asset else { return; };
        let Some(s) = self.s.as_ref() else { return; };
        if s.assets.len() <= 1 { return; }
        let pos = s.assets.iter().position(|a| a.id == id).unwrap_or(0);
        let n = s.assets.len() as isize;
        let next = ((pos as isize + dir).rem_euclid(n)) as usize;
        self.inspect_asset = Some(s.assets[next].id);
        self.board_page = next / 12;
        self.audio.play(Sfx::UiClick, 0.55);
    }

    fn main_opportunities(&self, s: &State) -> Vec<(OppAction, String, Color)> {
        let cb = self.settings.colorblind;
        let mut out = Vec::new();
        if s.p.card >= 1.0 && s.p.cash >= 1.0 {
            out.push((OppAction::PayCard, "Карта!".into(), pal::loss_c(cb)));
        }
        if let Some((idx, l)) = s.market.iter().enumerate().find(|(_, l)| l.special && l.tier <= s.max_tier) {
            out.push((OppAction::SpecialDeal { listing: idx, tier: l.tier }, "Скидка -25%".into(), pal::gain_c(cb)));
        }
        let mut up_cnt = 0usize;
        let mut best_up: Option<(u8, u8, u32)> = None;
        for a in &s.assets {
            if s.can_upgrade(&self.d, a.id).is_ok() {
                up_cnt += 1;
                if best_up.map_or(true, |b| (a.tier, a.level, a.id) > b) {
                    best_up = Some((a.tier, a.level, a.id));
                }
            }
        }
        if let Some((_, _, aid)) = best_up {
            out.push((OppAction::UpgradeBest { asset_id: aid }, format!("Улучш. ({up_cnt})"), pal::GOLD));
        }
        if let Some((amt, aid)) = s.assets.iter()
            .filter_map(|a| {
                let amt = s.refi_amount(&self.d, a);
                if amt >= 100.0 { Some((amt, a.id)) } else { None }
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
        {
            out.push((OppAction::RefinanceBest { asset_id: aid }, format!("Рефин.+{}", money_short(amt * 0.98)), pal::BLUE));
        }
        out.truncate(3);
        out
    }

    fn trigger_opportunity(&mut self, act: OppAction) {
        self.audio.play(Sfx::UiClick, 0.7);
        match act {
            OppAction::PayCard => {
                self.screen = Screen::Portfolio;
                self.port_tab = 2;
            }
            OppAction::SpecialDeal { listing, tier } => {
                self.open_market(Some(tier));
                self.select_listing(Some(listing));
            }
            OppAction::UpgradeBest { asset_id } | OppAction::RefinanceBest { asset_id } => {
                if let Some(s) = &self.s {
                    if let Some(pos) = s.assets.iter().position(|a| a.id == asset_id) {
                        self.board_page = pos / 12;
                    }
                }
                self.inspect_asset = Some(asset_id);
                self.inspect_opened_at = get_time();
            }
        }
    }

    fn ensure_market_idxs(&mut self) {
        let built = {
            let Some(s) = self.s.as_ref() else {
                self.market_idxs.clear();
                self.market_key_cached = None;
                self.market_scroll = 0.0;
                return;
            };
            let key = market_fingerprint(self.market_tier, self.market_sort, s);
            if self.market_key_cached == Some(key) { return; }
            let mut rows: Vec<(usize, f64, f64, f64)> = Vec::new();
            for (i, l) in s.market.iter().enumerate() {
                if l.tier != self.market_tier { continue; }
                rows.push((i, l.ask, listing_yield(&self.d, l), listing_noi(&self.d, l)));
            }
            (key, rows, self.market_sort)
        };
        let (key, mut rows, sort) = built;
        match sort {
            1 => rows.sort_by(|a, b| a.1.total_cmp(&b.1)),
            2 => rows.sort_by(|a, b| b.2.total_cmp(&a.2)),
            3 => rows.sort_by(|a, b| b.3.total_cmp(&a.3)),
            _ => {}
        }
        self.market_idxs = rows.into_iter().map(|r| r.0).collect();
        self.market_key_cached = Some(key);
        self.market_scroll = 0.0;
    }

    fn visible_market_cards(&mut self) -> Vec<CardSlot> {
        self.ensure_market_idxs();
        if self.market_traps { return Vec::new(); }
        let locked = self.s.as_ref().map(|s| self.market_tier > s.max_tier).unwrap_or(true);
        if locked { return Vec::new(); }
        let n = self.market_idxs.len();
        let (card_h, row_step) = market_card_pitch(n);
        let mut out = Vec::new();
        for (k, &index) in self.market_idxs.iter().enumerate().take(9) {
            let x = 20.0 + (k % 3) as f32 * 262.0;
            let y = input::market_card_y(k / 3, row_step, self.market_scroll);
            if input::far_offscreen(y, card_h, H, input::CULL_MARGIN) { continue; }
            out.push(CardSlot { index, x, y, w: 250.0, h: card_h });
        }
        out
    }

    fn nudge_market_scroll(&mut self) {
        if self.screen != Screen::Market || self.market_traps { return; }
        let wheel = mouse_wheel().1;
        if wheel == 0.0 { return; }
        self.ensure_market_idxs();
        let max = market_max_scroll(self.market_idxs.len().min(9));
        if max <= 0.0 { self.market_scroll = 0.0; return; }
        self.market_scroll = (self.market_scroll - wheel * 48.0).clamp(0.0, max);
    }

    fn speed_enabled(&self, i: usize) -> bool {
        let free = self.s.as_ref().map(|s| s.p.free).unwrap_or(false);
        i < 3 || free || !self.d.bal.fast_speed_requires_free
    }

    /// Баннер и тост перехватывают клик, чтобы он не проваливался в кнопки под ними.
    fn overlay_eats_click(&self, g: &Gfx) -> bool {
        if !g.clicked { return false; }
        let now = get_time();
        if let Some((_, _, at, _)) = &self.banner {
            let a = now - *at;
            if (0.0..3.4).contains(&a) {
                let slide = 1.0 - (1.0 - (a / 0.28).clamp(0.0, 1.0) as f32).powi(3);
                let by = 92.0 + slide * 56.0;
                if Rect::new(W / 2.0 - 280.0, by, 560.0, 68.0).contains(g.mouse) { return true; }
            }
        }
        if let Some((t, at, _)) = &self.toast {
            let a = now - *at;
            if (0.0..3.5).contains(&a) {
                let w = (g.text_w(t, 17.0) + 34.0).min(W - 40.0);
                let slide = 1.0 - (1.0 - (a / 0.2).clamp(0.0, 1.0) as f32).powi(3);
                let ty = 590.0 - slide * 30.0;
                if Rect::new(W / 2.0 - w / 2.0, ty, w, 38.0).contains(g.mouse) { return true; }
            }
        }
        false
    }

    /// Жест обрабатывается до отрисовки, чтобы новый экран или pressed попали в этот же кадр.
    fn dispatch_pointer(&mut self, g: &mut Gfx) {
        if self.overlay_eats_click(g) {
            g.clicked = false;
        }
        let p = g.mouse - g.shake;
        if self.screen == Screen::Title && !self.started {
            if g.clicked || is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                self.started = true;
                self.audio.play(Sfx::UiClick, 0.8);
                g.clicked = false;
            }
            return;
        }
        if !g.clicked { return; }
        if self.modal_layer_open() {
            if self.activate_top_overlay(p) { g.clicked = false; }
            return;
        }
        let acted = match self.screen {
            Screen::Title => self.try_title(p),
            Screen::Profession => self.try_prof(p),
            Screen::Main => self.try_main(p),
            Screen::Market | Screen::Portfolio | Screen::Events => self.try_subscreen(p),
            Screen::Menu => self.try_menu_resume(p),
        };
        if acted { g.clicked = false; }
    }

    fn activate_top_overlay(&mut self, p: Vec2) -> bool {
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
        if i == 0 {
            storage::remove(save::SAVE_KEY);
            self.s = None;
            self.screen = Screen::Profession;
        } else {
            self.screen = Screen::Title;
        }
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
        self.won_modal = false;
        if i == 1 {
            storage::remove(save::SAVE_KEY);
            self.s = None;
            self.screen = Screen::Profession;
        }
        true
    }

    fn try_event(&mut self, p: Vec2) -> bool {
        if get_time() - self.modal_t <= 0.6 { return false; }
        let Some(pe) = self.s.as_ref().and_then(|s| s.pending.clone()) else { return false; };
        let Some(ev) = self.d.event(&pe.id).cloned() else { return false; };
        if pe.needs_choice {
            let Some(ch) = ev.choice.clone() else { return false; };
            let rects = [hr(300.0, 532.0, 320.0, 56.0), hr(660.0, 532.0, 320.0, 56.0)];
            let Some(i) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false; };
            let accept = i == 0;
            let opens = accept && ch.accept.iter().any(|e| matches!(e, rdg_core::data::Effect::OpenMarket));
            if self.act(Action::ResolveEvent { accept }) && opens {
                let tier = self.s.as_ref().unwrap().market.first().filter(|l| l.special).map(|l| l.tier);
                self.open_market(tier);
                self.select_listing(Some(0));
            }
            if let Some(st) = self.s.as_mut() { st.mark_advice_seen(&pe.id); }
            self.persist();
            true
        } else {
            if !hit_at(p, hr(490.0, 532.0, 300.0, 56.0), input::PAD) { return false; }
            self.audio.play(Sfx::UiClick, 0.7);
            if let Some(st) = self.s.as_mut() {
                st.mark_advice_seen(&pe.id);
                st.pending = None;
            }
            self.persist();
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
        if self.s.as_ref().and_then(|s| s.asset(id)).is_none() { self.sell_confirm = None; return true; }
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
        let status = {
            let Some(s) = self.s.as_ref() else { return false; };
            match s.asset(id) {
                None => None,
                Some(a) => Some(s.refi_amount(&self.d, a)),
            }
        };
        let Some(amt) = status else { self.refi_confirm = None; return true; };
        if amt < 1.0 { self.refi_confirm = None; return true; }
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
        let close = hit_at(p, hr(856.0, 516.0, 152.0, 46.0), 0.0);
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

    fn try_title(&mut self, p: Vec2) -> bool {
        let has = self.s.as_ref().map(|s| !s.bankrupt).unwrap_or(false);
        let mut y = 296.0;
        let mut rects = Vec::new();
        if has {
            rects.push(hr(W / 2.0 - 210.0, y, 420.0, 64.0));
            y += 82.0;
        }
        rects.push(hr(W / 2.0 - 210.0, y, 420.0, 64.0));
        let Some(i) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false; };
        self.audio.play(Sfx::UiClick, 0.7);
        if has && i == 0 {
            self.screen = Screen::Main;
            self.sync_flashes(true);
        } else {
            self.screen = Screen::Profession;
        }
        true
    }

    fn try_prof(&mut self, p: Vec2) -> bool {
        let n = self.d.bal.professions.len();
        let mut rects = Vec::with_capacity(n);
        for i in 0..n {
            let x = 70.0 + i as f32 * 390.0;
            rects.push(hr(x + 36.0, 492.0, 288.0, 52.0));
        }
        if let Some(i) = input::resolve(&rects, p.x, p.y, input::PAD) {
            let id = self.d.bal.professions[i].id.clone();
            self.audio.play(Sfx::UiClick, 0.8);
            self.new_game(&id);
            self.screen = Screen::Main;
            self.sync_flashes(true);
            return true;
        }
        if hit_at(p, hr(W / 2.0 - 80.0, 650.0, 160.0, 42.0), input::PAD) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.screen = Screen::Title;
            return true;
        }
        false
    }

    fn try_main(&mut self, p: Vec2) -> bool {
        let Some(s_ref) = self.s.as_ref() else { return false; };
        let opps = self.main_opportunities(s_ref);
        let has_card = s_ref.p.card >= 1.0;
        if hit_at(p, pause_rect(), 0.0) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.paused = !self.paused;
            self.fast_skip = false;
            return true;
        }
        let speeds = [speed_rect(0), speed_rect(1), speed_rect(2), speed_rect(3)];
        if let Some(i) = input::resolve(&speeds, p.x, p.y, 0.0) {
            if self.speed_enabled(i) {
                self.audio.play(Sfx::UiClick, 0.6);
                self.set_speed(i);
            }
            return true;
        }
        if hit_at(p, skip_rect(), 0.0) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.fast_skip = !self.fast_skip;
            self.paused = false;
            return true;
        }
        if hit_at(p, menu_rect(), 0.0) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.screen = Screen::Menu;
            return true;
        }
        for (k, (act, _, _)) in opps.into_iter().enumerate() {
            if hit_at(p, hr(656.0 + k as f32 * 108.0, 83.0, 104.0, 22.0), 0.0) {
                self.trigger_opportunity(act);
                return true;
            }
        }
        if hit_at(p, hr(236.0, 8.0, 742.0, 70.0), 0.0) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Portfolio;
            self.port_tab = 1;
            return true;
        }
        if hit_at(p, hr(984.0, 8.0, 114.0, 70.0), 0.0) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Events;
            self.unread = 0;
            return true;
        }
        if has_card && hit_at(p, hr(58.0, 582.0, 160.0, 32.0), 0.0) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Portfolio;
            self.port_tab = 2;
            return true;
        }
        if hit_at(p, hr(972.0, 634.0, 290.0, 28.0), 0.0) {
            self.settings.muted = !self.settings.muted;
            self.save_settings();
            self.audio.play(Sfx::UiClick, 0.6);
            self.toast(if self.settings.muted { "Звук выкл" } else { "Звук вкл" }, true);
            return true;
        }
        let bottoms = bottom_rects();
        if let Some(i) = input::resolve(&bottoms, p.x, p.y, input::PAD) {
            self.audio.play(Sfx::UiClick, 0.7);
            match i {
                0 => self.open_market(None),
                1 => { self.screen = Screen::Portfolio; self.port_tab = 0; }
                _ => { self.screen = Screen::Events; self.unread = 0; }
            }
            return true;
        }
        false
    }

    fn try_menu_resume(&mut self, p: Vec2) -> bool {
        if !hit_at(p, hr(360.0, 126.0, 560.0, 50.0), 0.0) { return false; }
        self.audio.play(Sfx::UiClick, 0.7);
        self.screen = Screen::Main;
        true
    }

    fn try_subscreen(&mut self, p: Vec2) -> bool {
        if hit_at(p, back_rect(), input::PAD) {
            self.leave_to_main();
            return true;
        }
        if self.screen == Screen::Market { return self.try_market_card(p); }
        false
    }

    fn try_market_card(&mut self, p: Vec2) -> bool {
        let cards = self.visible_market_cards();
        let rects: Vec<input::HitRect> = cards.iter().map(|c| hr(c.x, c.y, c.w, c.h)).collect();
        let Some(k) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false; };
        self.focus_listing(cards[k].index);
        true
    }

    // ================= кадр =================
    pub fn frame(&mut self, g: &mut Gfx) {
        self.audio.update();
        let reaction = input_reaction(g);
        if is_key_pressed(KeyCode::N) {
            self.settings.muted = !self.settings.muted;
            self.save_settings();
            self.toast(if self.settings.muted { "Звук выключен (N)" } else { "Звук включён (N)" }, true);
        }
        self.hotkeys();
        if self.screen == Screen::Profession {
            for (k, idx) in [(KeyCode::Key1, 0usize), (KeyCode::Key2, 1), (KeyCode::Key3, 2)] {
                if is_key_pressed(k) {
                    if let Some(p) = self.d.bal.professions.get(idx).map(|x| x.id.clone()) {
                        self.audio.play(Sfx::UiClick, 0.8);
                        self.new_game(&p);
                        self.sync_flashes(true);
                        break;
                    }
                }
            }
        }
        // Хоткеи (в том числе U) уже сменили экран. Тик и сейв — только если кадр не про нажатие.
        self.step_clock(!reaction);
        if self.time_runs() {
            self.city_t += get_frame_time().min(0.1) as f64 * (1.0 + self.speed as f64 * 0.45);
        }
        g.shake = self.fx.shake();
        self.nudge_market_scroll();
        self.dispatch_pointer(g);
        if self.prev_screen != self.screen {
            self.prev_screen = self.screen;
            self.fx.begin_transition();
            if matches!(self.screen, Screen::Main | Screen::Market) {
                self.queue_visible_tiers();
            }
        }
        clear_background(pal::BG);
        g.rect(0.0, 0.0, W, H, pal::PANEL);
        match self.screen {
            Screen::Title => self.draw_title(g),
            Screen::Profession => self.draw_profession(g),
            Screen::Main => self.draw_main(g),
            Screen::Market => self.draw_market(g),
            Screen::Portfolio => self.draw_portfolio(g),
            Screen::Events => self.draw_events(g),
            Screen::Menu => self.draw_menu(g),
        }
        if self.s.is_some() && !matches!(self.screen, Screen::Title | Screen::Profession | Screen::Menu) { self.draw_modals(g); }
        g.shake = Vec2::ZERO;
        self.fx.draw(g, self.sprites.ic_coin.as_ref());
        if let Some((title, sub, at, col)) = self.banner.clone() {
            let a = get_time() - at;
            if a < 3.4 {
                let slide = 1.0 - (1.0 - (a / 0.28).clamp(0.0, 1.0) as f32).powi(3);
                let out = if a > 3.0 { 1.0 - ((a - 3.0) / 0.4) as f32 } else { 1.0 };
                let by = 92.0 + slide * 56.0;
                let oa = out.clamp(0.0, 1.0);
                g.cartoon_panel_alpha(W / 2.0 - 280.0, by, 560.0, 68.0, pal::NAVY_DEEP, col, oa);
                if let Some(crown) = &self.sprites.badge_flagship {
                    g.texture_tint(crown, W / 2.0 - 262.0, by + 16.0, 36.0, 36.0, Color { a: oa, ..WHITE });
                }
                g.text_c_outlined(&title, W / 2.0 + 12.0, by + 11.0, 22.0, Color { a: oa, ..pal::GOLD }, Color { a: oa, ..pal::INK });
                g.text_c(&sub, W / 2.0 + 12.0, by + 40.0, 14.0, Color { a: oa, ..pal::CREAM });
            } else { self.banner = None; }
        }
        if let Some((t, at, good)) = self.toast.clone() {
            let a = get_time() - at;
            if a < 3.5 {
                let w = (g.text_w(&t, 17.0) + 34.0).min(W - 40.0);
                let slide = 1.0 - (1.0 - (a / 0.2).clamp(0.0, 1.0) as f32).powi(3);
                let out = if a > 3.1 { 1.0 - ((a - 3.1) / 0.4) as f32 } else { 1.0 };
                let oa = out.clamp(0.0, 1.0);
                let ty = 590.0 - slide * 30.0;
                let border = if good { pal::gain_c(g.colorblind) } else { pal::loss_c(g.colorblind) };
                g.cartoon_panel_alpha(W / 2.0 - w / 2.0, ty, w, 38.0, pal::INK, border, oa);
                let tc = if good { pal::gain_glow_c(g.colorblind) } else { pal::loss_glow_c(g.colorblind) };
                g.text_c(&t, W / 2.0, ty + 10.0, 17.0, Color { a: oa, ..tc });
            } else { self.toast = None; }
        }
        let (ld, lt, lp) = self.sprites.load_progress();
        storage::report_progress(ld, lt, lp);
        if lt > 0 && ld < lt {
            g.draw_load_bar(ld, lt, lp);
        }
        // letterbox поверх (рамки вне 16:9)
        let v = g.v;
        if v.ox > 0.5 { draw_rectangle(0.0, 0.0, v.ox, screen_height(), pal::BG); draw_rectangle(screen_width() - v.ox, 0.0, v.ox, screen_height(), pal::BG); }
        if v.oy > 0.5 { draw_rectangle(0.0, 0.0, screen_width(), v.oy, pal::BG); draw_rectangle(0.0, screen_height() - v.oy, screen_width(), v.oy, pal::BG); }
        self.flush_storage(reaction);
    }

    fn hotkeys(&mut self) {
        if self.s.is_none() || matches!(self.screen, Screen::Title | Screen::Profession) { return; }
        let modal = self.s.as_ref().map_or(false, |s| s.pending.is_some()) || self.escape_modal.is_some() || self.won_modal || self.snatch.is_some();
        if is_key_pressed(KeyCode::Escape) {
            if self.snatch.is_some() { self.snatch = None; return; }
            if self.show_board { self.show_board = false; return; }
            if self.sell_confirm.is_some() || self.repay_modal.is_some() || self.refi_confirm.is_some() {
                self.sell_confirm = None; self.repay_modal = None; self.refi_confirm = None; return;
            }
            if self.inspect_asset.is_some() { self.inspect_asset = None; return; }
            if self.inspect_rival.is_some() { self.inspect_rival = None; return; }
            self.screen = if self.screen == Screen::Main { Screen::Menu } else { Screen::Main };
        }
        let now = get_time();
        if let Some(ri) = self.inspect_rival {
            let n = self.s.as_ref().map(|s| s.rivals.len()).unwrap_or(0);
            if n > 0 && now - self.inspect_rival_at > 0.12 {
                if is_key_pressed(KeyCode::Left) {
                    self.open_rival_dossier((ri + n - 1) % n);
                } else if is_key_pressed(KeyCode::Right) {
                    self.open_rival_dossier((ri + 1) % n);
                } else if is_key_pressed(KeyCode::R) {
                    self.inspect_rival = None;
                    self.show_board = true;
                }
            }
            return;
        }
        if self.snatch.is_some() {
            if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                self.snatch = None;
                self.audio.play(Sfx::UiClick, 0.7);
            }
            return;
        }
        if let Some(at) = self.escape_modal {
            if now - at > 0.6 && (is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter)) {
                self.escape_modal = None;
                self.audio.play(Sfx::UiClick, 0.7);
            }
            return;
        }
        if let Some(pe) = self.s.as_ref().and_then(|s| s.pending.clone()) {
            if now - self.modal_t > 0.6 {
                if pe.needs_choice {
                    if is_key_pressed(KeyCode::Key1) || is_key_pressed(KeyCode::Enter) {
                        let opens = self.d.event(&pe.id).and_then(|ev| ev.choice.as_ref())
                            .is_some_and(|ch| ch.accept.iter().any(|e| matches!(e, rdg_core::data::Effect::OpenMarket)));
                        if self.act(Action::ResolveEvent { accept: true }) && opens {
                            let tier = self.s.as_ref().unwrap().market.first().filter(|l| l.special).map(|l| l.tier);
                            self.open_market(tier);
                            self.select_listing(Some(0));
                        }
                        if let Some(st) = self.s.as_mut() { st.mark_advice_seen(&pe.id); }
                        self.persist();
                    } else if is_key_pressed(KeyCode::Key2) {
                        self.act(Action::ResolveEvent { accept: false });
                        if let Some(st) = self.s.as_mut() { st.mark_advice_seen(&pe.id); }
                        self.persist();
                    }
                } else if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                    self.audio.play(Sfx::UiClick, 0.7);
                    if let Some(st) = self.s.as_mut() {
                        st.mark_advice_seen(&pe.id);
                        st.pending = None;
                    }
                    self.persist();
                }
            }
            return;
        }
        if let Some(id) = self.inspect_asset {
            if now - self.inspect_opened_at > 0.12 {
                if is_key_pressed(KeyCode::Left) { self.cycle_inspected_asset(-1); }
                else if is_key_pressed(KeyCode::Right) { self.cycle_inspected_asset(1); }
                else if is_key_pressed(KeyCode::U) || is_key_pressed(KeyCode::Enter) {
                    if self.s.as_ref().is_some_and(|s| s.can_upgrade(&self.d, id).is_ok()) {
                        self.act(Action::Upgrade { asset_id: id });
                    }
                }
            }
            return;
        }
        if modal || self.sell_confirm.is_some() || self.repay_modal.is_some() || self.refi_confirm.is_some() { return; }
        if self.screen == Screen::Market {
            if is_key_pressed(KeyCode::Left) {
                self.market_tier = if self.market_tier <= 1 { 8 } else { self.market_tier - 1 };
                self.market_traps = false;
                self.sprites.queue_tier(self.market_tier);
                self.select_listing(None);
                self.audio.play(Sfx::UiClick, 0.55);
            } else if is_key_pressed(KeyCode::Right) {
                self.market_tier = if self.market_tier >= 8 { 1 } else { self.market_tier + 1 };
                self.market_traps = false;
                self.sprites.queue_tier(self.market_tier);
                self.select_listing(None);
                self.audio.play(Sfx::UiClick, 0.55);
            } else if is_key_pressed(KeyCode::Enter) {
                if let Some(i) = self.market_sel {
                    if self.s.as_ref().is_some_and(|s| s.can_buy(&self.d, i, self.loan_frac).is_ok()) {
                        if self.act(Action::Buy { listing: i, loan_frac: self.loan_frac }) {
                            self.select_listing(None);
                        }
                    }
                }
            }
        }
        if is_key_pressed(KeyCode::Space) && self.screen == Screen::Main { self.paused = !self.paused; self.fast_skip = false; }
        for (k, i) in [(KeyCode::Key1, 0), (KeyCode::Key2, 1), (KeyCode::Key3, 2), (KeyCode::Key4, 3)] { if is_key_pressed(k) { self.set_speed(i); } }
        if is_key_pressed(KeyCode::M) { self.open_market(None); }
        if is_key_pressed(KeyCode::P) { self.screen = Screen::Portfolio; self.port_tab = 0; }
        if is_key_pressed(KeyCode::B) { self.screen = Screen::Portfolio; self.port_tab = 2; }
        if is_key_pressed(KeyCode::E) { self.screen = Screen::Events; self.unread = 0; }
        if is_key_pressed(KeyCode::L) { self.open_market(None); self.market_traps = true; }
        if is_key_pressed(KeyCode::R) && self.screen == Screen::Main { self.show_board = !self.show_board; }
        if is_key_pressed(KeyCode::U) && self.screen == Screen::Main {
            let s = self.s.as_ref().unwrap();
            let cand = s.assets.iter()
                .filter(|a| s.quote_upgrade(&self.d, a.id).is_ok())
                .max_by_key(|a| (s.can_upgrade(&self.d, a.id).is_ok(), a.tier, a.level))
                .map(|a| a.id);
            if let Some(id) = cand {
                self.audio.play(Sfx::UiClick, 0.7);
                self.inspect_asset = Some(id);
                self.inspect_opened_at = get_time();
            } else {
                self.toast("Все активы максимального уровня или портфель пуст", false);
            }
        }
    }

    fn set_speed(&mut self, i: usize) {
        let free = self.s.as_ref().map_or(false, |s| s.p.free);
        if i == 3 && !free && self.d.bal.fast_speed_requires_free { self.toast("8× откроется после выхода из крысиных бегов", false); return; }
        self.speed = i; self.paused = false; self.fast_skip = false;
    }

    fn queue_visible_tiers(&mut self) {
        let tiers = {
            let Some(s) = self.s.as_ref() else { return };
            let mut tiers = vec![1u8, s.max_tier.clamp(1, 8)];
            tiers.extend(s.assets.iter().map(|a| a.tier).filter(|t| (1..=8).contains(t)));
            tiers
        };
        for t in tiers {
            self.sprites.queue_tier(t);
        }
    }

    fn open_market(&mut self, tier: Option<u8>) {
        let (tier_n, special) = {
            let s = self.s.as_ref().unwrap();
            (tier.unwrap_or(s.max_tier.min(8)), s.market.iter().any(|l| l.special))
        };
        self.market_tier = tier_n;
        self.sprites.queue_tier(tier_n);
        self.market_sel = None;
        self.watched = None;
        self.market_traps = false;
        self.market_scroll = 0.0;
        self.market_key_cached = None;
        self.last_card_click = None;
        self.loan_frac = 1.0;
        self.realtor_line = if special {
            "Есть срочная распродажа -25%! Смотрите карточки.".into()
        } else {
            "Выбирайте активы с зелёной доходностью!".into()
        };
        self.screen = Screen::Market;
    }

    // ================= экраны =================
    fn draw_title(&mut self, g: &Gfx) {
        let now = get_time();
        g.draw_bg(self.sprites.bg_title.as_ref(), pal::BG);
        // мягкая вуаль на нижней половине для читаемости футера
        g.rect(0.0, 646.0, W, 74.0, Color { a: 0.62, ..pal::BG });

        // золотые лучи и герой с мягким дыханием
        draw_sun_rays(g, 224.0, 480.0, 260.0, now, Color { a: 0.14, ..pal::GOLD });
        let bob = (now * 2.4).sin() as f32 * 3.0;
        g.character(self.sprites.hero_happy.as_ref().or(self.sprites.hero_front.as_ref()), 224.0, 668.0 + bob, 336.0);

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

        let has = self.s.as_ref().map_or(false, |s| !s.bankrupt);
        let mut y = 296.0;
        if has {
            let t = self.s.as_ref().unwrap().t;
            if g.cartoon_button(&format!("Продолжить (месяц {t})"), self.sprites.ic_coin.as_ref(), W / 2.0 - 210.0, y, 420.0, 64.0, true, pal::PAPER, pal::gain_c(g.colorblind), pal::INK) {
                self.audio.play(Sfx::UiClick, 0.7);
                self.screen = Screen::Main;
                self.sync_flashes(true);
            }
            y += 82.0;
        }
        if g.cartoon_button("Новая игра", self.sprites.ic_market.as_ref(), W / 2.0 - 210.0, y, 420.0, 64.0, true, pal::PAPER, pal::BLUE, pal::INK) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Profession;
        }
        if self.settings.wins_count > 0 || self.settings.best_escape_t.is_some() || self.settings.best_nw >= 10_000.0 {
            let esc = self.settings.best_escape_t.map(|t| format!("мес. {t}")).unwrap_or_else(|| "—".into());
            let rec = format!("Побед: {} · Лучший выход: {esc} · Рекорд ЧС: {}", self.settings.wins_count, money_short(self.settings.best_nw));
            g.cartoon_panel(W / 2.0 - 310.0, 584.0, 620.0, 44.0, pal::NAVY_DEEP, pal::GOLD_DARK);
            g.text_c(&rec, W / 2.0, 597.0, 15.0, pal::GOLD);
        }
        g.text_c("Игра вдохновлена идеями книги «Богатый папа, бедный папа»; не связана с автором и правообладателями.", W / 2.0, 678.0, 14.0, pal::CREAM);
    }

    fn draw_profession(&mut self, g: &Gfx) {
        g.draw_bg(self.sprites.bg_title.as_ref(), pal::PANEL);
        g.vignette_v(0.0, H, 0.56, 0.72);
        g.text_c_outlined("Кем вы работаете?", W / 2.0, 32.0, 42.0, pal::GOLD, pal::INK);
        g.text_c("Профессия задаёт зарплату, расходы и порог выхода из крысиных бегов", W / 2.0, 88.0, 19.0, pal::CREAM);
        g.character(self.sprites.hero_happy.as_ref().or(self.sprites.hero_front.as_ref()), 108.0, 138.0, 108.0);
        let profs = self.d.bal.professions.clone();
        for (i, p) in profs.iter().enumerate() {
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
                g.text(k, x + 26.0, y, 17.0, pal::PANEL);
                g.text_r(v, x + 334.0, y, 18.0, if j == 3 { pal::GAIN_DARK } else { pal::INK });
            }
            if g.cartoon_button("Выбрать", None, x + 36.0, 492.0, 288.0, 52.0, true, border, pal::INK, if border == pal::GOLD { pal::INK } else { pal::WHITE }) {
                self.audio.play(Sfx::UiClick, 0.8);
                self.new_game(&p.id);
                self.screen = Screen::Main;
                self.sync_flashes(true);
            }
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

    fn draw_chip(&self, g: &Gfx, x: f32, y: f32, w: f32, icon: Option<&Texture2D>, icon_col: Color, border: Color, label: &str, value: &str, vcol: Color, arrow_dir: i8, value_scale: f32) {
        g.hud_capsule(x, y, w, 70.0, border);
        g.draw_icon(icon, x + 10.0, y + 19.0, 32.0, icon_col);
        g.text(label, x + 46.0, y + 11.0, 11.0, pal::CONCRETE);
        let size = 20.0 * value_scale;
        g.text(value, x + 46.0, y + 38.0 - size * 0.45, size, vcol);
        if arrow_dir != 0 {
            let vx = x + 46.0 + g.text_w(value, size) + 5.0;
            if vx + 12.0 < x + w - 4.0 { g.draw_arrow_v(vx, y + 33.0, arrow_dir > 0, vcol); }
        }
    }


    fn asset_label(&self, kind: &str) -> String {
        self.d.asset_def(kind).map(|a| a.name.clone()).unwrap_or_else(|| kind.to_string())
    }

    fn building_look(&self, kind: &str, tier: u8) -> (Option<&Texture2D>, Color) {
        let def = self.d.asset_def(kind);
        let sprite = def.map(|a| a.sprite.as_str()).unwrap_or("");
        let tint = def.and_then(|a| a.tint).map(|[r, g, b]| Color::from_rgba(r, g, b, 255)).unwrap_or(WHITE);
        (self.sprites.building_of(kind, sprite, tier), tint)
    }

    fn draw_building(&self, g: &Gfx, cx: f32, foot: f32, kind: &str, tier: u8, level: u8, name: &str, cf: f64, vacant: bool, crisis: bool, boom: bool, locked: bool, can_upgrade: bool, pop: f32, now: f64) -> bool {
        let cb = g.colorblind;
        let bob = if pop >= 1.0 { (now * 1.5 + cx as f64 * 0.017).sin() as f32 * 1.7 } else { 0.0 };
        let foot = foot - bob;
        let sc = if pop < 1.0 {
            let u = pop - 1.0;
            (1.0 + 2.2 * u * u * u + 1.2 * u * u).max(0.35)
        } else { 1.0 };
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
        g.panel_r(cx - plot_w * 0.5, foot - 11.0, plot_w, 22.0, 10.0, Color { a: 0.24, ..pal::INK });
        g.panel_r(cx - plot_w * 0.5 + 2.0, foot - 9.5, plot_w - 4.0, 19.0, 9.0, lvl_base_col);

        if pop < 1.0 {
            let r = 18.0 + pop * 36.0;
            g.panel_r(cx - r, foot - 10.0, r * 2.0, 20.0, 10.0, Color { a: (1.0 - pop) * 0.45, ..pal::GOLD });
        }
        if level >= 5 && pop >= 1.0 {
            let pulse = (now * 2.4 + cx as f64 * 0.03).sin() as f32 * 0.14 + 0.34;
            g.panel_r(cx - 56.0, foot - 12.0, 112.0, 24.0, 12.0, Color { a: pulse, ..pal::GOLD });
        }
        if hover_box {
            g.panel_r(cx - 50.0, foot - 10.0, 100.0, 20.0, 10.0, Color { a: 0.45, ..pal::GOLD });
        }

        super::fx::draw_contact_shadow(g, cx, foot + 1.0, (96.0 * sc).clamp(40.0, 128.0));
        let (tex, tint) = self.building_look(kind, tier);
        if let Some(tex) = tex {
            g.draw_sprite_bottom_tint(tex, cx, foot, h, 0.0, tint);
        } else {
            let bw = 72.0 * sc;
            g.panel(cx - bw * 0.5, foot - h, bw, h, pal::tier(tier));
        }

        // оживление заводов (T5 и нефтехим T6) — поднимающийся дымок
        if (tier == 5 || kind == "t6_petrochem") && !vacant {
            for k in 0..3 {
                let ph = ((now * 0.9 + k as f64 * 0.33).fract()) as f32;
                let dy = ph * 28.0;
                g.circle(cx - 12.0 + (ph * 6.0).sin() * 4.0, foot - h - dy, 5.5 - ph * 2.5, Color { a: (1.0 - ph) * 0.55, ..pal::WHITE });
            }
        }
        // праздничное сияние у Стран (T8)
        if tier == 8 && !vacant && pop >= 1.0 {
            let phase = ((now * 2.5 + cx as f64 * 0.07).sin() as f32 * 0.5 + 0.5).clamp(0.2, 1.0);
            draw_star_pip(g, cx - 34.0, foot - h * 0.72, 4.5 + phase * 2.5, Color { a: phase, ..pal::GOLD });
            draw_star_pip(g, cx + 34.0, foot - h * 0.72, 4.5 + (1.0 - phase) * 2.5, Color { a: 0.9, ..pal::GOLD });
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
        }
        if level >= 2 {
            let lcol = if level >= 5 { pal::GOLD } else { pal::gain_glow_c(cb) };
            g.chip(&format!("Ур.{level}"), cx - 50.0, foot - h * 0.88, 10.0, lcol);
            let n = level.min(5) as usize;
            let start_sx = cx - (n as f32 - 1.0) * 5.0;
            for k in 0..n {
                draw_star_pip(g, start_sx + k as f32 * 10.0, foot - 5.0, if level >= 5 { 4.2 } else { 3.4 }, pal::GOLD);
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
            g.tri(vec2(ux, uy - 6.0), vec2(ux - 5.5, uy + 1.5), vec2(ux + 5.5, uy + 1.5), acol);
            g.rect(ux - 2.0, uy + 1.0, 4.0, 5.0, acol);
        }

        // подпись и глянцевая пилюля доходности
        let short: String = name.chars().take(18).collect();
        let nw = g.text_w(&short, 11.0) + 20.0;
        if level >= 5 {
            g.panel_r(cx - nw * 0.5 - 2.0, foot - 1.0, nw + 4.0, 19.0, 8.0, pal::GOLD);
        }
        g.panel_r(cx - nw * 0.5, foot + 1.0, nw, 15.0, 7.0, Color { a: 0.90, ..pal::NAVY_DEEP });
        g.circle(cx - nw * 0.5 + 8.0, foot + 8.5, 3.0, pal::tier(tier));
        g.text(&short, cx - nw * 0.5 + 14.0, foot + 2.0, 11.0, if level >= 5 { pal::GOLD } else { pal::CREAM });
        let cf_str = format!("{}/мес", signed(cf));
        let cw = g.text_w(&cf_str, 11.0) + 16.0;
        let pill_fill = if cf > 0.5 { pal::gain_c(cb) } else if cf < -0.5 { pal::loss_c(cb) } else { pal::PANEL };
        g.chip_pill(&cf_str, cx - cw * 0.5, foot + 17.0, 11.0, pill_fill, pal::WHITE);
        hover_box
    }

    fn draw_main(&mut self, g: &Gfx) {
        let s = self.s.clone().unwrap();
        let cb = g.colorblind;
        let now = get_time();
        let overlay_open = self.show_board || self.inspect_asset.is_some() || self.inspect_rival.is_some()
            || self.sell_confirm.is_some() || self.repay_modal.is_some() || self.refi_confirm.is_some()
            || s.pending.is_some() || self.escape_modal.is_some() || self.won_modal || s.bankrupt;

        // полноэкранный фон доски с эволюцией по max_tier
        let bg = if s.max_tier <= 2 {
            self.sprites.bg_meadow.as_ref()
        } else if s.max_tier <= 4 {
            self.sprites.bg_street.as_ref()
        } else {
            self.sprites.bg_city.as_ref()
        };
        g.draw_bg(bg, Color::from_hex(0x6BAA5A));
        super::fx::draw_tier_vignette(g, s.max_tier);
        // живой мир: плывущие облачка, кризисный дождь, налоговые каникулы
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
        if s.ev.crisis_left > 0 {
            g.rect(0.0, 140.0, W, 476.0, Color::new(0.08, 0.14, 0.28, 0.16));
            for i in 0..28 {
                let rx = ((i as f32 * 47.0) + (now * 110.0) as f32) % W;
                let ry = 144.0 + (((now * 460.0) as f32 + i as f32 * 83.0) % 460.0);
                g.line(rx, ry, rx - 6.0, ry + 18.0, 1.5, Color::new(0.72, 0.85, 1.0, 0.35));
            }
        } else if s.t < s.ev.tax_until {
            g.rect_line(2.0, 144.0, W - 4.0, 470.0, 3.0, Color { a: 0.45, ..pal::GOLD });
        }
        self.fx.draw_world_ambience(g, s.t, s.p.free, s.ev.crisis_left > 0, now);
        // мягкая верхняя виньетка вместо тёмной полосы, чтобы небо и зелень дышали свободно
        g.vignette_v(0.0, 96.0, 0.42, 0.0);

        // --- верхний HUD ---
        g.ribbon_logo(18.0, 8.0, 210.0, 70.0, "МОНЕТОПОЛИС", if s.rivals.is_empty() { "одиночный забег" } else { "улица соперников" });

        let (cc, cscale) = self.fl[0].style(pal::GOLD, cb);
        let cf = s.last.cashflow;
        let exp = s.last.expenses.max(s.lv());
        let nw = s.net_worth();
        let cash_dir = if self.fl[0].dir > 0.0 { 1 } else if self.fl[0].dir < 0.0 { -1 } else { 0 };
        let cf_dir = if cf > 0.5 { 1 } else if cf < -0.5 { -1 } else { 0 };
        self.draw_chip(g, 236.0, 8.0, 188.0, self.sprites.ic_coin.as_ref(), pal::GOLD, pal::GOLD, "ДЕНЬГИ", &money_short(self.fl[0].shown), cc, cash_dir, cscale);
        self.draw_chip(g, 432.0, 8.0, 188.0, self.sprites.ic_flow.as_ref(), pal::signed_c(cf, cb), pal::signed_c(cf, cb), "ПОТОК", &format!("{}/мес", signed(cf)), pal::signed_c(cf, cb), cf_dir, 1.0);
        self.draw_chip(g, 628.0, 8.0, 168.0, self.sprites.ic_expense.as_ref(), pal::loss_c(cb), pal::loss_c(cb), "РАСХОДЫ", &format!("{}/мес", money_short(exp)), pal::loss_glow_c(cb), 0, 1.0);

        // Чип ЧС со спарклайном
        g.hud_capsule(804.0, 8.0, 174.0, 70.0, pal::BILLS);
        g.text("ЧИСТ. СТОИМ.", 816.0, 14.0, 11.0, pal::CONCRETE);
        g.text(&money_short(nw), 816.0, 28.0, 18.0, pal::CREAM);
        if s.history.len() >= 2 {
            let pts: Vec<f64> = s.history.iter().rev().take(24).map(|h| h.nw).collect::<Vec<_>>().into_iter().rev().collect();
            let mn = pts.iter().copied().fold(f64::INFINITY, f64::min);
            let mx = pts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let span = (mx - mn).max(1.0);
            let ref_nw = pts.get(pts.len().saturating_sub(13)).copied().unwrap_or(pts[0]);
            let scol = if nw >= ref_nw { pal::gain_c(cb) } else { pal::loss_c(cb) };
            for i in 1..pts.len() {
                let x1 = 816.0 + (i - 1) as f32 / (pts.len() - 1) as f32 * 148.0;
                let x2 = 816.0 + i as f32 / (pts.len() - 1) as f32 * 148.0;
                let y1 = 70.0 - ((pts[i - 1] - mn) / span) as f32 * 17.0;
                let y2 = 70.0 - ((pts[i] - mn) / span) as f32 * 17.0;
                g.line(x1, y1, x2, y2, 2.2, scol);
            }
        }

        // Дата + ТОП + Пауза
        g.hud_capsule(984.0, 8.0, 114.0, 70.0, pal::BLUE);
        g.draw_icon(self.sprites.ic_calendar.as_ref(), 992.0, 20.0, 24.0, pal::BLUE);
        g.text(&format!("Мес. {}", s.t), 1020.0, 20.0, 16.0, pal::CREAM);
        g.text(&format!("{} · г.{}", month_short_ru(s.t), s.t / 12 + 1), 1020.0, 44.0, 12.0, pal::CONCRETE);

        if g.cartoon_button("ТОП", self.sprites.ic_trophy.as_ref(), 1104.0, 10.0, 82.0, 62.0, !overlay_open && !s.rivals.is_empty(), pal::PAPER, if self.show_board { pal::GOLD } else { pal::BLUE }, pal::INK) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.show_board = !self.show_board;
        }
        let pause = pause_rect();
        if g.cartoon_button(if self.paused { "ПУСК" } else { "ПАУЗА" }, None, pause.x, pause.y, pause.w, pause.h, !overlay_open, if self.paused { pal::GOLD } else { pal::BLUE_DARK }, pal::GOLD, if self.paused { pal::INK } else { pal::WHITE }) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.paused = !self.paused;
            self.fast_skip = false;
        }
        if !overlay_open { self.veil_if_down(g, pause, 0.0); }

        // полоска скоростей и «До события». Координаты те же, что у раннего хита.
        for i in 0..4 {
            let r = speed_rect(i);
            let en = !overlay_open && self.speed_enabled(i);
            let active = self.speed == i && !self.paused && !self.fast_skip;
            if g.button(SPEEDS[i], r.x, r.y, r.w, r.h, en, if active { pal::BLUE } else { Color { a: 0.88, ..pal::NAVY_DEEP } }) {
                self.audio.play(Sfx::UiClick, 0.6);
                self.set_speed(i);
            }
        }
        if !overlay_open {
            let speeds = [speed_rect(0), speed_rect(1), speed_rect(2), speed_rect(3)];
            let p = g.mouse - g.shake;
            if is_mouse_button_down(MouseButton::Left) {
                if let Some(i) = input::resolve(&speeds, p.x, p.y, 0.0) {
                    if self.speed_enabled(i) {
                        let r = speeds[i];
                        self.veil_rect(g, r.x, r.y, r.w, r.h);
                    }
                }
            }
        }
        let skip = skip_rect();
        if g.button("До события »", skip.x, skip.y, skip.w, skip.h, !overlay_open, if self.fast_skip { pal::GOLD } else { pal::BLUE_DARK }) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.fast_skip = !self.fast_skip;
            self.paused = false;
        }
        let menu = menu_rect();
        if g.button("Меню", menu.x, menu.y, menu.w, menu.h, !overlay_open, pal::NAVY_DEEP) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.screen = Screen::Menu;
        }
        let opps = self.main_opportunities(&s);
        for (k, (act, lbl, col)) in opps.into_iter().enumerate() {
            if g.button(&lbl, 656.0 + k as f32 * 108.0, 83.0, 104.0, 22.0, !overlay_open, col) {
                self.trigger_opportunity(act);
            }
        }

        // бар крысиных бегов / империи
        if !s.p.free {
            let prog = s.exit_progress().min(1.0) as f32;
            g.progress_bar(18.0, 109.0, 962.0, 30.0, prog, if prog >= 1.0 { pal::gain_c(cb) } else { pal::GOLD_DARK }, pal::GOLD_DARK, now);
            g.circle(34.0, 124.0, 14.0, pal::INK);
            g.circle(34.0, 124.0, 12.0, pal::NAVY_HUD);
            g.draw_icon(self.sprites.ic_wheel.as_ref(), 22.0, 112.0, 24.0, pal::GOLD);
            let gap = (s.lv() - s.last.passive_test).max(0.0);
            g.text(&format!("Крысиные бега: пассив {} из {} · до выхода {}/мес", money(s.last.passive_test.max(0.0)), money(s.lv()), money(gap)), 56.0, 116.0, 14.0, pal::WHITE);
            for k in 0..3u32 {
                let px = 834.0 + k as f32 * 14.0;
                g.circle(px, 124.0, 5.5, pal::INK);
                g.circle(px, 124.0, 4.0, if k < s.p.exit_streak { pal::gain_c(cb) } else { pal::PANEL });
            }
        } else {
            let next = (s.max_tier + 1).min(8);
            let need = self.d.tier(next).unlock_nw;
            let win_n = self.d.bal.rules.win_countries.max(1);
            let hold_need = self.d.bal.rules.win_hold_ticks.max(1);
            let (prog, t) = if s.max_tier >= 8 {
                let have = s.countries();
                if have >= win_n {
                    ((s.countries_hold as f32 / hold_need as f32).min(1.0), format!("Страны {have}/{win_n} · удержание {} из {hold_need}", s.countries_hold))
                } else {
                    ((have as f32 / win_n as f32).min(1.0), format!("Страны {have}/{win_n} · удержание начнётся с {win_n}"))
                }
            } else {
                ((s.net_worth() / need).clamp(0.0, 1.0) as f32, format!("Империя: до тира {} «{}» — {}", next, self.d.tier(next).name, money_short(s.net_worth())))
            };
            g.progress_bar(18.0, 109.0, 962.0, 30.0, prog, pal::PURPLE, pal::PURPLE, now);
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
        if self.board_page >= pages { self.board_page = pages - 1; }
        let start = self.board_page * 12;
        let on_page = s.assets.len().saturating_sub(start).min(12);

        // три квартальные улицы под рядами зданий + живой трафик
        for row_y in [292.0f32, 413.0, 538.0] {
            g.panel_r(286.0, row_y - 11.0, 600.0, 22.0, 10.0, Color { a: 0.20, ..pal::INK });
            g.panel_r(292.0, row_y - 6.0, 588.0, 12.0, 6.0, Color { a: 0.14, ..pal::PAPER_SHADE });
        }
        self.fx.draw_street_traffic(g, on_page, s.max_tier, self.city_t);

        // активы игрока на доске (рисуем сверху-вниз по рядам, чтобы передние перекрывали задние естественно!)
        let mut visible: Vec<(usize, &rdg_core::model::Owned, Vec2)> = s.assets.iter().enumerate()
            .skip(start).take(12)
            .map(|(idx, a)| (idx, a, board_pad(idx - start)))
            .collect();
        visible.sort_by(|a, b| a.2.y.total_cmp(&b.2.y));

        let mut hovered_asset: Option<(usize, Vec2)> = None;
        for (idx, a, p) in visible {
            let pop = self.appear.iter().find(|(id, _)| *id == a.id).map(|(_, t)| ((now - t) / 0.35).clamp(0.0, 1.0) as f32).unwrap_or(1.0);
            if pop <= 0.0 { continue; }
            let def = self.d.asset_def(&a.kind);
            let name = def.map(|d| d.name.as_str()).unwrap_or("?");
            let boom = a.timers.iter().any(|t| t.lucky && t.until > s.t);
            let locked = s.t < a.locked_until;
            let can_up = s.can_upgrade(&self.d, a.id).is_ok();
            let hov = self.draw_building(g, p.x, p.y, &a.kind, a.tier, a.level, name, a.last_cf, a.last_vacant, s.ev.crisis_left > 0, boom, locked, can_up, pop, now);
            if hov && !overlay_open {
                hovered_asset = Some((idx, p));
                if g.clicked {
                    self.inspect_asset = Some(a.id);
                    self.inspect_opened_at = now;
                    self.audio.play(Sfx::UiClick, 0.7);
                }
            }
        }
        self.appear.retain(|(_, t)| now - t < 1.0);

        // пустой слот [+] для быстрой покупки
        if s.assets.len() >= s.slots(&self.d) && on_page < 12 {
            let p = board_pad(on_page);
            let hov = !overlay_open && g.hover(p.x - 78.0, p.y - 58.0, 156.0, 64.0);
            g.cartoon_panel(p.x - 78.0, p.y - 58.0, 156.0, 64.0, if hov { pal::BLUE_DARK } else { pal::INK }, if hov { pal::BLUE } else { pal::GOLD });
            g.text_c("Слоты полные", p.x, p.y - 50.0, 13.0, pal::GOLD);
            g.text_c("Продать мелкий?", p.x, p.y - 32.0, 12.0, pal::CREAM);
            g.text_c("Клик — освободить", p.x, p.y - 16.0, 11.5, pal::gain_glow_c(cb));
            if hov && g.clicked {
                self.audio.play(Sfx::UiClick, 0.7);
                if let Some((wid, _, _)) = self.weakest_sellable(&s) {
                    self.sell_confirm = Some(wid);
                } else {
                    self.screen = Screen::Portfolio;
                    self.port_tab = 0;
                }
            }
        } else if on_page < 12 && s.assets.len() < s.slots(&self.d) {
            let p = board_pad(on_page);
            let hov = !overlay_open && g.hover(p.x - 32.0, p.y - 54.0, 64.0, 60.0);
            let pulse = (now * 3.0).sin() as f32 * 0.15 + 0.85;
            g.cartoon_panel(p.x - 30.0, p.y - 52.0, 60.0, 52.0, if hov { pal::BLUE_DARK } else { Color { a: 0.85 * pulse, ..pal::INK } }, pal::GOLD);
            g.text_c("+", p.x, p.y - 46.0, 26.0, pal::GOLD);
            g.text_c("Купить", p.x, p.y - 20.0, 11.0, pal::CREAM);
            if hov && g.clicked {
                self.audio.play(Sfx::UiClick, 0.7);
                self.open_market(None);
            }
        }

        if pages > 1 {
            if g.button("<", 256.0, 566.0, 34.0, 30.0, !overlay_open && self.board_page > 0, pal::INK) { self.board_page -= 1; }
            g.panel(296.0, 566.0, 74.0, 30.0, pal::INK);
            g.text_c(&format!("{}/{}", self.board_page + 1, pages), 333.0, 572.0, 15.0, pal::CREAM);
            if g.button(">", 376.0, 566.0, 34.0, 30.0, !overlay_open && self.board_page + 1 < pages, pal::INK) { self.board_page += 1; }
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
                    self.settings.tutorial_done = true;
                    self.save_settings();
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
            g.text(&format!("T{} · Ур.{}/{} · {}", a.tier, a.level, max_lvl, nm.chars().take(15).collect::<String>()), tx + 12.0, ty + 10.0, 13.0, pal::GOLD);
            g.text(&format!("Цена: {} · ДП: {}/мес", money_short(a.value), signed(a.last_cf)), tx + 12.0, ty + 32.0, 12.0, pal::CREAM);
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
        self.draw_rivals_panel(g, &s, overlay_open);

        // --- нижняя панель с плавающими кнопками прямо на пейзаже (как на `main_screen.jpg`) ---
        g.vignette_v(600.0, 120.0, 0.0, 0.44);
        let nav = bottom_rects();
        if g.cartoon_button("РЫНОК", self.sprites.ic_market.as_ref(), nav[0].x, nav[0].y, nav[0].w, nav[0].h, !overlay_open, pal::PAPER_WARM, pal::gain_c(cb), pal::INK) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.open_market(None);
        }
        if g.cartoon_button("ПОРТФЕЛЬ", self.sprites.ic_portfolio.as_ref(), nav[1].x, nav[1].y, nav[1].w, nav[1].h, !overlay_open, pal::PAPER_WARM, pal::BLUE, pal::INK) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Portfolio; self.port_tab = 0;
        }
        if g.cartoon_button("СОБЫТИЯ", self.sprites.ic_events.as_ref(), nav[2].x, nav[2].y, nav[2].w, nav[2].h, !overlay_open, pal::PAPER_WARM, pal::GOLD_DARK, pal::INK) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Events; self.unread = 0;
        }
        if self.unread > 0 {
            g.circle(940.0, 638.0, 14.0, pal::INK);
            g.circle(940.0, 638.0, 12.0, pal::loss_c(cb));
            g.text_c(&format!("{}", self.unread.min(99)), 940.0, 630.0, 13.0, pal::WHITE);
        }

        g.panel_r(970.0, 632.0, 294.0, 72.0, 16.0, Color { a: 0.86, ..pal::INK });
        g.panel_r(972.0, 634.0, 290.0, 68.0, 14.0, Color { a: 0.88, ..pal::NAVY_DEEP });
        g.text(if self.audio.muted { "Звук выкл (N)" } else if self.audio.loaded == 0 { "Звук недоступен" } else { "Звук вкл (N)" }, 988.0, 642.0, 13.5, pal::CREAM);
        g.text_r(&format!("Ст.{} · Инф.{}", pct(s.m.base), pct(s.m.pi)), 1250.0, 643.0, 11.5, pal::GOLD);
        g.text(if self.paused { "ПАУЗА (пробел)" } else if self.fast_skip { "Промотка до события..." } else { "Пробел — пауза · U — улучш. · R — топ" }, 988.0, 666.0, 12.5, if self.paused || self.fast_skip { pal::GOLD } else { pal::CONCRETE });
        if !self.save_ok { g.text("Сохранение недоступно", 988.0, 686.0, 12.0, pal::loss_glow_c(cb)); }

        if self.show_board { self.draw_leaderboard(g, &s); }
    }

    fn draw_rivals_panel(&mut self, g: &Gfx, s: &State, overlay_open: bool) {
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
            g.cartoon_panel(986.0, y, 280.0, h - 2.0, if hov { pal::BLUE_DARK } else { pal::NAVY_DEEP }, border);
            g.panel_r(1078.0, y + 7.0, 180.0, 22.0, 7.0, arch_col);

            // медальон под портрет соперника
            g.circle(1036.0, y + h * 0.52, (h * 0.36).min(36.0), pal::INK);
            g.circle(1036.0, y + h * 0.52, (h * 0.36).min(36.0) - 2.0, pal::NAVY_HUD);
            let foot = y + h - 10.0;
            g.character(self.sprites.rival(&r.look), 1036.0, foot, (h - 18.0).clamp(50.0, 88.0));

            // ранг-бейдж
            let rank_fill = match rank { 1 => pal::GOLD, 2 => pal::CONCRETE, _ => pal::BLUE };
            let rank_txt = if rank <= 2 { pal::INK } else { pal::WHITE };
            g.circle(1002.0, y + 18.0, 12.0, pal::INK);
            g.circle(1002.0, y + 18.0, 10.0, rank_fill);
            g.text_c(&format!("{rank}"), 1002.0, y + 10.0, 12.0, rank_txt);

            g.text(&r.name, 1084.0, y + 10.0, 14.0, if arch == "teacher" { pal::INK } else { pal::WHITE });
            g.text(rdg_core::rivals::personality_name(&r.personality).as_str(), 1084.0, y + 34.0, 12.0, pal::CONCRETE);
            let st = if r.bankrupt { "банкрот" } else if r.p.free { "на свободе" } else { "в бегах" };
            g.text(&format!("{} · {}", money_short(r.net_worth()), st), 1084.0, y + 54.0, 13.0, if r.bankrupt { pal::loss_glow_c(g.colorblind) } else { pal::GOLD });
            if h >= 84.0 && !r.bankrupt {
                let (frac, pcol) = if r.p.free {
                    let f = if r.max_tier >= 8 { (r.assets.iter().filter(|a| a.tier == 8).count() as f32 / 3.0).min(1.0) } else { r.max_tier as f32 / 8.0 };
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
                self.open_rival_dossier(i);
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

    fn draw_leaderboard(&mut self, g: &Gfx, s: &State) {
        let cb = g.colorblind;
        g.rect(0.0, 0.0, W, H, Color { a: 0.65, ..pal::BG });
        g.cartoon_panel(176.0, 74.0, 928.0, 562.0, pal::INK, pal::GOLD);
        g.text_c_outlined("РЕЙТИНГ УЛИЦЫ", W / 2.0, 92.0, 30.0, pal::GOLD, pal::INK);
        let hint = !self.settings.board_hint_done;
        if hint {
            g.panel_r(200.0, 128.0, 880.0, 36.0, 8.0, pal::NAVY_DEEP);
            g.text("Место считают по чистой стоимости. Карточка справа или клавиша R.", 216.0, 136.0, 15.0, pal::CREAM);
            if g.button("Понятно", 968.0, 132.0, 96.0, 28.0, true, pal::BLUE) {
                self.settings.board_hint_done = true;
                self.save_settings();
            }
        }
        let head_y = if hint { 174.0 } else { 146.0 };
        let row0 = if hint { 198.0 } else { 172.0 };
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
            g.panel_r(200.0, y, 880.0, row_h, 10.0, if row.is_player { pal::BLUE_DARK } else if rhov { pal::NAVY_HUD } else { pal::PANEL });
            if rhov && g.clicked {
                if let Some(ri) = row.rival_index {
                    self.show_board = false;
                    self.open_rival_dossier(ri);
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
            g.text(&if row.is_player { "Вы".into() } else { rdg_core::rivals::personality_name(&row.personality) }, 560.0, y + 9.0, 15.0, pal::CONCRETE);
            let port_assets: &[rdg_core::model::Owned] = if row.is_player { &s.assets } else if let Some(ri) = row.rival_index { &s.rivals[ri].assets } else { &[] };
            let summary = if let Some(best) = port_assets.iter().max_by(|a, b| a.tier.cmp(&b.tier).then(a.level.cmp(&b.level)).then(a.value.total_cmp(&b.value))) {
                let bname: String = self.d.asset_def(&best.kind).map(|x| x.name.as_str()).unwrap_or("").chars().take(12).collect();
                format!("{} акт. · T{} Ур.{} {}", port_assets.len(), best.tier, best.level, bname)
            } else {
                "Пока без активов".into()
            };
            g.text(&summary, 560.0, y + 32.0, 12.0, pal::MUTED);
            g.text(&money(row.nw), 760.0, y + 18.0, 17.0, pal::GOLD);
            g.text(&format!("{}/мес", signed(row.passive)), 960.0, y + 18.0, 15.0, pal::signed_c(row.passive, cb));
        }
        if g.cartoon_button("Закрыть", None, W / 2.0 - 120.0, 566.0, 240.0, 48.0, true, pal::PAPER, pal::BLUE, pal::INK) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.show_board = false;
        }
    }

    fn header(&mut self, g: &Gfx, title: &str) {
        g.rect(0.0, 0.0, W, 58.0, pal::NAVY_DEEP);
        g.rect(0.0, 56.0, W, 2.5, pal::GOLD_DARK);
        let back = back_rect();
        let p = g.mouse - g.shake;
        if g.button("« Назад", back.x, back.y, back.w, back.h, true, pal::PANEL)
            || (g.clicked && hit_at(p, back, input::PAD))
        {
            self.leave_to_main();
        }
        g.text_outlined(title, 156.0, 14.0, 25.0, pal::WHITE, pal::INK);
        let s = self.s.as_ref().unwrap();
        let w1 = g.chip_pill(&format!("Кэш {}", money(s.p.cash)), 812.0, 14.0, 16.0, pal::NAVY_HUD, pal::GOLD);
        let x2 = (812.0 + w1 + 10.0).max(1010.0);
        let w2 = g.chip_pill(&format!("Слоты {}/{}", s.assets.len(), s.slots(&self.d)), x2, 14.0, 16.0, pal::NAVY_HUD, pal::CREAM);
        g.chip_pill(&format!("Мес. {}", s.t), x2 + w2 + 10.0, 14.0, 16.0, pal::BLUE_DARK, pal::WHITE);
    }

    fn draw_market(&mut self, g: &Gfx) {
        let Some(_) = self.s.as_ref() else { return };
        let cb = g.colorblind;
        let now = get_time();
        g.draw_bg(self.sprites.bg_market.as_ref(), pal::PANEL);
        g.rect(0.0, 56.0, W, H - 56.0, Color { a: 0.48, ..pal::BG });

        let refresh = self.s.as_ref().unwrap().ticks_to_refresh(&self.d);
        self.header(g, &format!("РЫНОК · обновится через {refresh} мес."));
        let s = self.s.clone().unwrap();

        // вкладки тиров
        for t in 1..=8u8 {
            let x = 16.0 + (t - 1) as f32 * 132.0;
            let open = t <= s.max_tier;
            let lbl = if open { format!("T{t}") } else { format!("  T{t}") };
            let col = if self.market_tier == t && !self.market_traps { pal::GOLD } else if open { pal::BLUE } else { pal::BLUE_DARK };
            if g.button(&lbl, x, 64.0, 124.0, 38.0, true, col) {
                self.audio.play(Sfx::UiClick, 0.6);
                self.market_tier = t; self.sprites.queue_tier(t); self.market_traps = false; self.select_listing(None);
            }
            if !open { g.draw_lock(x + 28.0, 74.0, 16.0, pal::CONCRETE); }
        }
        if g.button("Потребление", 1072.0, 64.0, 192.0, 38.0, true, if self.market_traps { pal::GOLD } else { pal::BRICK }) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.market_traps = true; self.select_listing(None);
        }
        if self.market_traps { return self.draw_traps(g); }

        super::fx::draw_tier_vignette(g, self.market_tier);
        let tc = self.d.tier(self.market_tier).clone();
        // полосатый навес рынка как на концепте `market_event.jpg`
        g.panel_r(20.0, 113.0, 780.0, 12.0, 6.0, Color { a: 0.32, ..pal::INK });
        for k in 0..16 {
            let col = if k % 2 == 0 { pal::GAIN_DARK } else { pal::PAPER_WARM };
            let ax = 20.0 + k as f32 * 48.75;
            g.panel_r(ax, 106.0, 48.75, 16.0, 7.0, pal::INK);
            g.panel_r(ax + 1.5, 107.0, 45.75, 13.5, 6.0, col);
        }
        g.panel_r(20.0, 123.0, 780.0, 24.0, 6.0, pal::NAVY_DEEP);
        g.text(&format!("Т{} · {} · доход {}/мес · кредит до {:.0}% · налог {:.0}%", tc.tier, tc.name, pct(tc.noi_rate), tc.max_ltv * 100.0, tc.tax * 100.0), 28.0, 126.0, 14.0, pal::CREAM);

        g.text("Сорт.:", 820.0, 118.0, 14.0, pal::CREAM);
        for (k, slbl) in ["Тир", "Цена", "Доход%", "NOI"].iter().enumerate() {
            if g.button(slbl, 876.0 + k as f32 * 96.0, 113.0, 90.0, 26.0, true, if self.market_sort == k as u8 { pal::GOLD } else { pal::INK }) {
                self.audio.play(Sfx::UiClick, 0.5);
                self.market_sort = k as u8;
            }
        }

        if self.market_tier > s.max_tier {
            g.cartoon_panel(20.0, 156.0, 780.0, 210.0, pal::INK, pal::loss_c(cb));
            g.draw_lock(48.0, 178.0, 26.0, pal::loss_glow_c(cb));
            g.text("Тир закрыт", 86.0, 176.0, 30.0, pal::loss_glow_c(cb));
            let cond = if tc.requires_free { format!("Нужно: выйти из крысиных бегов и чистая стоимость >= {}", money(tc.unlock_nw)) } else { format!("Нужно: чистая стоимость >= {}", money(tc.unlock_nw)) };
            g.text(&cond, 48.0, 226.0, 20.0, pal::CREAM);
            g.text(&format!("Сейчас: {}{}", money(s.net_worth()), if tc.requires_free && !s.p.free { " · ещё в крысиных бегах" } else { "" }), 48.0, 262.0, 18.0, pal::CONCRETE);
            let prog = (s.net_worth() / tc.unlock_nw.max(1.0)).clamp(0.0, 1.0) as f32;
            g.panel(48.0, 302.0, 720.0, 20.0, pal::PANEL);
            g.rect(50.0, 304.0, 716.0 * prog, 16.0, pal::GOLD);
        } else {
            // Индекс тира уже отсортирован (или соберётся здесь после клика по вкладке). Далеко за кадром не рисуем.
            self.ensure_market_idxs();
            let idxs = self.market_idxs.clone();
            let med = {
                let mut r: Vec<f64> = idxs.iter().map(|&i| listing_yield(&self.d, &s.market[i])).collect();
                r.sort_by(f64::total_cmp);
                r.get(r.len() / 2).copied().unwrap_or(1.0)
            };
            let compact = idxs.len() > 6;
            let cards = self.visible_market_cards();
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
                let can100 = s.can_buy(&self.d, i, 1.0);
                let border = if sel { pal::GOLD } else if hov { pal::BLUE } else if can100.is_ok() { pal::gain_c(cb) } else { pal::tier(l.tier) };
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

                for (j, line) in wrap(g, &def_name, if compact { 14.0 } else { 16.0 }, 152.0).iter().take(2).enumerate() {
                    g.text(line, cx + 84.0, cy + 14.0 + j as f32 * 18.0, if compact { 14.0 } else { 16.0 }, pal::INK);
                }

                let price_y = if compact { cy + 56.0 } else { cy + 84.0 };
                g.draw_icon(self.sprites.ic_coin.as_ref(), cx + 84.0, price_y + 1.0, 22.0, pal::GOLD);
                g.text(&money(l.ask), cx + 110.0, price_y, if compact { 18.0 } else { 21.0 }, pal::INK);

                let rate = listing_yield(&self.d, l);
                let rcol = if rate > med + 1e-12 { pal::gain_c(cb) } else if rate < med - 1e-12 { pal::loss_c(cb) } else { pal::CREAM };
                g.chip(&format!("{}/мес · {}/год", pct(rate), pct(rate * 12.0)), cx + 10.0, price_y + 30.0, 11.0, rcol);
                let qcol = if l.quality >= 1.04 { pal::GOLD } else if l.quality <= 0.95 { pal::loss_glow_c(cb) } else { pal::CONCRETE };
                g.chip(&format!("Кач. {:.0}%", l.quality * 100.0), cx + 168.0, price_y + 30.0, 11.0, qcol);
                if !compact {
                    if l.special {
                        g.chip(&format!("−{:.0}% ВЫГОДНО", (1.0 - l.ask / l.market_value) * 100.0), cx + 12.0, cy + 136.0, 11.0, pal::gain_c(cb));
                        if let Ok(q) = &can100 {
                            g.chip(&format!("{}/мес", signed(q.cashflow)), cx + 148.0, cy + 136.0, 11.0, pal::signed_c(q.cashflow, cb));
                        }
                    } else {
                        match &can100 {
                            Ok(q) => {
                                g.chip(&format!("Доступно · {}/мес", signed(q.cashflow)), cx + 12.0, cy + 136.0, 11.0, pal::gain_c(cb));
                            }
                            Err(ActionError::NotEnoughCash { need }) => {
                                g.chip(&format!("Ещё {}", money_short(*need)), cx + 12.0, cy + 136.0, 11.0, pal::CONCRETE);
                            }
                            Err(ActionError::NoSlots) => {
                                g.chip("Слоты полные", cx + 12.0, cy + 136.0, 11.0, pal::GOLD);
                            }
                            _ => {}
                        }
                    }
                }
                if pressed { self.veil_rect(g, cx, cy, 250.0, card_h); }
                if g.clicked && winner == Some(ki) { self.focus_listing(i); }
            }
            if self.market_idxs.is_empty() {
                g.cartoon_panel(20.0, 154.0, 780.0, 80.0, pal::INK, pal::MUTED);
                g.text("Объявления по этому тиру разобраны — новые появятся через несколько месяцев.", 36.0, 184.0, 17.0, pal::CONCRETE);
            }
        }

        // --- прилавок NPC-агента и реакция героя внизу слева (V2-3) ---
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

        if let Some((bought_name, at)) = self.market_buy_anim.clone() {
            let age = (now - at) as f32;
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
                let short: String = bought_name.chars().take(20).collect();
                g.text_c(&short, 570.0, py + 41.0, 12.0, Color { a: oa, ..pal::INK });
                let rise = (1.0 - (age / 0.28).clamp(0.0, 1.0)) * 16.0;
                g.character(self.sprites.hero_rich.as_ref().or(self.sprites.hero_happy.as_ref()).or(self.sprites.hero_front.as_ref()), 728.0, 668.0 + bob - rise, 146.0);
            } else {
                self.market_buy_anim = None;
            }
        } else {
            g.character(self.sprites.hero_mood(s.p.free, s.p.card > 0.0, false), 728.0, 668.0 + bob, 138.0);
            g.text_c("Выбирайте с умом", 574.0, 668.0, 15.0, pal::CREAM);
        }

        // --- правая панель расчёта ---
        g.cartoon_panel(820.0, 148.0, 444.0, 558.0, pal::INK, pal::BLUE);
        let Some(i) = self.market_sel.filter(|&i| i < s.market.len()) else {
            g.text("Выберите объявление слева", 848.0, 178.0, 20.0, pal::MUTED);
            return;
        };
        let l = s.market[i].clone();
        let def_name = self.asset_label(&l.kind);
        let upkeep_share = self.d.asset_def(&l.kind).map(|d| d.upkeep_share).unwrap_or(0.3);
        let (tex, tint) = self.building_look(&l.kind, l.tier);
        if let Some(tex) = tex {
            g.draw_sprite_bottom_tint(tex, 854.0, 198.0, 40.0, 0.14, tint);
        }
        g.text(&def_name.chars().take(28).collect::<String>(), 884.0, 158.0, 20.0, pal::GOLD);
        g.text(&format!("T{} · Кач. {:.0}% · двойной клик — купить", l.tier, l.quality * 100.0), 884.0, 182.0, 12.0, pal::CONCRETE);
        let Ok(q) = s.quote_buy(&self.d, i, self.loan_frac) else {
            g.text("Не удалось рассчитать покупку.", 848.0, 212.0, 18.0, pal::MUTED);
            return;
        };
        let gross = q.noi / (1.0 - upkeep_share);
        let mut y = 208.0;
        let mut row = |k: &str, v: String, c: Color| { g.text(k, 844.0, y, 16.0, pal::CONCRETE); g.text_r(&v, 1244.0, y, 16.0, c); y += 26.0; };
        row("Цена", money(l.ask), pal::GOLD);
        row("Доход / Содержание", format!("{} / {}", money_short(gross), money_short(gross - q.noi)), pal::CREAM);
        row("NOI в месяц", format!("{} (кач. {:.0}%)", money(q.noi), l.quality * 100.0), pal::gain_c(cb));
        row("Ставка по кредиту (фикс.)", pct(q.rate), pal::CREAM);
        let y2 = y;
        if q.max_loan > 0.0 {
            g.text("Кредит:", 844.0, y2, 16.0, pal::CONCRETE);
            for (k, f) in [0.0, 0.25, 0.5, 0.75, 1.0].iter().enumerate() {
                let bx = 930.0 + k as f32 * 64.0;
                if g.button(&format!("{:.0}%", f * 100.0), bx, y2 - 4.0, 58.0, 30.0, true, if (self.loan_frac - f).abs() < 1e-9 { pal::BLUE } else { pal::BLUE_DARK }) {
                    self.audio.play(Sfx::UiClick, 0.5);
                    self.loan_frac = *f;
                }
            }
        } else { g.text("Кредит на этот тир не выдают", 844.0, y2, 16.0, pal::MUTED); }
        let mut y = y2 + 38.0;
        let mut row = |k: &str, v: String, c: Color| { g.text(k, 844.0, y, 16.0, pal::CONCRETE); g.text_r(&v, 1244.0, y, 16.0, c); y += 26.0; };
        let q = s.quote_buy(&self.d, i, self.loan_frac).unwrap();
        row("Сумма кредита", money(q.loan), pal::CREAM);
        row("Проценты в месяц", signed(-q.interest), pal::loss_c(cb));
        row("Налог в месяц", signed(-q.tax), pal::loss_c(cb));
        row("Свои деньги + сбор 3%", money(q.cash_needed), pal::GOLD);
        row("Пассив изменится", format!("{}/мес", signed(q.cashflow)), pal::signed_c(q.cashflow, cb));
        row("Слоты", format!("{} » {}", s.assets.len(), s.assets.len() + 1), pal::CREAM);
        row("Долговая нагрузка (ЛДН)", format!("{:.0}% из 70%", q.dsr_after * 100.0), if q.dsr_after <= 0.70 + 1e-9 { pal::gain_c(cb) } else { pal::loss_c(cb) });
        if l.lock > self.d.bal.rules.sell_lock_ticks { row("Продать можно через", format!("{} мес.", l.lock), pal::loss_glow_c(cb)); }
        let (roi_lbl, roi_col) = if q.cashflow > 0.5 && q.cash_needed > 1.0 {
            let coc = (q.cashflow * 12.0) / q.cash_needed;
            let pb = q.cash_needed / q.cashflow;
            (format!("{}/год (~{:.0} мес.)", pct(coc), pb), pal::GOLD)
        } else {
            ("Отриц. поток".into(), pal::loss_glow_c(cb))
        };
        row("ROI на кэш / окуп.", roi_lbl, roi_col);
        let can = s.can_buy(&self.d, i, self.loan_frac);
        if matches!(can, Err(ActionError::NoSlots)) {
            if let Some((wid, wnm, proc)) = self.weakest_sellable(&s) {
                if g.button(&format!("Освободить слот: {wnm} ({})", signed(proc)), 844.0, 594.0, 396.0, 34.0, true, pal::GOLD) {
                    self.audio.play(Sfx::UiClick, 0.6);
                    self.sell_confirm = Some(wid);
                }
            }
        }
        let label = match &can { Ok(q) => format!("КУПИТЬ за {}", money(q.cash_needed)), Err(e) => e.text() };
        let buy = buy_rect();
        let pointer = g.mouse - g.shake;
        let buy_hit = g.cartoon_button(&label, self.sprites.ic_coin.as_ref(), buy.x, buy.y, buy.w, buy.h, can.is_ok(), pal::PAPER, pal::gain_c(cb), pal::INK)
            || (can.is_ok() && g.clicked && hit_at(pointer, buy, input::PAD));
        if can.is_ok() { self.veil_if_down(g, buy, input::PAD); }
        if buy_hit {
            if self.act(Action::Buy { listing: i, loan_frac: self.loan_frac }) { self.select_listing(None); }
        }
    }

    fn draw_traps(&mut self, g: &Gfx) {
        let cb = g.colorblind;
        g.cartoon_panel(20.0, 112.0, 1240.0, 38.0, pal::INK, pal::BRICK);
        g.text("Лавка соблазнов: потребительские покупки — это ПАССИВЫ. Они забирают деньги каждый месяц.", 36.0, 122.0, 18.0, pal::loss_glow_c(cb));
        let traps = self.d.bal.traps.clone();
        for (k, tr) in traps.iter().enumerate() {
            let x = 20.0 + k as f32 * 440.0;
            g.cartoon_panel(x, 164.0, 420.0, 336.0, pal::PAPER, pal::BRICK);
            g.chip("ПАССИВ!", x + 318.0, 178.0, 13.0, pal::loss_glow_c(cb));
            g.text(&tr.name, x + 24.0, 180.0, 22.0, pal::INK);
            // спрайт ловушки (или векторный фоллбэк)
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
                let id = tr.id.clone();
                self.act(Action::BuyTrap { trap_id: id });
            }
        }
        g.speech_bubble(20.0, 524.0, 1020.0, 68.0, false);
        g.text("Дядя Монти: «Богатые покупают активы. Бедные — расходы. Средний класс — пассивы, думая, что это активы».", 40.0, 540.0, 16.0, pal::INK);
        g.text("Пока вы здесь, соперники стоят. На улице они снова покупают.", 40.0, 564.0, 15.0, pal::PANEL);
        g.character(self.sprites.monty.as_ref(), 1164.0, 636.0, 164.0);
    }

    fn draw_portfolio(&mut self, g: &Gfx) {
        let cb = g.colorblind;
        g.draw_bg(self.sprites.bg_street.as_ref(), pal::PANEL);
        g.rect(0.0, 56.0, W, H - 56.0, Color { a: 0.80, ..pal::BG });
        self.header(g, "ПОРТФЕЛЬ");
        let tab_icons = [self.sprites.ic_portfolio.as_ref(), self.sprites.ic_flow.as_ref(), self.sprites.ic_bank.as_ref().or(self.sprites.ic_coin.as_ref())];
        for (k, name) in ["Активы", "Фин. отчёт", "Банк"].iter().enumerate() {
            let active = self.port_tab == k as u8;
            if g.cartoon_button(name, tab_icons[k], 16.0 + k as f32 * 182.0, 62.0, 172.0, 42.0, true, if active { pal::PAPER } else { pal::BLUE_DARK }, if active { pal::GOLD } else { pal::BLUE }, if active { pal::INK } else { pal::WHITE }) {
                self.audio.play(Sfx::UiClick, 0.6);
                self.port_tab = k as u8;
                self.sell_confirm = None; self.repay_modal = None; self.refi_confirm = None;
            }
        }
        let s = self.s.clone().unwrap();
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
                if g.button("Все", 54.0, 108.0, 48.0, 26.0, !modal_open, if self.port_tier_filter == 0 { pal::GOLD } else { pal::INK }) { self.port_tier_filter = 0; self.port_scroll = 0; }
                for t in 1..=s.max_tier.min(8) {
                    let bx = 108.0 + (t - 1) as f32 * 44.0;
                    if g.button(&format!("T{t}"), bx, 108.0, 40.0, 26.0, !modal_open, if self.port_tier_filter == t { pal::GOLD } else { pal::INK }) {
                        self.port_tier_filter = t; self.port_scroll = 0;
                    }
                }
                g.text("Сорт.:", 696.0, 114.0, 14.0, pal::MUTED);
                for (k, slbl) in ["Порядок", "Тир", "Уровень", "Цена", "ДП/мес"].iter().enumerate() {
                    if g.button(slbl, 748.0 + k as f32 * 102.0, 108.0, 96.0, 26.0, !modal_open, if self.port_sort == k as u8 { pal::GOLD } else { pal::INK }) {
                        self.port_sort = k as u8;
                    }
                }

                let cols = [("Актив", 20.0), ("Тир", 308.0), ("Ур.", 354.0), ("Стоимость", 412.0), ("Кредит", 514.0), ("Ставка", 614.0), ("ДП / мес", 690.0)];
                for (c, x) in cols { g.text(c, x, 144.0, 15.0, pal::MUTED); }

                let mut filtered: Vec<rdg_core::model::Owned> = s.assets.iter()
                    .filter(|a| self.port_tier_filter == 0 || a.tier == self.port_tier_filter)
                    .cloned().collect();
                match self.port_sort {
                    1 => filtered.sort_by(|a, b| b.tier.cmp(&a.tier).then(b.value.total_cmp(&a.value))),
                    2 => filtered.sort_by(|a, b| b.level.cmp(&a.level).then(b.value.total_cmp(&a.value))),
                    3 => filtered.sort_by(|a, b| b.value.total_cmp(&a.value)),
                    4 => filtered.sort_by(|a, b| b.last_cf.total_cmp(&a.last_cf)),
                    _ => {}
                }
                if filtered.is_empty() { g.text("Активов по фильтру нет. Покупки — на Рынке (M).", 20.0, 184.0, 20.0, pal::CONCRETE); }
                let wheel = mouse_wheel().1;
                if !modal_open && wheel < 0.0 && self.port_scroll + 15 < filtered.len() { self.port_scroll += 1; }
                if !modal_open && wheel > 0.0 && self.port_scroll > 0 { self.port_scroll -= 1; }
                let max_lvl = self.d.max_upgrade_level();
                for (r, a) in filtered.iter().enumerate().skip(self.port_scroll).take(15) {
                    let y = 168.0 + (r - self.port_scroll) as f32 * 32.0;
                    let name = self.d.asset_def(&a.kind).map(|d| d.name.clone()).unwrap_or_default();
                    let row_hov = !modal_open && g.hover(16.0, y - 2.0, 774.0, 30.0);
                    let row_bg = if row_hov { pal::BLUE_DARK } else if r % 2 == 0 { pal::INK } else { Color { a: 0.90, ..pal::PANEL } };
                    g.panel_r(16.0, y - 2.0, 1248.0, 30.0, 6.0, row_bg);
                    if row_hov && g.clicked {
                        self.audio.play(Sfx::UiClick, 0.6);
                        self.inspect_asset = Some(a.id);
                        self.inspect_opened_at = get_time();
                    }
                    let (tex, tint) = self.building_look(&a.kind, a.tier);
                    if let Some(tex) = tex {
                        g.texture_tint(tex, 20.0, y, 26.0, 26.0, tint);
                    }
                    g.text(&name.chars().take(22).collect::<String>(), 52.0, y + 3.0, 17.0, pal::CREAM);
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
                        self.audio.play(Sfx::UiClick, 0.6);
                        self.inspect_asset = Some(a.id);
                        self.inspect_opened_at = get_time();
                    }
                    let locked = s.t < a.locked_until;
                    if g.button(if locked { "блок" } else { "Продать" }, 906.0, y + 1.0, 96.0, 24.0, !modal_open && !locked, pal::BRICK) {
                        self.audio.play(Sfx::UiClick, 0.6);
                        self.sell_confirm = Some(a.id);
                    }
                    if a.loan > 0.0 && g.button("Погасить", 1008.0, y + 1.0, 114.0, 24.0, !modal_open && s.p.cash > 1.0, pal::BLUE) {
                        self.audio.play(Sfx::UiClick, 0.6);
                        self.repay_modal = Some(a.id);
                    }
                    let refi = s.refi_amount(&self.d, a);
                    if refi >= 1.0 && g.button("Рефин.", 1128.0, y + 1.0, 122.0, 24.0, !modal_open, pal::GOLD) {
                        self.audio.play(Sfx::UiClick, 0.6);
                        self.refi_confirm = Some(a.id);
                    }
                }
                g.cartoon_panel(16.0, 658.0, 1248.0, 48.0, pal::INK, pal::BLUE_DARK);
                g.text(&format!("Итого стоимость {} · Долг {} · ПД {}/мес · Слоты {}/{}", money(s.total_asset_value()), money(s.total_asset_debt()), signed(s.last.passive), s.assets.len(), s.slots(&self.d)), 30.0, 673.0, 17.0, pal::CREAM);
                let best_up = s.assets.iter().filter(|a| s.can_upgrade(&self.d, a.id).is_ok()).max_by_key(|a| (a.tier, a.level, a.id)).map(|a| a.id);
                if let Some(uid) = best_up {
                    if g.button("Улучшить лучший", 1004.0, 666.0, 244.0, 32.0, !modal_open, pal::gain_c(cb)) {
                        self.audio.play(Sfx::UiClick, 0.6);
                        self.inspect_asset = Some(uid);
                        self.inspect_opened_at = get_time();
                    }
                } else if let Some((_, rid)) = s.assets.iter().filter_map(|a| {
                    let amt = s.refi_amount(&self.d, a);
                    if amt >= 100.0 { Some((amt, a.id)) } else { None }
                }).max_by(|a, b| a.0.total_cmp(&b.0)) {
                    if g.button("Рефин. лучший", 1004.0, 666.0, 244.0, 32.0, !modal_open, pal::GOLD) {
                        self.audio.play(Sfx::UiClick, 0.6);
                        self.refi_confirm = Some(rid);
                    }
                }
            }
            1 => {
                let l = s.last;
                g.cartoon_panel(16.0, 118.0, 616.0, 302.0, pal::NAVY_DEEP, pal::gain_c(cb));
                g.cartoon_panel(648.0, 118.0, 616.0, 302.0, pal::NAVY_DEEP, pal::loss_c(cb));
                g.panel_r(24.0, 124.0, 600.0, 36.0, 8.0, Color { a: 0.25, ..pal::gain_c(cb) });
                g.panel_r(656.0, 124.0, 600.0, 36.0, 8.0, Color { a: 0.25, ..pal::loss_c(cb) });
                g.text("ДОХОДЫ / мес", 36.0, 132.0, 20.0, pal::gain_glow_c(cb)); g.text("РАСХОДЫ / мес", 668.0, 132.0, 20.0, pal::loss_glow_c(cb));
                let gross = if s.p.free || s.t < s.ev.salary_pause_until { 0.0 } else { s.p.salary };
                let inc = [("Зарплата (нетто)", l.salary_net), ("Пассивный доход", l.passive)];
                let liab: f64 = s.lv() - s.p.living - s.p.child_cost;
                let exp = [("Налог на зарплату (уже вычтен)", self.d.salary_tax(gross)), ("Жизнь", s.p.living), ("Ребёнок", s.p.child_cost), ("Потребкредиты", liab), ("Проценты по карте", l.card_interest)];
                for (k, (n, v)) in inc.iter().enumerate() { g.text(n, 36.0, 174.0 + k as f32 * 30.0, 18.0, pal::CONCRETE); g.text_r(&money(*v), 612.0, 174.0 + k as f32 * 30.0, 18.0, pal::CREAM); }
                // график динамики Пассивный доход vs Расходы
                g.panel_r(36.0, 240.0, 576.0, 126.0, 8.0, pal::INK);
                g.text("Динамика: Пассивный доход", 48.0, 246.0, 12.0, pal::gain_c(cb));
                g.text("vs Расходы", 246.0, 246.0, 12.0, pal::loss_c(cb));
                if s.history.len() >= 2 {
                    let pts: Vec<(u32, f64, f64, f64)> = s.history.iter().rev().take(60)
                        .map(|h| (h.t, h.passive.max(0.0), h.expenses.max(0.0), h.nw))
                        .collect::<Vec<_>>().into_iter().rev().collect();
                    let mx = (pts.iter().map(|&(_, p, e, _)| p.max(e)).fold(1.0, f64::max) * 1.1).max(1.0);
                    g.text_r(&money_short(mx), 600.0, 246.0, 11.0, pal::MUTED);
                    let (gx, gy, gw, gh) = (48.0, 266.0, 552.0, 88.0);
                    g.line(gx, gy + gh * 0.5, gx + gw, gy + gh * 0.5, 1.0, Color { a: 0.18, ..pal::MUTED });
                    g.line(gx, gy + gh, gx + gw, gy + gh, 1.0, Color { a: 0.25, ..pal::MUTED });
                    let fill_col = Color { a: 0.14, ..pal::gain_c(cb) };
                    for i in 1..pts.len() {
                        let x1 = gx + (i - 1) as f32 / (pts.len() - 1) as f32 * gw;
                        let x2 = gx + i as f32 / (pts.len() - 1) as f32 * gw;
                        let py1 = gy + gh - (pts[i - 1].1 / mx) as f32 * gh;
                        let py2 = gy + gh - (pts[i].1 / mx) as f32 * gh;
                        let ey1 = gy + gh - (pts[i - 1].2 / mx) as f32 * gh;
                        let ey2 = gy + gh - (pts[i].2 / mx) as f32 * gh;
                        g.tri(vec2(x1, gy + gh), vec2(x1, py1), vec2(x2, py2), fill_col);
                        g.tri(vec2(x1, gy + gh), vec2(x2, py2), vec2(x2, gy + gh), fill_col);
                        g.line(x1, ey1, x2, ey2, 2.0, pal::loss_c(cb));
                        g.line(x1, py1, x2, py2, 2.5, pal::gain_c(cb));
                    }
                    let last_py = gy + gh - (pts.last().unwrap().1 / mx) as f32 * gh;
                    g.circle(gx + gw, last_py, 4.0, pal::GOLD);
                    if g.hover(gx, gy, gw, gh) {
                        let p = g.mouse - g.shake;
                        let frac = ((p.x - gx) / gw).clamp(0.0, 1.0);
                        let hi = ((frac * (pts.len() - 1) as f32).round() as usize).min(pts.len() - 1);
                        let hx = gx + hi as f32 / (pts.len() - 1) as f32 * gw;
                        let hpy = gy + gh - (pts[hi].1 / mx) as f32 * gh;
                        let hey = gy + gh - (pts[hi].2 / mx) as f32 * gh;
                        g.line(hx, gy, hx, gy + gh, 1.2, Color { a: 0.65, ..pal::GOLD });
                        g.circle(hx, hpy, 4.0, pal::gain_glow_c(cb));
                        g.circle(hx, hey, 3.5, pal::loss_glow_c(cb));
                        let tip = format!("Мес. {}: ПД {} · Расх. {} · ЧС {}", pts[hi].0, money_short(pts[hi].1), money_short(pts[hi].2), money_short(pts[hi].3));
                        let tw = g.text_w(&tip, 11.0) + 16.0;
                        let tx = (hx - tw * 0.5).clamp(40.0, 608.0 - tw);
                        g.chip_pill(&tip, tx, gy - 2.0, 11.0, pal::NAVY_HUD, pal::CREAM);
                    }
                } else {
                    g.text("График появится после 2 месяцев игры", 48.0, 296.0, 14.0, pal::MUTED);
                }
                g.text("ИТОГО", 36.0, 380.0, 20.0, pal::CREAM); g.text_r(&money(l.salary_net + l.passive), 612.0, 380.0, 20.0, pal::gain_c(cb));
                for (k, (n, v)) in exp.iter().enumerate() { g.text(n, 668.0, 174.0 + k as f32 * 30.0, 18.0, pal::CONCRETE); g.text_r(&money(*v), 1244.0, 174.0 + k as f32 * 30.0, 18.0, pal::CREAM); }
                g.text("ИТОГО РАСХОДЫ", 668.0, 380.0, 20.0, pal::CREAM); g.text_r(&money(l.expenses + l.card_interest), 1244.0, 380.0, 20.0, pal::loss_c(cb));
                g.cartoon_panel(16.0, 432.0, 616.0, 180.0, pal::NAVY_DEEP, pal::BLUE);
                g.cartoon_panel(648.0, 432.0, 616.0, 180.0, pal::NAVY_DEEP, pal::BRICK);
                g.text("АКТИВЫ", 36.0, 444.0, 20.0, pal::gain_glow_c(cb)); g.text("ПАССИВЫ", 668.0, 444.0, 20.0, pal::loss_glow_c(cb));
                let carv: f64 = s.p.liabilities.iter().map(|x| x.value).sum();
                let carb: f64 = s.p.liabilities.iter().map(|x| x.balance).sum();
                let a = [("Кэш", s.p.cash), ("Недвижимость и бизнес", s.total_asset_value()), ("Машина и вещи", carv)];
                let p = [("Кредиты по активам", s.total_asset_debt()), ("Кредитная карта", s.p.card), ("Потребкредиты", carb)];
                for (k, (n, v)) in a.iter().enumerate() { g.text(n, 36.0, 480.0 + k as f32 * 30.0, 18.0, pal::CONCRETE); g.text_r(&money(*v), 612.0, 480.0 + k as f32 * 30.0, 18.0, pal::CREAM); }
                for (k, (n, v)) in p.iter().enumerate() { g.text(n, 668.0, 480.0 + k as f32 * 30.0, 18.0, pal::CONCRETE); g.text_r(&money(*v), 1244.0, 480.0 + k as f32 * 30.0, 18.0, pal::CREAM); }
                let cf = l.cashflow;
                g.text(&format!("ДЕНЕЖНЫЙ ПОТОК: {} в месяц · ЧИСТАЯ СТОИМОСТЬ {}", signed(cf), money(s.net_worth())), 20.0, 630.0, 22.0, pal::signed_c(cf, cb));
                if !s.p.free { g.text(&format!("Пассив {} − расходы {} = {}  (до выхода из крысиных бегов)", money(l.passive_test), money(s.lv()), signed(l.passive_test - s.lv())), 20.0, 666.0, 18.0, pal::CONCRETE); }
            }
            _ => {
                let now = get_time();
                let card_lim = s.card_limit(&self.d).max(1.0);
                let card_frac = (s.p.card / card_lim).clamp(0.0, 1.0) as f32;
                let dsr = s.total_interest() / (s.dsr_capacity(&self.d, 0.0) / 0.7).max(1.0);
                let dsr_frac = (dsr / 0.70).clamp(0.0, 1.0) as f32;
                g.cartoon_panel(16.0, 120.0, 1248.0, 294.0, pal::NAVY_DEEP, pal::GOLD);
                let rows = [
                    ("Кредитная карта: долг", money(s.p.card)), ("Лимит карты (3 × расходы)", money(s.card_limit(&self.d))),
                    ("Ставка по карте", "2,4% в месяц (28,8% годовых)".to_string()), ("Ключевая ставка / инфляция", format!("{} / {}", pct(s.m.base), pct(s.m.pi))),
                    ("Проценты по всем кредитам активов", format!("{}/мес", money(s.total_interest()))),
                    ("Долговая нагрузка (ЛДН)", format!("{:.0}% из 70%", dsr * 100.0)),
                ];
                for (k, (n, v)) in rows.iter().enumerate() { let y = 136.0 + k as f32 * 30.0; g.text(n, 36.0, y, 18.0, pal::CONCRETE); g.text_r(v, 1244.0, y, 18.0, pal::CREAM); }
                g.text(&format!("Кредитная карта: {:.0}% лимита", card_frac * 100.0), 36.0, 322.0, 14.0, pal::CREAM);
                g.progress_bar(36.0, 344.0, 560.0, 24.0, card_frac, if card_frac > 0.7 { pal::loss_c(cb) } else { pal::GOLD }, pal::BLUE, now);
                g.text(&format!("Загрузка ЛДН: {:.0}% из 70%", dsr * 100.0), 640.0, 322.0, 14.0, pal::CREAM);
                g.progress_bar(640.0, 344.0, 600.0, 24.0, dsr_frac, if dsr_frac > 0.85 { pal::loss_c(cb) } else { pal::gain_c(cb) }, pal::GOLD_DARK, now);
                if s.p.card >= 0.5 {
                    let half = (s.p.card * 0.5).min(s.p.cash);
                    let full = s.p.card.min(s.p.cash);
                    if g.button(&format!("Погасить 50% ({})", money_short(half)), 36.0, 376.0, 272.0, 28.0, half >= 0.5, pal::BLUE) {
                        self.act(Action::PayCard { amount: half });
                    }
                    if g.button(&format!("Погасить карту ({})", money_short(full)), 320.0, 376.0, 276.0, 28.0, full >= 0.5, pal::gain_c(cb)) {
                        self.act(Action::PayCard { amount: full });
                    }
                } else {
                    g.text("Долгов по карте нет — проценты не капают", 36.0, 378.0, 14.0, pal::gain_glow_c(cb));
                }

                g.text(&format!("Реальная стоимость вашего долга дешевеет на ~{}/мес из-за инфляции", pct(s.m.pi / 12.0)), 20.0, 424.0, 18.0, pal::gain_glow_c(cb));
                if s.t < s.ev.loan_discount_until { g.text(&format!("Льготный кредит: −{:.0} п.п. на следующий кредит до месяца {}", s.ev.loan_discount * 100.0, s.ev.loan_discount_until), 20.0, 452.0, 18.0, pal::gain_c(cb)); }
                let mut y = 482.0;
                g.text("Потребительские кредиты:", 20.0, y, 20.0, pal::CREAM); y += 32.0;
                if s.p.liabilities.is_empty() { g.text("нет — так держать", 40.0, y, 18.0, pal::MUTED); }
                for l in &s.p.liabilities { g.text(&format!("{}: стоимость {}, долг {}, платёж {}/мес, осталось {} мес.", l.name, money(l.value), money(l.balance), money(if l.left > 0 { l.payment } else { 0.0 }), l.left), 40.0, y, 18.0, pal::loss_glow_c(cb)); y += 28.0; }
                g.text("Погашение и рефинансирование — на вкладке «Активы» (кнопки у каждого актива).", 20.0, 666.0, 16.0, pal::MUTED);
            }
        }
    }

    fn draw_events(&mut self, g: &Gfx) {
        let cb = g.colorblind;
        g.draw_bg(self.sprites.bg_street.as_ref(), pal::PANEL);
        g.rect(0.0, 56.0, W, H - 56.0, Color { a: 0.80, ..pal::BG });
        self.header(g, "СОБЫТИЯ · журнал");
        let s = self.s.clone().unwrap();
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
                self.audio.play(Sfx::UiClick, 0.55);
                self.events_filter = k as u8;
                self.events_scroll = 0;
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
        if filtered.is_empty() { g.text("Событий по фильтру пока не было.", 20.0, 118.0, 20.0, pal::CONCRETE); }
        let wheel = mouse_wheel().1;
        if wheel < 0.0 && self.events_scroll + 18 < filtered.len() { self.events_scroll += 1; }
        if wheel > 0.0 && self.events_scroll > 0 { self.events_scroll -= 1; }
        for (k, e) in filtered.iter().skip(self.events_scroll).take(18).enumerate() {
            let y = 110.0 + k as f32 * 33.0;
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
            g.text(&ev.map(|x| x.title.clone()).unwrap_or_default(), 214.0, y + 5.0, 17.0, pal::CREAM);
            g.text(&e.lines.join("; "), 548.0, y + 5.0, 16.0, line_color(&e.lines.join(" "), cb));
        }
    }

    fn draw_menu(&mut self, g: &Gfx) {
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
            self.settings.master = (self.settings.master - 0.1).max(0.0); self.save_settings(); self.audio.play(Sfx::UiClick, 0.7);
        }
        g.panel(792.0, 194.0, 80.0, 20.0, pal::PANEL);
        g.rect(794.0, 196.0, 76.0 * self.settings.master, 16.0, pal::GOLD);
        if g.button("+", 878.0, 188.0, 44.0, 32.0, true, pal::BLUE_DARK) {
            self.settings.master = (self.settings.master + 0.1).min(1.0); self.save_settings(); self.audio.play(Sfx::UiClick, 0.7);
        }

        g.text(&format!("Громкость эффектов: {:.0}%", self.settings.sfx_vol * 100.0), 360.0, 238.0, 18.0, pal::CREAM);
        if g.button("−", 740.0, 232.0, 44.0, 32.0, true, pal::BLUE_DARK) {
            self.settings.sfx_vol = (self.settings.sfx_vol - 0.1).max(0.0); self.save_settings(); self.audio.play(Sfx::UiClick, 0.7);
        }
        g.panel(792.0, 238.0, 80.0, 20.0, pal::PANEL);
        g.rect(794.0, 240.0, 76.0 * self.settings.sfx_vol, 16.0, pal::GOLD);
        if g.button("+", 878.0, 232.0, 44.0, 32.0, true, pal::BLUE_DARK) {
            self.settings.sfx_vol = (self.settings.sfx_vol + 0.1).min(1.0); self.save_settings(); self.audio.play(Sfx::UiClick, 0.7);
        }

        if g.button(if self.settings.muted { "Звук: выкл (N)" } else { "Звук: вкл (N)" }, 360.0, 280.0, 270.0, 42.0, true, pal::BLUE) {
            self.settings.muted = !self.settings.muted; self.save_settings();
        }
        if g.button(if self.settings.colorblind { "Дальтоникам: синий/оранж." } else { "Цвета: классические" }, 650.0, 280.0, 270.0, 42.0, true, if self.settings.colorblind { pal::GOLD } else { pal::BLUE_DARK }) {
            self.settings.colorblind = !self.settings.colorblind; self.save_settings(); self.audio.play(Sfx::UiClick, 0.6);
        }
        if g.button(if self.settings.shake { "Тряска экрана: вкл" } else { "Тряска экрана: выкл" }, 360.0, 332.0, 560.0, 38.0, true, pal::BLUE_DARK) {
            self.settings.shake = !self.settings.shake; self.save_settings(); self.audio.play(Sfx::UiClick, 0.6);
        }

        if g.button("Экспорт сохранения", 360.0, 384.0, 270.0, 42.0, self.s.is_some(), pal::GOLD) {
            if let Some(s) = &self.s {
                let code = save::export_code(s);
                if storage::prompt_export(&code) { self.toast("Код сохранения готов", true); } else { self.toast("Не удалось экспортировать", false); }
            }
        }
        if g.button("Импорт сохранения", 650.0, 384.0, 270.0, 42.0, true, pal::BLUE) {
            if let Some(code) = storage::prompt_import() {
                match save::import_code(&code) {
                    Ok(st) => {
                        self.s = Some(st); self.persist(); self.sync_flashes(true);
                        self.toast("Сохранение загружено!", true);
                        self.screen = Screen::Main;
                        return;
                    }
                    Err(_) => self.toast("Неверный или повреждённый код", false),
                }
            }
        }

        if !self.confirm_new {
            if g.button("Новая игра…", 360.0, 442.0, 560.0, 46.0, true, pal::BRICK) { self.confirm_new = true; }
        } else {
            g.text_c("Текущий забег будет удалён", W / 2.0, 434.0, 15.0, pal::loss_glow_c(cb));
            if g.button("Да, новая игра", 360.0, 456.0, 270.0, 42.0, true, pal::loss_c(cb)) {
                self.confirm_new = false; storage::remove(save::SAVE_KEY); self.s = None; self.screen = Screen::Profession; return;
            }
            if g.button("Отмена", 650.0, 456.0, 270.0, 42.0, true, pal::MUTED) { self.confirm_new = false; }
        }
        if g.button("На заставку", 360.0, 504.0, 560.0, 46.0, true, pal::MUTED) { self.screen = Screen::Title; }
        g.text_c("Пробел — пауза · 1–4 — скорость · U — улучшить · M/P/B/E/L — экраны · R — рейтинг · N — звук · Esc — назад", W / 2.0, 574.0, 13.0, pal::MUTED);
        g.text_c("Автосохранение после каждого месяца и действия", W / 2.0, 600.0, 13.0, pal::MUTED);
    }

    fn draw_modals(&mut self, g: &Gfx) {
        let cb = g.colorblind;
        let now = get_time();
        let s = self.s.clone().unwrap();
        let dim = |g: &Gfx| g.rect(0.0, 0.0, W, H, Color { a: 0.62, ..pal::BG });
        if s.bankrupt {
            dim(g);
            g.cartoon_panel(270.0, 170.0, 740.0, 360.0, pal::INK, pal::loss_c(cb));
            g.panel_r(276.0, 176.0, 728.0, 54.0, 10.0, pal::loss_c(cb));
            g.text_c_outlined("БАНКРОТСТВО", W / 2.0, 188.0, 30.0, pal::WHITE, pal::INK);
            g.character(self.sprites.hero_mood(false, false, true), 346.0, 412.0, 150.0);
            for (k, l) in wrap(g, "Кредитная карта превысила лимит, активы проданы со скидкой 15%. Совет: держите подушку не меньше двух месячных расходов и не берите пассивы в кредит.", 19.0, 540.0).iter().enumerate() {
                g.text(l, 424.0, 250.0 + k as f32 * 28.0, 19.0, pal::CREAM);
            }
            if g.cartoon_button("Новый забег", None, 350.0, 450.0, 270.0, 52.0, true, pal::PAPER, pal::gain_c(cb), pal::INK) {
                storage::remove(save::SAVE_KEY); self.s = None; self.screen = Screen::Profession;
            }
            if g.button("На заставку", 660.0, 450.0, 270.0, 52.0, true, pal::MUTED) { self.screen = Screen::Title; }
            return;
        }
        if let Some(at) = self.escape_modal {
            dim(g);
            draw_sun_rays(g, W / 2.0, 300.0, 340.0, now, Color { a: 0.14, ..pal::GOLD });
            g.cartoon_panel(220.0, 120.0, 840.0, 480.0, pal::INK, pal::gain_c(cb));
            g.panel_r(226.0, 126.0, 828.0, 56.0, 10.0, pal::gain_c(cb));
            g.text_c_outlined("ВЫ ВЫРВАЛИСЬ ИЗ КРЫСИНЫХ БЕГОВ!", W / 2.0, 138.0, 27.0, pal::WHITE, pal::INK);
            g.character(self.sprites.hero_mood(true, false, false), 316.0, 424.0, 196.0);

            let anim = ((now - at) * 1.4).clamp(0.0, 1.0) as f32;
            let split = anim * 18.0;
            g.circle(960.0 - split, 280.0, 34.0, pal::GOLD_DARK);
            g.circle(960.0 + split, 280.0, 34.0, pal::GOLD_DARK);
            g.circle(960.0, 280.0, 22.0, pal::INK);
            if let Some(tex) = &self.sprites.ic_wheel {
                g.texture(tex, 928.0, 248.0, 64.0, 64.0);
            }
            g.text_c("СВОБОДА!", 960.0, 326.0, 16.0, pal::GOLD);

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
                    g.text(wl, 404.0, 210.0 + k as f32 * 54.0 + j as f32 * 24.0, 19.0, if k == 0 { pal::gain_glow_c(cb) } else { pal::CREAM });
                }
            }
            if let Some(best) = self.settings.best_escape_t {
                g.text_c(&format!("Личный рекорд выхода: мес. {best}"), W / 2.0, 484.0, 15.0, pal::GOLD);
            }
            if g.cartoon_button("ПРОДОЛЖИТЬ » СВОБОДА", self.sprites.ic_trophy.as_ref(), 420.0, 518.0, 440.0, 58.0, now - at > 0.6, pal::PAPER, pal::gain_c(cb), pal::INK) {
                self.escape_modal = None;
            }
            return;
        }
        if self.won_modal {
            dim(g);
            draw_sun_rays(g, W / 2.0, 260.0, 360.0, now, Color { a: 0.16, ..pal::GOLD });
            g.cartoon_panel(200.0, 96.0, 880.0, 528.0, pal::INK, pal::PURPLE);
            g.panel_r(206.0, 102.0, 868.0, 56.0, 10.0, pal::PURPLE);
            g.text_c_outlined("ХОЗЯИН МИРА", W / 2.0, 114.0, 32.0, pal::WHITE, pal::INK);
            let top3: Vec<_> = s.leaderboard().into_iter().take(3).collect();
            let spots = [(640.0, 288.0, 54.0, 1), (450.0, 312.0, 36.0, 2), (830.0, 322.0, 26.0, 3)];
            for (idx, row) in top3.iter().enumerate() {
                let (px, py, ph, place) = spots[idx];
                let tex = if row.is_player { self.sprites.hero_mood(true, false, false) } else { self.sprites.rival(&row.look) };
                g.character(tex, px, py, 94.0);
                g.panel(px - 66.0, py, 132.0, ph, if row.is_player { pal::GOLD } else { pal::BLUE_DARK });
                g.text_c(&format!("#{place} {}", row.name.split_whitespace().next().unwrap_or(&row.name)), px, py + 8.0, 14.0, if row.is_player { pal::INK } else { pal::CREAM });
            }
            let st = &s.stats;
            let rows = s.leaderboard();
            let place = if s.rivals.is_empty() {
                "Соперников не было. Место только ваше.".to_string()
            } else {
                let n = rows.iter().position(|r| r.is_player).map(|i| i + 1).unwrap_or(1);
                format!("Ваше место: {n} из {}.", rows.len())
            };
            let lines = [
                format!("Три страны удержаны 12 месяцев · месяц {} (год {})", s.t, s.t / 12 + 1),
                format!("Чистая стоимость {} · пик {}", money(s.net_worth()), money_short(st.peak_nw)),
                format!("Выход из бегов: месяц {} · событий: {} · вынужденных продаж: {}", st.escaped_t.unwrap_or(0), st.events_seen, st.forced_sales),
                place,
            ];
            for (k, l) in lines.iter().enumerate() { g.text_c(l, W / 2.0, 384.0 + k as f32 * 28.0, 18.0, pal::CREAM); }
            g.text_c(&format!("Всего побед: {} · Рекорд победы: мес. {}", self.settings.wins_count.max(1), self.settings.best_win_t.unwrap_or(s.t)), W / 2.0, 502.0, 15.0, pal::GOLD);
            if g.cartoon_button("Продолжить песочницу", None, 280.0, 536.0, 320.0, 54.0, true, pal::PAPER, pal::gain_c(cb), pal::INK) { self.won_modal = false; }
            if g.cartoon_button("Новый забег", None, 680.0, 536.0, 320.0, 54.0, true, pal::PAPER, pal::BLUE, pal::INK) { self.won_modal = false; storage::remove(save::SAVE_KEY); self.s = None; self.screen = Screen::Profession; }
            return;
        }

        if let Some(pe) = s.pending.clone() {
            let Some(ev) = self.d.event(&pe.id).cloned() else { let _ = self.act(Action::ResolveEvent { accept: false }); return };
            dim(g);
            let (head, tag) = match ev.kind {
                EventKind::Crisis => (pal::loss_c(cb), "КРИЗИС"),
                EventKind::Lucky => (pal::gain_c(cb), "УДАЧА"),
                EventKind::Life => (pal::BLUE, "ЖИЗНЬ"),
            };
            g.cartoon_panel(220.0, 108.0, 840.0, 504.0, pal::INK, head);
            g.panel_r(226.0, 114.0, 828.0, 56.0, 10.0, head);
            g.text_outlined(&ev.title.to_uppercase(), 248.0, 126.0, 26.0, pal::WHITE, pal::INK);
            g.text_r(tag, 1032.0, 130.0, 18.0, pal::WHITE);

            let ev_hero = match ev.kind {
                EventKind::Crisis => self.sprites.hero_worried.as_ref(),
                EventKind::Lucky => self.sprites.hero_rich.as_ref(),
                EventKind::Life => self.sprites.hero_happy.as_ref(),
            }.or(self.sprites.hero_front.as_ref());
            g.character(ev_hero, 304.0, 398.0, 176.0);

            let mut y = 188.0;
            for l in wrap(g, &ev.text, 20.0, 640.0) { g.text(&l, 386.0, y, 20.0, pal::CREAM); y += 28.0; }
            y += 8.0;
            for l in &pe.lines { g.chip(l, 386.0, y, 18.0, line_color(l, cb)); y += 34.0; }
            if pe.needs_choice {
                g.text("Решите сами — от выбора зависит результат.", 386.0, y + 4.0, 16.0, pal::MUTED);
                y += 28.0;
            }
            if let Some(a) = &ev.advice {
                if !s.ev.advice_seen.iter().any(|id| id == &ev.id) {
                    let box_y = (y + 6.0).min(452.0);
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
                        g.chip(&msg, rx, 476.0, 12.0, pal::CONCRETE);
                        rx += g.text_w(&msg, 12.0) + 20.0;
                        if rx > 880.0 { break; }
                    }
                }
            }

            let ready = now - self.modal_t > 0.6;
            if pe.needs_choice {
                let ch = ev.choice.clone().unwrap();
                if g.cartoon_button(&ch.accept_label, None, 300.0, 532.0, 320.0, 56.0, ready, pal::PAPER, pal::gain_c(cb), pal::INK) {
                    let opens = ch.accept.iter().any(|e| matches!(e, rdg_core::data::Effect::OpenMarket));
                    if self.act(Action::ResolveEvent { accept: true }) && opens {
                        let tier = self.s.as_ref().unwrap().market.first().filter(|l| l.special).map(|l| l.tier);
                        self.open_market(tier);
                        self.select_listing(Some(0));
                    }
                    if let Some(st) = self.s.as_mut() { st.mark_advice_seen(&pe.id); }
                    self.persist();
                }
                if g.button(&ch.decline_label, 660.0, 532.0, 320.0, 56.0, ready, pal::MUTED) {
                    self.act(Action::ResolveEvent { accept: false });
                    if let Some(st) = self.s.as_mut() { st.mark_advice_seen(&pe.id); }
                    self.persist();
                }
            } else if g.cartoon_button("ПОНЯТНО", None, 490.0, 532.0, 300.0, 56.0, ready, pal::PAPER, pal::BLUE, pal::INK) {
                self.audio.play(Sfx::UiClick, 0.7);
                let st = self.s.as_mut().unwrap();
                st.mark_advice_seen(&pe.id);
                st.pending = None;
                self.persist();
            }
            return;
        }

        if let Some((name, what)) = self.snatch.clone() {
            dim(g);
            g.cartoon_panel(250.0, 180.0, 780.0, 340.0, pal::INK, pal::BRICK);
            g.panel_r(256.0, 186.0, 768.0, 52.0, 10.0, pal::BRICK);
            g.text_c_outlined("ЛОТ УЖЕ ЗАБРАЛИ", W / 2.0, 198.0, 26.0, pal::WHITE, pal::INK);
            let msg = format!("{name} купил(а) «{what}», пока вы на него смотрели. Этого объявления больше нет.");
            for (k, l) in wrap(g, &msg, 20.0, 680.0).iter().enumerate() {
                g.text(l, 280.0, 270.0 + k as f32 * 28.0, 20.0, pal::CREAM);
            }
            g.text("Время на паузе. Пробел запустит его снова.", 280.0, 390.0, 16.0, pal::MUTED);
            if g.cartoon_button("Понятно", None, 490.0, 430.0, 300.0, 56.0, true, pal::PAPER, pal::BRICK, pal::INK) {
                self.snatch = None;
                self.audio.play(Sfx::UiClick, 0.7);
            }
            return;
        }

        if let Some(id) = self.sell_confirm {
            if let Some(a) = s.asset(id) {
                let q = s.quote_sell(&self.d, a);
                dim(g);
                g.cartoon_panel(340.0, 210.0, 600.0, 310.0, pal::INK, pal::GOLD);
                g.text(&format!("Продать «{}»?", self.d.asset_def(&a.kind).map(|d| d.name.clone()).unwrap_or_default()), 364.0, 228.0, 22.0, pal::CREAM);
                let rows = [("Рыночная стоимость", q.value), ("Сбор 3%", -q.fee), ("Остаток кредита", -q.loan), ("Налог на прирост", -q.gain_tax)];
                for (k, (n, v)) in rows.iter().enumerate() { g.text(n, 364.0, 270.0 + k as f32 * 30.0, 18.0, pal::CONCRETE); g.text_r(&money(*v), 916.0, 270.0 + k as f32 * 30.0, 18.0, pal::signed_c(*v, cb)); }
                g.text("На руки", 364.0, 396.0, 20.0, pal::CREAM); g.text_r(&money(q.proceeds), 916.0, 396.0, 20.0, pal::signed_c(q.proceeds, cb));
                if g.button("Продать", 364.0, 448.0, 260.0, 48.0, true, pal::BRICK) { self.act(Action::Sell { asset_id: id }); self.sell_confirm = None; }
                if g.button("Отмена", 656.0, 448.0, 260.0, 48.0, true, pal::MUTED) { self.sell_confirm = None; }
            } else { self.sell_confirm = None; }
            return;
        }
        if let Some(id) = self.repay_modal {
            if let Some(a) = s.asset(id) {
                let max_pay = a.loan.min(s.p.cash);
                dim(g);
                g.cartoon_panel(360.0, 220.0, 560.0, 260.0, pal::INK, pal::BLUE);
                let nm = self.d.asset_def(&a.kind).map(|d| d.name.clone()).unwrap_or_default();
                g.text(&format!("Погасить кредит: {nm}"), 384.0, 238.0, 21.0, pal::CREAM);
                g.text(&format!("Долг {} · Кэш {}", money(a.loan), money(s.p.cash)), 384.0, 274.0, 18.0, pal::CONCRETE);
                for (k, (frac, lbl)) in [(0.25, "25%"), (0.50, "50%"), (1.0, "Всё")].iter().enumerate() {
                    let amt = max_pay * frac;
                    let bx = 384.0 + k as f32 * 172.0;
                    if g.button(&format!("{lbl} ({})", money_short(amt)), bx, 326.0, 160.0, 48.0, amt >= 1.0, pal::BLUE) {
                        self.act(Action::Repay { asset_id: id, amount: amt });
                        self.repay_modal = None;
                    }
                }
                if g.button("Отмена", 510.0, 404.0, 260.0, 46.0, true, pal::MUTED) { self.repay_modal = None; }
            } else { self.repay_modal = None; }
            return;
        }
        if let Some(id) = self.refi_confirm {
            if let Some(a) = s.asset(id) {
                let amt = s.refi_amount(&self.d, a);
                if amt < 1.0 { self.refi_confirm = None; } else {
                    let new_rate = s.loan_rate(&self.d, a.tier);
                    let net = amt * 0.98;
                    let old_i = a.loan * a.rate / 12.0;
                    let new_i = (a.loan + amt) * new_rate / 12.0;
                    dim(g);
                    g.cartoon_panel(340.0, 210.0, 600.0, 300.0, pal::INK, pal::GOLD);
                    g.text("Рефинансирование (cash-out)", 364.0, 228.0, 22.0, pal::GOLD);
                    let rows = [
                        ("Увеличение кредита", money(amt), pal::CREAM),
                        ("Комиссия 2%", signed(-(amt * 0.02)), pal::loss_c(cb)),
                        ("На руки (кэш)", signed(net), pal::gain_c(cb)),
                        ("Ставка / % в месяц", format!("{} ({}/мес вместо {})", pct(new_rate), money_short(new_i), money_short(old_i)), pal::CONCRETE),
                    ];
                    for (k, (n, v, c)) in rows.iter().enumerate() {
                        g.text(n, 364.0, 272.0 + k as f32 * 32.0, 18.0, pal::CONCRETE);
                        g.text_r(v, 916.0, 272.0 + k as f32 * 32.0, 18.0, *c);
                    }
                    if g.button("Подтвердить", 364.0, 434.0, 260.0, 48.0, true, pal::GOLD) {
                        self.act(Action::Refinance { asset_id: id });
                        self.refi_confirm = None;
                    }
                    if g.button("Отмена", 656.0, 434.0, 260.0, 48.0, true, pal::MUTED) { self.refi_confirm = None; }
                }
            } else { self.refi_confirm = None; }
            return;
        }
        if self.inspect_asset.is_some() {
            self.draw_asset_inspector(g);
            return;
        }
        if self.inspect_rival.is_some() {
            self.draw_rival_dossier(g);
        }
    }

    fn draw_rival_dossier(&mut self, g: &Gfx) {
        let Some(ri) = self.inspect_rival else { return };
        let s = self.s.clone().unwrap();
        let Some(r) = s.rivals.get(ri).cloned() else { self.inspect_rival = None; return };
        let cb = g.colorblind;
        let ready = get_time() - self.inspect_rival_at > 0.12;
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

        g.rect(0.0, 0.0, W, H, Color { a: 0.62, ..pal::BG });
        g.cartoon_panel(210.0, 96.0, 860.0, 528.0, pal::NAVY_DEEP, border);
        g.panel_r(216.0, 102.0, 848.0, 52.0, 10.0, if rank == 1 { pal::GOLD_DARK } else { pal::BLUE_DARK });
        g.text_outlined(&format!("#{rank} {}", r.name), 232.0, 114.0, 23.0, pal::WHITE, pal::INK);
        if s.rivals.len() > 1 {
            if g.button("<", 660.0, 110.0, 30.0, 34.0, ready, pal::BLUE) {
                self.open_rival_dossier((ri + s.rivals.len() - 1) % s.rivals.len());
                return;
            }
            if g.button(">", 694.0, 110.0, 30.0, 34.0, ready, pal::BLUE) {
                self.open_rival_dossier((ri + 1) % s.rivals.len());
                return;
            }
        }
        g.text(&rdg_core::rivals::personality_name(&r.personality), 736.0, 118.0, 16.0, pal::GOLD);
        if g.button("X", 1024.0, 110.0, 34.0, 34.0, ready, pal::BRICK) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.inspect_rival = None;
            return;
        }

        // Левый профиль соперника
        g.cartoon_panel(232.0, 168.0, 270.0, 372.0, pal::PAPER_WARM, border);
        g.character(self.sprites.rival(&r.look), 367.0, 302.0, 126.0);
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
            let y = 320.0 + k as f32 * 26.0;
            g.text(lbl, 246.0, y, 14.0, pal::PANEL);
            g.text_r(val, 488.0, y, 14.0, *col);
        }
        let diff = r.net_worth() - s.net_worth();
        let d_lbl = if diff > 100.0 {
            format!("Выше вас на {}", money_short(diff))
        } else if diff < -100.0 {
            format!("Ниже вас на {}", money_short(-diff))
        } else {
            "Почти вровень с вами".into()
        };
        g.chip_pill(&d_lbl, 248.0, 488.0, 13.0, if diff > 100.0 { pal::loss_c(cb) } else { pal::gain_c(cb) }, pal::WHITE);

        // Правый блок: портфель (топ-6 зданий) и реплика
        g.cartoon_panel(518.0, 168.0, 528.0, 372.0, pal::NAVY_HUD, pal::BLUE_DARK);
        g.text(&format!("Портфель: {} акт. · открыт T{}", r.assets.len(), r.max_tier), 536.0, 180.0, 17.0, pal::GOLD);
        if let Some(sp) = &r.speech {
            if !sp.text.is_empty() {
                g.text(&format!("«{}»", sp.text.chars().take(54).collect::<String>()), 536.0, 206.0, 13.0, pal::CONCRETE);
            }
        }
        let mut sorted = r.assets.clone();
        sorted.sort_by(|a, b| b.tier.cmp(&a.tier).then(b.level.cmp(&a.level)).then(b.value.total_cmp(&a.value)));
        if sorted.is_empty() {
            g.text("Пока не купил(а) ни одного актива", 536.0, 260.0, 17.0, pal::MUTED);
        } else {
            for (k, a) in sorted.iter().take(6).enumerate() {
                let cx = 534.0 + (k % 3) as f32 * 168.0;
                let cy = 236.0 + (k / 3) as f32 * 144.0;
                g.cartoon_panel(cx, cy, 160.0, 134.0, pal::PAPER, pal::tier(a.tier));
                let (tex, tint) = self.building_look(&a.kind, a.tier);
                if let Some(tex) = tex {
                    g.draw_sprite_bottom_tint(tex, cx + 80.0, cy + 64.0, 52.0, 0.15, tint);
                }
                g.chip(&format!("T{} Ур.{}", a.tier, a.level), cx + 8.0, cy + 8.0, 10.0, if a.level >= 5 { pal::GOLD } else { pal::CREAM });
                let nm: String = self.asset_label(&a.kind).chars().take(15).collect();
                g.text_c(&nm, cx + 80.0, cy + 72.0, 12.5, pal::INK);
                g.text_c(&format!("{} · {}/м", money_short(a.value), signed(a.last_cf)), cx + 80.0, cy + 96.0, 11.5, pal::signed_c(a.last_cf, cb));
            }
        }

        if g.button("К общему рейтингу (R)", 232.0, 556.0, 260.0, 46.0, ready, pal::BLUE) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.inspect_rival = None;
            self.show_board = true;
        }
        if g.button("Закрыть", 860.0, 556.0, 186.0, 46.0, ready, pal::MUTED) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.inspect_rival = None;
        }
    }

    fn draw_asset_inspector(&mut self, g: &Gfx) {
        let Some(id) = self.inspect_asset else { return };
        let s = self.s.clone().unwrap();
        let Some(a) = s.asset(id).cloned() else { self.inspect_asset = None; return };
        let cb = g.colorblind;
        let now = get_time();
        let ready = now - self.inspect_opened_at > 0.06;
        let max_lvl = self.d.max_upgrade_level();
        let Some(def) = self.d.asset_def(&a.kind).cloned() else { return };
        let stage = self.d.upgrade_stage(a.level);

        g.rect(0.0, 0.0, W, H, Color { a: 0.62, ..pal::BG });
        g.cartoon_panel(250.0, 100.0, 780.0, 520.0, pal::NAVY_DEEP, if a.level >= max_lvl { pal::GOLD } else { pal::BLUE });
        g.panel_r(256.0, 106.0, 768.0, 54.0, 10.0, if a.level >= max_lvl { pal::GOLD_DARK } else { pal::BLUE_DARK });
        let mut tx = 276.0;
        if a.level >= max_lvl {
            if let Some(crown) = &self.sprites.badge_flagship {
                g.texture(crown, 272.0, 117.0, 32.0, 32.0);
                tx = 310.0;
            }
        }
        g.text_outlined(&format!("T{} · {}", a.tier, def.name.chars().take(18).collect::<String>()), tx, 118.0, 22.0, pal::WHITE, pal::INK);
        if s.assets.len() > 1 {
            if g.button("<", 618.0, 114.0, 30.0, 34.0, ready, pal::BLUE) {
                self.cycle_inspected_asset(-1);
                return;
            }
            if g.button(">", 652.0, 114.0, 30.0, 34.0, ready, pal::BLUE) {
                self.cycle_inspected_asset(1);
                return;
            }
        }
        g.text(&format!("Ур. {}/{} · {}", a.level, max_lvl, stage.name), 692.0, 122.0, 15.0, pal::GOLD);
        for k in 0..max_lvl as usize {
            draw_star_pip(g, 894.0 + k as f32 * 15.0, 132.0, 5.5, if k < a.level as usize { pal::GOLD } else { Color { a: 0.25, ..pal::CREAM } });
        }
        if g.button("X", 982.0, 114.0, 34.0, 34.0, ready, pal::BRICK) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.inspect_asset = None;
            return;
        }

        // Левый блок — витрина объекта
        g.cartoon_panel(274.0, 172.0, 224.0, 256.0, pal::PAPER_WARM, if a.level >= max_lvl { pal::GOLD } else { pal::BLUE });
        if a.level >= max_lvl {
            g.panel_r(304.0, 286.0, 164.0, 28.0, 14.0, Color { a: 0.45, ..pal::GOLD });
        }
        let (tex, tint) = self.building_look(&a.kind, a.tier);
        if let Some(tex) = tex {
            g.draw_sprite_bottom_tint(tex, 386.0, 304.0, 132.0, 0.28, tint);
        }
        g.text(&format!("Качество: {:.0}%", a.quality * 100.0), 290.0, 326.0, 15.0, pal::INK);
        g.text(&format!("Владение: {} мес.", s.t.saturating_sub(a.bought_t)), 290.0, 350.0, 15.0, pal::PANEL);
        g.text(
            &if a.loan > 0.0 { format!("Долг: {} ({})", money_short(a.loan), pct(a.rate)) } else { "Без кредита".into() },
            290.0, 374.0, 14.0, if a.loan > 0.0 { pal::LOSS_DARK } else { pal::gain_c(cb) },
        );
        g.text(&format!("Нал. база: {}", money_short(a.basis)), 290.0, 398.0, 14.0, pal::PANEL);

        // Правый блок — сравнение «Было » Станет» или сводка Флагмана
        g.cartoon_panel(512.0, 172.0, 496.0, 256.0, Color { a: 0.96, ..pal::PANEL }, pal::GOLD_DARK);
        match s.quote_upgrade(&self.d, id) {
            Ok(q) => {
                let next_st = self.d.upgrade_stage(q.to_level);
                g.text(&format!("Улучшение: Ур.{} » Ур.{} ({})", q.from_level, q.to_level, next_st.name), 530.0, 184.0, 18.0, pal::GOLD);
                let mut y = 216.0;
                let mut row = |lbl: &str, v: String, col: Color| {
                    g.line(530.0, y + 22.0, 990.0, y + 22.0, 1.0, Color { a: 0.14, ..pal::WHITE });
                    g.text(lbl, 530.0, y, 16.0, pal::CONCRETE);
                    g.text_r(&v, 990.0, y, 16.0, col);
                    y += 28.0;
                };
                row("NOI / мес", format!("{} » {}", money_short(q.noi_before), money_short(q.noi_after)), pal::gain_glow_c(cb));
                row("Чистый поток", format!("{} » {}/мес", signed(q.cf_before), signed(q.cf_after)), pal::signed_c(q.cf_after, cb));
                row("Оценка актива", format!("{} » {}", money_short(q.value_before), money_short(q.value_after)), pal::GOLD);
                row("Риск простоя", format!("{:.1}% » {:.1}%", q.vacancy_before * 100.0, q.vacancy_after * 100.0), pal::CREAM);
                row("Удар кризиса", format!("{:.0}% » {:.0}%", q.crisis_sens_before * 100.0, q.crisis_sens_after * 100.0), pal::CREAM);
                let pb = if q.payback_months.is_finite() { format!("~{:.0} мес.", q.payback_months) } else { "—".into() };
                row("Окупаемость", pb, pal::CONCRETE);
                if q.refi_after >= 1.0 {
                    g.chip(&format!("BRRRR: после апгрейда рефин. +{}", money_short(q.refi_after * 0.98)), 530.0, 392.0, 14.0, pal::GOLD);
                }
            }
            Err(_) => {
                g.text("МАКСИМАЛЬНЫЙ УРОВЕНЬ — ФЛАГМАН", 530.0, 186.0, 18.0, pal::GOLD);
                let noi_now = s.noi_calc(&self.d, &a);
                let vac_now = def.vacancy * self.d.upgrade_vac_mult(a.level);
                let sens_now = def.crisis_sens * self.d.upgrade_crisis_mult(a.level);
                let mut y = 224.0;
                let mut row = |lbl: &str, v: String, col: Color| {
                    g.text(lbl, 530.0, y, 17.0, pal::CONCRETE);
                    g.text_r(&v, 990.0, y, 17.0, col);
                    y += 32.0;
                };
                row("Текущий NOI / мес", money_short(noi_now), pal::gain_glow_c(cb));
                row("Чистый поток", format!("{}/мес", signed(a.last_cf)), pal::signed_c(a.last_cf, cb));
                row("Оценка актива", money(a.value), pal::GOLD);
                row("Риск простоя", format!("{:.1}% (минимум)", vac_now * 100.0), pal::CREAM);
                row("Щит от кризиса", format!("{:.0}% удара", sens_now * 100.0), pal::gain_glow_c(cb));
            }
        }

        // Главная кнопка улучшения (работает только за кэш -> подталкивает к BRRRR через рефин.)
        let can_up = s.can_upgrade(&self.d, id);
        let up_label = match &can_up {
            Ok(q) => format!("УЛУЧШИТЬ ДО УР.{} за {}", q.to_level, money(q.cost)),
            Err(ActionError::MaxLevel) => "МАКСИМАЛЬНЫЙ УРОВЕНЬ (ФЛАГМАН)".into(),
            Err(e) => e.text(),
        };
        if g.cartoon_button(&up_label, self.sprites.ic_coin.as_ref(), 274.0, 442.0, 734.0, 56.0, ready && can_up.is_ok(), pal::PAPER, pal::gain_c(cb), pal::INK) {
            self.act(Action::Upgrade { asset_id: id });
        }

        let locked = s.t < a.locked_until;
        let refi_amt = s.refi_amount(&self.d, &a);
        if g.button("Погасить", 274.0, 516.0, 172.0, 46.0, ready && a.loan > 0.0 && s.p.cash > 1.0, pal::BLUE) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.inspect_asset = None;
            self.repay_modal = Some(id);
        }
        let refi_lbl = if refi_amt >= 1.0 { format!("Рефин. (+{})", money_short(refi_amt * 0.98)) } else { "Рефин.".into() };
        if g.button(&refi_lbl, 462.0, 516.0, 196.0, 46.0, ready && refi_amt >= 1.0, pal::GOLD) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.inspect_asset = None;
            self.refi_confirm = Some(id);
        }
        if g.button(if locked { "Блок" } else { "Продать" }, 674.0, 516.0, 166.0, 46.0, ready && !locked, pal::BRICK) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.inspect_asset = None;
            self.sell_confirm = Some(id);
        }
        if g.button("Закрыть", 856.0, 516.0, 152.0, 46.0, ready, pal::MUTED) {
            self.audio.play(Sfx::UiClick, 0.6);
            self.inspect_asset = None;
        }
    }
}
