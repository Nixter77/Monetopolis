//! Экономика: тик (GDD §2.2), действия игрока, события (GDD §8).
//! Чистые функции над State + GameData; никакого macroquad и системного времени.
use crate::data::{Effect, EventKind, GameData, Phase, Scope};
use crate::format::{money, signed};
use crate::model::*;
use crate::rng::{self, gauss, hash01, uniform};

use serde::{Deserialize, Serialize};

pub const MONEY_MAX: f64 = 9.0e15;
pub const LEASE_TICKS: u32 = 24;
pub const LEASE_NOI_MULT: f64 = 1.08;
pub const LEASE_LOCK_TICKS: u32 = 12;

/// Целочисленная степень только через умножение (без `powi`, для строгого детерминизма wasm ⇄ натив).
pub fn pow_int(mut base: f64, mut exp: u32) -> f64 {
    let mut acc = 1.0;
    while exp > 0 {
        if exp & 1 == 1 { acc *= base; }
        exp >>= 1;
        if exp > 0 { base *= base; }
    }
    acc
}

/// Ежемесячный аннуитетный платёж по потребительскому кредиту («Лавка соблазнов»).
pub fn trap_monthly_payment(tr: &crate::data::Trap) -> f64 {
    if tr.loan_ticks == 0 { return 0.0; }
    let i = tr.loan_rate / 12.0;
    if i > 0.0 {
        let inv = 1.0 / pow_int(1.0 + i, tr.loan_ticks);
        tr.price * i / (1.0 - inv)
    } else {
        tr.price / tr.loan_ticks as f64
    }
}

/// Что произошло — для UI (всплывающие числа, звуки, модалки) и симулятора.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// итог тика: изменение кэша (с учётом карты)
    TickCash { delta: f64 },
    Bought { asset_id: u32, price: f64, cash_spent: f64 },
    Sold { asset_id: u32, proceeds: f64 },
    Upgraded { asset_id: u32, new_level: u8, cost: f64, value_after: f64 },
    Refinanced { asset_id: u32, cash_out: f64 },
    Repaid { asset_id: u32, amount: f64 },
    CardPaid { amount: f64 },
    MarketScouted { tier: u8, fee: f64 },
    LoanRepriced { asset_id: u32, new_rate: f64, monthly_saved: f64, fee: f64 },
    LiabilityPaid { name: String, amount: f64, payment_freed: f64 },
    LeaseSigned { asset_id: u32, fee: f64, until: u32, cf_gain: f64 },
    RivalAssetAcquired { rival_name: String, asset_id: u32, ask: f64, cash_spent: f64, discounted: bool },
    TrapBought { trap_id: String, cash_spent: f64 },
    Event { id: String, modal: bool, kind: EventKind, cash_delta: f64 },
    ForcedSale { kind: String, proceeds: f64 },
    TierUnlocked { tier: u8 },
    Escaped { severance: f64 },
    Won,
    Bankrupt,
    RivalBought { name: String, kind: String, ask: f64, quality: f64 },
    RivalUpgraded { name: String, kind: String, level: u8 },
    RivalSpeech { name: String, text: String },
    RivalEscaped { name: String },
    RivalBankrupt { name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Action {
    /// купить объявление market[listing]; loan_frac ∈ [0,1] — доля от максимально возможного кредита
    Buy { listing: usize, loan_frac: f64 },
    Sell { asset_id: u32 },
    Upgrade { asset_id: u32 },
    Repay { asset_id: u32, amount: f64 },
    PayCard { amount: f64 },
    Refinance { asset_id: u32 },
    ScoutMarket { tier: u8 },
    RepriceLoan { asset_id: u32 },
    PayLiability { index: usize },
    SignLease { asset_id: u32 },
    TradeInBuy { sell_id: u32, listing: usize, loan_frac: f64 },
    AcquireRivalAsset { rival_id: u32, asset_id: u32, loan_frac: f64 },
    BuyTrap { trap_id: String },
    ResolveEvent { accept: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActionError {
    NoSuchListing, NoSuchAsset, TierLocked { tier: u8 }, NoSlots, CountryCap, MaxLevel,
    NotEnoughCash { need: f64 }, Locked { until: u32 }, RefiNotAvailable, NoCardDebt, NoPendingChoice, LeaseActive { left: u32 }, GameOver, Blocked,
}

impl ActionError {
    pub fn text(&self) -> String {
        match self {
            ActionError::NoSuchListing => "Объявление уже ушло".into(),
            ActionError::NoSuchAsset => "Нет такого актива".into(),
            ActionError::TierLocked { tier } => format!("Тир {tier} ещё закрыт"),
            ActionError::NoSlots => "Нет свободных слотов — продайте мелкий актив".into(),
            ActionError::CountryCap => "Больше 6 стран нельзя".into(),
            ActionError::MaxLevel => "Достигнут максимальный уровень".into(),
            ActionError::NotEnoughCash { need } => format!("Не хватает {}", money(*need)),
            ActionError::Locked { until } => format!("Продажа заблокирована до месяца {until}"),
            ActionError::RefiNotAvailable => "Рефинансирование сейчас недоступно".into(),
            ActionError::NoCardDebt => "Долга по кредитной карте нет".into(),
            ActionError::NoPendingChoice => "Нет события с выбором".into(),
            ActionError::LeaseActive { left } => format!("Контракт уже действует ({left} мес.)"),
            ActionError::GameOver => "Игра окончена".into(),
            ActionError::Blocked => "Сначала ответьте на событие".into(),
        }
    }
}

/// Превью покупки для правой панели рынка («что изменится»).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BuyQuote { pub ask: f64, pub loan: f64, pub max_loan: f64, pub rate: f64, pub fee: f64, pub cash_needed: f64, pub noi: f64, pub interest: f64, pub tax: f64, pub cashflow: f64, pub dsr_after: f64 }

/// Разбивка продажи.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SellQuote { pub value: f64, pub fee: f64, pub loan: f64, pub gain_tax: f64, pub proceeds: f64 }

/// Превью улучшения актива («Было -> Станет» + потенциал рефинансирования).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UpgradeQuote {
    pub from_level: u8, pub to_level: u8, pub cost: f64,
    pub value_before: f64, pub value_after: f64,
    pub noi_before: f64, pub noi_after: f64,
    pub cf_before: f64, pub cf_after: f64,
    pub vacancy_before: f64, pub vacancy_after: f64,
    pub crisis_sens_before: f64, pub crisis_sens_after: f64,
    pub refi_after: f64, pub payback_months: f64,
}

/// Превью перекредитования существующего займа на более низкую ставку (без роста тела долга).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RepriceQuote {
    pub old_rate: f64,
    pub new_rate: f64,
    pub fee: f64,
    pub monthly_saved: f64,
    pub cf_after: f64,
    pub payback_months: f64,
}

/// Превью якорного контракта аренды (24 мес., 0% простоя и +8% NOI).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeaseQuote {
    pub fee: f64,
    pub noi_before: f64,
    pub noi_after: f64,
    pub cf_before: f64,
    pub cf_after: f64,
    pub payback_months: f64,
}

/// Превью трейд-ина: продажа мелкого актива и покупка нового лота в один клик.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TradeInQuote {
    pub sell_id: u32,
    pub sell_proceeds: f64,
    pub ask: f64,
    pub loan: f64,
    pub rate: f64,
    pub buy_cash_needed: f64,
    pub net_cash_needed: f64,
    pub new_cashflow: f64,
    pub cf_delta: f64,
    pub dsr_after: f64,
}

/// Превью прямого выкупа актива у соперника (M&A).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RivalBuyQuote {
    pub ask: f64,
    pub mult: f64,
    pub loan: f64,
    pub max_loan: f64,
    pub rate: f64,
    pub fee: f64,
    pub cash_needed: f64,
    pub noi: f64,
    pub interest: f64,
    pub tax: f64,
    pub cashflow: f64,
    pub dsr_after: f64,
}

fn clampm(x: f64) -> f64 { if x.is_finite() { x.clamp(-MONEY_MAX, MONEY_MAX) } else { 0.0 } }

/// Срез 20% стоимости. Срезанное вернётся равными долями за `recover_ticks` месяцев.
pub fn apply_crisis_cut(a: &mut crate::model::Owned, recover_ticks: u32) {
    let drop = a.value * 0.20;
    if drop <= 0.0 { return; }
    a.value -= drop;
    a.crisis_gap += drop;
    a.crisis_left_recover = recover_ticks.max(1);
}

fn restore_crisis_step(a: &mut crate::model::Owned) {
    if a.crisis_left_recover == 0 || a.crisis_gap <= 0.0 { return; }
    let step = if a.crisis_left_recover == 1 { a.crisis_gap } else { a.crisis_gap / a.crisis_left_recover as f64 };
    a.value += step;
    a.crisis_gap -= step;
    a.crisis_left_recover -= 1;
    if a.crisis_left_recover == 0 { a.crisis_gap = 0.0; }
}

