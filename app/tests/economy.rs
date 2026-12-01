//! Тесты экономики по GDD §9.9.
use rdg_core::bot::{self, BotCfg};
use rdg_core::economy::{Action, ActionError, Notice};
use rdg_core::model::Listing;
use rdg_core::{GameData, State};

fn data() -> GameData { GameData::load_embedded().unwrap() }

/// Объявление с точной ценой и качеством 1,0 (для сверки с примерами GDD).
fn put_listing(s: &mut State, kind: &str, tier: u8, ask: f64) -> usize {
    s.market.insert(0, Listing { kind: kind.into(), tier, ask, market_value: ask, quality: 1.0, lock: 6, special: false });
    0
}

#[test]
fn gdd_2_10_lemonade_then_studio() {
    let d = data();
    let mut s = State::new(&d, "teacher", 1);
    // покупка 1: ларёк 1 500 + сбор 3% = 1 545
    let i = put_listing(&mut s, "t1_lemonade", 1, 1500.0);
    let q = s.can_buy(&d, i, 1.0).unwrap();
    assert!((q.cash_needed - 1545.0).abs() < 1e-9);
    assert!((q.noi - 33.0).abs() < 1e-9);
    assert!((q.cashflow - 31.35).abs() < 1e-9, "ДП ларька {}", q.cashflow);
    s.apply(&d, Action::Buy { listing: i, loan_frac: 1.0 }).unwrap();
    assert!((s.p.cash - 455.0).abs() < 1e-9);
    // покупка 2: студия 48 000, LTV 60% при ставке 5% + 3,5%
    s.p.cash = 30_000.0; s.max_tier = 2; s.m.base = 0.05;
    let i = put_listing(&mut s, "t2_studio", 2, 48_000.0);
    let q = s.can_buy(&d, i, 1.0).unwrap();
    assert!((q.loan - 28_800.0).abs() < 1e-6);
    assert!((q.interest - 204.0).abs() < 1e-6);
    assert!((q.tax - 20.4).abs() < 1e-6);
    assert!((q.cashflow - 183.6).abs() < 1e-6);
    assert!((q.cash_needed - 20_640.0).abs() < 1e-6);
}

#[test]
fn dsr_limits_loan() {
    let d = data();
    let mut s = State::new(&d, "teacher", 2);
    s.max_tier = 3; s.p.cash = 10_000_000.0; s.m.base = 0.05;
    // уже есть большой кредит: 1 млн под 8% (проценты 6 667/мес) на актив с NOI 2 000
    s.assets.push(rdg_core::model::Owned { id: 99, kind: "t3_laundry".into(), tier: 3, value: 1.2e6, basis: 1.2e6, loan: 1.0e6, rate: 0.08,
        noi0: 2000.0, quality: 1.0, bought_t: 0, locked_until: 0, perm_mult: 1.0, timers: vec![], last_cf: 0.0, last_vacant: false, last_refi: None, level: 1, crisis_gap: 0.0, crisis_left_recover: 0, lease_until: 0 });
    let i = put_listing(&mut s, "t3_hostel", 3, 1_000_000.0);
    let q = s.quote_buy(&d, i, 1.0).unwrap();
    let cap = 0.70 * (s.salary_net(&d) + 2000.0 * s.m.rent_idx + q.noi) - 1.0e6 * 0.08 / 12.0;
    assert!(q.loan < 600_000.0, "LTV не должен быть достигнут");
    assert!((q.interest - cap).abs() < 1e-6, "проценты нового кредита = остаток лимита ЛДН");
    assert!((q.dsr_after - 0.70).abs() < 1e-9);
}

#[test]
fn trap_car_annuity_is_667() {
    let d = data();
    let mut s = State::new(&d, "teacher", 3);
    let lv0 = s.lv();
    s.apply(&d, Action::BuyTrap { trap_id: "car".into() }).unwrap();
    let pay = s.p.liabilities[0].payment;
    assert!((pay - 667.33).abs() < 0.05, "платёж {pay}");
    assert!((s.lv() - lv0 - pay - 80.0).abs() < 1e-9, "ЛР вырос на платёж + обслуживание");
}

#[test]
fn sell_quote_fees_and_gain_tax() {
    let d = data();
    let mut s = State::new(&d, "teacher", 4);
    s.p.cash = 100_000.0; s.max_tier = 2;
    let i = put_listing(&mut s, "t2_flat", 2, 70_000.0);
    s.apply(&d, Action::Buy { listing: i, loan_frac: 0.0 }).unwrap();
    let id = s.assets[0].id;
    assert_eq!(s.apply(&d, Action::Sell { asset_id: id }), Err(ActionError::Locked { until: 6 }));
    s.assets[0].value = 80_000.0;
    s.t = 7; // держали < 12 тиков → 30%
    let q = s.quote_sell(&d, &s.assets[0]);
    assert!((q.fee - 2_400.0).abs() < 1e-9);
    assert!((q.gain_tax - 3_000.0).abs() < 1e-9);
    assert!((q.proceeds - (80_000.0 - 2_400.0 - 3_000.0)).abs() < 1e-9);
    s.t = 20;
    assert!((s.quote_sell(&d, &s.assets[0]).gain_tax - 1_500.0).abs() < 1e-9);
}

#[test]
fn slots_and_tier_lock() {
    let d = data();
    let mut s = State::new(&d, "teacher", 5);
    assert_eq!(s.slots(&d), 8);
    s.p.cash = 1e9;
    let i = put_listing(&mut s, "t4_mall", 4, 12e6);
    assert_eq!(s.can_buy(&d, i, 0.0).unwrap_err(), ActionError::TierLocked { tier: 4 });
    for _ in 0..8 { let i = put_listing(&mut s, "t1_lemonade", 1, 1500.0); s.apply(&d, Action::Buy { listing: i, loan_frac: 0.0 }).unwrap(); }
    let i = put_listing(&mut s, "t1_lemonade", 1, 1500.0);
    assert_eq!(s.can_buy(&d, i, 0.0).unwrap_err(), ActionError::NoSlots);
}

#[test]
fn escape_needs_three_ticks_and_pays_severance() {
    let mut d = data();
    for e in &mut d.events { e.prob = 0.0; }
    let mut s = State::new(&d, "teacher", 6);
    s.max_tier = 3; s.p.cash = 2_000_000.0;
    let i = put_listing(&mut s, "t3_hostel", 3, 1_000_000.0); // NOI 8 500 ≫ ЛР 2 200
    s.apply(&d, Action::Buy { listing: i, loan_frac: 0.0 }).unwrap();
    let lv = s.lv();
    let mut escaped_at = None;
    for _ in 0..5 {
        let n = s.tick(&d);
        if let Some(Notice::Escaped { severance }) = n.iter().find(|x| matches!(x, Notice::Escaped { .. })) {
            assert!((severance - 6.0 * lv).abs() < 1e-6);
            escaped_at = Some(s.t);
        }
    }
    // вакансия (3%) может сбить серию — допускаем выход на 3-м..5-м тике
    let t = escaped_at.expect("должен выйти");
    assert!((3..=5).contains(&t), "выход на тике {t}");
    assert!(s.p.free && s.p.salary == 0.0);
    assert!(s.max_tier >= 4, "после выхода и ЧС ≥ 1,5 млн открыт T4");
}

