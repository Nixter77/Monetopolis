//! Состояние игры (сериализуется в сохранение целиком).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Macro { pub pi: f64, pub base: f64, pub rent_idx: f64 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConsumerLoan { pub trap_id: String, pub name: String, pub value: f64, pub balance: f64, pub payment: f64, pub upkeep: f64, pub left: u32, pub depreciation: f64 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Player {
    pub cash: f64, pub card: f64, pub salary: f64, pub living: f64, pub child_cost: f64, pub has_child: bool,
    pub liabilities: Vec<ConsumerLoan>, pub free: bool, pub exit_streak: u32, pub status: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Timer { pub mult: f64, pub until: u32, pub lucky: bool }

fn default_level() -> u8 { 1 }
pub(crate) fn is_zero_u32(v: &u32) -> bool { *v == 0 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Owned {
    pub id: u32, pub kind: String, pub tier: u8,
    pub value: f64, pub basis: f64, pub loan: f64, pub rate: f64, pub noi0: f64, pub quality: f64,
    pub bought_t: u32, pub locked_until: u32, pub perm_mult: f64, pub timers: Vec<Timer>,
    /// последний месячный денежный поток актива (для UI)
    pub last_cf: f64, pub last_vacant: bool,
    #[serde(default)] pub last_refi: Option<u32>,
    #[serde(default = "default_level")] pub level: u8,
    /// Сколько стоимости ещё вернуть после кризиса. Ноль, если отскока нет.
    #[serde(default)] pub crisis_gap: f64,
    /// Сколько месяцев осталось возвращать `crisis_gap`.
    #[serde(default)] pub crisis_left_recover: u32,
    /// Тик окончания якорного контракта (0% простоя и +8% NOI). При 0 не сериализуется.
    #[serde(default, skip_serializing_if = "is_zero_u32")] pub lease_until: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Listing { pub kind: String, pub tier: u8, pub ask: f64, pub market_value: f64, pub quality: f64, pub lock: u32, pub special: bool }

/// Модальное событие, ждущее игрока (для событий с выбором эффекты применяются после выбора).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PendingEvent { pub id: String, pub t: u32, pub needs_choice: bool, pub target: Option<u32>, pub lines: Vec<String> }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LogEntry { pub t: u32, pub id: String, pub lines: Vec<String> }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct EventState {
    /// (id события, тик последнего срабатывания) — для кулдаунов и «один раз»
    pub last_fired: Vec<(String, u32)>,
    pub last_modal_t: Option<u32>,
    pub crisis_left: u32,
    pub salary_pause_until: u32,
    pub tax_mult: f64, pub tax_until: u32,
    pub loan_discount: f64, pub loan_discount_until: u32,
    /// журнал последних событий (новые в конце)
    pub log: Vec<LogEntry>,
    /// id событий, чей совет дяди Монти уже показан в этом забеге
    #[serde(default)] pub advice_seen: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct HistPoint { pub t: u32, pub cash: f64, pub nw: f64, pub passive: f64, pub expenses: f64, pub cashflow: f64 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Stats { pub first_tier_t: [Option<u32>; 9], pub escaped_t: Option<u32>, pub won_t: Option<u32>, pub peak_nw: f64, pub events_seen: u32, pub forced_sales: u32 }

/// Сводка последнего тика (для HUD и всплывающих чисел).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct TickSummary { pub salary_net: f64, pub passive: f64, pub passive_test: f64, pub expenses: f64, pub card_interest: f64, pub cashflow: f64, pub cash_delta: f64 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LoggedAction { pub t: u32, pub action: crate::economy::Action }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct State {
    pub version: u32, pub seed: u64, pub t: u32, pub profession: String,
    pub m: Macro, pub p: Player, pub assets: Vec<Owned>, pub market: Vec<Listing>,
    pub max_tier: u8, pub ev: EventState,
    pub pending: Option<PendingEvent>, pub stats: Stats, pub history: Vec<HistPoint>, pub last: TickSummary,
    pub countries_hold: u32, pub won: bool, pub bankrupt: bool, pub next_id: u32,
    /// ИИ-соперники (общий рынок). Пусто в старых сохранениях и в юнит-тестах одиночной экономики.
    #[serde(default)] pub rivals: Vec<Rival>,
    /// Лог действий игрока для детерминированного повтора (replay).
    #[serde(default)] pub action_log: Vec<LoggedAction>,
    /// Число платных обновлений витрины через брокера (при 0 не сериализуется -> FNV прежних партий неизменен).
    #[serde(default, skip_serializing_if = "is_zero_u32")] pub market_scouts: u32,
    /// Внутренний флаг: идёт ход ИИ-соперника (его действия не пишутся в action_log игрока).
    #[serde(skip)] pub(crate) in_rival: bool,
}

/// Внешность соперника: индексы частей конструктора (тело, волосы, одежда, аксессуар).
/// В прототипе v2 на экране берётся архетипический спрайт `outfit % 5`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Look { pub body: u8, pub hair: u8, pub outfit: u8, pub acc: u8 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Speech { pub text: String, pub t: u32 }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Rival {
    pub id: u32,
    pub name: String,
    pub personality: String,
    pub look: Look,
    pub profession: String,
    pub p: Player,
    pub assets: Vec<Owned>,
    pub max_tier: u8,
    pub ev: EventState,
    pub pending: Option<PendingEvent>,
    pub stats: Stats,
    pub last: TickSummary,
    pub countries_hold: u32,
    pub won: bool,
    pub bankrupt: bool,
    pub next_id: u32,
    pub speech: Option<Speech>,
}

impl Rival {
    pub fn net_worth(&self) -> f64 {
        self.p.cash - self.p.card
            + self.assets.iter().map(|a| a.value - a.loan).sum::<f64>()
            + self.p.liabilities.iter().map(|l| l.value - l.balance).sum::<f64>()
    }
    pub fn lv(&self) -> f64 {
        self.p.living + self.p.child_cost + self.p.liabilities.iter().map(|l| if l.left > 0 { l.payment } else { 0.0 } + l.upkeep).sum::<f64>()
    }
}

pub const SAVE_VERSION: u32 = 1;