impl State {
    pub fn new(d: &GameData, profession: &str, seed: u64) -> State {
        let pr = d.bal.professions.iter().find(|p| p.id == profession).unwrap_or(&d.bal.professions[0]);
        let mc = &d.bal.macro_;
        let mut s = State {
            version: SAVE_VERSION, seed, t: 0, profession: pr.id.clone(),
            m: Macro { pi: mc.pi_start, base: mc.base_start, rent_idx: 1.0 },
            p: Player { cash: pr.cash, card: 0.0, salary: pr.salary, living: pr.living, child_cost: 0.0, has_child: false, liabilities: vec![], free: false, exit_streak: 0, status: 0 },
            assets: vec![], market: vec![], max_tier: 1,
            ev: EventState { tax_mult: 1.0, ..Default::default() },
            pending: None, stats: Stats::default(), history: vec![], last: TickSummary::default(),
            countries_hold: 0, won: false, bankrupt: false, next_id: 1, rivals: vec![], action_log: vec![], market_scouts: 0, in_rival: false,
        };
        s.refresh_unlocks(d);
        s.refresh_market(d);
        s.stats.peak_nw = s.net_worth();
        s
    }

    // ---------- производные величины ----------
    pub fn lv(&self) -> f64 {
        self.p.living + self.p.child_cost + self.p.liabilities.iter().map(|l| if l.left > 0 { l.payment } else { 0.0 } + l.upkeep).sum::<f64>()
    }
    pub fn net_worth(&self) -> f64 {
        self.p.cash - self.p.card
            + self.assets.iter().map(|a| a.value - a.loan).sum::<f64>()
            + self.p.liabilities.iter().map(|l| l.value - l.balance).sum::<f64>()
    }
    pub fn total_asset_value(&self) -> f64 { self.assets.iter().map(|a| a.value).sum() }
    pub fn total_asset_debt(&self) -> f64 { self.assets.iter().map(|a| a.loan).sum() }
    pub fn slots(&self, d: &GameData) -> usize { d.bal.rules.slots_base + d.bal.rules.slots_per_tier * self.max_tier as usize }
    pub fn countries(&self) -> usize { self.assets.iter().filter(|a| a.tier == 8).count() }
    pub fn salary_net(&self, d: &GameData) -> f64 {
        if self.p.free || self.t < self.ev.salary_pause_until { 0.0 } else { self.p.salary - d.salary_tax(self.p.salary) }
    }
    fn focus(&self, d: &GameData) -> f64 { if self.p.free { d.bal.rules.free_focus_bonus } else { 1.0 } }
    /// расчётный NOI актива (без вакансий/событий) — для ЛДН и превью
    pub fn noi_calc(&self, d: &GameData, a: &Owned) -> f64 {
        let mut v = a.noi0 * self.m.rent_idx * self.focus(d) * a.perm_mult * d.upgrade_noi_mult(a.level);
        if self.t < a.lease_until { v *= LEASE_NOI_MULT; }
        v
    }
    pub fn crisis_mult(&self, d: &GameData) -> f64 {
        let r = &d.bal.rules;
        if self.ev.crisis_left > 0 { r.crisis_noi_floor + (1.0 - r.crisis_noi_floor) * (1.0 - self.ev.crisis_left as f64 / r.crisis_ticks as f64) } else { 1.0 }
    }
    fn tax_mult(&self) -> f64 { if self.t < self.ev.tax_until { self.ev.tax_mult } else { 1.0 } }
    pub fn loan_rate(&self, d: &GameData, tier: u8) -> f64 {
        let disc = if self.t < self.ev.loan_discount_until { self.ev.loan_discount } else { 0.0 };
        (self.m.base + d.tier(tier).spread - disc).max(0.0)
    }
    /// Σ месячных процентов по кредитам активов
    pub fn total_interest(&self) -> f64 { self.assets.iter().map(|a| a.loan * a.rate / 12.0).sum() }
    pub fn dsr_capacity(&self, d: &GameData, extra_noi: f64) -> f64 {
        d.bal.credit.dsr_max * (self.salary_net(d) + self.assets.iter().map(|a| self.noi_calc(d, a)).sum::<f64>() + extra_noi)
    }
    pub fn card_limit(&self, d: &GameData) -> f64 { d.bal.credit.card_limit_lv * self.lv() }
    /// Прогресс к выходу: ПД_тест / ЛР
    pub fn exit_progress(&self) -> f64 { let lv = self.lv(); if lv > 0.0 { (self.last.passive_test / lv).max(0.0) } else { 1.0 } }
    pub fn asset(&self, id: u32) -> Option<&Owned> { self.assets.iter().find(|a| a.id == id) }
    pub fn tier_open(&self, d: &GameData, tier: u8) -> bool {
        let tc = d.tier(tier);
        tier <= self.max_tier || (self.net_worth() >= tc.unlock_nw && (!tc.requires_free || self.p.free))
    }
    pub fn cooldown_ok(&self, id: &str, cooldown: u32, once: bool) -> bool {
        match self.ev.last_fired.iter().find(|(e, _)| e == id) { None => true, Some((_, t)) => !once && self.t >= t + cooldown }
    }

    /// Совет по `event.id` показывается один раз за забег.
    pub fn mark_advice_seen(&mut self, id: &str) {
        if !self.ev.advice_seen.iter().any(|x| x == id) {
            self.ev.advice_seen.push(id.to_string());
        }
    }

    // ---------- рынок ----------
    pub fn market_epoch(&self, d: &GameData) -> u32 { self.t / d.bal.rules.market_refresh_ticks.max(1) }
    pub fn ticks_to_refresh(&self, d: &GameData) -> u32 { let r = d.bal.rules.market_refresh_ticks.max(1); r - self.t % r }

    /// Объявления — детерминированная функция (seed, эпоха, тир, слот), GDD §9.4.
    /// Самый дешёвый вид тира всегда в витрине (стабильный ранний темп); остальные слоты —
    /// перестановка Фишера–Йетса на `h64` (без `rand`), чтобы за несколько эпох появлялись все виды.
    pub fn refresh_market(&mut self, d: &GameData) {
        let r = &d.bal.rules;
        let epoch = self.market_epoch(d).wrapping_add(self.market_scouts.wrapping_mul(10_007));
        self.market.clear();
        for tier in 1..=self.max_tier {
            let kinds: Vec<usize> = d.assets.iter().enumerate().filter(|(_, a)| a.tier == tier).map(|(i, _)| i).collect();
            if kinds.is_empty() { continue; }
            let cheapest = kinds[0];
            let mut rest = kinds[1..].to_vec();
            // Фишер–Йетс, соль (seed, epoch, tier, i)
            for i in (1..rest.len()).rev() {
                let j = (rng::h64(self.seed, epoch, 8_000 + u64::from(tier), i as u64) % (i as u64 + 1)) as usize;
                rest.swap(i, j);
            }
            let mut order = Vec::with_capacity(r.listings_per_tier);
            order.push(cheapest);
            order.extend(rest.into_iter().take(r.listings_per_tier.saturating_sub(1)));
            for slot in 0..r.listings_per_tier {
                let id = 200 + tier as u64 * 100 + slot as u64;
                let k = if slot < order.len() {
                    order[slot]
                } else {
                    kinds[(rng::h64(self.seed, epoch, id, 0) % kinds.len() as u64) as usize]
                };
                let def = &d.assets[k];
                let ask = def.price * uniform(self.seed, epoch, id, rng::K_LISTING_PRICE, r.listing_price_min, r.listing_price_max);
                let q = uniform(self.seed, epoch, id, rng::K_LISTING_QUALITY, r.quality_min, r.quality_max);
                self.market.push(Listing { kind: def.id.clone(), tier, ask, market_value: ask, quality: q, lock: r.sell_lock_ticks, special: false });
            }
        }
    }

    fn refresh_unlocks(&mut self, d: &GameData) -> Vec<Notice> {
        let mut out = vec![];
        let nw = self.net_worth();
        while self.max_tier < 8 {
            let tc = d.tier(self.max_tier + 1);
            if nw >= tc.unlock_nw && (!tc.requires_free || self.p.free) {
                self.max_tier += 1;
                out.push(Notice::TierUnlocked { tier: self.max_tier });
            } else { break; }
        }
        out
    }

    // ---------- покупка ----------
    pub fn quote_buy(&self, d: &GameData, listing: usize, loan_frac: f64) -> Result<BuyQuote, ActionError> {
        let l = self.market.get(listing).ok_or(ActionError::NoSuchListing)?;
        let tc = d.tier(l.tier);
        let rate = self.loan_rate(d, l.tier);
        let noi = l.market_value * tc.noi_rate * l.quality * self.focus(d);
        let ltv_cap = l.ask * tc.max_ltv;
        let cap = self.dsr_capacity(d, noi) - self.total_interest();
        let dsr_cap = if rate > 0.0 { (cap / (rate / 12.0)).max(0.0) } else { ltv_cap };
        let max_loan = ltv_cap.min(dsr_cap).max(0.0);
        let loan = max_loan * loan_frac.clamp(0.0, 1.0);
        let fee = l.ask * d.bal.fees.buy;
        let interest = loan * rate / 12.0;
        let tax = tc.tax * self.tax_mult() * (noi - interest).max(0.0);
        let total_cap = self.dsr_capacity(d, noi);
        let dsr_after = if total_cap > 0.0 { (self.total_interest() + interest) / (total_cap / d.bal.credit.dsr_max) } else { 0.0 };
        Ok(BuyQuote { ask: l.ask, loan, max_loan, rate, fee, cash_needed: l.ask - loan + fee, noi, interest, tax, cashflow: noi - interest - tax, dsr_after })
    }