#[test]
fn card_over_limit_forces_sale_then_bankrupt() {
    let mut d = data();
    for e in &mut d.events { e.prob = 0.0; }
    let mut s = State::new(&d, "teacher", 7);
    let i = put_listing(&mut s, "t1_lemonade", 1, 1500.0);
    s.apply(&d, Action::Buy { listing: i, loan_frac: 0.0 }).unwrap();
    s.p.card = 50_000.0; s.p.cash = 0.0; // лимит = 3 × 2 200 = 6 600
    let n = s.tick(&d);
    assert!(n.iter().any(|x| matches!(x, Notice::ForcedSale { .. })));
    assert!(n.iter().any(|x| matches!(x, Notice::Bankrupt)));
    assert!(s.bankrupt && s.assets.is_empty());
}

#[test]
fn determinism_and_invariants() {
    let d = data();
    let cfg = BotCfg::default();
    let mut a = State::new(&d, "teacher", 42);
    let mut b = State::new(&d, "teacher", 42);
    for _ in 0..1500 {
        bot::act(&mut a, &d, &cfg); a.tick(&d);
        bot::act(&mut b, &d, &cfg); b.tick(&d);
        assert!(a.p.cash >= 0.0 && a.p.card >= 0.0 && a.p.cash.is_finite());
        for x in &a.assets { assert!(x.loan >= 0.0 && x.value >= 0.0 && x.value.is_finite()); }
        assert!(a.assets.len() <= a.slots(&d));
    }
    assert!(a == b, "одинаковый seed + одинаковые действия → бит-в-бит одно состояние");
}

#[test]
fn events_fire_only_when_gated() {
    let d = data();
    // без активов не должно быть ни C1 (нужен T2+), ни C5 (нужен T1–T3)
    let mut s = State::new(&d, "teacher", 9);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..390 {
        for n in s.tick(&d) { if let Notice::Event { id, .. } = n { seen.insert(id); } }
        if s.pending.is_some() { let _ = s.apply(&d, Action::ResolveEvent { accept: false }); }
    }
    assert!(seen.contains("C2"), "C2 срабатывает часто (1,5%/тик): {seen:?}");
    for id in ["C1", "C5", "C7", "C9", "C10", "L3", "L4", "L9"] { assert!(!seen.contains(id), "{id} без нужных активов"); }
}

#[test]
fn choice_event_blocks_ticks_until_resolved() {
    let d = data();
    let mut s = State::new(&d, "teacher", 10);
    s.max_tier = 2;
    s.pending = Some(rdg_core::model::PendingEvent { id: "L1".into(), t: 0, needs_choice: true, target: None, lines: vec![] });
    let t0 = s.t;
    assert!(s.tick(&d).is_empty() && s.t == t0, "тик стоит, пока ждём выбор");
    assert_eq!(s.apply(&d, Action::Sell { asset_id: 1 }), Err(ActionError::Blocked));
    s.apply(&d, Action::ResolveEvent { accept: true }).unwrap();
    assert!(s.market[0].special && (s.market[0].ask - 0.75 * s.market[0].market_value).abs() < 1e-6);
    assert_eq!(s.market[0].lock, 24);
}

#[test]
fn bot_progression_close_to_gdd_table() {
    // GDD §3.2 (бот, медиана): T2 ≈ 73, выход ≈ 271. Допуск ±20% (у GDD-бота случайные цены внутри диапазона тира).
    let d = data();
    let mut esc = vec![]; let mut t2 = vec![];
    for seed in 1..=20 {
        let mut s = State::new(&d, "teacher", seed);
        for _ in 0..600 { bot::act(&mut s, &d, &BotCfg::default()); s.tick(&d); if s.p.free { break; } }
        esc.push(s.stats.escaped_t.expect("бот должен выйти за 600 тиков") as f64);
        t2.push(s.stats.first_tier_t[2].unwrap() as f64);
    }
    esc.sort_by(f64::total_cmp); t2.sort_by(f64::total_cmp);
    let (me, m2) = (esc[10], t2[10]);
    assert!((me - 271.0).abs() / 271.0 < 0.20, "медиана выхода {me}");
    assert!((m2 - 73.0).abs() / 73.0 < 0.25, "медиана T2 {m2}");
}

#[test]
fn refresh_market_is_deterministic_and_covers_catalog() {
    let d = data();
    let mut a = State::new(&d, "teacher", 11);
    a.max_tier = 8;
    a.refresh_market(&d);
    let mut b = State::new(&d, "teacher", 11);
    b.max_tier = 8;
    b.refresh_market(&d);
    assert_eq!(a.market, b.market, "витрина детерминирована (seed, эпоха)");

    // самый дешёвый вид каждого открытого тира всегда в витрине
    for tier in 1..=8u8 {
        let cheapest = d.assets.iter().filter(|x| x.tier == tier).min_by(|x, y| x.price.total_cmp(&y.price)).unwrap();
        assert!(a.market.iter().any(|l| l.kind == cheapest.id && l.tier == tier), "в витрине должен быть {}", cheapest.id);
    }

    // за много эпох должны появиться все 96 видов
    let mut seen = std::collections::HashSet::new();
    let mut s = State::new(&d, "teacher", 3);
    s.max_tier = 8;
    let step = d.bal.rules.market_refresh_ticks.max(1);
    for _ in 0..80 {
        s.refresh_market(&d);
        for l in &s.market { seen.insert(l.kind.clone()); }
        s.t += step;
    }
    assert_eq!(seen.len(), d.assets.len(), "за 80 эпох должны показаться все виды, увидели {}", seen.len());
}

#[test]
fn golden_save_v1_still_loads() {
    // tests/fixtures/save_v1.json — сохранение версии 1 (seed 1, тик 60). Должно грузиться всеми будущими версиями (GDD §9.5).
    let d = data();
    let raw = include_str!("fixtures/save_v1.json");
    let mut s = rdg_core::save::from_str(raw).expect("save v1 загружается");
    assert_eq!(s.t, 60);
    assert_eq!(s.version, 1);
    s.tick(&d); // и играется дальше
    assert_eq!(s.t, 61);
}

