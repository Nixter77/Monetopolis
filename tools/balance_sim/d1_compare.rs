//! Сравнение вариантов D-1 (темп после выхода vs дешевле заводы vs гибрид).
//! Не пишет в data/balance.json и не перезаписывает results/summary.json.
//! Запуск: cd app && cargo run --release --bin balance_d1 -- [runs]
//! Вывод: tools/balance_sim/results/d1_*.json|csv и таблица в stdout.
use rdg_core::bot::{self, BotCfg};
use rdg_core::data::{self, GameData};
use rdg_core::{Notice, State};
use std::fmt::Write as _;
use std::path::PathBuf;

const MAX_TICKS: u32 = 9000;
const PLAYER_FACTOR: f64 = 1.3;
const GDD_TEMPO: [f64; 9] = [12.0, 12.0, 12.0, 16.0, 20.0, 24.0, 26.0, 28.0, 30.0];
/// «Игрок почти всегда на 4×–8×» после выхода (как FAST в plot.py / прежняя пометка пути (а)).
#[allow(dead_code)]
const FAST_TEMPO: [f64; 9] = [12.0, 12.0, 12.0, 70.0, 80.0, 100.0, 120.0, 140.0, 160.0];
/// Постоянные 80 тик/мин после выхода ≈ слайдер 4× (0,75 с/тик).
const AUTO4X: [f64; 9] = [80.0, 80.0, 80.0, 80.0, 80.0, 80.0, 80.0, 80.0, 80.0];

struct Run {
    first: [Option<u32>; 9],
    escape: Option<u32>,
    win: Option<u32>,
    curve: Vec<(u32, f64, f64, u8)>, // t, nw, cashflow, max_tier
    events: u32,
    bankrupt: bool,
}

fn run(d: &GameData, prof: &str, seed: u64, cfg: &BotCfg, events: bool) -> Run {
    let mut dd = d.clone();
    if !events {
        for e in &mut dd.events {
            e.prob = 0.0;
        }
    }
    let mut s = State::new(&dd, prof, seed);
    let mut curve = vec![];
    let mut maxt = 0u8;
    for _ in 0..MAX_TICKS {
        bot::act(&mut s, &dd, cfg);
        let n = s.tick(&dd);
        maxt = s.assets.iter().map(|a| a.tier).max().unwrap_or(0).max(maxt);
        curve.push((s.t, s.net_worth(), s.last.cashflow, maxt));
        if n.iter().any(|x| matches!(x, Notice::Won)) || s.bankrupt {
            break;
        }
    }
    Run {
        first: s.stats.first_tier_t,
        escape: s.stats.escaped_t,
        win: s.stats.won_t,
        curve,
        events: s.stats.events_seen,
        bankrupt: s.bankrupt,
    }
}

fn lookup(tbl: &[f64], mx: u8) -> f64 {
    tbl[(mx as usize).min(tbl.len().saturating_sub(1))]
}

fn ticks_per_min(base: &[f64], after: Option<&[f64]>, escape: Option<u32>, tt: u32, mx: u8) -> f64 {
    if matches!(escape, Some(e) if tt > e) {
        lookup(after.unwrap_or(base), mx)
    } else {
        lookup(base, mx)
    }
}

fn minutes(r: &Run, t: u32, base: &[f64], after: Option<&[f64]>) -> f64 {
    let mut m = 0.0;
    for &(tt, _, _, mx) in r.curve.iter().take_while(|c| c.0 <= t) {
        m += 1.0 / ticks_per_min(base, after, r.escape, tt, mx);
    }
    m * PLAYER_FACTOR
}

fn pct(v: &mut Vec<f64>, p: f64) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    Some(v[((v.len() - 1) as f64 * p).round() as usize])
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn load_variant(path: &str) -> GameData {
    let p = root().join(path);
    let bal = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let mut d = GameData::from_json(&bal, data::ASSETS_JSON, data::EVENTS_JSON).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    // необязательный рычаг только для вариантов: множитель цен каталога по тиру (живой assets.json не трогаем)
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&bal) {
        if let Some(m) = v.get("_d1_asset_price_mult").and_then(|x| x.as_object()) {
            for a in &mut d.assets {
                let key = a.tier.to_string();
                if let Some(k) = m.get(&key).and_then(|x| x.as_f64()) {
                    a.price *= k;
                }
            }
        }
    }
    d
}