    pub fn can_buy(&self, d: &GameData, listing: usize, loan_frac: f64) -> Result<BuyQuote, ActionError> {
        let l = self.market.get(listing).ok_or(ActionError::NoSuchListing)?;
        if !self.tier_open(d, l.tier) { return Err(ActionError::TierLocked { tier: l.tier }); }
        if self.assets.len() >= self.slots(d) { return Err(ActionError::NoSlots); }
        if l.tier == 8 && self.countries() >= d.bal.rules.max_countries { return Err(ActionError::CountryCap); }
        let q = self.quote_buy(d, listing, loan_frac)?;
        if q.cash_needed > self.p.cash + 1e-9 { return Err(ActionError::NotEnoughCash { need: q.cash_needed - self.p.cash }); }
        Ok(q)
    }

    pub fn quote_sell(&self, d: &GameData, a: &Owned) -> SellQuote {
        let f = &d.bal.fees;
        let fee = a.value * f.sell;
        let held = self.t.saturating_sub(a.bought_t);
        let rate = if held < f.cap_gain_long_after { f.cap_gain_short } else { f.cap_gain_long };
        let gain_tax = (a.value - a.basis).max(0.0) * rate;
        SellQuote { value: a.value, fee, loan: a.loan, gain_tax, proceeds: a.value - fee - a.loan - gain_tax }
    }

    /// Сколько можно «вытащить» рефинансированием (0 — недоступно).
    pub fn refi_amount(&self, d: &GameData, a: &Owned) -> f64 {
        if a.last_refi.map_or(false, |t| self.t < t + 24) || a.value < a.loan { return 0.0; }
        let room = a.value * d.tier(a.tier).max_ltv - a.loan;
        let rate = self.loan_rate(d, a.tier);
        let cap = self.dsr_capacity(d, 0.0) - self.total_interest() + a.loan * a.rate / 12.0; // старый кредит заменяется
        let dsr_room = if rate > 0.0 { cap / (rate / 12.0) - a.loan } else { room };
        room.min(dsr_room).max(0.0)
    }

    pub fn quote_upgrade(&self, d: &GameData, asset_id: u32) -> Result<UpgradeQuote, ActionError> {
        let a = self.asset(asset_id).ok_or(ActionError::NoSuchAsset)?;
        let cur_lvl = a.level.max(1);
        if cur_lvl >= d.max_upgrade_level() { return Err(ActionError::MaxLevel); }
        let next_lvl = cur_lvl + 1;
        let st = d.upgrade_stage(next_lvl);
        let cost = (a.value * st.cost_ratio).max(1.0);
        let value_after = clampm(a.value + cost * st.value_add_mult);
        let noi_before = self.noi_calc(d, a);
        let noi_after = noi_before * (d.upgrade_noi_mult(next_lvl) / d.upgrade_noi_mult(cur_lvl));
        let interest = a.loan * a.rate / 12.0;
        let tr = d.tier(a.tier).tax * self.tax_mult();
        let cf_before = noi_before - interest - tr * (noi_before - interest).max(0.0);
        let cf_after = noi_after - interest - tr * (noi_after - interest).max(0.0);
        let def = d.asset_def(&a.kind);
        let base_vac = def.map_or(0.03, |x| x.vacancy);
        let base_sens = def.map_or(1.0, |x| x.crisis_sens);
        let refi_after = if a.last_refi.map_or(false, |t| self.t < t + 24) || value_after < a.loan {
            0.0
        } else {
            let room = value_after * d.tier(a.tier).max_ltv - a.loan;
            let rate = self.loan_rate(d, a.tier);
            let cap = self.dsr_capacity(d, noi_after - noi_before) - self.total_interest() + interest;
            let dsr_room = if rate > 0.0 { cap / (rate / 12.0) - a.loan } else { room };
            room.min(dsr_room).max(0.0)
        };
        let dcf = cf_after - cf_before;
        let payback_months = if dcf > 1e-6 { cost / dcf } else { f64::INFINITY };
        Ok(UpgradeQuote {
            from_level: cur_lvl, to_level: next_lvl, cost,
            value_before: a.value, value_after,
            noi_before, noi_after, cf_before, cf_after,
            vacancy_before: base_vac * d.upgrade_vac_mult(cur_lvl),
            vacancy_after: base_vac * d.upgrade_vac_mult(next_lvl),
            crisis_sens_before: base_sens * d.upgrade_crisis_mult(cur_lvl),
            crisis_sens_after: base_sens * d.upgrade_crisis_mult(next_lvl),
            refi_after, payback_months,
        })
    }

    pub fn can_upgrade(&self, d: &GameData, asset_id: u32) -> Result<UpgradeQuote, ActionError> {
        let q = self.quote_upgrade(d, asset_id)?;
        if q.cost > self.p.cash + 1e-9 { return Err(ActionError::NotEnoughCash { need: q.cost - self.p.cash }); }
        Ok(q)
    }

    pub fn scout_fee(&self, d: &GameData, tier: u8) -> Result<f64, ActionError> {
        if !(1..=8).contains(&tier) || !self.tier_open(d, tier) {
            return Err(ActionError::TierLocked { tier });
        }
        let min_p = d.assets.iter().filter(|a| a.tier == tier).map(|a| a.price).fold(f64::INFINITY, f64::min);
        let base = if min_p.is_finite() { min_p * 0.015 } else { 50.0 };
        Ok(base.max(50.0))
    }

    pub fn can_scout(&self, d: &GameData, tier: u8) -> Result<f64, ActionError> {
        let fee = self.scout_fee(d, tier)?;
        if fee > self.p.cash + 1e-9 { return Err(ActionError::NotEnoughCash { need: fee - self.p.cash }); }
        Ok(fee)
    }

    pub fn quote_reprice(&self, d: &GameData, asset_id: u32) -> Result<RepriceQuote, ActionError> {
        let a = self.asset(asset_id).ok_or(ActionError::NoSuchAsset)?;
        if a.loan < 100.0 || a.last_refi.map_or(false, |t| self.t < t + 12) {
            return Err(ActionError::RefiNotAvailable);
        }
        let new_rate = self.loan_rate(d, a.tier);
        if a.rate - new_rate < 0.005 - 1e-9 {
            return Err(ActionError::RefiNotAvailable);
        }
        let fee = (a.loan * 0.01).max(25.0);
        let noi = self.noi_calc(d, a);
        let tr = d.tier(a.tier).tax * self.tax_mult();
        let old_i = a.loan * a.rate / 12.0;
        let new_i = a.loan * new_rate / 12.0;
        let cf_before = noi - old_i - tr * (noi - old_i).max(0.0);
        let cf_after = noi - new_i - tr * (noi - new_i).max(0.0);
        let monthly_saved = (cf_after - cf_before).max(0.0);
        let payback_months = if monthly_saved > 1e-6 { fee / monthly_saved } else { f64::INFINITY };
        Ok(RepriceQuote { old_rate: a.rate, new_rate, fee, monthly_saved, cf_after, payback_months })
    }

    pub fn can_reprice(&self, d: &GameData, asset_id: u32) -> Result<RepriceQuote, ActionError> {
        let q = self.quote_reprice(d, asset_id)?;
        if q.fee > self.p.cash + 1e-9 { return Err(ActionError::NotEnoughCash { need: q.fee - self.p.cash }); }
        Ok(q)
    }

    pub fn quote_lease(&self, d: &GameData, asset_id: u32) -> Result<LeaseQuote, ActionError> {
        let a = self.asset(asset_id).ok_or(ActionError::NoSuchAsset)?;
        if self.t < a.lease_until {
            return Err(ActionError::LeaseActive { left: a.lease_until - self.t });
        }
        let noi_before = self.noi_calc(d, a);
        let fee = (noi_before * 1.5).max(25.0);
        let noi_after = noi_before * LEASE_NOI_MULT;
        let interest = a.loan * a.rate / 12.0;
        let tr = d.tier(a.tier).tax * self.tax_mult();
        let cf_before = noi_before - interest - tr * (noi_before - interest).max(0.0);
        let cf_after = noi_after - interest - tr * (noi_after - interest).max(0.0);
        let gain = (cf_after - cf_before).max(0.0);
        let payback_months = if gain > 1e-6 { fee / gain } else { f64::INFINITY };
        Ok(LeaseQuote { fee, noi_before, noi_after, cf_before, cf_after, payback_months })
    }

    pub fn can_lease(&self, d: &GameData, asset_id: u32) -> Result<LeaseQuote, ActionError> {
        let q = self.quote_lease(d, asset_id)?;
        if q.fee > self.p.cash + 1e-9 { return Err(ActionError::NotEnoughCash { need: q.fee - self.p.cash }); }
        Ok(q)
    }

