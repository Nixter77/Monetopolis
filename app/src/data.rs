//! Data-driven контент: data/*.json встраиваются в бинарь через include_str! и парсятся через Value.
use serde_json::Value;

pub const BALANCE_JSON: &str = include_str!("../../data/balance.json");
pub const ASSETS_JSON: &str = include_str!("../../data/assets.json");
pub const EVENTS_JSON: &str = include_str!("../../data/events.json");

#[derive(Debug, Clone)]
pub struct MacroCfg {
    pub pi_start: f64, pub pi_mean: f64, pub pi_revert: f64, pub pi_sigma: f64, pub pi_min: f64, pub pi_max: f64,
    pub base_start: f64, pub base_premium: f64, pub base_revert: f64, pub base_sigma: f64, pub base_min: f64, pub base_max: f64,
    pub noi_passthrough: f64, pub value_passthrough: f64, pub salary_passthrough: f64,
    pub value_sigma: f64, pub deposit_spread: f64,
}

#[derive(Debug, Clone)]
pub struct Fees { pub buy: f64, pub sell: f64, pub cap_gain_short: f64, pub cap_gain_long: f64, pub cap_gain_long_after: u32 }

#[derive(Debug, Clone)]
pub struct Credit { pub dsr_max: f64, pub card_rate_month: f64, pub card_limit_lv: f64, pub card_autopay: f64, pub forced_sale_price: f64 }

#[derive(Debug, Clone)]
pub struct Rules {
    pub sell_lock_ticks: u32, pub market_refresh_ticks: u32, pub listings_per_tier: usize, pub listing_price_min: f64, pub listing_price_max: f64,
    pub quality_min: f64, pub quality_max: f64, pub exit_streak: u32, pub severance_lv: f64, pub free_focus_bonus: f64,
    pub slots_base: usize, pub slots_per_tier: usize, pub max_countries: usize, pub win_countries: usize, pub win_hold_ticks: u32,
    pub crisis_ticks: u32, pub crisis_noi_floor: f64,
    /// За сколько месяцев стоимость, срезанная кризисом, возвращается целиком.
    pub crisis_recover_ticks: u32,
    pub modal_cooldown_ticks: u32, pub event_log_len: usize, pub history_len: usize,
}

#[derive(Debug, Clone)]
pub struct TierCfg { pub tier: u8, pub name: String, pub unlock_nw: f64, pub requires_free: bool, pub noi_rate: f64, pub max_ltv: f64, pub spread: f64, pub tax: f64 }

#[derive(Debug, Clone)]
pub struct Profession { pub id: String, pub name: String, pub salary: f64, pub living: f64, pub cash: f64, pub child_cost: f64 }

#[derive(Debug, Clone)]
pub struct Trap { pub id: String, pub name: String, pub price: f64, pub loan_rate: f64, pub loan_ticks: u32, pub upkeep: f64, pub depreciation: f64, pub status: u32 }

#[derive(Debug, Clone)]
pub struct UpgradeStage { pub name: String, pub cost_ratio: f64, pub noi_mult: f64, pub value_add_mult: f64, pub vacancy_mult: f64, pub crisis_mult: f64 }

#[derive(Debug, Clone)]
pub struct UpgradeCfg { pub max_level: u8, pub stages: Vec<UpgradeStage> }

#[derive(Debug, Clone)]
pub struct Balance {
    pub macro_: MacroCfg,
    pub fees: Fees,
    pub credit: Credit,
    pub rules: Rules,
    pub salary_tax: Vec<(f64, f64)>,
    pub speeds_sec_per_tick: Vec<f64>,
    pub fast_speed_requires_free: bool,
    pub tempo_ticks_per_min_by_tier: Vec<f64>,
    /// Если задано, после выхода минуты (не формулы тика) считаются по этой таблице. Для вариантов D-1.
    pub tempo_ticks_per_min_after_escape: Option<Vec<f64>>,
    pub tiers: Vec<TierCfg>,
    pub professions: Vec<Profession>,
    pub traps: Vec<Trap>,
    pub upgrades: UpgradeCfg,
}