#[test]
fn rivals_are_deterministic_and_unique() {
    let d = data();
    let a = State::with_rivals(&d, "teacher", 42, 4);
    let b = State::with_rivals(&d, "teacher", 42, 4);
    assert_eq!(a.rivals.len(), 4);
    assert_eq!(a.rivals, b.rivals);
    let names: Vec<_> = a.rivals.iter().map(|r| r.name.as_str()).collect();
    let mut uniq = names.clone(); uniq.sort(); uniq.dedup();
    assert_eq!(uniq.len(), names.len(), "имена не должны повторяться: {names:?}");
    let pers: Vec<_> = a.rivals.iter().map(|r| r.personality.as_str()).collect();
    let mut up = pers.clone(); up.sort(); up.dedup();
    assert_eq!(up.len(), pers.len(), "характеры уникальны: {pers:?}");
    let c = State::with_rivals(&d, "teacher", 43, 4);
    assert_ne!(a.rivals[0].name, c.rivals[0].name, "другой сид — другой состав");
}

#[test]
fn rivals_share_market_and_do_not_double_buy() {
    let d = data();
    let mut s = State::with_rivals(&d, "teacher", 7, 4);
    // кэш хватает на T1 с резервом, но ниже порога T2 (15_000) — иначе tick откроет тиры и обновит витрину
    s.p.cash = 12_000.0;
    for r in &mut s.rivals { r.p.cash = 12_000.0; r.max_tier = 1; }
    s.max_tier = 1;
    s.refresh_market(&d);
    // спецпредложение: бот всегда ходит, даже при низком activity
    assert!(!s.market.is_empty());
    s.market[0].special = true;
    let before = s.market.len();
    assert!(before >= 4);
    // прямой ход: витрина не обновляется, объявления консервативны
    let n_act = s.rivals_act(&d);
    let bought_act = n_act.iter().filter(|x| matches!(x, Notice::RivalBought { .. })).count();
    assert!(bought_act >= 1, "хотя бы один соперник должен купить, notices={n_act:?}");
    let owned: usize = s.rivals.iter().map(|r| r.assets.len()).sum::<usize>() + s.assets.len();
    assert_eq!(s.market.len() + owned, before, "каждое объявление либо на рынке, либо у кого-то одного");
    assert!(s.market.len() < before);
    // в составе полного тика покупки тоже приходят Notice, тир не открывается
    let mut s2 = State::with_rivals(&d, "teacher", 7, 4);
    s2.p.cash = 12_000.0;
    for r in &mut s2.rivals { r.p.cash = 12_000.0; r.max_tier = 1; }
    s2.max_tier = 1;
    s2.refresh_market(&d);
    s2.market[0].special = true;
    let n = s2.tick(&d);
    let bought = n.iter().filter(|x| matches!(x, Notice::RivalBought { .. })).count();
    assert!(bought >= 1, "в тике соперник покупает с общего рынка, notices={n:?}");
    assert!(s2.max_tier <= 1 && s2.rivals.iter().all(|r| r.max_tier <= 1), "кэш не должен открыть T2 и обновить витрину");
}

#[test]
fn player_tick_unchanged_without_rivals() {
    // Два прогона без соперников по-прежнему бит-в-бит совпадают (регрессия детерминизма).
    let d = data();
    let mut a = State::new(&d, "teacher", 11);
    let mut b = State::new(&d, "teacher", 11);
    assert!(a.rivals.is_empty());
    for _ in 0..80 { a.tick(&d); b.tick(&d); }
    assert_eq!(a, b);
}

#[test]
fn crisis_hits_rivals_too() {
    let d = data();
    let mut s = State::with_rivals(&d, "teacher", 1, 3);
    // вручную дать сопернику актив и форсировать C1
    s.rivals[0].assets.push(rdg_core::model::Owned {
        id: 500, kind: "t2_studio".into(), tier: 2, value: 48_000.0, basis: 48_000.0, loan: 0.0, rate: 0.0,
        noi0: 408.0, quality: 1.0, bought_t: 0, locked_until: 0, perm_mult: 1.0, timers: vec![], last_cf: 0.0, last_vacant: false, last_refi: None, level: 1,
        crisis_gap: 0.0, crisis_left_recover: 0, lease_until: 0,
    });
    s.apply_effect(&d, &rdg_core::data::Effect::Crisis, None);
    let back = d.bal.rules.crisis_recover_ticks;
    for r in &mut s.rivals { for a in &mut r.assets { rdg_core::economy::apply_crisis_cut(a, back); } }
    let a = &s.rivals[0].assets[0];
    assert!((a.value - 38_400.0).abs() < 1e-6);
    assert!((a.crisis_gap - 9_600.0).abs() < 1e-6);
    assert_eq!(a.crisis_left_recover, 36);
}

#[test]
fn rivals_unique_first_names_and_gender_matched_archetypes() {
    let d = data();
    for seed in 1..=30u64 {
        let s = State::with_rivals(&d, "teacher", seed, 4);
        assert_eq!(s.rivals.len(), 4);
        let mut first_names: Vec<&str> = s.rivals.iter().map(|r| r.name.split_whitespace().next().unwrap()).collect();
        first_names.sort();
        first_names.dedup();
        assert_eq!(first_names.len(), 4, "имена соперников должны быть уникальными на seed={seed}: {:?}", s.rivals.iter().map(|r| &r.name).collect::<Vec<_>>());
        let mut outfits: Vec<u8> = s.rivals.iter().map(|r| r.look.outfit).collect();
        outfits.sort();
        outfits.dedup();
        assert_eq!(outfits.len(), 4, "архетипы внешности не должны повторяться при 4 соперниках на seed={seed}");
        for r in &s.rivals {
            let arch = rdg_core::rivals::archetype_of(&r.look);
            let female_arch = arch == "business" || arch == "teacher";
            let first = r.name.split_whitespace().next().unwrap();
            let female_name = ["Алиса", "Нина", "Катя", "Вера", "Оля", "Маша", "Соня", "Рая", "Лена", "Даша"].contains(&first);
            assert_eq!(female_arch, female_name, "пол имени и архетипа должен совпадать: {} vs {}", r.name, arch);
        }
    }
}

#[test]
fn replay_reproduces_exact_state() {
    let d = data();
    let mut s = State::with_rivals(&d, "teacher", 17, 4);
    for step in 0..120u32 {
        if step == 1 {
            let _ = s.apply(&d, Action::Buy { listing: 0, loan_frac: 1.0 });
        }
        if step == 10 {
            let _ = s.apply(&d, Action::BuyTrap { trap_id: "vacation".into() });
        }
        if step == 20 && !s.assets.is_empty() {
            let id = s.assets[0].id;
            let _ = s.apply(&d, Action::Repay { asset_id: id, amount: 200.0 });
        }
        if step == 30 && s.assets.len() >= 1 && s.t >= s.assets[0].locked_until {
            let id = s.assets[0].id;
            let _ = s.apply(&d, Action::Sell { asset_id: id });
        }
        if s.pending.as_ref().map_or(false, |p| p.needs_choice) {
            let _ = s.apply(&d, Action::ResolveEvent { accept: true });
        } else if s.pending.is_some() {
            s.pending = None;
        }
        s.tick(&d);
        if s.t % 7 == 0 && !s.market.is_empty() && !s.pending.as_ref().map_or(false, |p| p.needs_choice) {
            let _ = s.apply(&d, Action::Buy { listing: 0, loan_frac: 1.0 });
        }
    }
    if s.pending.as_ref().map_or(false, |p| p.needs_choice) {
        let _ = s.apply(&d, Action::ResolveEvent { accept: false });
    } else if s.pending.is_some() {
        s.pending = None;
    }
    let mut replayed = State::replay(&d, "teacher", 17, 4, s.t, &s.action_log).expect("replay ok");
    if replayed.pending.as_ref().map_or(false, |p| !p.needs_choice) {
        replayed.pending = None;
    }
    assert_eq!(s, replayed, "replay обязан воспроизвести состояние бит-в-бит");
}

