//! Студия реплеев: разбор сейвов, миграция v, повтор лога, what-if и порча без `rand`.
use rdg_core::bot::{self, BotCfg};
use rdg_core::economy::{Action, ActionError};
use rdg_core::model::{LoggedAction, State};
use rdg_core::rng::h64;
use rdg_core::{save, GameData};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const PLAYER_FACTOR: f64 = 1.3;

#[derive(Debug)]
pub enum StudioError {
    Io(String),
    Load(String),
    Replay(String),
    Usage(String),
    Mismatch(String),
}

impl std::fmt::Display for StudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StudioError::Io(s) | StudioError::Load(s) | StudioError::Replay(s) | StudioError::Usage(s) | StudioError::Mismatch(s) => write!(f, "{s}"),
        }
    }
}

pub type Result<T> = std::result::Result<T, StudioError>;

fn io(e: impl std::fmt::Display) -> StudioError { StudioError::Io(e.to_string()) }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogFile {
    pub profession: String,
    pub seed: u64,
    pub rival_count: usize,
    pub target_t: u32,
    pub log: Vec<LoggedAction>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct Loaded {
    pub state: State,
    pub from_save: bool,
}

pub fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| io(format!("{}: {e}", path.display())))
}

/// Конверт `{v,crc,body}` или файл лога `{profession,seed,log}`.
pub fn load_input(raw: &str) -> Result<Loaded> {
    let v: serde_json::Value = serde_json::from_str(raw).map_err(|e| StudioError::Load(format!("JSON: {e}")))?;
    if v.get("v").is_some() && v.get("body").is_some() {
        let state = save::from_str(raw).map_err(|e| StudioError::Load(format!("сейв: {e:?}")))?;
        return Ok(Loaded { state, from_save: true });
    }
    if v.get("log").is_some() {
        let log: LogFile = serde_json::from_str(raw).map_err(|e| StudioError::Load(format!("лог: {e}")))?;
        let d = data()?;
        let state = play(&d, &log).map_err(|e| StudioError::Replay(format!("{e:?}")))?;
        return Ok(Loaded { state, from_save: false });
    }
    Err(StudioError::Load("не сейв и не лог".into()))
}

pub fn data() -> Result<GameData> {
    GameData::load_embedded().map_err(StudioError::Load)
}

pub fn play(d: &GameData, log: &LogFile) -> std::result::Result<State, ActionError> {
    State::replay(d, &log.profession, log.seed, log.rival_count, log.target_t, &log.log)
}

/// Тот же порядок, что `State::replay`, плюс ряд кассы и простоев.
pub fn trace(d: &GameData, log: &LogFile) -> std::result::Result<(State, Vec<Sample>), ActionError> {
    let mut s = if log.rival_count == 0 {
        State::new(d, &log.profession, log.seed)
    } else {
        State::with_rivals(d, &log.profession, log.seed, log.rival_count)
    };
    let mut sorted = log.log.clone();
    sorted.sort_by_key(|x| x.t);
    let mut pos = 0;
    while pos < sorted.len() && sorted[pos].t == s.t {
        s.apply(d, sorted[pos].action.clone())?;
        pos += 1;
    }
    let mut samples = Vec::new();
    while s.t < log.target_t {
        if s.pending.as_ref().map_or(false, |p| !p.needs_choice) { s.pending = None; }
        s.tick(d);
        let vacant = s.assets.iter().filter(|a| a.last_vacant).count() as u32;
        samples.push(Sample {
            t: s.t,
            cash: s.p.cash,
            nw: s.net_worth(),
            passive: s.last.passive,
            expenses: s.last.expenses,
            cashflow: s.last.cashflow,
            crisis_left: s.ev.crisis_left,
            vacant,
            max_tier: s.assets.iter().map(|a| a.tier).max().unwrap_or(0),
        });
        while pos < sorted.len() && sorted[pos].t == s.t {
            s.apply(d, sorted[pos].action.clone())?;
            pos += 1;
        }
    }
    Ok((s, samples))
}

#[derive(Debug, Clone, Serialize)]
pub struct Sample {
    pub t: u32,
    pub cash: f64,
    pub nw: f64,
    pub passive: f64,
    pub expenses: f64,
    pub cashflow: f64,
    pub crisis_left: u32,
    pub vacant: u32,
    pub max_tier: u8,
}

pub fn log_from_state(s: &State, note: &str) -> LogFile {
    LogFile {
        profession: s.profession.clone(),
        seed: s.seed,
        rival_count: s.rivals.len(),
        target_t: s.t,
        log: s.action_log.clone(),
        note: note.into(),
    }
}

pub fn ticks_per_min(d: &GameData, escape: Option<u32>, tt: u32, mx: u8) -> f64 {
    let tempo = &d.bal.tempo_ticks_per_min_by_tier;
    let tbl = if matches!(escape, Some(e) if tt > e) {
        d.bal.tempo_ticks_per_min_after_escape.as_deref().unwrap_or(tempo)
    } else {
        tempo.as_slice()
    };
    tbl[(mx as usize).min(tbl.len() - 1)]
}