    pub fn quote_trade_in(&self, d: &GameData, sell_id: u32, listing: usize, loan_frac: f64) -> Result<TradeInQuote, ActionError> {
        let old = self.asset(sell_id).ok_or(ActionError::NoSuchAsset)?;
        let l = self.market.get(listing).ok_or(ActionError::NoSuchListing)?;
        let sq = self.quote_sell(d, old);
        let tc = d.tier(l.tier);
        let rate = self.loan_rate(d, l.tier);
        let new_noi = l.market_value * tc.noi_rate * l.quality * self.focus(d);
        let old_noi = self.noi_calc(d, old);
        let total_cap = self.dsr_capacity(d, new_noi - old_noi).max(0.0);
        let base_int = (self.total_interest() - old.loan * old.rate / 12.0).max(0.0);
        let ltv_cap = l.ask * tc.max_ltv;
        let cap = (total_cap - base_int).max(0.0);
        let dsr_cap = if rate > 0.0 { (cap / (rate / 12.0)).max(0.0) } else { ltv_cap };
        let max_loan = ltv_cap.min(dsr_cap).max(0.0);
        let loan = max_loan * loan_frac.clamp(0.0, 1.0);
        let fee = l.ask * d.bal.fees.buy;
        let buy_cash_needed = l.ask - loan + fee;
        let net_cash_needed = buy_cash_needed - sq.proceeds;
        let interest = loan * rate / 12.0;
        let tax = tc.tax * self.tax_mult() * (new_noi - interest).max(0.0);
        let new_cashflow = new_noi - interest - tax;
        let cf_delta = new_cashflow - old.last_cf;
        let dsr_after = if total_cap > 0.0 { (base_int + interest) / (total_cap / d.bal.credit.dsr_max) } else { 0.0 };
        Ok(TradeInQuote {
            sell_id,
            sell_proceeds: sq.proceeds,
            ask: l.ask,
            loan,
            rate,
            buy_cash_needed,
            net_cash_needed,
            new_cashflow,
            cf_delta,
            dsr_after,
        })
    }

    pub fn can_trade_in(&self, d: &GameData, sell_id: u32, listing: usize, loan_frac: f64) -> Result<TradeInQuote, ActionError> {
        let old = self.asset(sell_id).ok_or(ActionError::NoSuchAsset)?;
        let l = self.market.get(listing).ok_or(ActionError::NoSuchListing)?;
        if self.t < old.locked_until { return Err(ActionError::Locked { until: old.locked_until }); }
        if !self.tier_open(d, l.tier) { return Err(ActionError::TierLocked { tier: l.tier }); }
        if self.assets.len().saturating_sub(1) >= self.slots(d) { return Err(ActionError::NoSlots); }
        if l.tier == 8 && self.countries().saturating_sub(usize::from(old.tier == 8)) >= d.bal.rules.max_countries {
            return Err(ActionError::CountryCap);
        }
        let q = self.quote_trade_in(d, sell_id, listing, loan_frac)?;
        if q.sell_proceeds + self.p.cash < -1e-9 {
            return Err(ActionError::NotEnoughCash { need: -(q.sell_proceeds + self.p.cash) });
        }
        if q.net_cash_needed > self.p.cash + 1e-9 {
            return Err(ActionError::NotEnoughCash { need: q.net_cash_needed - self.p.cash });
        }
        Ok(q)
    }

    pub fn best_trade_in(&self, d: &GameData, listing: usize, loan_frac: f64) -> Option<TradeInQuote> {
        let l = self.market.get(listing)?;
        let mut cands: Vec<&Owned> = self.assets.iter()
            .filter(|a| a.tier < l.tier && self.t >= a.locked_until)
            .collect();
        cands.sort_by(|a, b| a.tier.cmp(&b.tier).then(a.level.cmp(&b.level)).then(a.value.total_cmp(&b.value)));
        for a in cands {
            if let Ok(q) = self.can_trade_in(d, a.id, listing, loan_frac) {
                return Some(q);
            }
        }
        None
    }

    pub fn rival_ask_mult(&self, d: &GameData, r: &Rival) -> f64 {
        let r_lim = d.bal.credit.card_limit_lv * r.lv();
        if r_lim > 0.0 && r.p.card > 0.40 * r_lim { 0.92 }
        else if r.p.card >= 1.0 || self.ev.crisis_left > 0 { 1.02 }
        else { 1.18 }
    }

    pub fn quote_rival_buy(&self, d: &GameData, rival_id: u32, asset_id: u32, loan_frac: f64) -> Result<RivalBuyQuote, ActionError> {
        let r = self.rivals.iter().find(|r| r.id == rival_id && !r.bankrupt).ok_or(ActionError::NoSuchAsset)?;
        let a = r.assets.iter().find(|a| a.id == asset_id).ok_or(ActionError::NoSuchAsset)?;
        let mult = self.rival_ask_mult(d, r);
        let ask = clampm(a.value * mult);
        let tc = d.tier(a.tier);
        let rate = self.loan_rate(d, a.tier);
        let noi = self.noi_calc(d, a);
        let ltv_cap = a.value.min(ask) * tc.max_ltv;
        let cap = self.dsr_capacity(d, noi) - self.total_interest();
        let dsr_cap = if rate > 0.0 { (cap / (rate / 12.0)).max(0.0) } else { ltv_cap };
        let max_loan = ltv_cap.min(dsr_cap).max(0.0);
        let loan = max_loan * loan_frac.clamp(0.0, 1.0);
        let fee = ask * d.bal.fees.buy;
        let interest = loan * rate / 12.0;
        let tax = tc.tax * self.tax_mult() * (noi - interest).max(0.0);
        let total_cap = self.dsr_capacity(d, noi);
        let dsr_after = if total_cap > 0.0 { (self.total_interest() + interest) / (total_cap / d.bal.credit.dsr_max) } else { 0.0 };
        Ok(RivalBuyQuote {
            ask,
            mult,
            loan,
            max_loan,
            rate,
            fee,
            cash_needed: ask - loan + fee,
            noi,
            interest,
            tax,
            cashflow: noi - interest - tax,
            dsr_after,
        })
    }

    pub fn can_rival_buy(&self, d: &GameData, rival_id: u32, asset_id: u32, loan_frac: f64) -> Result<RivalBuyQuote, ActionError> {
        if self.in_rival { return Err(ActionError::Blocked); }
        let r = self.rivals.iter().find(|r| r.id == rival_id && !r.bankrupt).ok_or(ActionError::NoSuchAsset)?;
        let a = r.assets.iter().find(|a| a.id == asset_id).ok_or(ActionError::NoSuchAsset)?;
        if !self.tier_open(d, a.tier) { return Err(ActionError::TierLocked { tier: a.tier }); }
        if self.t < a.locked_until { return Err(ActionError::Locked { until: a.locked_until }); }
        if self.assets.len() >= self.slots(d) { return Err(ActionError::NoSlots); }
        if a.tier == 8 && self.countries() >= d.bal.rules.max_countries { return Err(ActionError::CountryCap); }
        let q = self.quote_rival_buy(d, rival_id, asset_id, loan_frac)?;
        if q.cash_needed > self.p.cash + 1e-9 { return Err(ActionError::NotEnoughCash { need: q.cash_needed - self.p.cash }); }
        Ok(q)
    }