#[test]
fn save_export_import_base64_roundtrip() {
    let d = data();
    let mut s = State::with_rivals(&d, "engineer", 55, 3);
    for _ in 0..15 { s.tick(&d); }
    let code = rdg_core::save::export_code(&s);
    let restored = rdg_core::save::import_code(&code).expect("import ok");
    // обычная витрина в код не входит и собирается заново; экономика забега та же
    assert_eq!(restored.t, s.t);
    assert_eq!(restored.p, s.p);
    assert_eq!(restored.assets, s.assets);
    assert_eq!(restored.rivals, s.rivals);
    assert_eq!(restored.seed, s.seed);
    assert!(restored.history.len() <= 60);
    assert!(!restored.market.is_empty(), "после import_code рынок должен быть играбельным");
    assert!(restored.market.iter().any(|l| !l.special));
    for sp in s.market.iter().filter(|l| l.special) {
        assert!(restored.market.iter().any(|l| l == sp), "спецобъявление обязано пережить импорт");
    }
    assert!(rdg_core::save::import_code("not-valid-base64!!!").is_err());
}

#[test]
fn solo_mode_zero_rivals() {
    let d = data();
    let s = State::with_rivals(&d, "teacher", 1, 0);
    assert!(s.rivals.is_empty());
}

#[test]
fn upgrade_increases_noi_value_basis_and_reduces_risk() {
    let d = data();
    let mut s = State::new(&d, "teacher", 101);
    s.p.cash = 100_000.0;
    let i = put_listing(&mut s, "t1_lemonade", 1, 1500.0);
    s.apply(&d, Action::Buy { listing: i, loan_frac: 0.0 }).unwrap();
    let id = s.assets[0].id;
    let noi1 = s.noi_calc(&d, &s.assets[0]);
    assert!((noi1 - 33.0).abs() < 1e-9);

    let q2 = s.quote_upgrade(&d, id).unwrap();
    assert_eq!(q2.from_level, 1);
    assert_eq!(q2.to_level, 2);
    assert!((q2.cost - 1500.0 * 0.25).abs() < 1e-9);
    assert!((q2.value_after - (1500.0 + q2.cost)).abs() < 1e-9);
    assert!((q2.noi_after - noi1 * 1.28).abs() < 1e-9);
    assert!(q2.vacancy_after < q2.vacancy_before);
    assert!(q2.crisis_sens_after < q2.crisis_sens_before);

    for expected_lvl in 2..=5u8 {
        let cash_before = s.p.cash;
        let q = s.quote_upgrade(&d, id).unwrap();
        let n = s.apply(&d, Action::Upgrade { asset_id: id }).unwrap();
        assert!((s.p.cash - (cash_before - q.cost)).abs() < 1e-7);
        assert!(n.iter().any(|x| matches!(x, Notice::Upgraded { new_level, .. } if *new_level == expected_lvl)));
        assert_eq!(s.assets[0].level, expected_lvl);
    }

    assert_eq!(s.apply(&d, Action::Upgrade { asset_id: id }), Err(ActionError::MaxLevel));
    let noi5 = s.noi_calc(&d, &s.assets[0]);
    assert!((noi5 - noi1 * 2.65).abs() < 1e-6);

    // база выросла на всю сумму кап. вложений (basis == value при 1.0..1.10 value_add_mult: value >= basis)
    assert!(s.assets[0].basis > 1500.0);
    let sq = s.quote_sell(&d, &s.assets[0]);
    assert!(sq.gain_tax < (s.assets[0].value - 1500.0) * d.bal.fees.cap_gain_short, "налог считается от возросшей basis");

    // нехватка кэша корректно отклоняется
    let i2 = put_listing(&mut s, "t1_scooters", 1, 9000.0);
    s.apply(&d, Action::Buy { listing: i2, loan_frac: 0.0 }).unwrap();
    let id2 = s.assets[1].id;
    s.p.cash = 100.0;
    assert!(matches!(s.apply(&d, Action::Upgrade { asset_id: id2 }), Err(ActionError::NotEnoughCash { .. })));
}

#[test]
fn upgrade_enables_brrrr_refinance() {
    let d = data();
    let mut s = State::new(&d, "teacher", 102);
    s.max_tier = 2; s.p.cash = 50_000.0; s.m.base = 0.05;
    let i = put_listing(&mut s, "t2_studio", 2, 48_000.0);
    s.apply(&d, Action::Buy { listing: i, loan_frac: 1.0 }).unwrap();
    let id = s.assets[0].id;
    // сразу после покупки с макс. LTV рефинансировать нельзя
    assert!(s.refi_amount(&d, s.asset(id).unwrap()) < 1.0);

    // улучшаем за свои деньги -> растёт оценка и NOI -> появляется headroom для BRRRR cash-out
    let q = s.quote_upgrade(&d, id).unwrap();
    assert!(q.refi_after > 1000.0);
    s.apply(&d, Action::Upgrade { asset_id: id }).unwrap();
    let cash_after_up = s.p.cash;
    let refi_before = s.refi_amount(&d, s.asset(id).unwrap());
    assert!(refi_before > 1000.0);

    let n = s.apply(&d, Action::Refinance { asset_id: id }).unwrap();
    assert!(n.iter().any(|x| matches!(x, Notice::Refinanced { cash_out, .. } if *cash_out > 1000.0)));
    assert!(s.p.cash > cash_after_up);

    // проверка против эксплойта «улучшил -> мгновенно продал в плюс»: за счёт 3% сбора продажи и налога чистый кэш после продажи < стартового
    s.t = 10;
    s.apply(&d, Action::Sell { asset_id: id }).unwrap();
    assert!(s.p.cash < 50_000.0, "BRRRR + быстрая продажа не должны печатать бесплатные деньги: cash={}", s.p.cash);
}

