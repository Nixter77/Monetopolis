//! Приложение: машина экранов (GDD §4.1), игровой цикл с фиксированным тиком, реакции на Notice.
use super::audio::{Audio, Sfx};
use super::fx::{Flash, Fx};
use super::sprites::Sprites;
use super::{pal, storage, truncate_str, Gfx, H, W};
use macroquad::prelude::*;

#[path = "board.rs"]
mod board;
#[path = "input.rs"]
mod input;
#[path = "modals.rs"]
mod modals;
#[path = "screens.rs"]
mod screens;

use rdg_core::data::{Effect, EventKind};
use rdg_core::economy::{Action, Notice};
use rdg_core::format::{money, money_short, pct, signed};
use rdg_core::model::Listing;
use rdg_core::{save, GameData, State};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Title,
    Profession,
    Main,
    Market,
    Portfolio,
    Events,
    Menu,
}

fn default_fx_quality() -> u8 {
    1
}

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
    #[serde(default = "default_fx_quality")]
    pub fx_quality: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            muted: false,
            master: 0.7,
            sfx_vol: 1.0,
            colorblind: false,
            shake: true,
            tutorial_done: false,
            board_hint_done: false,
            rivals_count: 4,
            best_escape_t: None,
            best_win_t: None,
            best_nw: 0.0,
            wins_count: 0,
            fx_quality: 1,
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
    bar_prog_shown: f32,
    sub_anim_t: f64,
    overlay_t: f64,
    market_tier: u8,
    market_sel: Option<usize>,
    /// Объявление в момент выбора, не то, что позже лежит по тому же индексу.
    watched: Option<Listing>,
    /// Кто и что забрал с витрины, пока игрок смотрел это объявление.
    snatch: Option<(String, String)>,
    market_traps: bool,
    market_sort: u8,
    market_affordable_only: bool,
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
    rival_sel_asset: Option<u32>,
    rival_page: usize,
    rival_loan: bool,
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