    // ---------- действия ----------
    pub fn apply(&mut self, d: &GameData, action: Action) -> Result<Vec<Notice>, ActionError> {
        if self.bankrupt { return Err(ActionError::GameOver); }
        if self.pending.as_ref().map_or(false, |p| p.needs_choice) && !matches!(action, Action::ResolveEvent { .. }) { return Err(ActionError::Blocked); }
        let log_copy = if !self.in_rival { Some(action.clone()) } else { None };
        let mut out = vec![];
        match action {
            Action::Buy { listing, loan_frac } => {
                let q = self.can_buy(d, listing, loan_frac)?;
                let l = self.market.remove(listing);
                let def = d.asset_def(&l.kind).expect("kind");
                let tc = d.tier(l.tier);
                self.p.cash = clampm(self.p.cash - q.cash_needed);
                let id = self.next_id; self.next_id += 1;
                self.assets.push(Owned {
                    id, kind: def.id.clone(), tier: l.tier, value: l.market_value, basis: l.market_value, loan: q.loan, rate: q.rate,
                    noi0: l.market_value * tc.noi_rate * l.quality / self.m.rent_idx, quality: l.quality,
                    bought_t: self.t, locked_until: self.t + l.lock, perm_mult: 1.0, timers: vec![], last_cf: q.cashflow, last_vacant: false, last_refi: None,
                    level: 1, crisis_gap: 0.0, crisis_left_recover: 0, lease_until: 0,
                });
                if q.loan > 0.0 && self.t < self.ev.loan_discount_until { self.ev.loan_discount_until = 0; } // скидка L8 — на один кредит
                let ft = &mut self.stats.first_tier_t[l.tier as usize];
                if ft.is_none() { *ft = Some(self.t); }
                out.push(Notice::Bought { asset_id: id, price: l.ask, cash_spent: q.cash_needed });
            }
            Action::Sell { asset_id } => {
                let i = self.assets.iter().position(|a| a.id == asset_id).ok_or(ActionError::NoSuchAsset)?;
                if self.t < self.assets[i].locked_until { return Err(ActionError::Locked { until: self.assets[i].locked_until }); }
                let q = self.quote_sell(d, &self.assets[i]);
                self.assets.remove(i);
                self.p.cash = clampm(self.p.cash + q.proceeds);
                self.settle_overdraft();
                out.push(Notice::Sold { asset_id, proceeds: q.proceeds });
            }
            Action::Upgrade { asset_id } => {
                let q = self.can_upgrade(d, asset_id)?;
                self.p.cash = clampm((self.p.cash - q.cost).max(0.0));
                let a = self.assets.iter_mut().find(|a| a.id == asset_id).ok_or(ActionError::NoSuchAsset)?;
                a.level = q.to_level;
                a.value = q.value_after;
                a.basis = clampm(a.basis + q.cost);
                a.last_cf = q.cf_after;
                out.extend(self.refresh_unlocks(d));
                out.push(Notice::Upgraded { asset_id, new_level: q.to_level, cost: q.cost, value_after: q.value_after });
            }
            Action::Repay { asset_id, amount } => {
                if !amount.is_finite() || amount <= 0.0 {
                    return Err(ActionError::NotEnoughCash { need: 1.0 });
                }
                let cash = self.p.cash;
                let i = self.assets.iter().position(|a| a.id == asset_id).ok_or(ActionError::NoSuchAsset)?;
                let pay = amount.min(self.assets[i].loan).min(cash).max(0.0);
                if pay < 0.5 {
                    return Err(ActionError::NotEnoughCash { need: (1.0 - cash).max(1.0) });
                }
                self.assets[i].loan -= pay;
                if self.assets[i].loan < 0.5 { self.assets[i].loan = 0.0; }
                self.p.cash = clampm((self.p.cash - pay).max(0.0));
                let noi = self.noi_calc(d, &self.assets[i]);
                let interest = self.assets[i].loan * self.assets[i].rate / 12.0;
                let tr = d.tier(self.assets[i].tier).tax * self.tax_mult();
                self.assets[i].last_cf = noi - interest - tr * (noi - interest).max(0.0);
                out.push(Notice::Repaid { asset_id, amount: pay });
            }
            Action::PayCard { amount } => {
                if self.p.card < 0.5 { return Err(ActionError::NoCardDebt); }
                let pay = amount.min(self.p.card).min(self.p.cash).max(0.0);
                if pay < 0.5 {
                    return Err(ActionError::NotEnoughCash { need: (1.0 - self.p.cash).max(1.0) });
                }
                self.p.card = clampm((self.p.card - pay).max(0.0));
                if self.p.card < 0.5 { self.p.card = 0.0; }
                self.p.cash = clampm((self.p.cash - pay).max(0.0));
                out.push(Notice::CardPaid { amount: pay });
            }
            Action::Refinance { asset_id } => {
                let i = self.assets.iter().position(|a| a.id == asset_id).ok_or(ActionError::NoSuchAsset)?;
                let amt = self.refi_amount(d, &self.assets[i]);
                if amt < 1.0 { return Err(ActionError::RefiNotAvailable); }
                let rate = self.loan_rate(d, self.assets[i].tier);
                self.assets[i].loan += amt;
                self.assets[i].rate = rate;
                self.assets[i].last_refi = Some(self.t);
                let noi = self.noi_calc(d, &self.assets[i]);
                let interest = self.assets[i].loan * self.assets[i].rate / 12.0;
                let tr = d.tier(self.assets[i].tier).tax * self.tax_mult();
                self.assets[i].last_cf = noi - interest - tr * (noi - interest).max(0.0);
                let net = amt * 0.98; // сбор 2%
                self.p.cash = clampm(self.p.cash + net);
                out.push(Notice::Refinanced { asset_id, cash_out: net });
            }
            Action::ScoutMarket { tier } => {
                let fee = self.can_scout(d, tier)?;
                self.p.cash = clampm((self.p.cash - fee).max(0.0));
                self.market_scouts = self.market_scouts.wrapping_add(1);
                let specials: Vec<Listing> = self.market.iter().filter(|l| l.special).cloned().collect();
                let saved = self.max_tier;
                let world_tier = saved.max(self.rivals.iter().map(|r| r.max_tier).max().unwrap_or(1));
                self.max_tier = world_tier;
                self.refresh_market(d);
                self.max_tier = saved;
                for s in specials.into_iter().rev() { self.market.insert(0, s); }
                out.push(Notice::MarketScouted { tier, fee });
            }
            Action::RepriceLoan { asset_id } => {
                let q = self.can_reprice(d, asset_id)?;
                self.p.cash = clampm((self.p.cash - q.fee).max(0.0));
                if self.t < self.ev.loan_discount_until { self.ev.loan_discount_until = 0; }
                let a = self.assets.iter_mut().find(|a| a.id == asset_id).ok_or(ActionError::NoSuchAsset)?;
                a.rate = q.new_rate;
                a.last_refi = Some(self.t);
                a.last_cf = q.cf_after;
                out.push(Notice::LoanRepriced { asset_id, new_rate: q.new_rate, monthly_saved: q.monthly_saved, fee: q.fee });
            }
            Action::PayLiability { index } => {
                let (pay, freed, name) = {
                    let l = self.p.liabilities.get(index).ok_or(ActionError::NoSuchAsset)?;
                    if l.left == 0 || l.balance < 0.5 { return Err(ActionError::NoCardDebt); }
                    if l.balance > self.p.cash + 1e-9 { return Err(ActionError::NotEnoughCash { need: l.balance - self.p.cash }); }
                    (l.balance, l.payment, l.name.clone())
                };
                self.p.cash = clampm((self.p.cash - pay).max(0.0));
                let l = &mut self.p.liabilities[index];
                l.balance = 0.0;
                l.left = 0;
                out.push(Notice::LiabilityPaid { name, amount: pay, payment_freed: freed });
            }
            Action::SignLease { asset_id } => {
                let q = self.can_lease(d, asset_id)?;
                self.p.cash = clampm((self.p.cash - q.fee).max(0.0));
                let until = self.t + LEASE_TICKS;
                let lock_until = self.t + LEASE_LOCK_TICKS;
                let a = self.assets.iter_mut().find(|a| a.id == asset_id).ok_or(ActionError::NoSuchAsset)?;
                a.lease_until = until;
                a.locked_until = a.locked_until.max(lock_until);
                a.last_cf = q.cf_after;
                a.last_vacant = false;
                out.push(Notice::LeaseSigned { asset_id, fee: q.fee, until, cf_gain: (q.cf_after - q.cf_before).max(0.0) });
            }
            Action::TradeInBuy { sell_id, listing, loan_frac } => {
                let q = self.can_trade_in(d, sell_id, listing, loan_frac)?;
                let pos = self.assets.iter().position(|a| a.id == sell_id).ok_or(ActionError::NoSuchAsset)?;
                self.assets.remove(pos);
                let l = self.market.remove(listing);
                let def = d.asset_def(&l.kind).expect("kind");
                let tc = d.tier(l.tier);
                self.p.cash = clampm((self.p.cash - q.net_cash_needed).max(0.0));
                if q.loan > 0.0 && self.t < self.ev.loan_discount_until { self.ev.loan_discount_until = 0; }
                let id = self.next_id; self.next_id += 1;
                self.assets.push(Owned {
                    id, kind: def.id.clone(), tier: l.tier, value: l.market_value, basis: l.market_value, loan: q.loan, rate: q.rate,
                    noi0: l.market_value * tc.noi_rate * l.quality / self.m.rent_idx, quality: l.quality,
                    bought_t: self.t, locked_until: self.t + l.lock, perm_mult: 1.0, timers: vec![], last_cf: q.new_cashflow, last_vacant: false, last_refi: None,
                    level: 1, crisis_gap: 0.0, crisis_left_recover: 0, lease_until: 0,
                });
                let ft = &mut self.stats.first_tier_t[l.tier as usize];
                if ft.is_none() { *ft = Some(self.t); }
                out.extend(self.refresh_unlocks(d));
                out.push(Notice::Sold { asset_id: sell_id, proceeds: q.sell_proceeds });
                out.push(Notice::Bought { asset_id: id, price: l.ask, cash_spent: q.net_cash_needed.max(0.0) });
            }
            Action::AcquireRivalAsset { rival_id, asset_id, loan_frac } => {
                let q = self.can_rival_buy(d, rival_id, asset_id, loan_frac)?;
                let ri = self.rivals.iter().position(|r| r.id == rival_id && !r.bankrupt).ok_or(ActionError::NoSuchAsset)?;
                let ai = self.rivals[ri].assets.iter().position(|a| a.id == asset_id).ok_or(ActionError::NoSuchAsset)?;
                let old = self.rivals[ri].assets.remove(ai);
                let f = &d.bal.fees;
                let fee_s = q.ask * f.sell;
                let held = self.t.saturating_sub(old.bought_t);
                let cg_rate = if held < f.cap_gain_long_after { f.cap_gain_short } else { f.cap_gain_long };
                let gain_tax = (q.ask - old.basis).max(0.0) * cg_rate;
                let r_proc = q.ask - fee_s - old.loan - gain_tax;
                let discounted = q.mult < 1.0;
                let r_name = {
                    let r = &mut self.rivals[ri];
                    r.p.cash = clampm(r.p.cash + r_proc);
                    if r.p.cash < 0.0 {
                        r.p.card = clampm(r.p.card - r.p.cash);
                        r.p.cash = 0.0;
                    } else if r.p.card > 0.0 {
                        let pay = r.p.card.min(r.p.cash);
                        r.p.card = clampm((r.p.card - pay).max(0.0));
                        if r.p.card < 0.5 { r.p.card = 0.0; }
                        r.p.cash = clampm((r.p.cash - pay).max(0.0));
                    }
                    if r.assets.iter().filter(|a| a.tier == 8).count() < d.bal.rules.win_countries {
                        r.countries_hold = 0;
                    }
                    let msg = if q.mult < 1.0 {
                        "Закрываю долги — пришлось уступить со скидкой!"
                    } else if q.mult < 1.10 {
                        "Хорошая сделка, кэш сейчас важнее."
                    } else {
                        "Сделка закрыта — отличная цена!"
                    };
                    r.speech = Some(Speech { text: msg.into(), t: self.t });
                    r.name.clone()
                };
                self.p.cash = clampm((self.p.cash - q.cash_needed).max(0.0));
                if q.loan > 0.0 && self.t < self.ev.loan_discount_until { self.ev.loan_discount_until = 0; }
                let id = self.next_id; self.next_id += 1;
                let tier = old.tier;
                self.assets.push(Owned {
                    id,
                    kind: old.kind,
                    tier,
                    value: old.value,
                    basis: q.ask,
                    loan: q.loan,
                    rate: q.rate,
                    noi0: old.noi0,
                    quality: old.quality,
                    bought_t: self.t,
                    locked_until: (self.t + d.bal.rules.sell_lock_ticks).max(old.locked_until),
                    perm_mult: old.perm_mult,
                    timers: old.timers,
                    last_cf: q.cashflow,
                    last_vacant: false,
                    last_refi: None,
                    level: old.level,
                    crisis_gap: old.crisis_gap,
                    crisis_left_recover: old.crisis_left_recover,
                    lease_until: old.lease_until,
                });
                let ft = &mut self.stats.first_tier_t[tier as usize];
                if ft.is_none() { *ft = Some(self.t); }
                out.extend(self.refresh_unlocks(d));
                out.push(Notice::RivalAssetAcquired { rival_name: r_name, asset_id: id, ask: q.ask, cash_spent: q.cash_needed, discounted });
            }
            Action::BuyTrap { trap_id } => {
                let tr = d.bal.traps.iter().find(|t| t.id == trap_id).ok_or(ActionError::NoSuchAsset)?;
                if tr.loan_ticks > 0 {
                    let pay = trap_monthly_payment(tr);
                    self.p.liabilities.push(ConsumerLoan { trap_id: tr.id.clone(), name: tr.name.clone(), value: tr.price, balance: tr.price, payment: pay, upkeep: tr.upkeep, left: tr.loan_ticks, depreciation: tr.depreciation });
                    out.push(Notice::TrapBought { trap_id: tr.id.clone(), cash_spent: 0.0 });
                } else {
                    if self.p.cash < tr.price { return Err(ActionError::NotEnoughCash { need: tr.price - self.p.cash }); }
                    self.p.cash -= tr.price;
                    out.push(Notice::TrapBought { trap_id: tr.id.clone(), cash_spent: tr.price });
                }
                self.p.status += tr.status;
            }
            Action::ResolveEvent { accept } => {
                let pe = self.pending.clone().ok_or(ActionError::NoPendingChoice)?;
                if !pe.needs_choice {
                    self.pending = None;
                    if let Some(a) = log_copy { self.action_log.push(LoggedAction { t: self.t, action: a }); }
                    return Ok(out);
                }
                let ev = d.event(&pe.id).ok_or(ActionError::NoPendingChoice)?.clone();
                let ch = ev.choice.as_ref().ok_or(ActionError::NoPendingChoice)?;
                let effs = if accept { &ch.accept } else { &ch.decline };
                let before = self.p.cash - self.p.card;
                let mut lines = vec![];
                for e in effs { lines.extend(self.apply_effect(d, e, pe.target)); }
                self.settle_overdraft();
                self.log_event(d, &pe.id, lines);
                self.pending = None;
                out.push(Notice::Event { id: pe.id.clone(), modal: false, kind: ev.kind, cash_delta: self.p.cash - self.p.card - before });
            }
        }
        if let Some(a) = log_copy { self.action_log.push(LoggedAction { t: self.t, action: a }); }
        Ok(out)
    }

