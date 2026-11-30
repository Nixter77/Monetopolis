//! Data-driven контент: data/*.json встраиваются в бинарь через include_str! и парсятся serde.
use serde::{Deserialize, Serialize};

pub const BALANCE_JSON: &str = include_str!("../../data/balance.json");
pub const ASSETS_JSON: &str = include_str!("../../data/assets.json");
pub const EVENTS_JSON: &str = include_str!("../../data/events.json");

#[derive(Debug, Clone, Deserialize)]
pub struct MacroCfg {
    pub pi_start: f64, pub pi_mean: f64, pub pi_revert: f64, pub pi_sigma: f64, pub pi_min: f64, pub pi_max: f64,
    pub base_start: f64, pub base_premium: f64, pub base_revert: f64, pub base_sigma: f64, pub base_min: f64, pub base_max: f64,
    pub noi_passthrough: f64, pub value_passthrough: f64, pub salary_passthrough: f64,
    pub value_sigma: f64, pub deposit_spread: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Fees { pub buy: f64, pub sell: f64, pub cap_gain_short: f64, pub cap_gain_long: f64, pub cap_gain_long_after: u32 }

fn default_crisis_recover_ticks() -> u32 { 36 }

#[derive(Debug, Clone, Deserialize)]
pub struct Credit { pub dsr_max: f64, pub card_rate_month: f64, pub card_limit_lv: f64, pub card_autopay: f64, pub forced_sale_price: f64 }

#[derive(Debug, Clone, Deserialize)]
pub struct Rules {
    pub sell_lock_ticks: u32, pub market_refresh_ticks: u32, pub listings_per_tier: usize, pub listing_price_min: f64, pub listing_price_max: f64,
    pub quality_min: f64, pub quality_max: f64, pub exit_streak: u32, pub severance_lv: f64, pub free_focus_bonus: f64,
    pub slots_base: usize, pub slots_per_tier: usize, pub max_countries: usize, pub win_countries: usize, pub win_hold_ticks: u32,
    pub crisis_ticks: u32, pub crisis_noi_floor: f64,
    /// За сколько месяцев стоимость, срезанная кризисом, возвращается целиком.
    #[serde(default = "default_crisis_recover_ticks")] pub crisis_recover_ticks: u32,
    pub modal_cooldown_ticks: u32, pub event_log_len: usize, pub history_len: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TierCfg { pub tier: u8, pub name: String, pub unlock_nw: f64, pub requires_free: bool, pub noi_rate: f64, pub max_ltv: f64, pub spread: f64, pub tax: f64 }

#[derive(Debug, Clone, Deserialize)]
pub struct Profession { pub id: String, pub name: String, pub salary: f64, pub living: f64, pub cash: f64, pub child_cost: f64 }

#[derive(Debug, Clone, Deserialize)]
pub struct Trap { pub id: String, pub name: String, pub price: f64, pub loan_rate: f64, pub loan_ticks: u32, pub upkeep: f64, pub depreciation: f64, pub status: u32 }

#[derive(Debug, Clone, Deserialize)]
pub struct UpgradeStage { pub name: String, pub cost_ratio: f64, pub noi_mult: f64, pub value_add_mult: f64, pub vacancy_mult: f64, pub crisis_mult: f64 }

#[derive(Debug, Clone, Deserialize)]
pub struct UpgradeCfg { pub max_level: u8, pub stages: Vec<UpgradeStage> }

#[derive(Debug, Clone, Deserialize)]
pub struct Balance {
    #[serde(rename = "macro")]
    pub macro_: MacroCfg,
    pub fees: Fees,
    pub credit: Credit,
    pub rules: Rules,
    pub salary_tax: Vec<(f64, f64)>,
    pub speeds_sec_per_tick: Vec<f64>,
    pub fast_speed_requires_free: bool,
    pub tempo_ticks_per_min_by_tier: Vec<f64>,
    /// Если задано, после выхода минуты (не формулы тика) считаются по этой таблице. Для вариантов D-1.
    #[serde(default)]
    pub tempo_ticks_per_min_after_escape: Option<Vec<f64>>,
    pub tiers: Vec<TierCfg>,
    pub professions: Vec<Profession>,
    pub traps: Vec<Trap>,
    pub upgrades: UpgradeCfg,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetDef {
    pub id: String, pub tier: u8, pub name: String, pub price: f64, pub vacancy: f64,
    pub upkeep_share: f64, pub crisis_sens: f64, #[serde(default)] pub tags: Vec<String>, pub sprite: String,
    /// Необязательный оттенок повторно используемого спрайта, RGB 0–255. Нет поля = без оттенка.
    #[serde(default)] pub tint: Option<[u8; 3]>,
}

#[derive(Debug, Clone, Deserialize)]
struct AssetsFile { assets: Vec<AssetDef> }

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct Filter { #[serde(default)] pub tiers: Vec<u8>, #[serde(default)] pub tag: Option<String> }

impl Filter {
    pub fn matches(&self, def: &AssetDef) -> bool {
        (self.tiers.is_empty() || self.tiers.contains(&def.tier))
            && self.tag.as_ref().map_or(true, |t| def.tags.iter().any(|x| x == t))
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Scope { All, One }

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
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

#[derive(Debug, Clone, Deserialize)]
pub struct Choice { pub accept_label: String, pub decline_label: String, pub accept: Vec<Effect>, pub decline: Vec<Effect> }

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum EventKind { Crisis, Lucky, Life }

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Phase { Any, Rat, Free }

#[derive(Debug, Clone, Deserialize)]
pub struct EventDef {
    pub id: String, pub kind: EventKind, pub title: String, pub text: String, pub prob: f64,
    pub modal: bool, pub cooldown: u32, pub phase: Phase, pub min_tick: u32,
    #[serde(default)] pub max_tick: Option<u32>, #[serde(default)] pub once: bool,
    /// событие доступно, только если есть актив, подходящий под фильтр (он же — цель для scope "one")
    #[serde(default)] pub requires_owned: Option<Filter>,
    /// событие доступно, если открыт тир ≥ N
    #[serde(default)] pub requires_unlocked: Option<u8>,
    /// C2: не срабатывает, если долг по карте ≥ доли лимита
    #[serde(default)] pub card_below_frac: Option<f64>,
    pub effects: Vec<Effect>, #[serde(default)] pub choice: Option<Choice>,
    #[serde(default)] pub advice: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct EventsFile { events: Vec<EventDef> }

/// Всё содержимое игры. Создаётся один раз.
#[derive(Debug, Clone)]
pub struct GameData { pub bal: Balance, pub assets: Vec<AssetDef>, pub events: Vec<EventDef> }

impl GameData {
    pub fn load_embedded() -> Result<Self, String> {
        Self::from_json(BALANCE_JSON, ASSETS_JSON, EVENTS_JSON)
    }
    pub fn from_json(bal: &str, assets: &str, events: &str) -> Result<Self, String> {
        let bal: Balance = serde_json::from_str(bal).map_err(|e| format!("balance.json: {e}"))?;
        let assets = serde_json::from_str::<AssetsFile>(assets).map_err(|e| format!("assets.json: {e}"))?.assets;
        let events = serde_json::from_str::<EventsFile>(events).map_err(|e| format!("events.json: {e}"))?.events;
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