pub(super) fn wrap(g: &Gfx, text: &str, size: f32, maxw: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for w in text.split_whitespace() {
        let prev_len = cur.len();
        if prev_len > 0 {
            cur.push(' ');
        }
        cur.push_str(w);
        if prev_len > 0 && g.text_w(&cur, size) > maxw {
            cur.truncate(prev_len);
            lines.push(std::mem::take(&mut cur));
            cur.push_str(w);
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

pub(super) fn line_color(l: &str, cb: bool) -> Color {
    if l.contains('−') {
        pal::loss_glow_c(cb)
    } else if l.contains('+') {
        pal::gain_glow_c(cb)
    } else {
        pal::CREAM
    }
}

pub(super) fn hr(x: f32, y: f32, w: f32, h: f32) -> input::HitRect {
    input::HitRect { x, y, w, h }
}

pub(super) fn hit_at(p: Vec2, r: input::HitRect, pad: f32) -> bool {
    input::hit_padded(r.x, r.y, r.w, r.h, p.x, p.y, pad)
}

pub(super) fn speed_rect(i: usize) -> input::HitRect {
    hr(236.0 + i as f32 * 52.0, 83.0, 48.0, 22.0)
}
pub(super) fn skip_rect() -> input::HitRect {
    hr(444.0, 83.0, 124.0, 22.0)
}
pub(super) fn menu_rect() -> input::HitRect {
    hr(574.0, 83.0, 74.0, 22.0)
}
pub(super) fn pause_rect() -> input::HitRect {
    hr(1192.0, 10.0, 74.0, 62.0)
}
pub(super) fn back_rect() -> input::HitRect {
    hr(16.0, 9.0, 120.0, 40.0)
}
pub(super) fn buy_rect() -> input::HitRect {
    hr(844.0, 636.0, 396.0, 56.0)
}
pub(super) fn bottom_rects() -> [input::HitRect; 3] {
    [
        hr(36.0, 632.0, 290.0, 72.0),
        hr(348.0, 632.0, 290.0, 72.0),
        hr(660.0, 632.0, 290.0, 72.0),
    ]
}

pub(super) fn listing_yield(d: &GameData, l: &Listing) -> f64 {
    d.tier(l.tier).noi_rate * l.quality * l.market_value / l.ask
}

pub(super) fn listing_noi(d: &GameData, l: &Listing) -> f64 {
    d.tier(l.tier).noi_rate * l.quality * l.market_value
}

fn market_fingerprint(tier: u8, sort: u8, affordable_only: bool, loan_key: u8, s: &State) -> u64 {
    let mut h = ((u64::from(tier) << 17)
        | (u64::from(sort) << 10)
        | (u64::from(affordable_only) << 9)
        | u64::from(loan_key))
        ^ (u64::from(s.market_scouts).wrapping_mul(0x9e37_79b9));
    if affordable_only {
        h = h
            .wrapping_mul(0x100000001b3)
            .wrapping_add(
                (s.p.cash.round() as u64)
                    ^ (s.total_asset_value().round() as u64)
                    ^ ((s.assets.len() as u64) << 32),
            );
    }
    for l in &s.market {
        h = h
            .wrapping_mul(0x100000001b3)
            .wrapping_add(l.ask.to_bits() ^ (u64::from(l.tier) << 40) ^ l.quality.to_bits());
        for b in l.kind.bytes() {
            h = h.wrapping_mul(0x100000001b3).wrapping_add(u64::from(b));
        }
    }
    h
}

/// (высота карточки, шаг ряда). 6 лотов — 2 ряда, больше — 3.
fn market_card_pitch(n: usize) -> (f32, f32) {
    if n > 6 { (112.0, 118.0) } else { (168.0, 176.0) }
}

fn market_max_scroll(n: usize) -> f32 {
    let shown = n.min(9);
    if shown == 0 {
        return 0.0;
    }
    let (_, row_step) = market_card_pitch(n);
    let rows = ((shown - 1) / 3) + 1;
    (input::market_card_y(rows, row_step, 0.0) - 514.0).max(0.0)
}

pub(super) struct CardSlot {
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy)]
pub(super) enum OppAction {
    PayCard,
    SpecialDeal { listing: usize, tier: u8 },
    DistressedRival { rival_index: usize, asset_id: u32 },
    UpgradeBest { asset_id: u32 },
    RefinanceBest { asset_id: u32 },
    RepriceBest { asset_id: u32 },
}

pub(super) enum UiCmd {
    Act(Action),
    FocusListing(usize),
    TradeInListing { sell_id: u32, listing: usize, loan_frac: f64 },
    SelectRivalAsset(u32),
    RivalPage(usize),
    ToggleRivalLoan,
    BuyRivalAsset { rival_id: u32, asset_id: u32 },
    OpenMarket { tier: Option<u8>, sel: Option<usize>, traps: bool },
    SetScreen(Screen),
    LeaveToMain,
    SetPortTab(u8),
    SetPortFilter(u8),
    SetPortSort(u8),
    SetPortScroll(usize),
    SetEventsFilter(u8),
    SetEventsScroll(usize),
    SetMarketTier(u8),
    SetMarketTraps(bool),
    SetMarketSort(u8),
    ToggleMarketAffordable,
    SetLoanFrac(f64),
    BuyListing(usize),
    InspectAsset(u32),
    CloseInspectAsset,
    CycleInspectAsset(isize),
    OpenRivalDossier(usize),
    CloseRivalDossier,
    OpenSell(u32),
    CloseSell,
    OpenRepay(u32),
    CloseRepay,
    OpenRefi(u32),
    CloseRefi,
    ToggleBoard(bool),
    DismissBoardHint,
    DismissTutorial,
    TogglePause,
    SetSpeed(usize),
    ToggleFastSkip,
    SetBoardPage(usize),
    TriggerOpp(OppAction),
    ResolvePending { accept: bool, opens_market: bool, id: String },
    DismissPending { id: String },
    DismissSnatch,
    DismissEscape,
    CloseWon { new_game: bool },
    BankruptAction { new_game: bool },
    ClearUnread,
    PlayClick(f32),
}

pub(super) fn month_short_ru(t: u32) -> &'static str {
    const M: [&str; 12] = ["Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек"];
    M[(t % 12) as usize]
}

fn input_reaction(g: &Gfx) -> bool {
    if g.clicked {
        return true;
    }
    const KEYS: [KeyCode; 21] = [
        KeyCode::N, KeyCode::Escape, KeyCode::Space, KeyCode::F, KeyCode::G, KeyCode::Tab,
        KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4,
        KeyCode::M, KeyCode::P, KeyCode::B, KeyCode::E, KeyCode::L, KeyCode::R, KeyCode::T, KeyCode::U,
        KeyCode::Enter, KeyCode::Left, KeyCode::Right,
    ];
    KEYS.iter().any(|k| is_key_pressed(*k))
}

pub(super) fn draw_star_pip(g: &Gfx, cx: f32, cy: f32, r: f32, col: Color) {
    g.tri(vec2(cx, cy - r), vec2(cx + r * 0.42, cy), vec2(cx - r * 0.42, cy), col);
    g.tri(vec2(cx, cy + r), vec2(cx - r * 0.42, cy), vec2(cx + r * 0.42, cy), col);
    g.tri(vec2(cx - r, cy), vec2(cx, cy - r * 0.42), vec2(cx, cy + r * 0.42), col);
    g.tri(vec2(cx + r, cy), vec2(cx, cy + r * 0.42), vec2(cx, cy - r * 0.42), col);
}

pub(super) fn draw_sun_rays(g: &Gfx, cx: f32, cy: f32, radius: f32, now: f64, col: Color) {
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
        fx.quality = settings.fx_quality;
        let mut a = App {
            d,
            s,
            screen: Screen::Title,
            prev_screen: Screen::Title,
            settings,
            speed: 0,
            paused: false,
            fast_skip: false,
            acc: 0.0,
            audio,
            fx,
            fl: [Flash::new(0.0), Flash::new(0.0), Flash::new(0.0), Flash::new(0.0)],
            board_page: 0,
            bar_prog_shown: 0.0,
            sub_anim_t: 0.0,
            overlay_t: 0.0,
            market_tier: 1,
            market_sel: None,
            watched: None,
            snatch: None,
            market_traps: false,
            market_sort: 0,
            market_affordable_only: false,
            market_scroll: 0.0,
            market_key_cached: None,
            market_idxs: Vec::new(),
            last_card_click: None,
            market_buy_anim: None,
            realtor_line: "Выбирайте активы с зелёной доходностью!".into(),
            loan_frac: 1.0,
            port_tab: 0,
            port_scroll: 0,
            port_tier_filter: 0,
            port_sort: 0,
            inspect_asset: None,
            inspect_opened_at: 0.0,
            inspect_rival: None,
            inspect_rival_at: 0.0,
            rival_sel_asset: None,
            rival_page: 0,
            rival_loan: true,
            city_t: 0.0,
            sell_confirm: None,
            repay_modal: None,
            refi_confirm: None,
            events_filter: 0,
            events_scroll: 0,
            confirm_new: false,
            toast: None,
            banner: None,
            modal_t: 0.0,
            escape_modal: None,
            won_modal: false,
            appear: vec![],
            agg: (0.0, 0),
            unread: 0,
            save_ok: true,
            save_dirty: false,
            settings_dirty: false,
            save_hold: 0,
            started: false,
            show_board: false,
            sprites,
        };
        a.sync_flashes(true);
        a
    }

    pub(super) fn save_settings(&mut self) {
        self.audio.muted = self.settings.muted;
        self.audio.master = self.settings.master.clamp(0.0, 1.0);
        self.audio.sfx_vol = self.settings.sfx_vol.clamp(0.0, 1.0);
        self.fx.shake_enabled = self.settings.shake;
        self.fx.quality = self.settings.fx_quality;
        self.settings_dirty = true;
        if let Ok(json) = serde_json::to_string(&self.settings) {
            storage::stash(save::SETTINGS_KEY, &json);
        }
    }

    pub(super) fn sync_flashes(&mut self, snap: bool) {
        let Some(s) = &self.s else { return };
        let vals = [s.p.cash - s.p.card, s.last.passive, s.last.expenses.max(s.lv()), s.net_worth()];
        let th = [0.0005, 0.005, 0.005, 0.0025];
        for i in 0..4 {
            if snap {
                self.fl[i] = Flash::new(vals[i]);
            } else {
                self.fl[i].set(vals[i], th[i]);
            }
        }
    }

    pub(super) fn persist(&mut self) {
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

    pub(super) fn toast(&mut self, t: impl Into<String>, good: bool) {
        self.toast = Some((t.into(), get_time(), good));
    }

    pub(super) fn act(&mut self, a: Action) -> bool {
        let Some(s) = &mut self.s else { return false };
        match s.apply(&self.d, a) {
            Ok(n) => {
                self.handle(n);
                self.persist();
                self.sync_flashes(false);
                true
            }
            Err(e) => {
                self.toast(e.text(), false);
                self.audio.play(Sfx::Loss, 0.4);
                false
            }
        }
    }

    pub(super) fn exec_cmds(&mut self, cmds: Vec<UiCmd>) {
        for cmd in cmds {
            self.exec_cmd(cmd);
        }
    }

    pub(super) fn exec_cmd(&mut self, cmd: UiCmd) {
        match cmd {
            UiCmd::Act(a) => { let _ = self.act(a); }
            UiCmd::FocusListing(i) => self.focus_listing(i),
            UiCmd::TradeInListing { sell_id, listing, loan_frac } => {
                if self.act(Action::TradeInBuy { sell_id, listing, loan_frac }) {
                    self.select_listing(None);
                }
            }
            UiCmd::SelectRivalAsset(id) => { self.rival_sel_asset = Some(id); }
            UiCmd::RivalPage(page) => {
                self.rival_page = page;
                self.rival_sel_asset = None;
            }
            UiCmd::ToggleRivalLoan => { self.rival_loan = !self.rival_loan; }
            UiCmd::BuyRivalAsset { rival_id, asset_id } => {
                let frac = if self.rival_loan { 1.0 } else { 0.0 };
                if self.act(Action::AcquireRivalAsset { rival_id, asset_id, loan_frac: frac }) {
                    self.rival_sel_asset = None;
                }
            }
            UiCmd::OpenMarket { tier, sel, traps } => {
                self.open_market(tier);
                self.market_traps = traps;
                if let Some(i) = sel {
                    self.select_listing(Some(i));
                }
            }
            UiCmd::SetScreen(sc) => {
                self.screen = sc;
                self.sub_anim_t = get_time();
            }
            UiCmd::LeaveToMain => self.leave_to_main(),
            UiCmd::SetPortTab(tab) => {
                self.port_tab = tab;
                self.sub_anim_t = get_time();
                self.sell_confirm = None;
                self.repay_modal = None;
                self.refi_confirm = None;
            }
            UiCmd::SetPortFilter(t) => {
                self.port_tier_filter = t;
                self.port_scroll = 0;
            }
            UiCmd::SetPortSort(k) => { self.port_sort = k; }
            UiCmd::SetPortScroll(v) => { self.port_scroll = v; }
            UiCmd::SetEventsFilter(f) => {
                self.events_filter = f;
                self.events_scroll = 0;
                self.sub_anim_t = get_time();
            }
            UiCmd::SetEventsScroll(v) => { self.events_scroll = v; }
            UiCmd::SetMarketTier(t) => {
                self.market_tier = t;
                self.sprites.queue_tier(t);
                self.market_traps = false;
                self.select_listing(None);
            }
            UiCmd::SetMarketTraps(b) => {
                self.market_traps = b;
                self.select_listing(None);
            }
            UiCmd::SetMarketSort(k) => { self.market_sort = k; }
            UiCmd::ToggleMarketAffordable => {
                self.market_affordable_only = !self.market_affordable_only;
                self.market_key_cached = None;
            }
            UiCmd::SetLoanFrac(f) => {
                self.loan_frac = f;
                if self.market_affordable_only {
                    self.market_key_cached = None;
                }
            }
            UiCmd::BuyListing(i) => {
                if self.act(Action::Buy { listing: i, loan_frac: self.loan_frac }) {
                    self.select_listing(None);
                }
            }
            UiCmd::InspectAsset(id) => {
                self.inspect_asset = Some(id);
                self.inspect_opened_at = get_time();
            }
            UiCmd::CloseInspectAsset => { self.inspect_asset = None; }
            UiCmd::CycleInspectAsset(dir) => self.cycle_inspected_asset(dir),
            UiCmd::OpenRivalDossier(ri) => self.open_rival_dossier(ri),
            UiCmd::CloseRivalDossier => { self.inspect_rival = None; }
            UiCmd::OpenSell(id) => {
                self.sell_confirm = Some(id);
                self.overlay_t = get_time();
            }
            UiCmd::CloseSell => { self.sell_confirm = None; }
            UiCmd::OpenRepay(id) => {
                self.repay_modal = Some(id);
                self.overlay_t = get_time();
            }
            UiCmd::CloseRepay => { self.repay_modal = None; }
            UiCmd::OpenRefi(id) => {
                self.refi_confirm = Some(id);
                self.overlay_t = get_time();
            }
            UiCmd::CloseRefi => { self.refi_confirm = None; }
            UiCmd::ToggleBoard(open) => {
                self.show_board = open;
                if open { self.overlay_t = get_time(); }
            }
            UiCmd::DismissBoardHint => {
                self.settings.board_hint_done = true;
                self.save_settings();
            }
            UiCmd::DismissTutorial => {
                self.settings.tutorial_done = true;
                self.save_settings();
            }
            UiCmd::TogglePause => {
                self.paused = !self.paused;
                self.fast_skip = false;
            }
            UiCmd::SetSpeed(i) => self.set_speed(i),
            UiCmd::ToggleFastSkip => {
                self.fast_skip = !self.fast_skip;
                self.paused = false;
            }
            UiCmd::SetBoardPage(p) => { self.board_page = p; }
            UiCmd::TriggerOpp(act) => self.trigger_opportunity(act),
            UiCmd::ResolvePending { accept, opens_market, id } => {
                if self.act(Action::ResolveEvent { accept }) && opens_market {
                    let tier = self.s.as_ref().unwrap().market.first().filter(|l| l.special).map(|l| l.tier);
                    self.open_market(tier);
                    self.select_listing(Some(0));
                }
                if let Some(st) = self.s.as_mut() { st.mark_advice_seen(&id); }
                self.persist();
            }
            UiCmd::DismissPending { id } => {
                self.audio.play(Sfx::UiClick, 0.7);
                if let Some(st) = self.s.as_mut() {
                    st.mark_advice_seen(&id);
                    st.pending = None;
                }
                self.persist();
            }
            UiCmd::DismissSnatch => { self.snatch = None; }
            UiCmd::DismissEscape => { self.escape_modal = None; }
            UiCmd::CloseWon { new_game } => {
                self.won_modal = false;
                if new_game {
                    storage::remove(save::SAVE_KEY);
                    self.s = None;
                    self.screen = Screen::Profession;
                }
            }
            UiCmd::BankruptAction { new_game } => {
                if new_game {
                    storage::remove(save::SAVE_KEY);
                    self.s = None;
                    self.screen = Screen::Profession;
                } else {
                    self.screen = Screen::Title;
                }
            }
            UiCmd::ClearUnread => { self.unread = 0; }
            UiCmd::PlayClick(vol) => self.audio.play(Sfx::UiClick, vol),
        }
    }

    fn slot_pos(&self, asset_id: u32) -> Vec2 {
        let Some(s) = &self.s else { return vec2(640.0, 380.0) };
        let idx = s.assets.iter().position(|a| a.id == asset_id).unwrap_or(0);
        board::board_pad(idx % 12)
    }

    /// Реакция на уведомления ядра: звуки, всплывающие числа, модалки.
    fn handle(&mut self, notices: Vec<Notice>) {
        let cash_pos = vec2(260.0, 82.0);
        for n in notices {
            let (cash, speed) = {
                let s = self.s.as_ref().unwrap();
                (s.p.cash, self.speed)
            };
            match n {
                Notice::TickCash { delta } => {
                    self.check_records(false, false);
                    if delta >= 1.0f64.max(0.005 * cash) {
                        self.audio.play(Sfx::Gain, Audio::gain_volume(delta, cash));
                    }
                    if delta <= -(1.0f64.max(0.01 * cash)) {
                        self.audio.play(Sfx::Loss, 0.8);
                    }
                    if delta < 0.0 && cash > 0.0 && delta <= -0.2 * (cash - delta) {
                        self.fx.big_loss();
                    }
                    if speed <= 1 && !self.fast_skip {
                        let start = self.board_page * 12;
                        let items: Vec<(u32, f64)> = self.s.as_ref().unwrap().assets.iter().map(|a| (a.id, a.last_cf)).collect();
                        for (i, (id, cf)) in items.into_iter().enumerate() {
                            if i < start || i >= start + 12 || cf.abs() < 1.0 { continue; }
                            let p = self.slot_pos(id);
                            self.fx.popup(signed(cf), p.x, p.y - 76.0, cf > 0.0, false);
                        }
                    } else {
                        self.agg.0 += delta;
                        self.agg.1 += 1;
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
                Notice::MarketScouted { tier, fee } => {
                    self.audio.play(Sfx::Buy, 0.75);
                    self.fx.popup(signed(-fee), cash_pos.x + 80.0, cash_pos.y + 30.0, false, false);
                    self.realtor_line = format!("Поднял связи! Свежие предложения по T{tier} на витрине.");
                    self.select_listing(None);
                    self.market_key_cached = None;
                }
                Notice::LoanRepriced { new_rate, monthly_saved, fee, .. } => {
                    self.audio.play(Sfx::Gain, 0.9);
                    self.fx.popup(signed(-fee), cash_pos.x + 80.0, cash_pos.y + 30.0, false, false);
                    self.toast(format!("Ставка снижена до {} (поток +{}/мес)", pct(new_rate), money_short(monthly_saved)), true);
                }
                Notice::LiabilityPaid { name, amount, payment_freed } => {
                    self.audio.play(Sfx::Gain, 0.95);
                    self.fx.burst(cash_pos.x, cash_pos.y, pal::GOLD, 10);
                    self.fx.popup(signed(-amount), cash_pos.x + 80.0, cash_pos.y + 30.0, false, true);
                    self.toast(format!("{name}: кредит закрыт! Расходы −{}/мес", money_short(payment_freed)), true);
                }
                Notice::LeaseSigned { asset_id, fee, cf_gain, .. } => {
                    self.audio.play(Sfx::BuildUpgrade, 0.95);
                    let to = self.slot_pos(asset_id);
                    self.fx.burst(to.x, to.y - 44.0, pal::GOLD, 10);
                    self.fx.popup(signed(-fee), cash_pos.x + 80.0, cash_pos.y + 30.0, false, false);
                    self.fx.popup("Контракт 24м".into(), to.x, to.y - 82.0, true, false);
                    self.toast(format!("Якорный контракт на 24 мес.: 0% простоя, +{}/мес", money_short(cf_gain)), true);
                }
                Notice::RivalAssetAcquired { rival_name, asset_id, cash_spent, discounted, .. } => {
                    self.audio.play(Sfx::Buy, 1.0);
                    self.audio.play_later(Sfx::NewAsset, 0.15, 0.9);
                    let to = self.slot_pos(asset_id);
                    self.fx.coins(cash_pos, to);
                    self.fx.burst(to.x, to.y - 48.0, pal::GOLD, 12);
                    self.fx.popup(signed(-cash_spent), cash_pos.x + 80.0, cash_pos.y + 30.0, false, true);
                    self.appear.push((asset_id, get_time() + 0.15));
                    if let Some(s) = &self.s {
                        self.board_page = s.assets.len().saturating_sub(1) / 12;
                    }
                    self.toast(format!("Выкуплен актив у {rival_name}{}!", if discounted { " со скидкой -8%" } else { "" }), true);
                }
                Notice::TrapBought { cash_spent, trap_id } => {
                    self.audio.play(Sfx::Buy, 1.0);
                    if cash_spent > 0.0 {
                        self.fx.popup(signed(-cash_spent), cash_pos.x + 80.0, cash_pos.y + 30.0, false, true);
                    }
                    if trap_id == "car" {
                        self.toast("Машина куплена в кредит: расходы выросли на ~747 $/мес. Это пассив!", false);
                    }
                }
                Notice::Event { id, modal, kind, cash_delta } => {
                    if modal {
                        self.fast_skip = false;
                        self.modal_t = get_time();
                        match kind {
                            EventKind::Crisis => self.audio.play(Sfx::Crisis, 0.95),
                            EventKind::Lucky => {
                                self.audio.play(Sfx::Lucky, 0.95);
                                self.fx.big_gain();
                            }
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
                    if self.speed < 1 { self.speed = 1; }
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
                    self.overlay_t = get_time();
                    self.audio.play(Sfx::Escape, 1.0);
                    self.fx.celebrate();
                    self.check_records(false, true);
                }
                Notice::Bankrupt => {
                    self.fast_skip = false;
                    self.overlay_t = get_time();
                    self.audio.play(Sfx::Crisis, 1.0);
                }
                Notice::RivalBought { name, kind, ask, quality } => {
                    let mine = self.watched.as_ref().is_some_and(|l| l.kind == kind && l.ask == ask && l.quality == quality);
                    let nm = self.d.asset_def(&kind).map(|a| a.name.clone()).unwrap_or(kind);
                    if mine {
                        self.fast_skip = false;
                        self.paused = true;
                        self.snatch = Some((name, nm));
                        self.overlay_t = get_time();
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
    pub(super) fn select_listing(&mut self, i: Option<usize>) {
        self.market_sel = i;
        self.watched = i.and_then(|i| self.s.as_ref().and_then(|s| s.market.get(i).cloned()));
        if i.is_none() {
            self.last_card_click = None;
        }
    }

    fn time_runs(&self) -> bool {
        let Some(s) = &self.s else { return false };
        self.screen == Screen::Main
            && !self.paused
            && !self.show_board
            && self.inspect_asset.is_none()
            && self.inspect_rival.is_none()
            && self.sell_confirm.is_none()
            && self.repay_modal.is_none()
            && self.refi_confirm.is_none()
            && s.pending.is_none()
            && self.escape_modal.is_none()
            && !self.won_modal
            && self.snatch.is_none()
            && !s.bankrupt
    }

    pub(super) fn new_game(&mut self, prof: &str) {
        let seed = (macroquad::miniquad::date::now() * 1000.0) as u64;
        self.s = Some(State::with_rivals(&self.d, prof, seed, self.settings.rivals_count));
        self.speed = 0;
        self.paused = false;
        self.fast_skip = false;
        self.acc = 0.0;
        self.board_page = 0;
        self.bar_prog_shown = 0.0;
        self.port_scroll = 0;
        self.events_scroll = 0;
        self.unread = 0;
        self.market_tier = 1;
        self.market_affordable_only = false;
        self.select_listing(None);
        self.snatch = None;
        self.show_board = false;
        self.inspect_asset = None;
        self.inspect_rival = None;
        self.rival_sel_asset = None;
        self.rival_page = 0;
        self.rival_loan = true;
        self.sell_confirm = None;
        self.repay_modal = None;
        self.refi_confirm = None;
        self.banner = None;
        self.market_buy_anim = None;
        self.realtor_line = "Выбирайте активы с зелёной доходностью!".into();
        self.escape_modal = None;
        self.won_modal = false;
        self.market_scroll = 0.0;
        self.market_key_cached = None;
        self.last_card_click = None;
        self.sync_flashes(true);
        self.persist();
        self.screen = Screen::Main;
    }

    fn step_clock(&mut self, run_ticks: bool) {
        if !self.time_runs() {
            self.fast_skip = false;
            for f in &mut self.fl {
                f.update();
            }
            return;
        }
        if !self.fast_skip {
            self.acc += get_frame_time().min(0.25);
        }
        if !run_ticks {
            for f in &mut self.fl {
                f.update();
            }
            return;
        }
        let free = self.s.as_ref().unwrap().p.free;
        if self.speed == 3 && !free && self.d.bal.fast_speed_requires_free {
            self.speed = 2;
        }
        if self.fast_skip {
            let mut guard = 0;
            while guard < 4 && self.fast_skip && self.time_runs() {
                guard += 1;
                let marks = self.streak_marks();
                let (had_special, had_card_danger) = {
                    let s = self.s.as_ref().unwrap();
                    (
                        s.market.iter().any(|l| l.special && l.tier <= s.max_tier),
                        s.p.card > 0.72 * s.card_limit(&self.d).max(1.0),
                    )
                };
                let n = self.s.as_mut().unwrap().tick(&self.d);
                self.handle(n);
                self.note_breaks(marks);
                let (new_special, new_card_danger) = {
                    let s = self.s.as_ref().unwrap();
                    (
                        !had_special && s.market.iter().any(|l| l.special && l.tier <= s.max_tier),
                        !had_card_danger && s.p.card > 0.72 * s.card_limit(&self.d).max(1.0),
                    )
                };
                if new_special {
                    self.fast_skip = false;
                    self.audio.play(Sfx::Lucky, 0.7);
                    self.toast("Срочная скидка -25% на рынке — промотка остановлена!", true);
                } else if new_card_danger {
                    self.fast_skip = false;
                    self.audio.play(Sfx::Loss, 0.75);
                    self.toast("Опасный долг по карте (>72% лимита) — промотка остановлена!", false);
                }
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
        for f in &mut self.fl {
            f.count_ms = if self.speed >= 2 || self.fast_skip { 150.0 } else { 400.0 };
        }
        self.sync_flashes(false);
        for f in &mut self.fl {
            f.update();
        }
    }

    pub(super) fn veil_rect(&self, g: &Gfx, x: f32, y: f32, w: f32, h: f32) {
        g.rect(x + 3.0, y + 3.0, (w - 6.0).max(0.0), (h - 6.0).max(0.0), Color { a: 0.20, ..pal::INK });
        g.rect(x + 3.0, y + h - 7.0, (w - 6.0).max(0.0), 4.0, Color { a: 0.45, ..pal::INK });
    }

    pub(super) fn veil_if_down(&self, g: &Gfx, r: input::HitRect, pad: f32) {
        if !is_mouse_button_down(MouseButton::Left) { return; }
        let p = g.mouse - g.shake;
        if hit_at(p, r, pad) {
            self.veil_rect(g, r.x, r.y, r.w, r.h);
        }
    }

    pub(super) fn modal_layer_open(&self) -> bool {
        let pending = self.s.as_ref().map(|s| s.pending.is_some() || s.bankrupt).unwrap_or(false);
        pending
            || self.escape_modal.is_some()
            || self.won_modal
            || self.snatch.is_some()
            || self.sell_confirm.is_some()
            || self.repay_modal.is_some()
            || self.refi_confirm.is_some()
            || self.inspect_asset.is_some()
            || self.inspect_rival.is_some()
            || self.show_board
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
        let Some(l) = self.s.as_ref().and_then(|s| s.market.get(i).cloned()) else { return };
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
        let Some(s) = &self.s else { return false };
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
        if dirty {
            self.save_settings();
        }
        new_best
    }

    pub(super) fn weakest_sellable(&self, s: &State) -> Option<(u32, String, f64)> {
        let a = s.assets.iter()
            .filter(|a| s.t >= a.locked_until)
            .min_by(|a, b| a.tier.cmp(&b.tier).then(a.level.cmp(&b.level)).then(a.value.total_cmp(&b.value)))?;
        let nm = truncate_str(&self.asset_label(&a.kind), 16).to_string();
        let proc = s.quote_sell(&self.d, a).proceeds;
        Some((a.id, nm, proc))
    }

    fn open_rival_dossier(&mut self, ri: usize) {
        let tiers: Vec<u8> = self.s.as_ref()
            .and_then(|s| s.rivals.get(ri))
            .map(|r| r.assets.iter().map(|a| a.tier).collect())
            .unwrap_or_default();
        for t in tiers {
            self.sprites.queue_tier(t);
        }
        self.inspect_rival = Some(ri);
        self.inspect_rival_at = get_time();
        self.rival_sel_asset = None;
        self.rival_page = 0;
        self.audio.play(Sfx::UiClick, 0.7);
    }

    fn cycle_inspected_asset(&mut self, dir: isize) {
        let Some(id) = self.inspect_asset else { return };
        let Some(s) = self.s.as_ref() else { return };
        if s.assets.len() <= 1 { return; }
        let pos = s.assets.iter().position(|a| a.id == id).unwrap_or(0);
        let n = s.assets.len() as isize;
        let next = ((pos as isize + dir).rem_euclid(n)) as usize;
        self.inspect_asset = Some(s.assets[next].id);
        self.board_page = next / 12;
        self.audio.play(Sfx::UiClick, 0.55);
    }

    pub(super) fn main_opportunities(&self, s: &State) -> Vec<(OppAction, String, Color)> {
        let cb = self.settings.colorblind;
        let mut out = Vec::new();
        if s.p.card >= 1.0 && s.p.cash >= 1.0 {
            out.push((OppAction::PayCard, "Карта!".into(), pal::loss_c(cb)));
        }
        if let Some((idx, l)) = s.market.iter().enumerate().find(|(_, l)| l.special && l.tier <= s.max_tier) {
            out.push((OppAction::SpecialDeal { listing: idx, tier: l.tier }, "Скидка -25%".into(), pal::gain_c(cb)));
        }
        if let Some((ri, aid, _)) = s.rivals.iter().enumerate()
            .filter(|(_, r)| !r.bankrupt && s.rival_ask_mult(&self.d, r) < 1.0)
            .flat_map(|(ri, r)| {
                r.assets.iter()
                    .filter(|a| a.tier <= s.max_tier && s.t >= a.locked_until)
                    .map(move |a| (ri, a.id, (s.can_rival_buy(&self.d, r.id, a.id, 1.0).is_ok(), a.tier, a.level)))
            })
            .max_by_key(|x| x.2)
        {
            out.push((OppAction::DistressedRival { rival_index: ri, asset_id: aid }, "Выкуп -8%!".into(), pal::gain_c(cb)));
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
        if let Some((saved, aid)) = s.assets.iter()
            .filter_map(|a| {
                s.can_reprice(&self.d, a.id).ok()
                    .filter(|q| q.monthly_saved >= 35.0 && q.payback_months <= 20.0)
                    .map(|q| (q.monthly_saved, a.id))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
        {
            out.push((OppAction::RepriceBest { asset_id: aid }, format!("Ставка +{}/м", money_short(saved)), pal::BILLS));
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
                self.sub_anim_t = get_time();
            }
            OppAction::SpecialDeal { listing, tier } => {
                self.open_market(Some(tier));
                self.select_listing(Some(listing));
            }
            OppAction::DistressedRival { rival_index, asset_id } => {
                self.open_rival_dossier(rival_index);
                if let Some(s) = &self.s {
                    if let Some(r) = s.rivals.get(rival_index) {
                        let mut sorted: Vec<&rdg_core::model::Owned> = r.assets.iter().collect();
                        sorted.sort_by(|a, b| b.tier.cmp(&a.tier).then(b.level.cmp(&a.level)).then(b.value.total_cmp(&a.value)));
                        if let Some(pos) = sorted.iter().position(|a| a.id == asset_id) {
                            self.rival_page = pos / 6;
                        }
                    }
                }
                self.rival_sel_asset = Some(asset_id);
            }
            OppAction::UpgradeBest { asset_id } | OppAction::RefinanceBest { asset_id } | OppAction::RepriceBest { asset_id } => {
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

    pub(super) fn ensure_market_idxs(&mut self) {
        let built = {
            let Some(s) = self.s.as_ref() else {
                self.market_idxs.clear();
                self.market_key_cached = None;
                self.market_scroll = 0.0;
                return;
            };
            let loan_key = if self.market_affordable_only {
                (self.loan_frac * 100.0).round() as u8
            } else {
                0
            };
            let key = market_fingerprint(self.market_tier, self.market_sort, self.market_affordable_only, loan_key, s);
            if self.market_key_cached == Some(key) {
                return;
            }
            let mut rows: Vec<(usize, f64, f64, f64)> = Vec::new();
            for (i, l) in s.market.iter().enumerate() {
                if l.tier != self.market_tier {
                    continue;
                }
                if self.market_affordable_only
                    && s.can_buy(&self.d, i, self.loan_frac).is_err()
                    && s.can_buy(&self.d, i, 0.0).is_err()
                    && s.best_trade_in(&self.d, i, self.loan_frac).is_none()
                    && s.best_trade_in(&self.d, i, 0.0).is_none()
                {
                    continue;
                }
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

    pub(super) fn visible_market_cards(&mut self) -> Vec<CardSlot> {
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

    pub(super) fn speed_enabled(&self, i: usize) -> bool {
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

    fn try_title(&mut self, p: Vec2) -> bool {
        let has = self.s.as_ref().map(|s| !s.bankrupt).unwrap_or(false);
        let mut y = 296.0;
        let mut rects = Vec::new();
        if has {
            rects.push(hr(W / 2.0 - 210.0, y, 420.0, 64.0));
            y += 82.0;
        }
        rects.push(hr(W / 2.0 - 210.0, y, 420.0, 64.0));
        let Some(i) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false };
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
        let Some(s_ref) = self.s.as_ref() else { return false };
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
            self.sub_anim_t = get_time();
            return true;
        }
        if hit_at(p, hr(984.0, 8.0, 114.0, 70.0), 0.0) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Events;
            self.unread = 0;
            self.sub_anim_t = get_time();
            return true;
        }
        if has_card && hit_at(p, hr(58.0, 582.0, 160.0, 32.0), 0.0) {
            self.audio.play(Sfx::UiClick, 0.7);
            self.screen = Screen::Portfolio;
            self.port_tab = 2;
            self.sub_anim_t = get_time();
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
                1 => {
                    self.screen = Screen::Portfolio;
                    self.port_tab = 0;
                    self.sub_anim_t = get_time();
                }
                _ => {
                    self.screen = Screen::Events;
                    self.unread = 0;
                    self.sub_anim_t = get_time();
                }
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
        let Some(k) = input::resolve(&rects, p.x, p.y, input::PAD) else { return false };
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
        if self.s.is_some() && !matches!(self.screen, Screen::Title | Screen::Profession | Screen::Menu) {
            self.draw_modals(g);
        }
        g.shake = Vec2::ZERO;
        self.fx.draw(g, self.sprites.ic_coin.as_ref());
        if let Some((title, sub, at, col)) = &self.banner {
            let a = get_time() - *at;
            if a < 3.4 {
                let slide = 1.0 - (1.0 - (a / 0.28).clamp(0.0, 1.0) as f32).powi(3);
                let out = if a > 3.0 { 1.0 - ((a - 3.0) / 0.4) as f32 } else { 1.0 };
                let by = 92.0 + slide * 56.0;
                let oa = out.clamp(0.0, 1.0);
                g.cartoon_panel_alpha(W / 2.0 - 280.0, by, 560.0, 68.0, pal::NAVY_DEEP, *col, oa);
                if let Some(crown) = &self.sprites.badge_flagship {
                    g.texture_tint(crown, W / 2.0 - 262.0, by + 16.0, 36.0, 36.0, Color { a: oa, ..WHITE });
                }
                g.text_c_outlined(title, W / 2.0 + 12.0, by + 11.0, 22.0, Color { a: oa, ..pal::GOLD }, Color { a: oa, ..pal::INK });
                g.text_c(sub, W / 2.0 + 12.0, by + 40.0, 14.0, Color { a: oa, ..pal::CREAM });
            } else {
                self.banner = None;
            }
        }
        if let Some((t, at, good)) = &self.toast {
            let a = get_time() - *at;
            if a < 3.5 {
                let w = (g.text_w(t, 17.0) + 34.0).min(W - 40.0);
                let slide = 1.0 - (1.0 - (a / 0.2).clamp(0.0, 1.0) as f32).powi(3);
                let out = if a > 3.1 { 1.0 - ((a - 3.1) / 0.4) as f32 } else { 1.0 };
                let oa = out.clamp(0.0, 1.0);
                let ty = 590.0 - slide * 30.0;
                let border = if *good { pal::gain_c(g.colorblind) } else { pal::loss_c(g.colorblind) };
                g.cartoon_panel_alpha(W / 2.0 - w / 2.0, ty, w, 38.0, pal::INK, border, oa);
                let tc = if *good { pal::gain_glow_c(g.colorblind) } else { pal::loss_glow_c(g.colorblind) };
                g.text_c(t, W / 2.0, ty + 10.0, 17.0, Color { a: oa, ..tc });
            } else {
                self.toast = None;
            }
        }
        let (ld, lt, lp) = self.sprites.load_progress();
        storage::report_progress(ld, lt, lp);
        if lt > 0 && ld < lt {
            g.draw_load_bar(ld, lt, lp);
        }
        let v = g.v;
        if v.ox > 0.5 {
            draw_rectangle(0.0, 0.0, v.ox, screen_height(), pal::BG);
            draw_rectangle(screen_width() - v.ox, 0.0, v.ox, screen_height(), pal::BG);
        }
        if v.oy > 0.5 {
            draw_rectangle(0.0, 0.0, screen_width(), v.oy, pal::BG);
            draw_rectangle(0.0, screen_height() - v.oy, screen_width(), v.oy, pal::BG);
        }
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
                    self.overlay_t = now;
                } else if is_key_pressed(KeyCode::Left) {
                    if self.rival_page > 0 {
                        self.rival_page -= 1;
                        self.rival_sel_asset = None;
                        self.audio.play(Sfx::UiClick, 0.55);
                    }
                } else if is_key_pressed(KeyCode::Right) {
                    let pages = self.s.as_ref().and_then(|s| s.rivals.get(ri)).map(|r| r.assets.len().div_ceil(6).max(1)).unwrap_or(1);
                    if self.rival_page + 1 < pages {
                        self.rival_page += 1;
                        self.rival_sel_asset = None;
                        self.audio.play(Sfx::UiClick, 0.55);
                    }
                } else if is_key_pressed(KeyCode::L) {
                    self.rival_loan = !self.rival_loan;
                    self.audio.play(Sfx::UiClick, 0.55);
                } else if is_key_pressed(KeyCode::Enter) {
                    let pick = self.s.as_ref().and_then(|s| {
                        let r = s.rivals.get(ri)?;
                        let mut sorted: Vec<&rdg_core::model::Owned> = r.assets.iter().collect();
                        sorted.sort_by(|a, b| b.tier.cmp(&a.tier).then(b.level.cmp(&a.level)).then(b.value.total_cmp(&a.value)));
                        let pages = sorted.len().div_ceil(6).max(1);
                        let page = self.rival_page.min(pages - 1);
                        let slice: Vec<&rdg_core::model::Owned> = sorted.into_iter().skip(page * 6).take(6).collect();
                        let aid = self.rival_sel_asset.filter(|id| slice.iter().any(|a| a.id == *id))
                            .or_else(|| slice.first().map(|a| a.id))?;
                        let frac = if self.rival_loan { 1.0 } else { 0.0 };
                        if s.can_rival_buy(&self.d, r.id, aid, frac).is_ok() {
                            Some((r.id, aid, frac))
                        } else {
                            None
                        }
                    });
                    if let Some((rid, aid, frac)) = pick {
                        if self.act(Action::AcquireRivalAsset { rival_id: rid, asset_id: aid, loan_frac: frac }) {
                            self.rival_sel_asset = None;
                        }
                    }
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
                            .is_some_and(|ch| ch.accept.iter().any(|e| matches!(e, Effect::OpenMarket)));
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
                } else if is_key_pressed(KeyCode::R) {
                    let refi_ok = self.s.as_ref().and_then(|s| s.asset(id)).is_some_and(|a| self.s.as_ref().unwrap().refi_amount(&self.d, a) >= 1.0);
                    if refi_ok {
                        self.audio.play(Sfx::UiClick, 0.6);
                        self.inspect_asset = None;
                        self.refi_confirm = Some(id);
                        self.overlay_t = now;
                    } else if self.s.as_ref().is_some_and(|s| s.can_reprice(&self.d, id).is_ok()) {
                        self.act(Action::RepriceLoan { asset_id: id });
                    }
                } else if is_key_pressed(KeyCode::L) {
                    if self.s.as_ref().is_some_and(|s| s.can_lease(&self.d, id).is_ok()) {
                        self.act(Action::SignLease { asset_id: id });
                    }
                }
            }
            return;
        }
        if modal || self.sell_confirm.is_some() || self.repay_modal.is_some() || self.refi_confirm.is_some() { return; }
        if self.screen == Screen::Market {
            if is_key_pressed(KeyCode::G) && !self.market_traps {
                let tier = self.market_tier;
                let _ = self.act(Action::ScoutMarket { tier });
            } else if is_key_pressed(KeyCode::T) && !self.market_traps {
                if let Some(i) = self.market_sel {
                    let trade = self.s.as_ref().and_then(|s| {
                        s.best_trade_in(&self.d, i, self.loan_frac).map(|q| (q, self.loan_frac))
                            .or_else(|| (self.loan_frac > 0.0).then(|| s.best_trade_in(&self.d, i, 0.0).map(|q| (q, 0.0))).flatten())
                    });
                    if let Some((tq, tf)) = trade {
                        if self.act(Action::TradeInBuy { sell_id: tq.sell_id, listing: i, loan_frac: tf }) {
                            self.select_listing(None);
                        }
                    }
                }
            } else if is_key_pressed(KeyCode::Left) {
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
        if is_key_pressed(KeyCode::Tab) {
            if self.screen == Screen::Portfolio {
                self.port_tab = (self.port_tab + 1) % 3;
                self.sub_anim_t = now;
                self.sell_confirm = None;
                self.repay_modal = None;
                self.refi_confirm = None;
                self.audio.play(Sfx::UiClick, 0.55);
            } else if self.screen == Screen::Events {
                self.events_filter = (self.events_filter + 1) % 4;
                self.events_scroll = 0;
                self.sub_anim_t = now;
                self.audio.play(Sfx::UiClick, 0.55);
            }
        }
        if is_key_pressed(KeyCode::Space) && self.screen == Screen::Main {
            self.paused = !self.paused;
            self.fast_skip = false;
        }
        if is_key_pressed(KeyCode::F) && self.screen == Screen::Main {
            self.fast_skip = !self.fast_skip;
            self.paused = false;
            self.audio.play(Sfx::UiClick, 0.6);
        }
        for (k, i) in [(KeyCode::Key1, 0), (KeyCode::Key2, 1), (KeyCode::Key3, 2), (KeyCode::Key4, 3)] {
            if is_key_pressed(k) { self.set_speed(i); }
        }
        if is_key_pressed(KeyCode::M) { self.open_market(None); }
        if is_key_pressed(KeyCode::P) {
            self.screen = Screen::Portfolio;
            self.port_tab = 0;
            self.sub_anim_t = now;
        }
        if is_key_pressed(KeyCode::B) {
            self.screen = Screen::Portfolio;
            self.port_tab = 2;
            self.sub_anim_t = now;
        }
        if is_key_pressed(KeyCode::E) {
            self.screen = Screen::Events;
            self.unread = 0;
            self.sub_anim_t = now;
        }
        if is_key_pressed(KeyCode::L) {
            self.open_market(None);
            self.market_traps = true;
        }
        if is_key_pressed(KeyCode::R) && self.screen == Screen::Main {
            self.show_board = !self.show_board;
            if self.show_board { self.overlay_t = now; }
        }
        if is_key_pressed(KeyCode::U) && self.screen == Screen::Main {
            let s = self.s.as_ref().unwrap();
            let cand = s.assets.iter()
                .filter(|a| s.quote_upgrade(&self.d, a.id).is_ok())
                .max_by_key(|a| (s.can_upgrade(&self.d, a.id).is_ok(), a.tier, a.level))
                .map(|a| a.id);
            if let Some(id) = cand {
                self.audio.play(Sfx::UiClick, 0.7);
                self.inspect_asset = Some(id);
                self.inspect_opened_at = now;
            } else {
                self.toast("Все активы максимального уровня или портфель пуст", false);
            }
        }
    }

    fn set_speed(&mut self, i: usize) {
        let free = self.s.as_ref().map_or(false, |s| s.p.free);
        if i == 3 && !free && self.d.bal.fast_speed_requires_free {
            self.toast("8× откроется после выхода из крысиных бегов", false);
            return;
        }
        self.speed = i;
        self.paused = false;
        self.fast_skip = false;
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
        self.market_affordable_only = false;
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

    pub(super) fn asset_label(&self, kind: &str) -> String {
        self.d.asset_def(kind).map(|a| a.name.clone()).unwrap_or_else(|| kind.to_string())
    }

    pub(super) fn building_look(&self, kind: &str, tier: u8) -> (Option<&Texture2D>, Color) {
        let def = self.d.asset_def(kind);
        let sprite = def.map(|a| a.sprite.as_str()).unwrap_or("");
        let tint = def.and_then(|a| a.tint).map(|[r, g, b]| Color::from_rgba(r, g, b, 255)).unwrap_or(WHITE);
        (self.sprites.building_of(kind, sprite, tier), tint)
    }
}