    /// Детерминированный повтор забега по начальному сиду и логу действий (для проверки рекордов).
    pub fn replay(d: &GameData, profession: &str, seed: u64, rival_count: usize, target_t: u32, log: &[LoggedAction]) -> Result<State, ActionError> {
        let mut s = if rival_count == 0 { State::new(d, profession, seed) } else { State::with_rivals(d, profession, seed, rival_count) };
        let mut sorted = log.to_vec();
        sorted.sort_by_key(|x| x.t);
        let mut pos = 0;
        while pos < sorted.len() && sorted[pos].t == s.t {
            s.apply(d, sorted[pos].action.clone())?;
            pos += 1;
        }
        while s.t < target_t {
            if s.pending.as_ref().map_or(false, |p| !p.needs_choice) { s.pending = None; }
            s.tick(d);
            while pos < sorted.len() && sorted[pos].t == s.t {
                s.apply(d, sorted[pos].action.clone())?;
                pos += 1;
            }
        }
        Ok(s)
    }

    fn settle_overdraft(&mut self) {
        if self.p.cash < 0.0 { self.p.card += -self.p.cash; self.p.cash = 0.0; }
    }

    fn log_event(&mut self, d: &GameData, id: &str, lines: Vec<String>) {
        self.ev.log.push(LogEntry { t: self.t, id: id.to_string(), lines });
        let n = d.bal.rules.event_log_len;
        if self.ev.log.len() > n { let k = self.ev.log.len() - n; self.ev.log.drain(0..k); }
    }

    // ---------- события ----------
    fn pick_target(&self, d: &GameData, filter: &crate::data::Filter, salt: u64) -> Option<u32> {
        let ids: Vec<u32> = self.assets.iter()
            .filter(|a| d.asset_def(&a.kind).map_or(filter.tiers.is_empty() || filter.tiers.contains(&a.tier), |def| filter.matches(def)))
            .map(|a| a.id).collect();
        if ids.is_empty() { return None; }
        Some(ids[(rng::h64(self.seed, self.t, salt, rng::K_EVENT_PICK) % ids.len() as u64) as usize])
    }

    fn event_eligible(&self, d: &GameData, e: &crate::data::EventDef) -> bool {
        match e.phase { Phase::Rat if self.p.free => return false, Phase::Free if !self.p.free => return false, _ => {} }
        if self.t < e.min_tick || e.max_tick.map_or(false, |m| self.t > m) { return false; }
        if !self.cooldown_ok(&e.id, e.cooldown, e.once) { return false; }
        if let Some(f) = &e.requires_owned { if !self.assets.iter().any(|a| d.asset_def(&a.kind).map_or(f.tiers.is_empty() || f.tiers.contains(&a.tier), |def| f.matches(def))) { return false; } }
        if let Some(u) = e.requires_unlocked { if self.max_tier < u { return false; } }
        if let Some(fr) = e.card_below_frac { if self.p.card >= fr * self.card_limit(d) && self.p.card > 0.0 { return false; } }
        if e.modal {
            if self.pending.is_some() { return false; }
            if let Some(lm) = self.ev.last_modal_t { if self.t < lm + d.bal.rules.modal_cooldown_ticks { return false; } }
        }
        true
    }

    fn roll_events(&mut self, d: &GameData) -> Vec<Notice> {
        let mut out = vec![];
        for e in d.events.iter() {
            if !self.event_eligible(d, e) { continue; }
            if hash01(self.seed, self.t, rng::str_id(&e.id), rng::K_EVENT) >= e.prob { continue; }
            let salt = rng::str_id(&e.id);
            let target = e.requires_owned.as_ref().and_then(|f| self.pick_target(d, f, salt));
            let before = self.p.cash - self.p.card;
            let mut lines = vec![];
            for eff in &e.effects { lines.extend(self.apply_effect(d, eff, target)); }
            self.settle_overdraft();
            self.ev.last_fired.retain(|(x, _)| x != &e.id);
            self.ev.last_fired.push((e.id.clone(), self.t));
            self.stats.events_seen += 1;
            let needs_choice = e.choice.is_some();
            if e.modal {
                self.ev.last_modal_t = Some(self.t);
                self.pending = Some(PendingEvent { id: e.id.clone(), t: self.t, needs_choice, target, lines: lines.clone() });
            }
            if !needs_choice { self.log_event(d, &e.id, lines); }
            out.push(Notice::Event { id: e.id.clone(), modal: e.modal, kind: e.kind, cash_delta: self.p.cash - self.p.card - before });
        }
        out
    }