fn tempo_of(d: &GameData) -> (Vec<f64>, Option<Vec<f64>>) {
    let base = if d.bal.tempo_ticks_per_min_by_tier.is_empty() {
        GDD_TEMPO.to_vec()
    } else {
        d.bal.tempo_ticks_per_min_by_tier.clone()
    };
    (base, d.bal.tempo_ticks_per_min_after_escape.clone())
}

struct Milestone {
    tick_p10: Option<f64>,
    tick_med: Option<f64>,
    tick_p90: Option<f64>,
    min_p10: Option<f64>,
    min_med: Option<f64>,
    min_p90: Option<f64>,
    reached: usize,
}

fn mil(rs: &[Run], pick: impl Fn(&Run) -> Option<u32>, base: &[f64], after: Option<&[f64]>) -> Milestone {
    let mut ticks: Vec<f64> = rs.iter().filter_map(|r| pick(r).map(|x| x as f64)).collect();
    let mut mins: Vec<f64> = rs.iter().filter_map(|r| pick(r).map(|x| minutes(r, x, base, after))).collect();
    let reached = ticks.len();
    Milestone {
        tick_p10: pct(&mut ticks, 0.1),
        tick_med: pct(&mut ticks, 0.5),
        tick_p90: pct(&mut ticks, 0.9),
        min_p10: pct(&mut mins, 0.1),
        min_med: pct(&mut mins, 0.5),
        min_p90: pct(&mut mins, 0.9),
        reached,
    }
}

fn fmt_m(x: Option<f64>) -> String {
    x.map(|v| {
        if v >= 120.0 {
            format!("{} ч {:02.0} мин", (v / 60.0).floor() as i32, v % 60.0)
        } else {
            format!("{v:.1} мин")
        }
    })
    .unwrap_or_else(|| "—".into())
}

fn fmt_t(x: Option<f64>) -> String {
    x.map(|v| format!("{v:.0}")).unwrap_or_else(|| "—".into())
}

struct Variant {
    id: &'static str,
    title: &'static str,
    path: Option<&'static str>, // None = embedded live
    /// Если Some, подменяет after-escape темп (для информационных строк вроде «авто-4×»).
    force_after: Option<Vec<f64>>,
    /// Если true, минуты всегда по GDD (игнор after в json) — честная база.
    force_gdd_only: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let runs: u64 = args.get(1).and_then(|x| x.parse().ok()).unwrap_or(60);
    let scen_runs = runs.min(30);
    let prof = "teacher";
    let out = root().join("tools/balance_sim/results");
    std::fs::create_dir_all(&out).unwrap();

    let variants = [
        Variant {
            id: "baseline",
            title: "База (текущие формулы, темп GDD)",
            path: Some("data/variants/d1_baseline.json"),
            force_after: None,
            force_gdd_only: true,
        },
        Variant {
            id: "client_4x",
            title: "Информ.: текущий клиент, авто-4× после выхода",
            path: Some("data/variants/d1_baseline.json"),
            force_after: Some(AUTO4X.to_vec()),
            force_gdd_only: false,
        },
        Variant {
            id: "A",
            title: "A. Ускорение часов после выхода (4×–8×)",
            path: Some("data/variants/d1_a_tempo.json"),
            force_after: None,
            force_gdd_only: false,
        },
        Variant {
            id: "B",
            title: "B. Ближе/дешевле T5–T8, темп GDD",
            path: Some("data/variants/d1_b_cheaper_t5.json"),
            force_after: None,
            force_gdd_only: true,
        },
        Variant {
            id: "C",
            title: "C. Гибрид: плечо + мягкие пороги + ~2× темп",
            path: Some("data/variants/d1_c_hybrid.json"),
            force_after: None,
            force_gdd_only: false,
        },
    ];

    let cfg = BotCfg::default();
    let t0 = std::time::Instant::now();
    let mut all_json = serde_json::Map::new();
    let mut csv = String::from("variant,scenario,profession,runs,reached_escape,reached_t5,reached_t8,reached_win,bankrupt,escape_tick_p10,escape_tick_med,escape_tick_p90,escape_min_p10,escape_min_med,escape_min_p90,t5_tick_p10,t5_tick_med,t5_tick_p90,t5_min_p10,t5_min_med,t5_min_p90,t8_tick_p10,t8_tick_med,t8_tick_p90,t8_min_p10,t8_min_med,t8_min_p90,win_tick_p10,win_tick_med,win_tick_p90,win_min_p10,win_min_med,win_min_p90\n");
    let mut curves = String::from("variant,tick,minutes,net_worth,max_tier\n");