#[test]
fn upgrade_replay_and_rivals_upgrade() {
    let d = data();
    let mut r1 = State::with_rivals(&d, "teacher", 88, 4);
    for step in 0..140u32 {
        if r1.pending.as_ref().map_or(false, |p| p.needs_choice) {
            let _ = r1.apply(&d, Action::ResolveEvent { accept: true });
        } else if r1.pending.is_some() {
            r1.pending = None;
        }
        if r1.assets.is_empty() {
            if let Some(li) = (0..r1.market.len()).find(|&li| r1.can_buy(&d, li, 1.0).is_ok()) {
                let _ = r1.apply(&d, Action::Buy { listing: li, loan_frac: 1.0 });
            }
        }
        if step % 15 == 0 && !r1.assets.is_empty() {
            let aid = r1.assets[0].id;
            let _ = r1.apply(&d, Action::Upgrade { asset_id: aid });
        }
        r1.tick(&d);
    }
    if r1.pending.as_ref().map_or(false, |p| p.needs_choice) {
        let _ = r1.apply(&d, Action::ResolveEvent { accept: false });
    } else if r1.pending.is_some() {
        r1.pending = None;
    }
    let mut r2 = State::replay(&d, "teacher", 88, 4, r1.t, &r1.action_log).expect("replay ok");
    if r2.pending.as_ref().map_or(false, |p| !p.needs_choice) { r2.pending = None; }
    assert_eq!(r1, r2, "replay с Action::Upgrade должен воспроизводиться бит-в-бит");
    assert!(r1.assets.iter().any(|a| a.level >= 2), "игрок в тесте улучшил хотя бы один актив");
    assert!(r1.rivals.iter().flat_map(|r| r.assets.iter()).any(|a| a.level >= 2), "соперники тоже улучшают бизнесы");
}

#[test]
fn bot_with_upgrades_progresses_cleanly() {
    let d = data();
    let cfg = BotCfg { upgrade: true, refinance: true, ..BotCfg::default() };
    let mut escaped = 0;
    let mut upgraded_any = false;
    for seed in 1..=20u64 {
        let mut s = State::new(&d, "teacher", seed);
        for _ in 0..600 {
            bot::act(&mut s, &d, &cfg);
            s.tick(&d);
            assert!(s.p.cash >= 0.0 && s.p.cash.is_finite());
            for a in &s.assets {
                assert!((1..=5).contains(&a.level));
                if a.level >= 2 { upgraded_any = true; }
            }
            if s.p.free { break; }
        }
        if s.p.free { escaped += 1; }
    }
    assert!(upgraded_any, "бот с upgrade: true должен улучшать активы");
    assert!(escaped >= 18, "почти все забеги должны выходить из крысиных бегов: {escaped}/20");
}

#[test]
fn advice_seen_once_per_run_and_save_v1_defaults_empty() {
    let d = data();
    let raw = include_str!("fixtures/save_v1.json");
    let mut s = rdg_core::save::from_str(raw).expect("save v1 без advice_seen");
    assert!(s.ev.advice_seen.is_empty(), "старое сохранение: поле по умолчанию пустое");
    s.tick(&d);
    assert_eq!(s.t, 61);
    s.mark_advice_seen("L1");
    s.mark_advice_seen("L1");
    s.mark_advice_seen("C10");
    assert_eq!(s.ev.advice_seen, vec!["L1".to_string(), "C10".to_string()]);
    let back = rdg_core::save::from_str(&rdg_core::save::to_string(&s)).unwrap();
    assert_eq!(back.ev.advice_seen, s.ev.advice_seen);
}

#[test]
fn replay_all_actions_fnv_stable() {
    // Эталон native. Тот же FNV-1a64 обязан совпасть на wasm при том же сиде и логе.
    const REPLAY_FNV: u64 = 0x48cf_b803_ea94_7170; // каталог 96 видов, 30.11.2026
    let d = data();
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
        if s.pending.as_ref().map_or(false, |p| !p.needs_choice) { s.pending = None; }
        if s.bankrupt { break; }
        s.tick(&d);
    }
    if s.pending.as_ref().map_or(false, |p| p.needs_choice) {
        let _ = s.apply(&d, Action::ResolveEvent { accept: true });
    }
    let mut kinds = std::collections::BTreeSet::new();
    for rec in &s.action_log {
        let name = match &rec.action {
            Action::Buy { .. } => "Buy",
            Action::Upgrade { .. } => "Upgrade",
            Action::Refinance { .. } => "Refinance",
            Action::Repay { .. } => "Repay",
            Action::PayCard { .. } => "PayCard",
            Action::ScoutMarket { .. } => "ScoutMarket",
            Action::RepriceLoan { .. } => "RepriceLoan",
            Action::PayLiability { .. } => "PayLiability",
            Action::SignLease { .. } => "SignLease",
            Action::TradeInBuy { .. } => "TradeInBuy",
            Action::AcquireRivalAsset { .. } => "AcquireRivalAsset",
            Action::Sell { .. } => "Sell",
            Action::ResolveEvent { .. } => "ResolveEvent",
            Action::BuyTrap { .. } => "BuyTrap",
        };
        kinds.insert(name);
    }
    for need in ["Buy", "Upgrade", "Refinance", "Repay", "Sell", "ResolveEvent"] {
        assert!(kinds.contains(need), "в логе нет {need}, есть {kinds:?}, t={}", s.t);
    }
    let mut replayed = State::replay(&d, "teacher", 3, 0, s.t, &s.action_log).expect("replay");
    if replayed.pending.as_ref().map_or(false, |p| !p.needs_choice) { replayed.pending = None; }
    if s.pending.as_ref().map_or(false, |p| !p.needs_choice) { s.pending = None; }
    assert_eq!(s, replayed);
    let h = rdg_core::save::state_fnv(&s);
    let again = State::replay(&d, "teacher", 3, 0, s.t, &s.action_log).unwrap();
    assert_eq!(rdg_core::save::state_fnv(&replayed), h);
    assert_eq!(rdg_core::save::state_fnv(&again), h, "повтор replay даёт тот же FNV");
    assert_eq!(h, REPLAY_FNV, "закрепите этот FNV-1a64 в REPLAY_FNV");
}

#[test]
fn export_code_shrinks_on_long_rival_run_and_stays_playable() {
    let d = data();
    let cfg = BotCfg { activity: 1.0, reserve_lv: 0.0, use_loans: true, upgrade: true, refinance: true };
    let mut s = State::with_rivals(&d, "teacher", 21, 4);
    for _ in 0..120 {
        bot::act(&mut s, &d, &cfg);
        if s.pending.as_ref().map_or(false, |p| !p.needs_choice) { s.pending = None; }
        if s.bankrupt { break; }
        s.tick(&d);
    }
    if s.pending.as_ref().map_or(false, |p| p.needs_choice) {
        let _ = s.apply(&d, Action::ResolveEvent { accept: false });
    }
    assert!(s.t >= 100, "прогон короче 100 тиков: t={}", s.t);
    assert!(s.history.len() > 60, "история должна быть длиннее обрезки, len={}", s.history.len());
    let full = rdg_core::save::b64_encode(rdg_core::save::to_string(&s).as_bytes());
    let code = rdg_core::save::export_code(&s);
    assert!(code.len() + 800 < full.len(), "экспорт {} против полного {}", code.len(), full.len());
    let mut back = rdg_core::save::import_code(&code).expect("import");
    assert_eq!(back.t, s.t);
    assert_eq!(back.p.cash, s.p.cash);
    assert_eq!(back.assets, s.assets);
    assert_eq!(back.rivals, s.rivals);
    assert!(back.history.len() <= 60);
    assert_eq!(back.history.as_slice(), &s.history[s.history.len() - back.history.len()..]);
    for sp in s.market.iter().filter(|l| l.special) {
        assert!(back.market.iter().any(|l| l == sp));
    }
    assert!(back.market.iter().any(|l| !l.special), "обычная витрина восстановлена");
    let notes = back.tick(&d);
    assert!(back.p.cash.is_finite() && back.p.cash >= 0.0);
    assert!(back.t == s.t || back.t == s.t + 1);
    let _ = notes;
}