/// Минуты как в `tools/balance_sim`: сумма 1/темп до тика, × 1,3.
pub fn minutes(d: &GameData, escape: Option<u32>, samples: &[Sample], t: u32) -> f64 {
    let mut m = 0.0;
    for sm in samples.iter().take_while(|c| c.t <= t) {
        m += 1.0 / ticks_per_min(d, escape, sm.t, sm.max_tier);
    }
    m * PLAYER_FACTOR
}

#[derive(Debug, Serialize)]
pub struct Inspect {
    pub version: u32,
    pub seed: u64,
    pub profession: String,
    pub tick: u32,
    pub cash: f64,
    pub net_worth: f64,
    pub max_tier: u8,
    pub assets: usize,
    pub countries: usize,
    pub bankrupt: bool,
    pub free: bool,
    pub pending: Option<String>,
    pub rivals: usize,
    pub fnv: u64,
}

pub fn inspect_state(s: &State) -> Inspect {
    Inspect {
        version: s.version,
        seed: s.seed,
        profession: s.profession.clone(),
        tick: s.t,
        cash: s.p.cash,
        net_worth: s.net_worth(),
        max_tier: s.max_tier,
        assets: s.assets.len(),
        countries: s.countries(),
        bankrupt: s.bankrupt,
        free: s.p.free,
        pending: s.pending.as_ref().map(|p| p.id.clone()),
        rivals: s.rivals.len(),
        fnv: save::state_fnv(s),
    }
}

pub fn migrate_raw(raw: &str) -> Result<String> {
    let state = save::from_str(raw).map_err(|e| StudioError::Load(format!("миграция: {e:?}")))?;
    Ok(save::to_string(&state))
}

#[derive(Debug, Serialize)]
pub struct FieldDiff {
    pub field: String,
    pub live: String,
    pub replay: String,
}

pub fn compare_states(live: &State, replayed: &State) -> Vec<FieldDiff> {
    let mut out = Vec::new();
    let push = |out: &mut Vec<FieldDiff>, field: &str, a: String, b: String| {
        if a != b { out.push(FieldDiff { field: field.into(), live: a, replay: b }); }
    };
    push(&mut out, "fnv", save::state_fnv(live).to_string(), save::state_fnv(replayed).to_string());
    push(&mut out, "tick", live.t.to_string(), replayed.t.to_string());
    push(&mut out, "cash", fmt_num(live.p.cash), fmt_num(replayed.p.cash));
    push(&mut out, "net_worth", fmt_num(live.net_worth()), fmt_num(replayed.net_worth()));
    push(&mut out, "assets", live.assets.len().to_string(), replayed.assets.len().to_string());
    push(&mut out, "max_tier", live.max_tier.to_string(), replayed.max_tier.to_string());
    push(&mut out, "countries", live.countries().to_string(), replayed.countries().to_string());
    push(&mut out, "bankrupt", live.bankrupt.to_string(), replayed.bankrupt.to_string());
    push(&mut out, "free", live.p.free.to_string(), replayed.p.free.to_string());
    out
}

fn fmt_num(x: f64) -> String { format!("{x:.6}") }