    /// Применить эффект; вернуть строки «±» для модалки/журнала.
    pub fn apply_effect(&mut self, d: &GameData, eff: &Effect, target: Option<u32>) -> Vec<String> {
        let t = self.t;
        let sel = |a: &Owned, f: &crate::data::Filter, scope: Scope| -> bool {
            let fit = f.tiers.is_empty() || f.tiers.contains(&a.tier);
            let fit = fit && f.tag.as_ref().map_or(true, |tag| d.asset_def(&a.kind).map_or(false, |def| def.tags.contains(tag)));
            fit && (scope == Scope::All || Some(a.id) == target)
        };
        let name_of = |s: &State, id: Option<u32>| -> String { id.and_then(|i| s.asset(i)).and_then(|a| d.asset_def(&a.kind)).map(|x| x.name.clone()).unwrap_or_default() };
        match eff {
            Effect::CashLv { k } => {
                let amt = k * self.lv();
                self.p.cash += amt;
                vec![format!("Кэш {}", signed(amt))]
            }
            Effect::TaxAudit { months } => {
                let monthly: f64 = self.assets.iter().map(|a| { let noi = self.noi_calc(d, a); d.tier(a.tier).tax * (noi - a.loan * a.rate / 12.0).max(0.0) }).sum();
                let amt = -months * monthly;
                self.p.cash += amt;
                vec![format!("Кэш {}", signed(amt))]
            }
            Effect::Crisis => {
                let before = self.total_asset_value();
                let back = d.bal.rules.crisis_recover_ticks;
                for a in &mut self.assets { apply_crisis_cut(a, back); }
                self.ev.crisis_left = d.bal.rules.crisis_ticks;
                let fl = d.bal.rules.crisis_noi_floor;
                vec![format!("Стоимость всех активов −20% ({})", signed(self.total_asset_value() - before)),
                     format!("Доход ×{:.2} за {} мес. Стоимость вернётся за {} мес.", fl, d.bal.rules.crisis_ticks, back).replace('.', ",")]
            }
            Effect::ValueMult { mult, filter, scope } => {
                let mut delta = 0.0;
                for a in self.assets.iter_mut().filter(|a| sel(a, filter, *scope)) { delta += a.value * (mult - 1.0); a.value *= mult; }
                let who = if *scope == Scope::One { name_of(self, target) } else { "Активы".into() };
                vec![format!("{who}: стоимость ×{mult:.2} ({})", signed(delta)).replace("×0.", "×0,").replace("×1.", "×1,")]
            }
            Effect::NoiTimer { mult, ticks, filter, scope, lucky } => {
                let mut n = 0;
                for a in self.assets.iter_mut().filter(|a| sel(a, filter, *scope)) { a.timers.push(Timer { mult: *mult, until: t + ticks, lucky: *lucky }); n += 1; }
                let who = if *scope == Scope::One { name_of(self, target) } else { format!("{n} акт.") };
                vec![format!("{who}: доход ×{mult:.2} на {ticks} мес.").replace('.', ",")]
            }
            Effect::RepairNoi { months, filter } => {
                let noi = target.and_then(|id| self.asset(id)).filter(|a| filter.tiers.is_empty() || filter.tiers.contains(&a.tier)).map(|a| self.noi_calc(d, a)).unwrap_or(0.0);
                let amt = -months * noi;
                self.p.cash += amt;
                vec![format!("Кэш {}", signed(amt))]
            }
            Effect::SalaryMult { mult } => { let old = self.p.salary; self.p.salary *= mult; vec![format!("Зарплата {}/мес", signed(self.p.salary - old))] }
            Effect::SalaryPause { ticks } => { self.ev.salary_pause_until = t + ticks; vec![format!("Зарплата 0 на {ticks} мес.")] }
            Effect::RateShift { pp } => {
                let mc = &d.bal.macro_;
                self.m.base = (self.m.base + pp).clamp(mc.base_min, mc.base_max);
                vec![format!("Ключевая ставка {:+.1} п.п. » {}", pp * 100.0, crate::format::pct(self.m.base)).replace('.', ",")]
            }
            Effect::Child => {
                let cc = d.bal.professions.iter().find(|p| p.id == self.profession).map(|p| p.child_cost).unwrap_or(350.0);
                self.p.has_child = true; self.p.child_cost += cc;
                vec![format!("Расходы {}/мес навсегда", signed(-cc))]
            }
            Effect::TaxTimer { mult, ticks } => { self.ev.tax_mult = *mult; self.ev.tax_until = t + ticks; vec![format!("Налог на активы ×{mult:.1} на {ticks} мес.").replace('.', ",")] }
            Effect::LoanDiscount { pp, ticks } => { self.ev.loan_discount = *pp; self.ev.loan_discount_until = t + ticks; vec![format!("Следующий кредит −{:.0} п.п. ({ticks} мес.)", pp * 100.0)] }
            Effect::DiscountListing { discount, lock } => {
                // посильное: самый дорогой вид в открытых тирах, где свои деньги при макс. LTV ≤ кэша; иначе самый дешёвый
                let cash = self.p.cash;
                let mut best: Option<&crate::data::AssetDef> = None;
                for a in d.assets.iter().filter(|a| a.tier <= self.max_tier && a.tier >= 2) {
                    let ask = a.price * discount;
                    let need = ask * (1.0 - d.tier(a.tier).max_ltv) + ask * d.bal.fees.buy;
                    if need <= cash && best.map_or(true, |b| a.price > b.price) { best = Some(a); }
                }
                let def = best.or_else(|| d.assets.iter().filter(|a| a.tier == 2).min_by(|x, y| x.price.total_cmp(&y.price))).expect("tier 2 assets");
                let q = uniform(self.seed, t, 999, rng::K_LISTING_QUALITY, d.bal.rules.quality_min, d.bal.rules.quality_max);
                self.market.insert(0, Listing { kind: def.id.clone(), tier: def.tier, ask: def.price * discount, market_value: def.price, quality: q, lock: *lock, special: true });
                vec![format!("{}: {} вместо {}", def.name, money(def.price * discount), money(def.price))]
            }
            Effect::OpenMarket => vec![],
        }
    }

    // ---------- тик ----------
    /// Один месяц. GDD §2.2. Возвращает уведомления для UI.