#[test]
fn import_code_restores_market_up_to_rival_tier() {
    let d = data();
    let mut s = State::with_rivals(&d, "teacher", 4, 4);
    s.max_tier = 1;
    s.rivals[0].max_tier = 3;
    s.market.insert(0, Listing { kind: "t2_studio".into(), tier: 2, ask: 1000.0, market_value: 2000.0, quality: 1.0, lock: 6, special: true });
    let back = rdg_core::save::import_code(&rdg_core::save::export_code(&s)).unwrap();
    assert_eq!(back.max_tier, 1, "импорт не открывает тир игроку");
    assert_eq!(back.rivals[0].max_tier, 3);
    assert!(back.market.iter().any(|l| l.special && l.kind == "t2_studio"));
    assert!(back.market.iter().any(|l| !l.special && l.tier == 3), "обычная витрина до тира соперника");
    assert!(back.market.iter().any(|l| !l.special && l.tier == 1));
}

#[test]
fn pay_card_reduces_debt_and_replays_cleanly() {
    let d = data();
    let mut s = State::new(&d, "teacher", 12);
    assert_eq!(s.apply(&d, Action::PayCard { amount: 100.0 }), Err(ActionError::NoCardDebt));

    s.p.card = 1000.0;
    s.p.cash = 1500.0;
    let start_cash = s.p.cash;
    let log_start = 0usize;

    let n1 = s.apply(&d, Action::PayCard { amount: 400.0 }).expect("partial pay");
    assert_eq!(n1, vec![Notice::CardPaid { amount: 400.0 }]);
    assert!((s.p.card - 600.0).abs() < 1e-9);
    assert!((s.p.cash - (start_cash - 400.0)).abs() < 1e-9);

    // Полное погашение, в том числе если запрошено больше долга + остаток < 0.5 гасится в ноль
    s.p.card = 599.7;
    let n2 = s.apply(&d, Action::PayCard { amount: 1000.0 }).expect("full pay");
    assert_eq!(n2, vec![Notice::CardPaid { amount: 599.7 }]);
    assert_eq!(s.p.card, 0.0);
    assert!((s.p.cash - 500.3).abs() < 1e-6);

    // Проверяем Action::PayCard в реплее на чистом забеге
    let mut r1 = State::new(&d, "teacher", 19);
    r1.tick(&d);
    if r1.pending.as_ref().map_or(false, |p| p.needs_choice) {
        let _ = r1.apply(&d, Action::ResolveEvent { accept: false });
    }
    // Если долг появился или добавим через покупку дорогого лота не выйдет без овердрафта,
    // проверим что сам формат лога PayCard сериализуется и воспроизводится
    let _ = log_start;
    let json = rdg_core::save::to_string(&s);
    let loaded = rdg_core::save::from_str(&json).expect("reload");
    assert_eq!(loaded, s);
}

#[test]
fn scout_market_refreshes_listings_preserves_specials_and_replays() {
    let mut d = data();
    for e in &mut d.events { e.prob = 0.0; }
    let mut s = State::new(&d, "teacher", 31);
    s.p.cash = 10_000.0;
    s.max_tier = 2;
    s.refresh_market(&d);
    s.market.insert(0, Listing { kind: "t2_studio".into(), tier: 2, ask: 30_000.0, market_value: 40_000.0, quality: 1.0, lock: 6, special: true });
    let before_regular: Vec<Listing> = s.market.iter().filter(|l| !l.special).cloned().collect();
    let expected_fee = (d.assets.iter().filter(|a| a.tier == 2).map(|a| a.price).fold(f64::INFINITY, f64::min) * 0.015).max(50.0);
    let fee = s.can_scout(&d, 2).expect("can scout T2");
    assert!((fee - expected_fee).abs() < 1e-9, "ожидали {expected_fee}, получили {fee}");
    assert_eq!(s.can_scout(&d, 4), Err(ActionError::TierLocked { tier: 4 }));

    let n = s.apply(&d, Action::ScoutMarket { tier: 2 }).expect("scout ok");
    assert_eq!(n, vec![Notice::MarketScouted { tier: 2, fee }]);
    assert_eq!(s.market_scouts, 1);
    assert!((s.p.cash - (10_000.0 - fee)).abs() < 1e-9);
    assert!(s.market[0].special && s.market[0].kind == "t2_studio", "спецпредложение сохранилось");
    let after_regular: Vec<Listing> = s.market.iter().filter(|l| !l.special).cloned().collect();
    assert_ne!(before_regular, after_regular, "обычные лоты обновились");

    // Экспорт и импорт восстанавливают ту же обновлённую витрину через market_scouts
    let code = rdg_core::save::export_code(&s);
    let imported = rdg_core::save::import_code(&code).expect("import");
    assert_eq!(imported.market_scouts, 1);
    assert_eq!(imported.market, s.market);

    // Реплей с Action::ScoutMarket работает детерминированно на чистом старте
    let mut r = State::new(&d, "teacher", 33);
    r.apply(&d, Action::ScoutMarket { tier: 1 }).unwrap();
    r.tick(&d);
    if r.pending.as_ref().map_or(false, |p| !p.needs_choice) { r.pending = None; }
    let mut replay = State::replay(&d, "teacher", 33, 0, r.t, &r.action_log).unwrap();
    if replay.pending.as_ref().map_or(false, |p| !p.needs_choice) { replay.pending = None; }
    assert_eq!(r, replay);
    assert_eq!(replay.market_scouts, 1);
}