pub fn replay_check(s: &State) -> Result<Vec<FieldDiff>> {
    let d = data()?;
    let log = log_from_state(s, "");
    let replayed = play(&d, &log).map_err(|e| StudioError::Replay(format!("{e:?}")))?;
    Ok(compare_states(s, &replayed))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WhatIf {
    InvertEvent,
    DelayRefi,
    SkipTrap,
}

impl WhatIf {
    pub fn parse(s: &str) -> Result<Self> {
        match s {
            "invert-event" => Ok(WhatIf::InvertEvent),
            "delay-refi" => Ok(WhatIf::DelayRefi),
            "skip-trap" => Ok(WhatIf::SkipTrap),
            other => Err(StudioError::Usage(format!("неизвестное действие {other}. Жду invert-event, delay-refi или skip-trap"))),
        }
    }
}

pub fn apply_whatif(log: &LogFile, at: u32, kind: WhatIf) -> Result<LogFile> {
    let mut alt = log.clone();
    match kind {
        WhatIf::InvertEvent => {
            let pos = alt.log.iter().position(|a| a.t >= at && matches!(a.action, Action::ResolveEvent { .. }))
                .or_else(|| alt.log.iter().position(|a| matches!(a.action, Action::ResolveEvent { .. })))
                .ok_or_else(|| StudioError::Usage("в логе нет ResolveEvent".into()))?;
            if let Action::ResolveEvent { accept } = &mut alt.log[pos].action { *accept = !*accept; }
        }
        WhatIf::DelayRefi => {
            let pos = alt.log.iter().position(|a| a.t >= at && matches!(a.action, Action::Refinance { .. }))
                .or_else(|| alt.log.iter().position(|a| matches!(a.action, Action::Refinance { .. })))
                .ok_or_else(|| StudioError::Usage("в логе нет Refinance".into()))?;
            alt.log[pos].t = alt.log[pos].t.saturating_add(6);
        }
        WhatIf::SkipTrap => {
            let pos = alt.log.iter().position(|a| a.t >= at && matches!(a.action, Action::BuyTrap { .. }))
                .or_else(|| alt.log.iter().position(|a| matches!(a.action, Action::BuyTrap { .. })))
                .ok_or_else(|| StudioError::Usage("в логе нет BuyTrap".into()))?;
            alt.log.remove(pos);
        }
    }
    Ok(alt)
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct WhatIfReport {
    pub action: String,
    pub at_tick: u32,
    pub base_cash: f64,
    pub alt_cash: Option<f64>,
    pub base_nw: f64,
    pub alt_nw: Option<f64>,
    pub base_escaped: Option<u32>,
    pub alt_escaped: Option<u32>,
    pub base_fnv: u64,
    pub alt_fnv: Option<u64>,
    pub same: bool,
    #[serde(default)]
    pub alt_error: Option<String>,
}

pub fn whatif(log: &LogFile, at: u32, kind: WhatIf) -> Result<WhatIfReport> {
    let d = data()?;
    let base = play(&d, log).map_err(|e| StudioError::Replay(format!("база: {e:?}")))?;
    let alt_log = apply_whatif(log, at, kind)?;
    let action = match kind { WhatIf::InvertEvent => "invert-event", WhatIf::DelayRefi => "delay-refi", WhatIf::SkipTrap => "skip-trap" }.to_string();
    let base_fnv = save::state_fnv(&base);
    match play(&d, &alt_log) {
        Ok(alt) => {
            let alt_fnv = save::state_fnv(&alt);
            Ok(WhatIfReport {
                action, at_tick: at,
                base_cash: base.p.cash, alt_cash: Some(alt.p.cash),
                base_nw: base.net_worth(), alt_nw: Some(alt.net_worth()),
                base_escaped: base.stats.escaped_t, alt_escaped: alt.stats.escaped_t,
                base_fnv, alt_fnv: Some(alt_fnv), same: base_fnv == alt_fnv, alt_error: None,
            })
        }
        Err(e) => Ok(WhatIfReport {
            action, at_tick: at,
            base_cash: base.p.cash, alt_cash: None,
            base_nw: base.net_worth(), alt_nw: None,
            base_escaped: base.stats.escaped_t, alt_escaped: None,
            base_fnv, alt_fnv: None, same: false,
            alt_error: Some(e.text()),
        }),
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FuzzReport {
    pub n: u32,
    pub salt: u64,
    pub opened: u32,
    pub rejected: u32,
    pub kinds: Vec<String>,
}

pub fn fuzz(raw: &str, n: u32, salt: u64) -> FuzzReport {
    let mut opened = 0;
    let mut rejected = 0;
    let mut kinds = Vec::new();
    for i in 0..n {
        let kind = (h64(salt, i, 1, 0x5A17) % 5) as u8;
        let name = match kind { 0 => "truncate", 1 => "crc", 2 => "swap", 3 => "zero-field", _ => "version" };
        kinds.push(name.into());
        let mutated = mutate(raw, salt, i, kind);
        match save::from_str(&mutated) {
            Ok(_) => opened += 1,
            Err(_) => rejected += 1,
        }
    }
    FuzzReport { n, salt, opened, rejected, kinds }
}

fn mutate(raw: &str, salt: u64, i: u32, kind: u8) -> String {
    match kind {
        0 => {
            let keep = (raw.chars().count() / 2).max(1);
            raw.chars().take(keep).collect()
        }
        1 => {
            if let Some(pos) = raw.find("\"crc\":\"") {
                let start = pos + 7;
                let bytes = raw.as_bytes();
                if start < bytes.len() {
                    let mut v = raw.as_bytes().to_vec();
                    let b = v[start];
                    v[start] = if b == b'0' { b'1' } else { b'0' };
                    return String::from_utf8_lossy(&v).into_owned();
                }
            }
            format!("{raw} ")
        }
        2 => {
            let mut v = raw.as_bytes().to_vec();
            if v.len() < 4 { return raw.into(); }
            let a = (h64(salt, i, 2, 0x5A17) as usize) % v.len();
            let b = (h64(salt, i, 3, 0x5A17) as usize) % v.len();
            v.swap(a, b);
            String::from_utf8_lossy(&v).into_owned()
        }
        3 => {
            if let Some(pos) = raw.find("\\\"cash\\\":") {
                let rest = &raw[pos..];
                if let Some(rel) = rest.find(':') {
                    let num_at = pos + rel + 1;
                    let tail = &raw[num_at..];
                    let end = tail.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E' || c == '+')).unwrap_or(tail.len());
                    if end > 0 {
                        return format!("{}0{}", &raw[..num_at], &raw[num_at + end..]);
                    }
                }
            }
            raw.replacen("\"v\":1", "\"v\":1", 1)
        }
        _ => raw.replacen("\"v\":1", "\"v\":99", 1),
    }
}

#[derive(Debug, Serialize)]
pub struct Milestone {
    pub name: String,
    pub tick: Option<u32>,
    pub minutes: Option<f64>,
}

pub fn milestones(d: &GameData, s: &State, samples: &[Sample]) -> Vec<Milestone> {
    let esc = s.stats.escaped_t;
    let mut rows = vec![Milestone { name: "выход из бегов".into(), tick: esc, minutes: esc.map(|t| minutes(d, esc, samples, t)) }];
    for tier in 1..=8u8 {
        let tick = s.stats.first_tier_t.get(tier as usize).copied().flatten();
        let name = if tier == 5 { "завод T5".into() } else if tier == 8 { "первая страна T8".into() } else { format!("первый тир T{tier}") };
        rows.push(Milestone { name, tick, minutes: tick.map(|t| minutes(d, esc, samples, t)) });
    }
    let three = if s.countries() >= 3 { s.stats.won_t.or(Some(s.t)) } else { s.stats.won_t };
    rows.push(Milestone { name: "три страны".into(), tick: three.filter(|_| s.won || s.countries() >= 3), minutes: three.filter(|_| s.won).map(|t| minutes(d, esc, samples, t)) });
    rows
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub inspect: Inspect,
    pub milestones: Vec<Milestone>,
    pub crisis_hits: Vec<u32>,
    pub crisis_months: u32,
    pub vacant_months: u32,
    pub cash_curve: Vec<Sample>,
    pub actions: usize,
    pub diffs: Vec<FieldDiff>,
}

pub fn build_report(loaded: &Loaded) -> Result<Report> {
    let d = data()?;
    let log = log_from_state(&loaded.state, "");
    let (traced, samples) = trace(&d, &log).map_err(|e| StudioError::Replay(format!("{e:?}")))?;
    let diffs = if loaded.from_save { compare_states(&loaded.state, &traced) } else { compare_states(&traced, &traced) };
    let crisis_hits: Vec<u32> = loaded.state.ev.log.iter().filter(|e| e.id == "C1").map(|e| e.t).collect();
    let crisis_months = samples.iter().filter(|s| s.crisis_left > 0).count() as u32;
    let vacant_months = samples.iter().filter(|s| s.vacant > 0).count() as u32;
    Ok(Report {
        inspect: inspect_state(&loaded.state),
        milestones: milestones(&d, &loaded.state, &samples),
        crisis_hits,
        crisis_months,
        vacant_months,
        cash_curve: samples,
        actions: loaded.state.action_log.len(),
        diffs,
    })
}

pub fn write_report(rep: &Report, dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).map_err(io)?;
    let md = render_md(rep);
    fs::write(dir.join("report.md"), md).map_err(io)?;
    fs::write(dir.join("report.json"), serde_json::to_string_pretty(rep).map_err(io)?).map_err(io)?;
    fs::write(dir.join("report.html"), render_html(rep)).map_err(io)?;
    Ok(())
}

fn render_md(rep: &Report) -> String {
    let i = &rep.inspect;
    let mut s = String::new();
    s.push_str("# Отчёт студии сохранений\n\n");
    let yes = |v: bool| if v { "да" } else { "нет" };
    s.push_str(&format!("- Версия конверта в состоянии: {}\n- Профессия: {}\n- Сид: {}\n- Тик: {}\n- Касса: {:.2}\n- Чистая стоимость: {:.2}\n- Тир: {}\n- Активов: {}\n- Стран: {}\n- Банкрот: {}\n- Свободен: {}\n- FNV: {:#x}\n- Действий в логе: {}\n\n",
        i.version, i.profession, i.seed, i.tick, i.cash, i.net_worth, i.max_tier, i.assets, i.countries, yes(i.bankrupt), yes(i.free), i.fnv, rep.actions));
    s.push_str("## Вехи\n\n| Веха | Тик | Минуты игрока |\n|---|---:|---:|\n");
    for m in &rep.milestones {
        s.push_str(&format!("| {} | {} | {} |\n", m.name, m.tick.map(|t| t.to_string()).unwrap_or_else(|| "—".into()), m.minutes.map(|x| format!("{x:.1}")).unwrap_or_else(|| "—".into())));
    }
    s.push_str(&format!("\n## Кризис и простой\n\n- Удары C1 на тиках: {}\n- Месяцев с пониженным доходом после кризиса: {}\n- Месяцев, где хотя бы один актив простаивал: {}\n\n",
        if rep.crisis_hits.is_empty() { "нет".into() } else { rep.crisis_hits.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(", ") },
        rep.crisis_months, rep.vacant_months));
    s.push_str("## Расхождения живого сейва и повтора\n\n");
    if rep.diffs.is_empty() {
        s.push_str("Пусто.\n\n");
    } else {
        for d in &rep.diffs {
            s.push_str(&format!("- {}: сейв {} / повтор {}\n", d.field, d.live, d.replay));
        }
        s.push('\n');
    }
    s.push_str("## Касса\n\n| Тик | Касса | ЧС | Поток |\n|---:|---:|---:|---:|\n");
    for c in rep.cash_curve.iter().step_by(step_of(rep.cash_curve.len())) {
        s.push_str(&format!("| {} | {:.0} | {:.0} | {:.0} |\n", c.t, c.cash, c.nw, c.cashflow));
    }
    s.push_str("\nМинуты: темп `tempo_ticks_per_min_by_tier`, после выхода `tempo_ticks_per_min_after_escape`, если он задан, множитель игрока ×1,3. Так же считает `tools/balance_sim`.\n");
    s
}

fn step_of(n: usize) -> usize { if n > 80 { n / 40 } else { 1 }.max(1) }

fn render_html(rep: &Report) -> String {
    let mut rows = String::new();
    for c in &rep.cash_curve {
        rows.push_str(&format!("<tr><td>{}</td><td>{:.0}</td><td>{:.0}</td></tr>", c.t, c.cash, c.nw));
    }
    format!(r#"<!DOCTYPE html><html lang="ru"><head><meta charset="utf-8"><title>Студия сохранений</title>
<style>body{{font:16px sans-serif;background:#1b1e2b;color:#f4efe4;margin:24px}}table{{border-collapse:collapse}}td,th{{border:1px solid #444;padding:4px 8px}}</style>
</head><body><h1>Забег, тик {}</h1><p>FNV {fnv:#x}</p><table><tr><th>Тик</th><th>Касса</th><th>ЧС</th></tr>{rows}</table></body></html>"#,
        rep.inspect.tick, fnv = rep.inspect.fnv, rows = rows)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ManifestItem {
    pub id: String,
    pub file: String,
    pub envelope_v: u32,
    pub origin: String,
    pub seed: u64,
    pub tick: u32,
    pub fnv_after_migrate: String,
    pub note: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Manifest { pub policy: String, pub fixtures: Vec<ManifestItem> }

pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tools/save_studio/fixtures")
}

fn run_until(
    d: &GameData,
    seed: u64,
    rivals: usize,
    max_t: u32,
    cfg: &BotCfg,
    mut extra: impl FnMut(&mut State, &GameData),
    mut stop: impl FnMut(&State) -> bool,
) -> State {
    let mut s = if rivals == 0 { State::new(d, "teacher", seed) } else { State::with_rivals(d, "teacher", seed, rivals) };
    while s.t < max_t && !s.bankrupt && !s.won {
        bot::act(&mut s, d, cfg);
        extra(&mut s, d);
        s.tick(d);
        if stop(&s) { break; }
    }
    s
}

/// Ловушка в кредит не требует кассы. Покупка за кэш — только если кэш уже есть.
/// Скрытую прибавку к кассе не делаем: повтор её не увидит.
fn already_bought(s: &State, id: &str) -> bool {
    s.action_log.iter().any(|a| matches!(&a.action, Action::BuyTrap { trap_id } if trap_id == id))
}

fn buy_trap(s: &mut State, d: &GameData, id: &str) -> bool {
    if already_bought(s, id) { return true; }
    let Some(tr) = d.bal.traps.iter().find(|t| t.id == id) else { return false };
    if tr.loan_ticks == 0 && s.p.cash < tr.price { return false; }
    s.apply(d, Action::BuyTrap { trap_id: id.into() }).is_ok()
}

fn has_kind(s: &State, kind: &str) -> bool {
    s.action_log.iter().any(|a| match (&a.action, kind) {
        (Action::Buy { .. }, "buy") => true,
        (Action::Sell { .. }, "sell") => true,
        (Action::Upgrade { .. }, "upgrade") => true,
        (Action::Repay { .. }, "repay") => true,
        (Action::Refinance { .. }, "refi") => true,
        (Action::BuyTrap { .. }, "trap") => true,
        (Action::ResolveEvent { .. }, "event") => true,
        _ => false,
    })
}

fn kind_list(s: &State) -> String {
    ["buy", "sell", "upgrade", "repay", "refi", "trap", "event"].into_iter().filter(|k| has_kind(s, k)).collect::<Vec<_>>().join(", ")
}

fn noop(_: &mut State, _: &GameData) {}
fn never(_: &State) -> bool { false }

fn loan_and_level(s: &State) -> bool {
    s.assets.iter().any(|a| a.level >= 2) && s.assets.iter().any(|a| a.loan > 1.0)
}

fn long_ready(s: &State) -> bool {
    let kinds = kind_list(s).split(", ").filter(|k| !k.is_empty()).count();
    let base = s.t >= 80 && has_kind(s, "trap") && has_kind(s, "buy") && (has_kind(s, "upgrade") || has_kind(s, "sell")) && kinds >= 3;
    base && (has_kind(s, "refi") || s.t >= 200)
}

pub fn bake(dir: &Path) -> Result<Manifest> {
    fs::create_dir_all(dir).map_err(io)?;
    let d = data()?;
    let src_v1 = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/save_v1.json");
    let v1_raw = fs::read_to_string(&src_v1).map_err(io)?;
    fs::write(dir.join("save_v1.json"), &v1_raw).map_err(io)?;

    let early = run_until(&d, 11, 0, 12, &BotCfg::default(), noop, never);
    if early.t == 0 || early.assets.iter().any(|a| a.tier > 1) {
        return Err(StudioError::Replay("короткий забег вышел из T1".into()));
    }

    let escape_cfg = BotCfg { activity: 1.0, reserve_lv: 0.0, use_loans: true, refinance: false, upgrade: false };
    let mut escape = None;
    for seed in [2u64, 1, 3, 5, 8, 11, 13] {
        let s = run_until(&d, seed, 0, 700, &escape_cfg, noop, |s| s.p.free);
        if s.p.free {
            escape = Some(s);
            break;
        }
    }
    let escape = escape.ok_or_else(|| StudioError::Replay("не дошёл до выхода".into()))?;

    let up_cfg = BotCfg { activity: 1.0, reserve_lv: 0.5, use_loans: true, refinance: true, upgrade: true };
    let mut upgraded = None;
    for seed in [6u64, 2, 4, 8, 1, 9, 12, 15] {
        let s = run_until(&d, seed, 0, 360, &up_cfg, noop, loan_and_level);
        if loan_and_level(&s) {
            upgraded = Some(s);
            break;
        }
    }
    let upgraded = upgraded.ok_or_else(|| StudioError::Replay("нет улучшения Ур.2 с кредитом".into()))?;

    let mut pending_state = None;
    for seed in 1..60u64 {
        let mut s = State::new(&d, "teacher", seed);
        for _ in 0..120 {
            if s.pending.is_some() { break; }
            bot::act(&mut s, &d, &BotCfg::default());
            s.tick(&d);
            if s.pending.is_some() { break; }
        }
        if s.pending.is_some() {
            pending_state = Some(s);
            break;
        }
    }
    let pending_state = pending_state.ok_or_else(|| StudioError::Replay("не поймал модалку".into()))?;

    let rivals = run_until(&d, 9, 4, 24, &BotCfg::default(), noop, never);
    if rivals.rivals.len() != 4 { return Err(StudioError::Replay("соперников не 4".into())); }

    let trap = run_until(&d, 4, 0, 8, &BotCfg::default(), |s, d| {
        if s.t >= 1 { let _ = buy_trap(s, d, "car"); }
    }, |s| s.p.liabilities.iter().any(|l| l.trap_id == "car"));
    if !trap.p.liabilities.iter().any(|l| l.trap_id == "car") {
        return Err(StudioError::Replay("ловушка не купилась".into()));
    }

    let mut long = None;
    for seed in [8u64, 6, 4, 2, 9, 11, 15, 21] {
        let s = run_until(&d, seed, 0, 260, &up_cfg, |s, d| {
            if s.t < 20 || s.action_log.iter().any(|a| matches!(a.action, Action::BuyTrap { .. })) { return; }
            if !buy_trap(s, d, "vacation") && s.t >= 60 {
                let _ = buy_trap(s, d, "car");
            }
        }, long_ready);
        if long_ready(&s) {
            long = Some(s);
            break;
        }
    }
    let long = long.ok_or_else(|| StudioError::Replay("длинный забег не набрал разные действия".into()))?;

    let escape_note = format!("сразу после выхода, сид {}, тик {}", escape.seed, escape.t);
    let upgrade_note = format!("кредит и Ур.≥2, сид {}, тик {}", upgraded.seed, upgraded.t);
    let pending_id = pending_state.pending.as_ref().map(|p| p.id.clone()).unwrap_or_default();
    let pending_note = format!("модалка {pending_id} ещё не закрыта, сид {}", pending_state.seed);
    let trap_note = format!("куплена машина, сид {}, тик {}", trap.seed, trap.t);
    let long_note = format!("тик {}, действия: {}", long.t, kind_list(&long));
    let early_note = format!("первые месяцы, только T1, сид {}, тик {}, активов {}", early.seed, early.t, early.assets.len());

    let specs = [
        ("early_t1", &early, early_note),
        ("after_escape", &escape, escape_note),
        ("loan_upgrade", &upgraded, upgrade_note),
        ("pending_modal", &pending_state, pending_note),
        ("four_rivals", &rivals, "четыре соперника, сид 9, 24 тика".to_string()),
        ("trap_car", &trap, trap_note),
        ("long_mixed", &long, long_note),
    ];
    for (id, st, _) in &specs {
        let diffs = replay_check(st)?;
        if !diffs.is_empty() {
            return Err(StudioError::Mismatch(format!("{id}: {}", diffs.iter().map(|d| format!("{} {}/{}", d.field, d.live, d.replay)).collect::<Vec<_>>().join("; "))));
        }
        fs::write(dir.join(format!("{id}.json")), save::to_string(st)).map_err(io)?;
        fs::write(dir.join(format!("{id}_log.json")), serde_json::to_string_pretty(&log_from_state(st, id)).map_err(io)?).map_err(io)?;
    }
    let long_log = log_from_state(&long, "long");
    let trap_tick = long.action_log.iter().find(|a| matches!(a.action, Action::BuyTrap { .. })).map(|a| a.t).unwrap_or(20);
    let wi = whatif(&long_log, trap_tick, WhatIf::SkipTrap)?;
    if wi.same { return Err(StudioError::Mismatch("skip-trap не изменил забег".into())); }
    fs::write(dir.join("whatif_skip_trap.json"), serde_json::to_string_pretty(&wi).map_err(io)?).map_err(io)?;

    let mut items = vec![item_from_raw("save_v1", "save_v1.json", &v1_raw, "копия app/tests/fixtures/save_v1.json", "золотой сейв v1, тик 60. Лог действий в нём пуст: повтор конверта с пустым логом не обязан совпасть, контракт — открытие и тик +1.")?];
    for (id, st, note) in specs {
        items.push(item_from_state(id, &format!("{id}.json"), st, "сгенерировано студией на ядре этой ветки, учитель", &note)?);
    }
    let manifest = Manifest { policy: POLICY.into(), fixtures: items };
    fs::write(dir.join("manifest.json"), serde_json::to_string_pretty(&manifest).map_err(io)?).map_err(io)?;
    Ok(manifest)
}

fn item_from_raw(id: &str, file: &str, raw: &str, origin: &str, note: &str) -> Result<ManifestItem> {
    let migrated = migrate_raw(raw)?;
    let s = save::from_str(&migrated).map_err(|e| StudioError::Load(format!("{e:?}")))?;
    Ok(ManifestItem {
        id: id.into(), file: file.into(), envelope_v: 1, origin: origin.into(),
        seed: s.seed, tick: s.t, fnv_after_migrate: format!("{:#x}", save::state_fnv(&s)), note: note.into(),
    })
}

fn item_from_state(id: &str, file: &str, s: &State, origin: &str, note: &str) -> Result<ManifestItem> {
    item_from_raw(id, file, &save::to_string(s), origin, note)
}

pub const POLICY: &str = "\
Конверт {v, crc, body}. crc — FNV-1a64 текста body. Сейчас живая версия v = 1.\n\
- Неизвестный v больше текущего: загрузка отвергается (TooNew), миграция не угадывает будущее.\n\
- Битый crc: сейв отвергается, студия его не чинит.\n\
- Обрезанный или не-JSON: отвергается.\n\
- Лишнее поле в body: serde его игнорирует. Повторная запись миграции выкидывает лишнее и ставит свежий crc.\n\
- Нет нового поля: действует #[serde(default)] (соперники, лог, уровень, щель кризиса). Бамп v только вместе с явной миграцией.\n\
- v = 1 читается как есть и переписывается текущим to_string.\n";

pub fn help_text() -> &'static str {
    "Студия сохранений Монетополиса\n\n\
Команды:\n\
  save_studio inspect <сейв-или-лог>\n\
  save_studio migrate <сейв> [--out файл]\n\
  save_studio replay <сейв-или-лог>\n\
  save_studio whatif <лог> --at-tick N --action invert-event|delay-refi|skip-trap\n\
  save_studio fuzz <сейв> --n K --salt S\n\
  save_studio report <сейв-или-лог> --out каталог\n\
  save_studio bake [--dir каталог]\n\n\
inspect печатает версию, сид, профессию, тик, кассу, чистую стоимость, тир, активы, страны, банкротство и FNV.\n\
replay сравнивает сейв с повтором лога. Код выхода 2, если поля разъехались.\n\
fuzz портит сейв детерминированно через hash01/h64, без крейта rand.\n\
Минуты в отчёте считаются как в balance_sim: 1/темп и ×1,3.\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use rdg_core::save;

    fn manifest() -> Manifest {
        let raw = fs::read_to_string(fixtures_dir().join("manifest.json")).expect("манифест");
        serde_json::from_str(&raw).expect("json манифеста")
    }

    #[test]
    fn manifest_opens_and_covers_classes() {
        let m = manifest();
        assert!(m.fixtures.len() >= 8, "фикстур {}", m.fixtures.len());
        assert!(m.policy.contains("Битый crc"));
        let ids: Vec<_> = m.fixtures.iter().map(|f| f.id.as_str()).collect();
        for id in ["save_v1", "early_t1", "after_escape", "loan_upgrade", "pending_modal", "four_rivals", "trap_car", "long_mixed"] {
            assert!(ids.contains(&id), "нет {id}");
        }
        let d = data().unwrap();
        for item in &m.fixtures {
            let raw = fs::read_to_string(fixtures_dir().join(&item.file)).unwrap_or_else(|e| panic!("{}: {e}", item.file));
            let s = save::from_str(&raw).unwrap_or_else(|e| panic!("{} не открылся: {e:?}", item.file));
            assert_eq!(s.version, 1);
            assert_eq!(format!("{:#x}", save::state_fnv(&s)), item.fnv_after_migrate);
            let _ = d.bal.tiers.len();
        }
    }

    #[test]
    fn save_v1_ticks_forward() {
        let raw = fs::read_to_string(fixtures_dir().join("save_v1.json")).unwrap();
        let mut s = save::from_str(&raw).unwrap();
        assert_eq!(s.t, 60);
        let d = data().unwrap();
        s.tick(&d);
        assert_eq!(s.t, 61);
    }

    #[test]
    fn golden_logs_replay_to_manifest_fnv() {
        let m = manifest();
        let d = data().unwrap();
        for item in &m.fixtures {
            if item.id == "save_v1" { continue; }
            let log_path = fixtures_dir().join(format!("{}_log.json", item.id));
            let raw = fs::read_to_string(&log_path).unwrap_or_else(|e| panic!("{}: {e}", log_path.display()));
            let log: LogFile = serde_json::from_str(&raw).unwrap();
            let played = play(&d, &log).unwrap();
            assert_eq!(format!("{:#x}", save::state_fnv(&played)), item.fnv_after_migrate, "{}", item.id);
            assert!(replay_check(&played).unwrap().is_empty(), "{}", item.id);
        }
    }

    #[test]
    fn fuzz_is_deterministic_and_rejects_some() {
        let raw = fs::read_to_string(fixtures_dir().join("save_v1.json")).unwrap();
        let a = fuzz(&raw, 40, 7);
        let b = fuzz(&raw, 40, 7);
        assert_eq!(a, b);
        assert_eq!(a.opened + a.rejected, 40);
        assert!(a.rejected > 0);
        let future = raw.replacen("\"v\":1", "\"v\":99", 1);
        assert!(save::from_str(&future).is_err());
        let bad = raw.replacen("\"crc\":\"", "\"crc\":\"0", 1);
        assert!(save::from_str(&bad).is_err());
    }

    #[test]
    fn whatif_edits_the_log_without_playing() {
        let log = LogFile {
            profession: "teacher".into(),
            seed: 1,
            rival_count: 0,
            target_t: 30,
            note: String::new(),
            log: vec![
                rdg_core::model::LoggedAction { t: 10, action: Action::ResolveEvent { accept: true } },
                rdg_core::model::LoggedAction { t: 12, action: Action::Refinance { asset_id: 1 } },
                rdg_core::model::LoggedAction { t: 20, action: Action::BuyTrap { trap_id: "car".into() } },
            ],
        };
        let inv = apply_whatif(&log, 0, WhatIf::InvertEvent).unwrap();
        assert!(matches!(inv.log[0].action, Action::ResolveEvent { accept: false }));
        let delayed = apply_whatif(&log, 0, WhatIf::DelayRefi).unwrap();
        assert_eq!(delayed.log[1].t, 18);
        let skipped = apply_whatif(&log, 0, WhatIf::SkipTrap).unwrap();
        assert_eq!(skipped.log.len(), 2);
    }

    #[test]
    fn whatif_skip_trap_matches_file() {
        let committed: WhatIfReport = serde_json::from_str(&fs::read_to_string(fixtures_dir().join("whatif_skip_trap.json")).unwrap()).unwrap();
        let log: LogFile = serde_json::from_str(&fs::read_to_string(fixtures_dir().join("long_mixed_log.json")).unwrap()).unwrap();
        let again = whatif(&log, committed.at_tick, WhatIf::SkipTrap).unwrap();
        assert!(!again.same);
        assert_eq!(again.base_fnv, committed.base_fnv);
        assert_eq!(again.alt_fnv, committed.alt_fnv);
        assert!((again.base_cash - committed.base_cash).abs() < 1e-6);
        assert!((again.alt_cash.unwrap() - committed.alt_cash.unwrap()).abs() < 1e-6);
    }

    #[test]
    fn minutes_follow_balance_sim_scale() {
        let d = data().unwrap();
        let sample = |t, tier| Sample { t, cash: 0.0, nw: 0.0, passive: 0.0, expenses: 0.0, cashflow: 0.0, crisis_left: 0, vacant: 0, max_tier: tier };
        let samples = vec![sample(1, 4), sample(2, 4)];
        let before = ticks_per_min(&d, Some(1), 1, 4);
        let after = ticks_per_min(&d, Some(1), 2, 4);
        assert!(d.bal.tempo_ticks_per_min_after_escape.is_some());
        assert_ne!(before, after);
        let expect = (1.0 / before + 1.0 / after) * PLAYER_FACTOR;
        let got = minutes(&d, Some(1), &samples, 2);
        assert!((got - expect).abs() < 1e-9);
    }

    #[test]
    fn report_writes_markdown_and_json() {
        let log_raw = fs::read_to_string(fixtures_dir().join("early_t1_log.json")).unwrap();
        let loaded = load_input(&log_raw).unwrap();
        let rep = build_report(&loaded).unwrap();
        assert!(!rep.milestones.is_empty());
        assert!(!rep.cash_curve.is_empty());
        let dir = std::env::temp_dir().join("monetopolis-save-studio-test");
        let _ = fs::remove_dir_all(&dir);
        write_report(&rep, &dir).unwrap();
        let md = fs::read_to_string(dir.join("report.md")).unwrap();
        let js = fs::read_to_string(dir.join("report.json")).unwrap();
        assert!(md.contains("Вехи"));
        assert!(md.contains("Касса"));
        assert!(js.contains("cash_curve"));
        assert!(fs::read_to_string(dir.join("report.html")).unwrap().contains("<table"));
        let _ = fs::remove_dir_all(&dir);
    }
}