#[derive(Debug, Clone)]
pub struct AssetDef {
    pub id: String, pub tier: u8, pub name: String, pub price: f64, pub vacancy: f64,
    pub upkeep_share: f64, pub crisis_sens: f64, pub tags: Vec<String>, pub sprite: String,
    /// Необязательный оттенок повторно используемого спрайта, RGB 0–255. Нет поля = без оттенка.
    pub tint: Option<[u8; 3]>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter { pub tiers: Vec<u8>, pub tag: Option<String> }

impl Filter {
    pub fn matches(&self, def: &AssetDef) -> bool {
        (self.tiers.is_empty() || self.tiers.contains(&def.tier))
            && self.tag.as_ref().map_or(true, |t| def.tags.iter().any(|x| x == t))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scope { All, One }

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// cash += k × ЛР (личные расходы в месяц); дефицит уходит на карту
    CashLv { k: f64 },
    /// cash −= months × Σ месячных налогов по активам (отрицательное months = возврат)
    TaxAudit { months: f64 },
    /// C1: стоимость всех активов ×0,80 + кризисный множитель NOI на crisis_ticks
    Crisis,
    ValueMult { mult: f64, filter: Filter, scope: Scope },
    NoiTimer { mult: f64, ticks: u32, filter: Filter, scope: Scope, lucky: bool },
    /// cash −= months × месячный NOI целевого актива (ремонт, взнос)
    RepairNoi { months: f64, filter: Filter },
    SalaryMult { mult: f64 },
    SalaryPause { ticks: u32 },
    RateShift { pp: f64 },
    Child,
    TaxTimer { mult: f64, ticks: u32 },
    LoanDiscount { pp: f64, ticks: u32 },
    /// L1: одно посильное объявление за discount × базовой цены, блок перепродажи lock тиков
    DiscountListing { discount: f64, lock: u32 },
    /// Только подсказка UI: открыть рынок
    OpenMarket,
}

#[derive(Debug, Clone)]
pub struct Choice { pub accept_label: String, pub decline_label: String, pub accept: Vec<Effect>, pub decline: Vec<Effect> }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EventKind { Crisis, Lucky, Life }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase { Any, Rat, Free }

#[derive(Debug, Clone)]
pub struct EventDef {
    pub id: String, pub kind: EventKind, pub title: String, pub text: String, pub prob: f64,
    pub modal: bool, pub cooldown: u32, pub phase: Phase, pub min_tick: u32,
    pub max_tick: Option<u32>, pub once: bool,
    /// событие доступно, только если есть актив, подходящий под фильтр (он же — цель для scope "one")
    pub requires_owned: Option<Filter>,
    /// событие доступно, если открыт тир ≥ N
    pub requires_unlocked: Option<u8>,
    /// C2: не срабатывает, если долг по карте ≥ доли лимита
    pub card_below_frac: Option<f64>,
    pub effects: Vec<Effect>, pub choice: Option<Choice>,
    pub advice: Option<String>,
}

/// Всё содержимое игры. Создаётся один раз.
#[derive(Debug, Clone)]
pub struct GameData { pub bal: Balance, pub assets: Vec<AssetDef>, pub events: Vec<EventDef> }

fn num(v: &Value, k: &str) -> Result<f64, String> { v.get(k).and_then(|x| x.as_f64()).ok_or_else(|| format!("missing {k}")) }
fn uint(v: &Value, k: &str) -> Result<u64, String> { v.get(k).and_then(|x| x.as_u64()).ok_or_else(|| format!("missing {k}")) }
fn flag(v: &Value, k: &str) -> Result<bool, String> { v.get(k).and_then(|x| x.as_bool()).ok_or_else(|| format!("missing {k}")) }
fn txt(v: &Value, k: &str) -> Result<String, String> { v.get(k).and_then(|x| x.as_str()).map(str::to_owned).ok_or_else(|| format!("missing {k}")) }
fn arr<'a>(v: &'a Value, k: &str) -> Result<&'a [Value], String> { v.get(k).and_then(|x| x.as_array()).map(|a| a.as_slice()).ok_or_else(|| format!("missing {k}")) }
fn obj<'a>(v: &'a Value, k: &str) -> Result<&'a Value, String> { v.get(k).ok_or_else(|| format!("missing {k}")) }
fn f64_vec(v: &Value) -> Result<Vec<f64>, String> {
    v.as_array().ok_or_else(|| "expected array".to_string())?.iter().map(|x| x.as_f64().ok_or_else(|| "expected number".to_string())).collect()
}