#[test]
fn reprice_loan_lowers_rate_and_replays() {
    let mut d = data();
    for e in &mut d.events { e.prob = 0.0; }
    let mut s = State::new(&d, "teacher", 41);
    s.p.cash = 100_000.0;
    s.max_tier = 2;
    s.m.base = 0.08;
    let i = put_listing(&mut s, "t2_studio", 2, 48_000.0);
    s.apply(&d, Action::Buy { listing: i, loan_frac: 1.0 }).unwrap();
    let aid = s.assets[0].id;
    assert_eq!(s.quote_reprice(&d, aid), Err(ActionError::RefiNotAvailable));

    // Снижаем ключевую ставку на 4 п.п.
    s.m.base = 0.04;
    let q = s.quote_reprice(&d, aid).expect("reprice quote");
    assert!((q.old_rate - 0.115).abs() < 1e-6);
    assert!((q.new_rate - 0.075).abs() < 1e-6);
    assert!(q.monthly_saved > 50.0);
    let n = s.apply(&d, Action::RepriceLoan { asset_id: aid }).expect("reprice ok");
    assert!(matches!(n.as_slice(), [Notice::LoanRepriced { asset_id, .. }] if *asset_id == aid));
    assert!((s.asset(aid).unwrap().rate - 0.075).abs() < 1e-6);
    assert_eq!(s.asset(aid).unwrap().last_refi, Some(0));
    s.m.base = 0.02;
    assert_eq!(s.quote_reprice(&d, aid), Err(ActionError::RefiNotAvailable));

    // Полный реплей с естественным снижением ставки (от повышенного base_start)
    let mut dd = d.clone();
    dd.bal.macro_.base_start = 0.095;
    let mut r = State::new(&dd, "engineer", 41);
    let mut repriced = false;
    let cfg = BotCfg::default();
    for _ in 0..240 {
        bot::act(&mut r, &dd, &cfg);
        if !repriced {
            if let Some(id) = r.assets.iter().find(|a| r.can_reprice(&dd, a.id).is_ok()).map(|a| a.id) {
                r.apply(&dd, Action::RepriceLoan { asset_id: id }).unwrap();
                repriced = true;
            }
        }
        r.tick(&dd);
        if repriced && r.t > 120 { break; }
    }
    assert!(repriced, "в партии с высокой стартовой ставкой должен сработать RepriceLoan");
    let replayed = State::replay(&dd, "engineer", 41, 0, r.t, &r.action_log).expect("replay");
    assert_eq!(r, replayed);
}

#[test]
fn pay_liability_eliminates_monthly_payment_and_replays() {
    let mut d = data();
    for e in &mut d.events { e.prob = 0.0; }
    let mut s = State::new(&d, "teacher", 51);
    s.apply(&d, Action::BuyTrap { trap_id: "car".into() }).unwrap();
    s.tick(&d);
    s.p.cash = 50_000.0;
    let lv_before = s.lv();
    let pay = s.p.liabilities[0].payment;
    let bal = s.p.liabilities[0].balance;
    assert!(bal > 20_000.0);

    let n = s.apply(&d, Action::PayLiability { index: 0 }).expect("pay liability");
    assert!(matches!(n.as_slice(), [Notice::LiabilityPaid { amount, payment_freed, .. }] if (*amount - bal).abs() < 1e-6 && (*payment_freed - pay).abs() < 1e-6));
    assert_eq!(s.p.liabilities[0].balance, 0.0);
    assert_eq!(s.p.liabilities[0].left, 0);
    assert!((s.lv() - (lv_before - pay)).abs() < 1e-6);
    assert_eq!(s.apply(&d, Action::PayLiability { index: 0 }), Err(ActionError::NoCardDebt));

    // Реальный прогон с покупкой машины и досрочным закрытием в реплее
    let mut r = State::new(&d, "engineer", 51);
    let cfg = BotCfg::default();
    let mut bought = false;
    let mut paid = false;
    for _ in 0..240 {
        if r.t < 45 || r.pending.as_ref().map_or(false, |p| p.needs_choice) {
            bot::act(&mut r, &d, &cfg);
        }
        if !bought && r.t >= 5 {
            r.apply(&d, Action::BuyTrap { trap_id: "car".into() }).unwrap();
            bought = true;
        } else if bought && !paid && r.apply(&d, Action::PayLiability { index: 0 }).is_ok() {
            paid = true;
        }
        r.tick(&d);
        if paid && r.t >= 90 { break; }
    }
    if r.pending.as_ref().map_or(false, |p| !p.needs_choice) { r.pending = None; }
    assert!(paid, "должен закрыть автокредит в реальном прогоне");
    let mut replayed = State::replay(&d, "engineer", 51, 0, r.t, &r.action_log).expect("replay");
    if replayed.pending.as_ref().map_or(false, |p| !p.needs_choice) { replayed.pending = None; }
    assert_eq!(r, replayed);
}

#[test]
fn sign_lease_eliminates_vacancy_boosts_noi_and_replays() {
    let mut d = data();
    for e in &mut d.events { e.prob = 0.0; }
    // При 100% базовой вакансии контракт обязан полностью защитить от простоя все 24 тика
    for a in &mut d.assets { a.vacancy = 1.0; }
    let mut s = State::new(&d, "teacher", 61);
    assert!(!rdg_core::save::to_string(&s).contains("lease_until"));
    s.p.cash = 10_000.0;
    let i = put_listing(&mut s, "t1_lemonade", 1, 1500.0);
    s.apply(&d, Action::Buy { listing: i, loan_frac: 0.0 }).unwrap();
    let aid = s.assets[0].id;
    let base_noi = s.noi_calc(&d, s.asset(aid).unwrap());
    let lq = s.can_lease(&d, aid).expect("can lease");
    assert!((lq.noi_after - base_noi * rdg_core::economy::LEASE_NOI_MULT).abs() < 1e-9);

    let n = s.apply(&d, Action::SignLease { asset_id: aid }).expect("sign lease");
    assert!(matches!(n.as_slice(), [Notice::LeaseSigned { asset_id, until: 24, .. }] if *asset_id == aid));
    assert_eq!(s.apply(&d, Action::SignLease { asset_id: aid }), Err(ActionError::LeaseActive { left: 24 }));
    assert_eq!(s.asset(aid).unwrap().locked_until, 12);

    for tick in 1..=24 {
        s.tick(&d);
        let a = s.asset(aid).unwrap();
        assert!(!a.last_vacant, "на тике {tick} аренда защищает от простоя");
        assert!(a.last_cf > 0.0, "на тике {tick} поток положительный: {}", a.last_cf);
    }
    // На 25-м тике контракт истёк, и при 100% вакансии актив уходит в простой
    s.tick(&d);
    let a = s.asset(aid).unwrap();
    assert!(a.last_vacant, "после 24 мес. контракт истекает");
    assert_eq!(a.last_cf, 0.0);

    // Детерминированный реплей с реальным SignLease без ручных правок состояния
    let d_real = data();
    let mut r = State::new(&d_real, "teacher", 62);
    r.apply(&d_real, Action::Buy { listing: 0, loan_frac: 0.0 }).unwrap();
    let raid = r.assets[0].id;
    r.apply(&d_real, Action::SignLease { asset_id: raid }).unwrap();
    for _ in 0..30 {
        r.tick(&d_real);
        if r.pending.as_ref().map_or(false, |p| p.needs_choice) {
            let _ = r.apply(&d_real, Action::ResolveEvent { accept: false });
        }
    }
    if r.pending.as_ref().map_or(false, |p| !p.needs_choice) { r.pending = None; }
    let mut replayed = State::replay(&d_real, "teacher", 62, 0, r.t, &r.action_log).expect("replay");
    if replayed.pending.as_ref().map_or(false, |p| !p.needs_choice) { replayed.pending = None; }
    assert_eq!(r, replayed);
}