    /// Месячный расчёт портфеля, который сейчас в `self.p` / `self.assets`.
    /// Не двигает тик, макро и рынок. `cm` — уже посчитанный кризисный множитель мира.
    fn settle_actor_month(&mut self, d: &GameData, cm: f64, pm: f64, defl: f64, track_history: bool) -> Vec<Notice> {
        let mc = &d.bal.macro_;
        let rules = &d.bal.rules;
        let t = self.t;
        let liquid_before = self.p.cash - self.p.card;
        let focus = self.focus(d);
        let taxm = self.tax_mult();
        let (mut passive, mut passive_test) = (0.0, 0.0);
        for a in &mut self.assets {
            let def = d.asset_def(&a.kind);
            let leased = a.lease_until >= t && a.lease_until > 0;
            let vac_p = if leased { 0.0 } else { def.map_or(0.03, |x| x.vacancy) * d.upgrade_vac_mult(a.level) };
            let sens = def.map_or(1.0, |x| x.crisis_sens) * d.upgrade_crisis_mult(a.level);
            a.value = clampm(a.value * (1.0 + mc.value_passthrough * pm + mc.value_sigma * gauss(self.seed, t, a.id as u64, rng::K_VALUE)) * defl).max(0.0);
            restore_crisis_step(a);
            let vacant = !leased && hash01(self.seed, t, a.id as u64, rng::K_VAC) < vac_p;
            let vac = if vacant { 0.0 } else { 1.0 };
            a.timers.retain(|x| x.until > t - 1);
            let tm: f64 = a.timers.iter().map(|x| x.mult).product();
            let tm_test: f64 = a.timers.iter().filter(|x| !x.lucky).map(|x| x.mult).product();
            let cme = 1.0 - (1.0 - cm) * sens;
            let mut noi_base = a.noi0 * self.m.rent_idx * cme * focus * a.perm_mult * d.upgrade_noi_mult(a.level);
            if leased { noi_base *= LEASE_NOI_MULT; }
            let noi = noi_base * vac * tm;
            let interest = a.loan * a.rate / 12.0;
            a.loan *= defl; if a.loan < 0.5 { a.loan = 0.0; }
            let tr = d.tier(a.tier).tax * taxm;
            let tax = tr * (noi - interest).max(0.0);
            a.last_cf = noi - interest - tax;
            a.last_vacant = vacant;
            passive += a.last_cf;
            let nt = noi_base * vac * tm_test;
            passive_test += nt - interest - tr * (nt - interest).max(0.0);
        }

        for l in &mut self.p.liabilities {
            l.value *= 1.0 - l.depreciation;
            if l.left > 0 {
                let rate = d.bal.traps.iter().find(|tr| tr.id == l.trap_id).map_or(0.12, |tr| tr.loan_rate);
                let i = l.balance * rate / 12.0;
                l.balance = (l.balance - (l.payment - i)).max(0.0);
                l.left -= 1;
            }
        }

        let lv = self.lv();
        let gross = if self.p.free || t < self.ev.salary_pause_until { 0.0 } else { self.p.salary };
        let sal_net = gross - d.salary_tax(gross);
        self.p.cash += sal_net - lv + passive;
        let mut card_interest = 0.0;
        if self.p.card > 0.0 {
            card_interest = self.p.card * d.bal.credit.card_rate_month;
            self.p.cash -= card_interest;
            let pay = self.p.card.min((self.p.cash - lv).max(0.0) * d.bal.credit.card_autopay);
            self.p.card -= pay; self.p.cash -= pay;
        }
        if self.p.cash > 0.0 { self.p.cash *= defl * (1.0 + (self.m.base - mc.deposit_spread).max(0.0) / 12.0); }
        self.settle_overdraft();
        self.p.cash = clampm(self.p.cash); self.p.card = clampm(self.p.card);

        let mut out = vec![];
        let lim = self.card_limit(d);
        while self.p.card > lim && !self.assets.is_empty() {
            let i = (0..self.assets.len()).min_by(|&x, &y| {
                let (a, b) = (&self.assets[x], &self.assets[y]);
                a.tier.cmp(&b.tier).then(a.value.total_cmp(&b.value))
            }).unwrap();
            let a = self.assets.remove(i);
            let proceeds = a.value * d.bal.credit.forced_sale_price - a.loan;
            self.p.cash += proceeds;
            let pay = self.p.card.min(self.p.cash.max(0.0));
            self.p.card -= pay; self.p.cash -= pay;
            self.settle_overdraft();
            self.stats.forced_sales += 1;
            out.push(Notice::ForcedSale { kind: a.kind, proceeds });
        }
        if self.p.card > lim && self.assets.is_empty() && lim > 0.0 {
            self.bankrupt = true;
            out.push(Notice::Bankrupt);
        }

        if !self.p.free {
            self.p.exit_streak = if passive_test >= lv && lv > 0.0 { self.p.exit_streak + 1 } else { 0 };
            if self.p.exit_streak >= rules.exit_streak {
                let sev = rules.severance_lv * lv;
                self.p.free = true; self.p.salary = 0.0; self.p.cash += sev;
                self.stats.escaped_t = Some(t);
                out.push(Notice::Escaped { severance: sev });
            }
        }

        let unl = self.refresh_unlocks(d);
        out.extend(unl);

        if !self.won {
            self.countries_hold = if self.countries() >= rules.win_countries { self.countries_hold + 1 } else { 0 };
            if self.countries_hold >= rules.win_hold_ticks { self.won = true; self.stats.won_t = Some(t); out.push(Notice::Won); }
        }

        let nw = self.net_worth();
        if nw > self.stats.peak_nw { self.stats.peak_nw = nw; }
        let cf = sal_net + passive - lv;
        let delta = self.p.cash - self.p.card - liquid_before;
        self.last = TickSummary { salary_net: sal_net, passive, passive_test, expenses: lv, card_interest, cashflow: cf, cash_delta: delta };
        if track_history {
            self.history.push(HistPoint { t, cash: self.p.cash, nw, passive, expenses: lv, cashflow: cf });
            if self.history.len() > rules.history_len { let k = self.history.len() - rules.history_len; self.history.drain(0..k); }
            out.insert(0, Notice::TickCash { delta });
        }
        out
    }


    pub fn tick(&mut self, d: &GameData) -> Vec<Notice> {
        if self.bankrupt || self.pending.as_ref().map_or(false, |p| p.needs_choice) { return vec![]; }
        let mut out = vec![];
        let mc = &d.bal.macro_;
        let rules = &d.bal.rules;
        self.t += 1;
        let t = self.t;

        // (1) макро
        self.m.pi = (self.m.pi + mc.pi_revert * (mc.pi_mean - self.m.pi) + mc.pi_sigma * gauss(self.seed, t, 0, rng::K_PI)).clamp(mc.pi_min, mc.pi_max);
        self.m.base = (self.m.base + mc.base_revert * (mc.base_premium + self.m.pi - self.m.base) + mc.base_sigma * gauss(self.seed, t, 0, rng::K_BASE)).clamp(mc.base_min, mc.base_max);
        let pm = self.m.pi / 12.0;
        let defl = 1.0 / (1.0 + pm);
        self.m.rent_idx *= (1.0 + mc.noi_passthrough * pm) * defl;
        if !self.p.free { self.p.salary *= (1.0 + mc.salary_passthrough * pm) * defl; }
        for r in &mut self.rivals {
            if !r.p.free { r.p.salary *= (1.0 + mc.salary_passthrough * pm) * defl; }
        }

        // (2) события игрока (порядок ГСЧ как раньше — соперники сюда не лезут)
        out.extend(self.roll_events(d));
        if out.iter().any(|n| matches!(n, Notice::Event { id, .. } if id == "C1")) {
            for r in &mut self.rivals {
                let back = d.bal.rules.crisis_recover_ticks;
                for a in &mut r.assets { apply_crisis_cut(a, back); }
                if !r.bankrupt {
                    let text = crate::rivals::pick_speech("crisis", &r.personality, self.seed, self.t, r.id as u64);
                    if !text.is_empty() { r.speech = Some(Speech { text, t: self.t }); }
                }
            }
        }

        // (3–6) портфель игрока
        let cm = self.crisis_mult(d);
        if self.ev.crisis_left > 0 { self.ev.crisis_left -= 1; }
        out.extend(self.settle_actor_month(d, cm, pm, defl, true));

        // Соперники: тот же месяц, затем покупки с общего рынка (пока время идёт)
        if !self.rivals.is_empty() {
            let n = self.rivals.len();
            for i in 0..n {
                if self.rivals[i].bankrupt { continue; }
                let name = self.rivals[i].name.clone();
                self.swap_rival(i);
                let evs = self.settle_actor_month(d, cm, pm, defl, false);
                self.swap_rival(i);
                for e in evs {
                    match e {
                        Notice::Escaped { .. } => {
                            let text = crate::rivals::pick_speech("escape", &self.rivals[i].personality, self.seed, self.t, self.rivals[i].id as u64);
                            if !text.is_empty() { self.rivals[i].speech = Some(Speech { text, t: self.t }); }
                            out.push(Notice::RivalEscaped { name: name.clone() });
                        }
                        Notice::Bankrupt => {
                            self.rivals[i].speech = Some(Speech { text: "Кредитка сгорела…".into(), t: self.t });
                            out.push(Notice::RivalBankrupt { name: name.clone() });
                        }
                        _ => {}
                    }
                }
            }
            out.extend(self.rivals_act(d));
        }

        // (7) рынок: объявления по максимальному открытому тиру в партии
        let world_tier = self.max_tier.max(self.rivals.iter().map(|r| r.max_tier).max().unwrap_or(1));
        let opened = world_tier > self.market.iter().map(|l| l.tier).max().unwrap_or(1);
        if t % rules.market_refresh_ticks.max(1) == 0 || opened {
            let specials: Vec<Listing> = if opened { self.market.iter().filter(|l| l.special).cloned().collect() } else { vec![] };
            let saved = self.max_tier;
            self.max_tier = world_tier;
            self.refresh_market(d);
            self.max_tier = saved;
            for s in specials.into_iter().rev() { self.market.insert(0, s); }
        }

        out
    }
}

#[cfg(test)]
mod crisis_recover_tests {
    use super::{apply_crisis_cut, restore_crisis_step};
    use crate::model::Owned;

    fn asset(value: f64) -> Owned {
        Owned {
            id: 1, kind: "t".into(), tier: 1, value, basis: value, loan: 0.0, rate: 0.0,
            noi0: 1.0, quality: 1.0, bought_t: 0, locked_until: 0, perm_mult: 1.0, timers: vec![],
            last_cf: 0.0, last_vacant: false, last_refi: None, level: 1, crisis_gap: 0.0, crisis_left_recover: 0, lease_until: 0,
        }
    }

    #[test]
    fn thirty_six_steps_return_the_cut() {
        let mut a = asset(1000.0);
        apply_crisis_cut(&mut a, 36);
        assert!((a.value - 800.0).abs() < 1e-9);
        assert!((a.crisis_gap - 200.0).abs() < 1e-9);
        for _ in 0..36 { restore_crisis_step(&mut a); }
        assert!((a.value - 1000.0).abs() < 1e-6, "value {}", a.value);
        assert_eq!(a.crisis_left_recover, 0);
        assert!(a.crisis_gap.abs() < 1e-9);
    }
}