fn parse_filter(v: &Value) -> Result<Filter, String> {
    let tiers = match v.get("tiers") {
        Some(x) if !x.is_null() => x.as_array().ok_or_else(|| "bad filter tiers".to_string())?
            .iter().map(|n| n.as_u64().map(|u| u as u8).ok_or_else(|| "bad filter tier".to_string()))
            .collect::<Result<Vec<_>, _>>()?,
        _ => Vec::new(),
    };
    let tag = match v.get("tag") {
        Some(x) if !x.is_null() => Some(x.as_str().ok_or_else(|| "bad filter tag".to_string())?.to_owned()),
        _ => None,
    };
    Ok(Filter { tiers, tag })
}

fn parse_scope(v: &Value) -> Result<Scope, String> {
    match txt(v, "scope")?.as_str() {
        "all" => Ok(Scope::All),
        "one" => Ok(Scope::One),
        other => Err(format!("bad scope: {other}")),
    }
}

fn parse_effect(v: &Value) -> Result<Effect, String> {
    Ok(match txt(v, "type")?.as_str() {
        "cash_lv" => Effect::CashLv { k: num(v, "k")? },
        "tax_audit" => Effect::TaxAudit { months: num(v, "months")? },
        "crisis" => Effect::Crisis,
        "value_mult" => Effect::ValueMult { mult: num(v, "mult")?, filter: parse_filter(obj(v, "filter")?)?, scope: parse_scope(v)? },
        "noi_timer" => Effect::NoiTimer { mult: num(v, "mult")?, ticks: uint(v, "ticks")? as u32, filter: parse_filter(obj(v, "filter")?)?, scope: parse_scope(v)?, lucky: flag(v, "lucky")? },
        "repair_noi" => Effect::RepairNoi { months: num(v, "months")?, filter: parse_filter(obj(v, "filter")?)? },
        "salary_mult" => Effect::SalaryMult { mult: num(v, "mult")? },
        "salary_pause" => Effect::SalaryPause { ticks: uint(v, "ticks")? as u32 },
        "rate_shift" => Effect::RateShift { pp: num(v, "pp")? },
        "child" => Effect::Child,
        "tax_timer" => Effect::TaxTimer { mult: num(v, "mult")?, ticks: uint(v, "ticks")? as u32 },
        "loan_discount" => Effect::LoanDiscount { pp: num(v, "pp")?, ticks: uint(v, "ticks")? as u32 },
        "discount_listing" => Effect::DiscountListing { discount: num(v, "discount")?, lock: uint(v, "lock")? as u32 },
        "open_market" => Effect::OpenMarket,
        other => return Err(format!("bad effect type: {other}")),
    })
}

fn parse_effects(v: &Value, k: &str) -> Result<Vec<Effect>, String> {
    arr(v, k)?.iter().map(parse_effect).collect()
}