    // стратегии только на базе и на трёх вариантах (учитель / курьер / инженер / без кредитов / рефин / BRRRR)
    let strategies: &[(&str, BotCfg, bool, &str)] = &[
        ("учитель (база бота)", BotCfg::default(), true, "teacher"),
        ("курьер", BotCfg::default(), true, "courier"),
        ("инженер", BotCfg::default(), true, "engineer"),
        ("без кредитов", BotCfg { use_loans: false, ..BotCfg::default() }, true, "teacher"),
        ("рефинансирование", BotCfg { refinance: true, ..BotCfg::default() }, true, "teacher"),
        ("BRRRR (апгрейд+рефин)", BotCfg { upgrade: true, refinance: true, ..BotCfg::default() }, true, "teacher"),
        ("без событий", BotCfg::default(), false, "teacher"),
    ];

    for v in &variants {
        let d = match v.path {
            Some(p) => load_variant(p),
            None => GameData::load_embedded().expect("embedded"),
        };
        let (mut base_t, mut after_t) = tempo_of(&d);
        if v.force_gdd_only {
            base_t = d.bal.tempo_ticks_per_min_by_tier.clone();
            if base_t.is_empty() {
                base_t = GDD_TEMPO.to_vec();
            }
            after_t = None;
        }
        if let Some(f) = &v.force_after {
            after_t = Some(f.clone());
        }
        let after_ref = after_t.as_deref();

        // основной прогон 60 сидов, учитель, события, бот по умолчанию
        let rs: Vec<Run> = (1..=runs).map(|seed| run(&d, prof, seed, &cfg, true)).collect();
        let e = mil(&rs, |r| r.escape, &base_t, after_ref);
        let t5 = mil(&rs, |r| r.first[5], &base_t, after_ref);
        let t8 = mil(&rs, |r| r.first[8], &base_t, after_ref);
        let w = mil(&rs, |r| r.win, &base_t, after_ref);
        let bankrupt = rs.iter().filter(|r| r.bankrupt).count();

        let mut evs: Vec<f64> = rs.iter().map(|r| r.events as f64).collect();
        let events_median = pct(&mut evs, 0.5);
        let mut rec = serde_json::json!({
            "id": v.id,
            "title": v.title,
            "path": v.path,
            "runs": runs,
            "profession": prof,
            "bankrupt": bankrupt,
            "events_median": events_median,
            "escape": mile_json(&e),
            "t5_factory": mile_json(&t5),
            "t8_country": mile_json(&t8),
            "win_3_countries": mile_json(&w),
        });

        append_csv(&mut csv, v.id, "учитель (база бота)", prof, runs, &e, &t5, &t8, &w, bankrupt);

        // медианный по выходу прогон → кривая минут
        let mut by_e: Vec<&Run> = rs.iter().filter(|r| r.escape.is_some()).collect();
        by_e.sort_by_key(|r| r.escape.unwrap());
        if let Some(med) = by_e.get(by_e.len() / 2).copied() {
            let mut m = 0.0;
            for &(t, nw, _cf, mx) in &med.curve {
                m += PLAYER_FACTOR / ticks_per_min(&base_t, after_ref, med.escape, t, mx);
                if t == 1 || t % 10 == 0 || med.win == Some(t) || med.escape == Some(t) || med.first[5] == Some(t) || med.first[8] == Some(t) {
                    let _ = writeln!(curves, "{},{t},{m:.3},{nw:.2},{mx}", v.id);
                }
            }
        }

        // стратегии (не для информационной строки client_4x, чтобы не дублировать базу)
        let mut scen_json = vec![];
        if v.id != "client_4x" {
            for (name, scfg, ev, sp) in strategies.iter().skip(1) {
                let rr: Vec<Run> = (1..=scen_runs).map(|s| run(&d, sp, s, scfg, *ev)).collect();
                let e2 = mil(&rr, |r| r.escape, &base_t, after_ref);
                let t52 = mil(&rr, |r| r.first[5], &base_t, after_ref);
                let t82 = mil(&rr, |r| r.first[8], &base_t, after_ref);
                let w2 = mil(&rr, |r| r.win, &base_t, after_ref);
                let br = rr.iter().filter(|r| r.bankrupt).count();
                append_csv(&mut csv, v.id, name, sp, scen_runs, &e2, &t52, &t82, &w2, br);
                scen_json.push(serde_json::json!({
                    "scenario": name, "profession": sp, "runs": scen_runs, "bankrupt": br,
                    "escape": mile_json(&e2), "t5_factory": mile_json(&t52),
                    "t8_country": mile_json(&t82), "win_3_countries": mile_json(&w2),
                }));
            }
        }
        rec["scenarios"] = serde_json::Value::Array(scen_json);
        all_json.insert(v.id.to_string(), rec);

        println!(
            "{:<8}  выход {:>8} (тик {})   завод {:>8} (тик {})   страна {:>8} (тик {})   3 страны {:>8} (тик {})   банкр. {}/{}",
            v.id,
            fmt_m(e.min_med), fmt_t(e.tick_med),
            fmt_m(t5.min_med), fmt_t(t5.tick_med),
            fmt_m(t8.min_med), fmt_t(t8.tick_med),
            fmt_m(w.min_med), fmt_t(w.tick_med),
            bankrupt, runs
        );
    }

