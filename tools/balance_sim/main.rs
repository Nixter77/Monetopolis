//! Балансный симулятор на том же ядре, что и игра (rdg_core).
//! Запуск: cd app && cargo run --release --bin balance_sim -- [runs] [profession] [out_dir]
//! Пишет: out_dir/summary.json, milestones.csv, curve_median.csv, curves_all.csv (для plot.py).
use rdg_core::bot::{self, BotCfg};
use rdg_core::{GameData, Notice, State};
use std::fmt::Write as _;

const MAX_TICKS: u32 = 9000;
const PLAYER_FACTOR: f64 = 1.3; // GDD §3.1: игрок ≈ бот × 1,3 (допущение)

struct Run { first: [Option<u32>; 9], escape: Option<u32>, win: Option<u32>, curve: Vec<(u32, f64, f64, f64, f64, u8)>, events: u32, forced: u32, bankrupt: bool }

fn run(d: &GameData, prof: &str, seed: u64, cfg: &BotCfg, events: bool) -> Run {
    let mut dd = d.clone();
    if !events { for e in &mut dd.events { e.prob = 0.0; } }
    let mut s = State::new(&dd, prof, seed);
    let mut curve = vec![];
    let mut maxt = 0u8;
    for _ in 0..MAX_TICKS {
        bot::act(&mut s, &dd, cfg);
        let n = s.tick(&dd);
        maxt = s.assets.iter().map(|a| a.tier).max().unwrap_or(0).max(maxt);
        curve.push((s.t, s.net_worth(), s.last.passive, s.last.expenses, s.last.cashflow, maxt));
        if n.iter().any(|x| matches!(x, Notice::Won)) || s.bankrupt { break; }
    }
    Run { first: s.stats.first_tier_t, escape: s.stats.escaped_t, win: s.stats.won_t, curve, events: s.stats.events_seen, forced: s.stats.forced_sales, bankrupt: s.bankrupt }
}

/// Тиков в минуту. До выхода — таблица GDD. После — `tempo_ticks_per_min_after_escape`, если задано (D-1 C: ~2×).
fn ticks_per_min(d: &GameData, escape: Option<u32>, tt: u32, mx: u8) -> f64 {
    let tempo = &d.bal.tempo_ticks_per_min_by_tier;
    let tbl = if matches!(escape, Some(e) if tt > e) {
        d.bal.tempo_ticks_per_min_after_escape.as_deref().unwrap_or(tempo)
    } else {
        tempo.as_slice()
    };
    tbl[(mx as usize).min(tbl.len() - 1)]
}

/// Минуты реального времени до тика t: темп зависит от максимального купленного тира (GDD §3.2), × фактор игрока.
fn minutes(d: &GameData, r: &Run, t: u32) -> f64 {
    let mut m = 0.0;
    for &(tt, _, _, _, _, mx) in r.curve.iter().take_while(|c| c.0 <= t) {
        m += 1.0 / ticks_per_min(d, r.escape, tt, mx);
    }
    m * PLAYER_FACTOR
}

fn pct(v: &mut Vec<f64>, p: f64) -> Option<f64> {
    if v.is_empty() { return None; }
    v.sort_by(|a, b| a.total_cmp(b));
    Some(v[((v.len() - 1) as f64 * p).round() as usize])
}

struct Comp {
    escape: Option<u32>,
    t5: Option<u32>,
    win: Option<u32>,
    won: bool,
    bankrupt: bool,
    mean_level: f64,
}

fn run_vs_rivals(d: &GameData, prof: &str, seed: u64, cfg: &BotCfg) -> Comp {
    let mut s = State::with_rivals(d, prof, seed, 4);
    for _ in 0..MAX_TICKS {
        bot::act(&mut s, d, cfg);
        s.tick(d);
        if s.won || s.bankrupt { break; }
    }
    let n = s.assets.len();
    let mean_level = if n == 0 { 0.0 } else { s.assets.iter().map(|a| a.level as f64).sum::<f64>() / n as f64 };
    Comp { escape: s.stats.escaped_t, t5: s.stats.first_tier_t[5], win: s.stats.won_t, won: s.won, bankrupt: s.bankrupt, mean_level }
}