fn parse_balance(bv: &Value) -> Result<Balance, String> {
    let mc = obj(bv, "macro")?;
    let macro_ = MacroCfg {
        pi_start: num(mc, "pi_start")?, pi_mean: num(mc, "pi_mean")?, pi_revert: num(mc, "pi_revert")?, pi_sigma: num(mc, "pi_sigma")?, pi_min: num(mc, "pi_min")?, pi_max: num(mc, "pi_max")?,
        base_start: num(mc, "base_start")?, base_premium: num(mc, "base_premium")?, base_revert: num(mc, "base_revert")?, base_sigma: num(mc, "base_sigma")?, base_min: num(mc, "base_min")?, base_max: num(mc, "base_max")?,
        noi_passthrough: num(mc, "noi_passthrough")?, value_passthrough: num(mc, "value_passthrough")?, salary_passthrough: num(mc, "salary_passthrough")?,
        value_sigma: num(mc, "value_sigma")?, deposit_spread: num(mc, "deposit_spread")?,
    };
    let fe = obj(bv, "fees")?;
    let fees = Fees { buy: num(fe, "buy")?, sell: num(fe, "sell")?, cap_gain_short: num(fe, "cap_gain_short")?, cap_gain_long: num(fe, "cap_gain_long")?, cap_gain_long_after: uint(fe, "cap_gain_long_after")? as u32 };
    let cr = obj(bv, "credit")?;
    let credit = Credit { dsr_max: num(cr, "dsr_max")?, card_rate_month: num(cr, "card_rate_month")?, card_limit_lv: num(cr, "card_limit_lv")?, card_autopay: num(cr, "card_autopay")?, forced_sale_price: num(cr, "forced_sale_price")? };
    let rl = obj(bv, "rules")?;
    let rules = Rules {
        sell_lock_ticks: uint(rl, "sell_lock_ticks")? as u32, market_refresh_ticks: uint(rl, "market_refresh_ticks")? as u32, listings_per_tier: uint(rl, "listings_per_tier")? as usize,
        listing_price_min: num(rl, "listing_price_min")?, listing_price_max: num(rl, "listing_price_max")?, quality_min: num(rl, "quality_min")?, quality_max: num(rl, "quality_max")?,
        exit_streak: uint(rl, "exit_streak")? as u32, severance_lv: num(rl, "severance_lv")?, free_focus_bonus: num(rl, "free_focus_bonus")?,
        slots_base: uint(rl, "slots_base")? as usize, slots_per_tier: uint(rl, "slots_per_tier")? as usize, max_countries: uint(rl, "max_countries")? as usize,
        win_countries: uint(rl, "win_countries")? as usize, win_hold_ticks: uint(rl, "win_hold_ticks")? as u32,
        crisis_ticks: uint(rl, "crisis_ticks")? as u32, crisis_noi_floor: num(rl, "crisis_noi_floor")?,
        crisis_recover_ticks: rl.get("crisis_recover_ticks").and_then(|x| x.as_u64()).unwrap_or(36) as u32,
        modal_cooldown_ticks: uint(rl, "modal_cooldown_ticks")? as u32, event_log_len: uint(rl, "event_log_len")? as usize, history_len: uint(rl, "history_len")? as usize,
    };
    let salary_tax = arr(bv, "salary_tax")?.iter().map(|row| {
        let a = row.as_array().ok_or_else(|| "salary_tax row".to_string())?;
        if a.len() != 2 { return Err("salary_tax len".into()); }
        Ok((a[0].as_f64().ok_or_else(|| "tax lim".to_string())?, a[1].as_f64().ok_or_else(|| "tax rate".to_string())?))
    }).collect::<Result<Vec<_>, String>>()?;
    let speeds_sec_per_tick = f64_vec(obj(bv, "speeds_sec_per_tick")?)?;
    let fast_speed_requires_free = flag(bv, "fast_speed_requires_free")?;
    let tempo_ticks_per_min_by_tier = f64_vec(obj(bv, "tempo_ticks_per_min_by_tier")?)?;
    let tempo_ticks_per_min_after_escape = match bv.get("tempo_ticks_per_min_after_escape") {
        Some(v) if !v.is_null() => Some(f64_vec(v)?),
        _ => None,
    };
    let tiers = arr(bv, "tiers")?.iter().map(|t| Ok(TierCfg {
        tier: uint(t, "tier")? as u8, name: txt(t, "name")?, unlock_nw: num(t, "unlock_nw")?, requires_free: flag(t, "requires_free")?,
        noi_rate: num(t, "noi_rate")?, max_ltv: num(t, "max_ltv")?, spread: num(t, "spread")?, tax: num(t, "tax")?,
    })).collect::<Result<Vec<_>, String>>()?;
    let professions = arr(bv, "professions")?.iter().map(|p| Ok(Profession {
        id: txt(p, "id")?, name: txt(p, "name")?, salary: num(p, "salary")?, living: num(p, "living")?, cash: num(p, "cash")?, child_cost: num(p, "child_cost")?,
    })).collect::<Result<Vec<_>, String>>()?;
    let traps = arr(bv, "traps")?.iter().map(|tr| Ok(Trap {
        id: txt(tr, "id")?, name: txt(tr, "name")?, price: num(tr, "price")?, loan_rate: num(tr, "loan_rate")?,
        loan_ticks: uint(tr, "loan_ticks")? as u32, upkeep: num(tr, "upkeep")?, depreciation: num(tr, "depreciation")?, status: uint(tr, "status")? as u32,
    })).collect::<Result<Vec<_>, String>>()?;
    let up = obj(bv, "upgrades")?;
    let stages = arr(up, "stages")?.iter().map(|s| Ok(UpgradeStage {
        name: txt(s, "name")?, cost_ratio: num(s, "cost_ratio")?, noi_mult: num(s, "noi_mult")?,
        value_add_mult: num(s, "value_add_mult")?, vacancy_mult: num(s, "vacancy_mult")?, crisis_mult: num(s, "crisis_mult")?,
    })).collect::<Result<Vec<_>, String>>()?;
    let upgrades = UpgradeCfg { max_level: uint(up, "max_level")? as u8, stages };
    Ok(Balance { macro_, fees, credit, rules, salary_tax, speeds_sec_per_tick, fast_speed_requires_free, tempo_ticks_per_min_by_tier, tempo_ticks_per_min_after_escape, tiers, professions, traps, upgrades })
}

