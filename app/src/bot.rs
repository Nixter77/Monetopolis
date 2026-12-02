//! «Жадный» бот (GDD §3.1): каждый тик с вероятностью `activity` покупает актив наивысшего
//! доступного тира, который может себе позволить (резерв 2×ЛР, кредит по максимуму),
//! при полных слотах продаёт самый мелкий актив, если новый — выше тиром.
//! Используется в tools/balance_sim и в тестах.
use crate::economy::Action;
use crate::model::State;
use crate::rng::{hash01, K_BOT};
use crate::GameData;

#[derive(Debug, Clone, Copy)]
pub struct BotCfg { pub activity: f64, pub reserve_lv: f64, pub use_loans: bool, pub refinance: bool, pub upgrade: bool }

impl Default for BotCfg { fn default() -> Self { BotCfg { activity: 0.35, reserve_lv: 2.0, use_loans: true, refinance: false, upgrade: false } } }

/// Ход бота на текущем тике. Возвращает true, если что-то купил или улучшил.
pub fn act(s: &mut State, d: &GameData, cfg: &BotCfg) -> bool { act_seeded(s, d, cfg, 0) }

/// Как `act`, но бросок активности солит `actor` (у соперников — их id, чтобы не ходить хором).
pub fn act_seeded(s: &mut State, d: &GameData, cfg: &BotCfg, actor: u64) -> bool {
    // события с выбором: L1 — принять (купит в этом же ходе), C10 — платить взнос, если хватает, L8 — принять
    if let Some(p) = s.pending.clone() {
        let accept = p.needs_choice;
        let _ = s.apply(d, Action::ResolveEvent { accept });
    }
    if cfg.refinance {
        let ids: Vec<u32> = s.assets.iter().map(|a| a.id).collect();
        for id in ids {
            let a = s.asset(id).unwrap().clone();
            if s.refi_amount(d, &a) > 0.05 * a.value { let _ = s.apply(d, Action::Refinance { asset_id: id }); }
        }
    }
    let special = s.market.iter().position(|l| l.special);
    if special.is_none() && hash01(s.seed, s.t, actor, K_BOT) >= cfg.activity { return false; }
    let frac = if cfg.use_loans { 1.0 } else { 0.0 };
    let reserve = cfg.reserve_lv * s.lv();
    // кандидаты: сначала спецпредложение, затем по убыванию тира, внутри тира — по цене убыв.
    let mut order: Vec<usize> = (0..s.market.len()).collect();
    order.sort_by(|&a, &b| {
        let (x, y) = (&s.market[a], &s.market[b]);
        y.special.cmp(&x.special).then(y.tier.cmp(&x.tier)).then(y.ask.total_cmp(&x.ask))
    });

    if cfg.upgrade && !s.assets.is_empty() {
        let mut best_up: Option<(u32, u8, f64)> = None;
        for a in &s.assets {
            if let Ok(q) = s.quote_upgrade(d, a.id) {
                if q.cost + reserve <= s.p.cash {
                    let roi = (q.cf_after - q.cf_before) / q.cost.max(1.0);
                    if best_up.map_or(true, |(_, bt, br)| a.tier > bt || (a.tier == bt && roi > br)) {
                        best_up = Some((a.id, a.tier, roi));
                    }
                }
            }
        }
        if let Some((up_id, up_tier, up_roi)) = best_up {
            let slots_full = s.assets.len() >= s.slots(d);
            let mut best_buy: Option<(u8, bool, f64)> = None;
            for &i in &order {
                let l = &s.market[i];
                if !s.tier_open(d, l.tier) { continue; }
                let Ok(q) = s.quote_buy(d, i, frac) else { continue };
                let ok_cash = if !slots_full {
                    q.cash_needed + reserve <= s.p.cash
                } else if let Some(sm) = s.assets.iter().filter(|a| a.tier < l.tier && s.t >= a.locked_until)
                    .min_by(|a, b| a.tier.cmp(&b.tier).then(a.value.total_cmp(&b.value))) {
                    s.p.cash + s.quote_sell(d, sm).proceeds >= q.cash_needed + reserve
                } else {
                    false
                };
                if ok_cash {
                    let roi = q.cashflow / q.cash_needed.max(1.0);
                    best_buy = Some((l.tier, l.special, roi));
                    break;
                }
            }
            let prefer_buy = best_buy.map_or(false, |(l_tier, l_spec, l_roi)| {
                l_spec || l_tier > up_tier || (!slots_full && up_roi < l_roi * 0.95)
            });
            if !prefer_buy && s.apply(d, Action::Upgrade { asset_id: up_id }).is_ok() {
                return true;
            }
        }
    }

    for i in order {
        let tier = s.market[i].tier;
        if !s.tier_open(d, tier) { continue; }
        if tier == 8 && s.countries() >= d.bal.rules.max_countries { continue; }
        let Ok(q) = s.quote_buy(d, i, frac) else { continue };
        if q.cash_needed + reserve > s.p.cash { continue; }
        if s.assets.len() >= s.slots(d) {
            // продать самый мелкий (если он ниже тиром, не заблокирован и сделка пройдёт по DSR/кэшу)
            let smallest = s.assets.iter()
                .filter(|a| a.tier < tier && s.t >= a.locked_until && s.can_trade_in(d, a.id, i, frac).is_ok())
                .min_by(|a, b| a.tier.cmp(&b.tier).then(a.value.total_cmp(&b.value))).map(|a| a.id);
            match smallest { Some(id) => { let _ = s.apply(d, Action::Sell { asset_id: id }); } None => continue }
            // после продажи индексы рынка не меняются
            if s.p.cash < q.cash_needed + reserve { return false; }
        }
        if s.apply(d, Action::Buy { listing: i, loan_frac: frac }).is_ok() { return true; }
    }
    false
}