struct CompAgg { name: &'static str, runs: usize, wins: usize, win_pct: f64, escape_med: Option<f64>, t5_med: Option<f64>, win_med: Option<f64>, mean_level: f64, bankrupt: usize }

fn agg(name: &'static str, rows: &[Comp]) -> CompAgg {
    let mut e: Vec<f64> = rows.iter().filter_map(|r| r.escape.map(|x| x as f64)).collect();
    let mut t5: Vec<f64> = rows.iter().filter_map(|r| r.t5.map(|x| x as f64)).collect();
    let mut w: Vec<f64> = rows.iter().filter_map(|r| r.win.map(|x| x as f64)).collect();
    let wins = rows.iter().filter(|r| r.won).count();
    let mean_level = rows.iter().map(|r| r.mean_level).sum::<f64>() / rows.len().max(1) as f64;
    CompAgg {
        name, runs: rows.len(), wins, win_pct: 100.0 * wins as f64 / rows.len().max(1) as f64,
        escape_med: pct(&mut e, 0.5), t5_med: pct(&mut t5, 0.5), win_med: pct(&mut w, 0.5),
        mean_level, bankrupt: rows.iter().filter(|r| r.bankrupt).count(),
    }
}

fn fmt_tick(x: Option<f64>) -> String { x.map(|v| format!("{v:.0}")).unwrap_or_else(|| "—".into()) }

fn suggestions(base: &CompAgg, up: &CompAgg, brrrr: &CompAgg) -> String {
    let mut out = String::new();
    let gap_b = brrrr.win_pct - base.win_pct;
    let gap_u = up.win_pct - base.win_pct;
    if gap_b > 25.0 {
        let _ = writeln!(out, "- BRRRR побеждает чаще базы на {gap_b:.0} п.п. В `data/balance.json` → `upgrades.stages`: поднять `cost_ratio` на 0,05 у ступеней после Стандарта (Ремонт 0,25→0,30, Брендинг 0,30→0,35, Автоматизация 0,35→0,40, Флагман 0,40→0,45).");
        let _ = writeln!(out, "- Там же снизить `value_add_mult` у Автоматизации 1,05→1,00 и у Флагмана 1,10→1,05, чтобы кэш-аут рефинанса не разгонял оценку.");
    } else if gap_b < -10.0 {
        let _ = writeln!(out, "- BRRRR слабее базы на {:.0} п.п. `cost_ratio` не повышать. Если медиана победы BRRRR позже базы, снизить `cost_ratio` Флагмана 0,40→0,35.", -gap_b);
    }
    if gap_u > 25.0 && gap_b <= 25.0 {
        let _ = writeln!(out, "- Одни улучшения без рефинанса уже дают +{gap_u:.0} п.п. к победам. Поднять `cost_ratio` ступеней 2–5 на 0,05, `value_add_mult` не трогать.");
    }
    if base.bankrupt * 4 > base.runs {
        let _ = writeln!(out, "- Банкротств в базе больше четверти прогонов ({}/{}). Это не повод усиливать кредит: `max_ltv` и `dsr` оставить.", base.bankrupt, base.runs);
    }
    if out.is_empty() {
        let _ = writeln!(out, "- По проценту побед перекоса нет: BRRRR относительно базы {gap_b:+.0} п.п., улучшения {gap_u:+.0} п.п. (порог правки ±25 п.п.).");
    }
    if let (Some(bw), Some(uw), Some(rw)) = (base.win_med, up.win_med, brrrr.win_med) {
        if bw > 0.0 {
            let up_late = (uw - bw) / bw;
            let br_late = (rw - bw) / bw;
            if up_late > 0.10 && br_late.abs() <= 0.05 {
                let _ = writeln!(out, "- По темпу есть сдвиг, не по победам: улучшения без рефинанса затягивают медиану победы на {:.0}%, BRRRR возвращает её к базе. `cost_ratio` не повышать. Если нужно подтянуть режим «только улучшения», снизить `cost_ratio` Автоматизации 0,35→0,30 и Флагмана 0,40→0,35. Иначе оставить: BRRRR не обгоняет базу.", up_late * 100.0);
            } else if up_late.abs() <= 0.10 && br_late.abs() <= 0.10 {
                let _ = writeln!(out, "- Медианы победы у трёх режимов в пределах 10%. `data/balance.json` не менять.");
            }
        }
    }
    let _ = writeln!(out, "- Это предложение по цифрам прогона. `data/balance.json` и `GDD.md` скрипт не меняет.");
    out
}

fn write_balance_upgrades(prof: &str) {
    const SEEDS: u64 = 12;
    let d = GameData::load_embedded().expect("data");
    let modes: [(&str, BotCfg); 3] = [
        ("база, без улучшений", BotCfg { upgrade: false, refinance: false, ..BotCfg::default() }),
        ("улучшения", BotCfg { upgrade: true, refinance: false, ..BotCfg::default() }),
        ("BRRRR, улучшение и рефинанс", BotCfg { upgrade: true, refinance: true, ..BotCfg::default() }),
    ];
    let t0 = std::time::Instant::now();
    let mut aggs = Vec::new();
    for (name, cfg) in &modes {
        let rows: Vec<Comp> = (1..=SEEDS).map(|seed| run_vs_rivals(&d, prof, seed, cfg)).collect();
        aggs.push(agg(name, &rows));
    }
    let secs = t0.elapsed().as_secs_f64();
    let (base, up, brrrr) = (&aggs[0], &aggs[1], &aggs[2]);
    let mut md = String::new();
    let _ = writeln!(md, "# Баланс: улучшения и BRRRR против 4 соперников");
    let _ = writeln!(md);
    let _ = writeln!(md, "Прогон ядра `rdg_core`: профессия «{prof}», сиды 1–{SEEDS}, `State::with_rivals(..., 4)`, потолок {MAX_TICKS} тиков.");
    let _ = writeln!(md, "Соперники ходят по характерам из `data/rivals.json` (у большинства `upgrade: true`). События включены.");
    let _ = writeln!(md, "Время прогона: {secs:.1} с.");
    let _ = writeln!(md);
    let _ = writeln!(md, "| режим | победы | медиана выхода | медиана T5 | медиана победы | средний ур. активов | банкротства |");
    let _ = writeln!(md, "| --- | --- | --- | --- | --- | --- | --- |");
    for a in &aggs {
        let _ = writeln!(
            md,
            "| {} | {}/{} ({:.0}%) | {} | {} | {} | {:.2} | {} |",
            a.name, a.wins, a.runs, a.win_pct, fmt_tick(a.escape_med), fmt_tick(a.t5_med), fmt_tick(a.win_med), a.mean_level, a.bankrupt
        );
    }
    let _ = writeln!(md);
    let _ = writeln!(md, "## Предложения по `data/balance.json`");
    let _ = writeln!(md);
    md.push_str(&suggestions(base, up, brrrr));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/BALANCE_UPGRADES.md");
    std::fs::write(path, &md).unwrap_or_else(|e| panic!("не записать {path}: {e}"));
    println!("отчёт соперников: {path}");
    print!("{md}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let runs: u64 = args.get(1).and_then(|x| x.parse().ok()).unwrap_or(60);
    let prof = args.get(2).cloned().unwrap_or_else(|| "teacher".into());
    let out = args.get(3).cloned().unwrap_or_else(|| "../tools/balance_sim/results".into());
    std::fs::create_dir_all(&out).unwrap();
    let d = GameData::load_embedded().expect("data");
    let cfg = BotCfg::default();
    let t0 = std::time::Instant::now();
    let rs: Vec<Run> = (1..=runs).map(|seed| run(&d, &prof, seed, &cfg, true)).collect();
    let elapsed = t0.elapsed().as_secs_f64();

    let names = ["", "1-я покупка T1", "1-я покупка T2", "1-я покупка T3", "1-я покупка T4", "1-я покупка T5 (заводы)", "1-я покупка T6", "1-я покупка T7", "1-я покупка T8 (страна)"];
    let mut csv = String::from("milestone,reached,p10_tick,median_tick,p90_tick,median_minutes_player\n");
    let mut summary = serde_json::Map::new();
    let mut add = |label: &str, key: &str, f: &dyn Fn(&Run) -> Option<u32>| {
        let mut ticks: Vec<f64> = rs.iter().filter_map(|r| f(r).map(|x| x as f64)).collect();
        let mut mins: Vec<f64> = rs.iter().filter_map(|r| f(r).map(|x| minutes(&d, r, x))).collect();
        let reached = ticks.len();
        let (p10, p50, p90) = (pct(&mut ticks, 0.1), pct(&mut ticks, 0.5), pct(&mut ticks, 0.9));
        let (m10, m50, m90) = (pct(&mut mins, 0.1), pct(&mut mins, 0.5), pct(&mut mins, 0.9));
        let f0 = |x: Option<f64>| x.map(|v| format!("{v:.0}")).unwrap_or("-".into());
        let f1 = |x: Option<f64>| x.map(|v| format!("{v:.1}")).unwrap_or("-".into());
        let _ = writeln!(csv, "{label},{reached}/{},{},{},{},{}", rs.len(), f0(p10), f0(p50), f0(p90), f1(m50));
        summary.insert(key.into(), serde_json::json!({"label": label, "reached": reached, "runs": rs.len(), "tick_p10": p10, "tick_median": p50, "tick_p90": p90, "min_p10": m10, "min_median": m50, "min_p90": m90}));
    };
    for t in 1..=8usize { add(names[t], &format!("t{t}"), &|r: &Run| r.first[t]); }
    add("Выход из крысиных бегов", "escape", &|r: &Run| r.escape);
    add("Победа (3 страны × 12 мес.)", "win", &|r: &Run| r.win);
    std::fs::write(format!("{out}/milestones.csv"), &csv).unwrap();

    // кривая медианного по выходу прогона
    let mut by_escape: Vec<&Run> = rs.iter().filter(|r| r.escape.is_some()).collect();
    by_escape.sort_by_key(|r| r.escape.unwrap());
    let med = by_escape.get(by_escape.len() / 2).copied().unwrap_or(&rs[0]);
    let mut c = String::from("tick,minutes,net_worth,passive,expenses,cashflow,max_tier\n");
    let mut m = 0.0;
    for &(t, nw, pa, ex, cf, mx) in &med.curve {
        m += PLAYER_FACTOR / ticks_per_min(&d, med.escape, t, mx);
        let _ = writeln!(c, "{t},{m:.3},{nw:.2},{pa:.2},{ex:.2},{cf:.2},{mx}");
    }
    std::fs::write(format!("{out}/curve_median.csv"), c).unwrap();
    let mut all = String::from("seed,tick,net_worth\n");
    for (i, r) in rs.iter().enumerate() { for &(t, nw, ..) in r.curve.iter().step_by(10) { let _ = writeln!(all, "{},{t},{nw:.2}", i + 1); } }
    std::fs::write(format!("{out}/curves_all.csv"), all).unwrap();

    // доп. сценарии (медианы тиков)
    let scen = |name: &str, cfg: BotCfg, events: bool, prof: &str| -> serde_json::Value {
        let rr: Vec<Run> = (1..=runs.min(30)).map(|s| run(&d, prof, s, &cfg, events)).collect();
        let mut e: Vec<f64> = rr.iter().filter_map(|r| r.escape.map(|x| x as f64)).collect();
        let mut t5: Vec<f64> = rr.iter().filter_map(|r| r.first[5].map(|x| x as f64)).collect();
        let mut w: Vec<f64> = rr.iter().filter_map(|r| r.win.map(|x| x as f64)).collect();
        serde_json::json!({"scenario": name, "runs": rr.len(), "escape_median": pct(&mut e, 0.5), "t5_median": pct(&mut t5, 0.5), "win_median": pct(&mut w, 0.5), "won": w.len(), "bankrupt": rr.iter().filter(|r| r.bankrupt).count()})
    };
    let scenarios = vec![
        scen("без событий", cfg, false, &prof),
        scen("без кредитов", BotCfg { use_loans: false, ..cfg }, true, &prof),
        scen("с рефинансированием", BotCfg { refinance: true, ..cfg }, true, &prof),
        scen("с улучшениями", BotCfg { upgrade: true, ..cfg }, true, &prof),
        scen("BRRRR (апгрейд+рефин)", BotCfg { upgrade: true, refinance: true, ..cfg }, true, &prof),
        scen("активность 15%", BotCfg { activity: 0.15, ..cfg }, true, &prof),
        scen("активность 60%", BotCfg { activity: 0.60, ..cfg }, true, &prof),
        scen("Курьер", cfg, true, "courier"),
        scen("Инженер", cfg, true, "engineer"),
    ];
    summary.insert("scenarios".into(), serde_json::Value::Array(scenarios));
    summary.insert("profession".into(), prof.clone().into());
    summary.insert("runs".into(), runs.into());
    summary.insert("player_factor".into(), PLAYER_FACTOR.into());
    summary.insert("events_per_run_median".into(), { let mut v: Vec<f64> = rs.iter().map(|r| r.events as f64).collect(); pct(&mut v, 0.5).into() });
    summary.insert("forced_sales_total".into(), rs.iter().map(|r| r.forced).sum::<u32>().into());
    summary.insert("bankrupt_runs".into(), rs.iter().filter(|r| r.bankrupt).count().into());
    summary.insert("sim_seconds".into(), elapsed.into());
    std::fs::write(format!("{out}/summary.json"), serde_json::to_string_pretty(&summary).unwrap()).unwrap();
    print!("{csv}");
    println!("{}", serde_json::to_string_pretty(&summary["scenarios"]).unwrap());
    println!("основной прогон: {runs} забегов за {elapsed:.2} с; вывод в {out}");
    write_balance_upgrades(&prof);
}