impl GameData {
    pub fn load_embedded() -> Result<Self, String> {
        Self::from_json(BALANCE_JSON, ASSETS_JSON, EVENTS_JSON)
    }
    pub fn from_json(bal: &str, assets: &str, events: &str) -> Result<Self, String> {
        let bv: Value = serde_json::from_str(bal).map_err(|e| format!("balance.json: {e}"))?;
        let av: Value = serde_json::from_str(assets).map_err(|e| format!("assets.json: {e}"))?;
        let ev: Value = serde_json::from_str(events).map_err(|e| format!("events.json: {e}"))?;
        let bal = parse_balance(&bv)?;
        let assets = arr(&av, "assets")?.iter().map(|a| {
            let tags = match a.get("tags") {
                Some(x) if !x.is_null() => x.as_array().ok_or_else(|| "bad tags".to_string())?
                    .iter().map(|s| s.as_str().map(str::to_owned).ok_or_else(|| "bad tag".to_string()))
                    .collect::<Result<Vec<_>, _>>()?,
                _ => Vec::new(),
            };
            let tint = match a.get("tint") {
                Some(x) if !x.is_null() => {
                    let v = x.as_array().ok_or_else(|| "bad tint".to_string())?;
                    if v.len() != 3 { return Err("bad tint len".into()); }
                    let ch = |i: usize| v[i].as_u64().filter(|&n| n <= 255).map(|n| n as u8).ok_or_else(|| "bad tint channel".to_string());
                    Some([ch(0)?, ch(1)?, ch(2)?])
                }
                _ => None,
            };
            Ok(AssetDef {
                id: txt(a, "id")?, tier: uint(a, "tier")? as u8, name: txt(a, "name")?, price: num(a, "price")?,
                vacancy: num(a, "vacancy")?, upkeep_share: num(a, "upkeep_share")?, crisis_sens: num(a, "crisis_sens")?,
                tags, sprite: txt(a, "sprite")?, tint,
            })
        }).collect::<Result<Vec<_>, String>>()?;
        let events = arr(&ev, "events")?.iter().map(|e| {
            let kind = match txt(e, "kind")?.as_str() {
                "crisis" => EventKind::Crisis, "lucky" => EventKind::Lucky, "life" => EventKind::Life,
                other => return Err(format!("bad event kind: {other}")),
            };
            let phase = match txt(e, "phase")?.as_str() {
                "any" => Phase::Any, "rat" => Phase::Rat, "free" => Phase::Free,
                other => return Err(format!("bad phase: {other}")),
            };
            let choice = match e.get("choice") {
                Some(c) if !c.is_null() => Some(Choice {
                    accept_label: txt(c, "accept_label")?, decline_label: txt(c, "decline_label")?,
                    accept: parse_effects(c, "accept")?, decline: parse_effects(c, "decline")?,
                }),
                _ => None,
            };
            let requires_owned = e.get("requires_owned").filter(|x| !x.is_null()).map(parse_filter).transpose()?;
            Ok(EventDef {
                id: txt(e, "id")?, kind, title: txt(e, "title")?, text: txt(e, "text")?, prob: num(e, "prob")?,
                modal: flag(e, "modal")?, cooldown: uint(e, "cooldown")? as u32, phase, min_tick: uint(e, "min_tick")? as u32,
                max_tick: e.get("max_tick").and_then(|x| x.as_u64()).map(|n| n as u32),
                once: e.get("once").and_then(|x| x.as_bool()).unwrap_or(false),
                requires_owned, requires_unlocked: e.get("requires_unlocked").and_then(|x| x.as_u64()).map(|n| n as u8),
                card_below_frac: e.get("card_below_frac").and_then(|x| x.as_f64()),
                effects: parse_effects(e, "effects")?, choice, advice: e.get("advice").and_then(|x| x.as_str()).map(str::to_owned),
            })
        }).collect::<Result<Vec<_>, String>>()?;
        let d = GameData { bal, assets, events };
        d.validate()?;
        Ok(d)
    }
    fn validate(&self) -> Result<(), String> {
        if self.bal.tiers.len() != 8 { return Err("ожидается 8 тиров".into()); }
        for (i, t) in self.bal.tiers.iter().enumerate() {
            if t.tier as usize != i + 1 { return Err(format!("тир {} не по порядку", t.tier)); }
        }
        for a in &self.assets {
            if a.tier < 1 || a.tier > 8 { return Err(format!("{}: тир вне 1..8", a.id)); }
            if a.price <= 0.0 || !(0.0..1.0).contains(&a.upkeep_share) { return Err(format!("{}: цена/содержание", a.id)); }
        }
        let mut ids: Vec<&str> = self.assets.iter().map(|a| a.id.as_str()).collect();
        ids.sort(); ids.dedup();
        if ids.len() != self.assets.len() { return Err("дубли id активов".into()); }
        for e in &self.events { if !(0.0..=1.0).contains(&e.prob) { return Err(format!("{}: prob", e.id)); } }
        if self.bal.professions.is_empty() { return Err("нет профессий".into()); }
        if self.bal.upgrades.max_level < 2 || self.bal.upgrades.stages.len() != self.bal.upgrades.max_level as usize {
            return Err("upgrades: неверные стадии".into());
        }
        Ok(())
    }
    pub fn tier(&self, t: u8) -> &TierCfg { &self.bal.tiers[(t.clamp(1, 8) - 1) as usize] }
    pub fn asset_def(&self, id: &str) -> Option<&AssetDef> { self.assets.iter().find(|a| a.id == id) }
    pub fn asset_idx(&self, id: &str) -> Option<usize> { self.assets.iter().position(|a| a.id == id) }
    pub fn event(&self, id: &str) -> Option<&EventDef> { self.events.iter().find(|e| e.id == id) }
    pub fn max_upgrade_level(&self) -> u8 { self.bal.upgrades.max_level }
    pub fn upgrade_stage(&self, level: u8) -> &UpgradeStage {
        let l = level.clamp(1, self.bal.upgrades.max_level);
        &self.bal.upgrades.stages[(l - 1) as usize]
    }
    pub fn upgrade_noi_mult(&self, level: u8) -> f64 { self.upgrade_stage(level).noi_mult }
    pub fn upgrade_vac_mult(&self, level: u8) -> f64 { self.upgrade_stage(level).vacancy_mult }
    pub fn upgrade_crisis_mult(&self, level: u8) -> f64 { self.upgrade_stage(level).crisis_mult }
    pub fn salary_tax(&self, gross: f64) -> f64 {
        let (mut tax, mut prev) = (0.0, 0.0);
        for &(lim, rate) in &self.bal.salary_tax {
            if gross > prev { tax += (gross.min(lim) - prev) * rate; }
            prev = lim;
        }
        tax
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_data_parses() {
        let d = GameData::load_embedded().unwrap();
        assert_eq!(d.assets.len(), 96);
        assert!(d.events.len() >= 15);
        for t in 1..=8u8 { assert_eq!(d.assets.iter().filter(|a| a.tier == t).count(), 12); }
        // исходные 32 вида и их цены гибрида C на месте
        assert!((d.asset_def("t1_lemonade").unwrap().price - 1_500.0).abs() < 1e-9);
        assert!((d.asset_def("t2_studio").unwrap().price - 48_000.0).abs() < 1e-9);
        assert!((d.asset_def("t8_taleria").unwrap().price - 1_200_000_000_000.0).abs() < 1.0);
        assert!(d.assets.iter().all(|a| !a.sprite.is_empty()));
        let houses = d.assets.iter().filter(|a| a.tags.iter().any(|x| x == "realty")).count();
        let countries = d.assets.iter().filter(|a| a.tier == 8).count();
        assert_eq!(houses, 12);
        assert_eq!(countries, 12);
        assert_eq!(d.assets.len() - houses - countries, 72);
    }
    #[test]
    fn salary_tax_matches_gdd_examples() {
        let d = GameData::load_embedded().unwrap();
        assert!((d.salary_tax(3200.0) - 440.0).abs() < 1e-9);
        assert!((d.salary_tax(4800.0) - 760.0).abs() < 1e-9);
        assert!((d.salary_tax(2400.0) - 280.0).abs() < 1e-9);
    }

    /// D-1, решение nixter 29.11.2026: живой дефолт = гибрид C.
    #[test]
    fn d1_hybrid_c_is_live_default() {
        let d = GameData::load_embedded().unwrap();
        let t4 = d.tier(4);
        assert!((t4.max_ltv - 0.65).abs() < 1e-12);
        assert!((t4.spread - 0.025).abs() < 1e-12);
        let t5 = d.tier(5);
        assert!((t5.unlock_nw - 12_000_000.0).abs() < 1e-6);
        assert!((t5.max_ltv - 0.62).abs() < 1e-12);
        assert!((t5.noi_rate - 0.0078).abs() < 1e-12);
        assert!((t5.spread - 0.022).abs() < 1e-12);
        let t8 = d.tier(8);
        assert!((t8.unlock_nw - 55_000_000_000.0).abs() < 1.0);
        assert!((t8.max_ltv - 0.48).abs() < 1e-12);
        let after = d.bal.tempo_ticks_per_min_after_escape.as_ref().expect("темп после выхода задан");
        assert_eq!(after, &vec![12.0, 12.0, 12.0, 32.0, 40.0, 48.0, 52.0, 56.0, 60.0]);
        // цены T5–T8: ×0,70 / ×0,75 / ×0,80; T1 не тронут
        assert!((d.asset_def("t5_packaging").unwrap().price - 63_000_000.0).abs() < 1e-6);
        assert!((d.asset_def("t6_solar").unwrap().price - 1_125_000_000.0).abs() < 1e-3);
        assert!((d.asset_def("t7_bank").unwrap().price - 20_000_000_000.0).abs() < 1e-3);
        assert!((d.asset_def("t8_monetia").unwrap().price - 320_000_000_000.0).abs() < 1.0);
        assert!((d.asset_def("t1_lemonade").unwrap().price - 1_500.0).abs() < 1e-9);
        assert!((d.tier(1).max_ltv - 0.0).abs() < 1e-12);
        assert!((d.tier(2).unlock_nw - 15_000.0).abs() < 1e-9);
    }
}
