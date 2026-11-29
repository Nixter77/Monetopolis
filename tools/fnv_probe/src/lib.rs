//! Тот же забег, что тест replay_all_actions_fnv_stable: учитель, сид 3, без соперников.
use rdg_core::bot::{self, BotCfg};
use rdg_core::economy::Action;
use rdg_core::save::state_fnv;
use rdg_core::{GameData, State};

pub fn pin_fnv() -> u64 {
    let d = GameData::load_embedded().expect("данные");
    let cfg = BotCfg { activity: 1.0, reserve_lv: 0.0, use_loans: true, upgrade: true, refinance: true };
    let mut s = State::new(&d, "teacher", 3);
    let mut did_repay = false;
    let mut did_sell = false;
    for _ in 0..280 {
        bot::act(&mut s, &d, &cfg);
        let blocked = s.pending.as_ref().map_or(false, |p| p.needs_choice);
        if !blocked && !did_repay {
            if let Some(id) = s.assets.iter().find(|a| a.loan > 1.0).map(|a| a.id) {
                if s.p.cash > 20.0 && s.apply(&d, Action::Repay { asset_id: id, amount: 15.0 }).is_ok() {
                    did_repay = true;
                }
            }
        }
        if !blocked && !did_sell && s.t >= 12 {
            if let Some(id) = s.assets.iter().find(|a| s.t >= a.locked_until).map(|a| a.id) {
                if s.assets.len() >= 2 && s.apply(&d, Action::Sell { asset_id: id }).is_ok() {
                    did_sell = true;
                }
            }
        }
        if s.pending.as_ref().map_or(false, |p| !p.needs_choice) {
            s.pending = None;
        }
        if s.bankrupt {
            break;
        }
        s.tick(&d);
    }
    if s.pending.as_ref().map_or(false, |p| p.needs_choice) {
        let _ = s.apply(&d, Action::ResolveEvent { accept: true });
    }
    if s.pending.as_ref().map_or(false, |p| !p.needs_choice) {
        s.pending = None;
    }
    state_fnv(&s)
}

#[no_mangle]
pub extern "C" fn rdg_pin_fnv() -> u64 {
    pin_fnv()
}