    let elapsed = t0.elapsed().as_secs_f64();
    all_json.insert("meta".into(), serde_json::json!({
        "runs_main": runs,
        "runs_scenarios": scen_runs,
        "player_factor": PLAYER_FACTOR,
        "sim_seconds": elapsed,
        "gdd_targets": {"escape_min": 29.0, "factory_gdd_min": 114.0, "three_countries_min": 200.0, "factory_wish_min": [20, 40]},
        "note": "Минуты = интеграл 1/tempo по тикам × 1,3 (игрок медленнее бота, GDD §3.1). База считает минуты строго по таблице GDD, даже если в клиенте уже включён авто-4×. Вариант A и строка client_4x меняют только перевод тиков в минуты (и A — поле tempo_ticks_per_min_after_escape). B и C меняют пороги/LTV/NOI и пересчитывают экономику."
    }));

    std::fs::write(out.join("d1_summary.json"), serde_json::to_string_pretty(&serde_json::Value::Object(all_json)).unwrap()).unwrap();
    std::fs::write(out.join("d1_milestones.csv"), csv).unwrap();
    std::fs::write(out.join("d1_curves.csv"), curves).unwrap();
    println!("готово за {elapsed:.2} с; файлы в {}", out.display());
}

fn fmt_m_num(x: Option<f64>) -> String {
    x.map(|v| format!("{v:.2}")).unwrap_or_else(|| "".into())
}

fn mile_json(m: &Milestone) -> serde_json::Value {
    serde_json::json!({
        "reached": m.reached,
        "tick_p10": m.tick_p10, "tick_median": m.tick_med, "tick_p90": m.tick_p90,
        "min_p10": m.min_p10, "min_median": m.min_med, "min_p90": m.min_p90,
    })
}

fn append_csv(csv: &mut String, id: &str, scen: &str, prof: &str, n: u64, e: &Milestone, t5: &Milestone, t8: &Milestone, w: &Milestone, bankrupt: usize) {
    let _ = writeln!(
        csv,
        "{id},{scen},{prof},{n},{},{},{},{},{bankrupt},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
        e.reached, t5.reached, t8.reached, w.reached,
        fmt_t(e.tick_p10), fmt_t(e.tick_med), fmt_t(e.tick_p90),
        fmt_m_num(e.min_p10), fmt_m_num(e.min_med), fmt_m_num(e.min_p90),
        fmt_t(t5.tick_p10), fmt_t(t5.tick_med), fmt_t(t5.tick_p90),
        fmt_m_num(t5.min_p10), fmt_m_num(t5.min_med), fmt_m_num(t5.min_p90),
        fmt_t(t8.tick_p10), fmt_t(t8.tick_med), fmt_t(t8.tick_p90),
        fmt_m_num(t8.min_p10), fmt_m_num(t8.min_med), fmt_m_num(t8.min_p90),
        fmt_t(w.tick_p10), fmt_t(w.tick_med), fmt_t(w.tick_p90),
        fmt_m_num(w.min_p10), fmt_m_num(w.min_med), fmt_m_num(w.min_p90),
    );
}