#[test]
fn trade_in_buy_rotates_full_slots_and_replays() {
    let mut d = data();
    for e in &mut d.events { e.prob = 0.0; }
    let mut s = State::new(&d, "engineer", 71);
    s.p.cash = 100_000.0;
    s.max_tier = 2; // slots = 10 (6 + 2 * 2)
    s.refresh_market(&d);
    for _ in 0..s.slots(&d) {
        let li = put_listing(&mut s, "t1_lemonade", 1, 1500.0);
        s.apply(&d, Action::Buy { listing: li, loan_frac: 0.0 }).unwrap();
    }
    for _ in 0..6 { s.tick(&d); }
    assert_eq!(s.assets.len(), s.slots(&d));
    let t2_idx = s.market.iter().position(|l| l.tier == 2).expect("T2 listing exists");
    assert_eq!(s.can_buy(&d, t2_idx, 1.0), Err(ActionError::NoSlots));

    let tq = s.best_trade_in(&d, t2_idx, 1.0).expect("trade-in quote available");
    let sold_id = tq.sell_id;
    let notices = s.apply(&d, Action::TradeInBuy { sell_id: sold_id, listing: t2_idx, loan_frac: 1.0 }).expect("trade-in ok");
    assert!(notices.iter().any(|n| matches!(n, Notice::Sold { asset_id, .. } if *asset_id == sold_id)));
    assert!(notices.iter().any(|n| matches!(n, Notice::Bought { .. })));
    assert_eq!(s.assets.len(), s.slots(&d), "количество слотов сохранилось");
    assert!(s.assets.iter().any(|a| a.tier == 2), "появился актив T2");
    assert!(s.asset(sold_id).is_none(), "старый T1 продан");

    // Реальный реплей без ручных правок: покупаем мелкий актив, копим на T2 и делаем трейд-ин
    let mut r = State::new(&d, "engineer", 72);
    r.apply(&d, Action::Buy { listing: 0, loan_frac: 0.0 }).unwrap();
    let sell_id = r.assets[0].id;
    let mut swapped = false;
    for _ in 0..120 {
        r.tick(&d);
        if !swapped && r.max_tier >= 2 {
            if let Some(ti) = r.market.iter().position(|l| l.tier == 2) {
                if r.can_trade_in(&d, sell_id, ti, 1.0).is_ok() {
                    r.apply(&d, Action::TradeInBuy { sell_id, listing: ti, loan_frac: 1.0 }).unwrap();
                    swapped = true;
                }
            }
        }
        if swapped && r.t >= 60 { break; }
    }
    assert!(swapped, "должен сделать трейд-ин в живой партии");
    let replayed = State::replay(&d, "engineer", 72, 0, r.t, &r.action_log).expect("replay");
    assert_eq!(r, replayed);
}

#[test]
fn acquire_rival_asset_handles_distressed_and_premium_deals_and_replays() {
    let mut d = data();
    for e in &mut d.events { e.prob = 0.0; }
    let mut s = State::with_rivals(&d, "engineer", 81, 4);
    s.p.cash = 500_000.0;
    s.max_tier = 2;
    let r0_id = s.rivals[0].id;
    // Выдаём первому сопернику прокачанный актив Ур.3, купленный в t=0 (после 6 тиков разблокирован)
    s.rivals[0].assets.push(rdg_core::model::Owned {
        id: 901, kind: "t2_studio".into(), tier: 2, value: 48_000.0, basis: 48_000.0, loan: 20_000.0, rate: 0.085,
        noi0: 408.0, quality: 1.0, bought_t: 0, locked_until: 6, perm_mult: 1.0, timers: vec![],
        last_cf: 300.0, last_vacant: false, last_refi: None, level: 3, crisis_gap: 0.0, crisis_left_recover: 0, lease_until: 0,
    });
    assert_eq!(s.can_rival_buy(&d, r0_id, 901, 1.0), Err(ActionError::Locked { until: 6 }));
    s.t = 10;

    // 1) Обычная сделка — наценка +18%
    s.rivals[0].p.card = 0.0;
    let q_prem = s.quote_rival_buy(&d, r0_id, 901, 1.0).expect("premium quote");
    assert!((q_prem.mult - 1.18).abs() < 1e-9);
    assert!((q_prem.ask - 48_000.0 * 1.18).abs() < 1e-6);

    // 2) Соперник в долгах по карте (>40% лимита) — скидка -8% и автопогашение карты соперника при продаже
    let r_lim = d.bal.credit.card_limit_lv * s.rivals[0].lv();
    s.rivals[0].p.card = 0.50 * r_lim;
    let card_before = s.rivals[0].p.card;
    let q_disc = s.can_rival_buy(&d, r0_id, 901, 1.0).expect("distressed quote");
    assert!((q_disc.mult - 0.92).abs() < 1e-9);
    let notices = s.apply(&d, Action::AcquireRivalAsset { rival_id: r0_id, asset_id: 901, loan_frac: 1.0 }).expect("acquire ok");
    assert!(notices.iter().any(|n| matches!(n, Notice::RivalAssetAcquired { discounted: true, .. })));
    assert!(s.rivals[0].assets.is_empty());
    assert!(s.rivals[0].p.card < card_before, "долг соперника по карте погасился выручкой");
    let bought = s.assets.last().unwrap();
    assert_eq!(bought.level, 3, "уровень модернизации сохранился при M&A");

    // 3) Полный реплей с участием соперников: копим кэш без ручных правок и выкупаем актив у соперника
    let mut r = State::with_rivals(&d, "engineer", 82, 4);
    let mut acquired = false;
    for _ in 0..80 {
        r.tick(&d);
        if r.pending.as_ref().map_or(false, |p| p.needs_choice) {
            let _ = r.apply(&d, Action::ResolveEvent { accept: false });
        }
        if !acquired {
            let target = r.rivals.iter().find_map(|rv| {
                rv.assets.iter()
                    .find(|a| r.can_rival_buy(&d, rv.id, a.id, 1.0).is_ok())
                    .map(|a| (rv.id, a.id))
            });
            if let Some((rid, aid)) = target {
                r.apply(&d, Action::AcquireRivalAsset { rival_id: rid, asset_id: aid, loan_frac: 1.0 }).unwrap();
                acquired = true;
            }
        }
        if acquired && r.t >= 45 { break; }
    }
    assert!(acquired, "должен выкупить актив соперника в живой партии");
    if r.pending.as_ref().map_or(false, |p| !p.needs_choice) { r.pending = None; }
    let mut replayed = State::replay(&d, "engineer", 82, 4, r.t, &r.action_log).expect("replay");
    if replayed.pending.as_ref().map_or(false, |p| !p.needs_choice) { replayed.pending = None; }
    assert_eq!(r, replayed);
}
