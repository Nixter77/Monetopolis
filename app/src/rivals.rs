//! Генерация ИИ-соперников: имя, внешность, характер. Детерминированно от (seed, индекс).
use crate::bot::{self, BotCfg};
use crate::data::GameData;
use crate::economy::Notice;
use crate::model::{EventState, Look, Player, Rival, Speech, State, Stats, TickSummary};
use crate::rng::{self, h64};
use serde_json::Value;
use std::sync::OnceLock;

pub const RIVALS_JSON: &str = include_str!("../../data/rivals.json");
pub const ARCHETYPES: [&str; 5] = ["business", "coder", "tycoon", "teacher", "farmer"];

struct PersonalityDef {
    id: String, pub name: String, activity: f64, reserve_lv: f64, use_loans: bool, refinance: bool,
    upgrade: bool,
}

struct File {
    count_default: usize,
    names_f: Vec<String>, names_m: Vec<String>,
    surnames_f: Vec<String>, surnames_m: Vec<String>,
    personalities: Vec<PersonalityDef>,
    speech: Value,
}

static FILE_CACHE: OnceLock<File> = OnceLock::new();

fn str_vec(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

fn file() -> &'static File {
    FILE_CACHE.get_or_init(|| {
        let v: Value = serde_json::from_str(RIVALS_JSON).expect("rivals.json");
        let personalities = v["personalities"].as_array().map(|arr| {
            arr.iter().map(|p| PersonalityDef {
                id: p["id"].as_str().unwrap_or("").to_string(),
                name: p["name"].as_str().unwrap_or("").to_string(),
                activity: p["activity"].as_f64().unwrap_or(0.35),
                reserve_lv: p["reserve_lv"].as_f64().unwrap_or(2.0),
                use_loans: p["use_loans"].as_bool().unwrap_or(true),
                refinance: p["refinance"].as_bool().unwrap_or(false),
                upgrade: p["upgrade"].as_bool().unwrap_or(false),
            }).collect()
        }).unwrap_or_default();
        File {
            count_default: v["count_default"].as_u64().unwrap_or(4) as usize,
            names_f: str_vec(&v["names_f"]),
            names_m: str_vec(&v["names_m"]),
            surnames_f: str_vec(&v["surnames_f"]),
            surnames_m: str_vec(&v["surnames_m"]),
            personalities,
            speech: v["speech"].clone(),
        }
    })
}

pub fn default_count() -> usize { file().count_default.clamp(3, 5) }

pub fn personality_name(id: &str) -> String {
    file().personalities.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_else(|| id.to_string())
}

pub fn cfg_for(id: &str) -> BotCfg {
    file().personalities.iter().find(|p| p.id == id).map(|p| BotCfg {
        activity: p.activity, reserve_lv: p.reserve_lv, use_loans: p.use_loans, refinance: p.refinance, upgrade: p.upgrade,
    }).unwrap_or_default()
}

pub fn archetype_of(look: &Look) -> &'static str { ARCHETYPES[(look.outfit as usize) % ARCHETYPES.len()] }

/// Какое объявление исчезло между двумя снимками витрины. Снимок берётся до хода соперника.
fn missing_listing<'a>(before: &'a [crate::model::Listing], after: &[crate::model::Listing]) -> Option<&'a crate::model::Listing> {
    let mut rest = after.to_vec();
    for l in before {
        if let Some(i) = rest.iter().position(|x| x == l) { rest.remove(i); }
        else { return Some(l); }
    }
    None
}

pub fn is_female_archetype(arch_idx: usize) -> bool {
    matches!(arch_idx % ARCHETYPES.len(), 0 | 3) // business, teacher
}

pub fn pick_speech(kind: &str, personality: &str, seed: u64, t: u32, id: u64) -> String {
    let speech = &file().speech[kind];
    let arr = speech.get(personality).or_else(|| speech.get("default")).and_then(|x| x.as_array());
    let Some(arr) = arr else { return String::new() };
    if arr.is_empty() { return String::new(); }
    let i = (h64(seed, t, id, rng::K_BOT) as usize) % arr.len();
    arr[i].as_str().unwrap_or("").to_string()
}

/// Создать `count` соперников (0 — режим «Только я», иначе 3–5) с уникальными характерами, именами и архетипами.
pub fn generate(d: &GameData, seed: u64, count: usize) -> Vec<Rival> {
    if count == 0 { return vec![]; }
    let f = file();
    let n = count.clamp(3, 5);
    let mut used_first = vec![];
    let mut used_names = vec![];
    let mut pers: Vec<&PersonalityDef> = f.personalities.iter().collect();
    // перемешать характеры детерминированно
    for i in 0..pers.len() {
        let j = (h64(seed, 0, i as u64, 0xA11) as usize) % pers.len();
        pers.swap(i, j);
    }
    // перемешать архетипы внешности, чтобы все соперники выглядели по-разному
    let mut arch_order = [0usize, 1, 2, 3, 4];
    for i in 0..arch_order.len() {
        let j = (h64(seed, 0, i as u64, 0xA2C) as usize) % arch_order.len();
        arch_order.swap(i, j);
    }
    let mut out = vec![];
    for i in 0..n {
        let arch_idx = arch_order[i % ARCHETYPES.len()];
        let female = is_female_archetype(arch_idx);
        let (names, surnames) = if female { (&f.names_f, &f.surnames_f) } else { (&f.names_m, &f.surnames_m) };
        let mut first = String::new();
        let mut name = String::new();
        for attempt in 0..32u64 {
            let a = &names[(h64(seed, 0, 200 + i as u64 + attempt * 17, 0x11E) as usize) % names.len()];
            let b = &surnames[(h64(seed, 0, 300 + i as u64 + attempt * 13, 0x51A) as usize) % surnames.len()];
            first = a.clone();
            name = format!("{a} {b}");
            if !used_first.contains(&first) && !used_names.contains(&name) { break; }
        }
        used_first.push(first);
        used_names.push(name.clone());
        let look = Look {
            body: (h64(seed, 0, 400 + i as u64, 0xB0D) % 4) as u8,
            hair: (h64(seed, 0, 401 + i as u64, 0x0A1) % 8) as u8,
            outfit: arch_idx as u8,
            acc: (h64(seed, 0, 403 + i as u64, 0xACC) % 8) as u8,
        };
        // профессия тоже от сида, не обязательно как у игрока
        let pr = &d.bal.professions[(h64(seed, 0, 500 + i as u64, 0x02F) as usize) % d.bal.professions.len()];
        out.push(Rival {
            id: (i as u32) + 1,
            name,
            personality: pers[i % pers.len()].id.clone(),
            look,
            profession: pr.id.clone(),
            p: Player {
                cash: pr.cash, card: 0.0, salary: pr.salary, living: pr.living,
                child_cost: 0.0, has_child: false, liabilities: vec![], free: false, exit_streak: 0, status: 0,
            },
            assets: vec![], max_tier: 1,
            ev: EventState { tax_mult: 1.0, ..Default::default() },
            pending: None, stats: Stats::default(), last: TickSummary::default(),
            countries_hold: 0, won: false, bankrupt: false, next_id: 1000 * (i as u32 + 1),
            speech: None,
        });
    }
    out
}

impl State {
    pub fn with_rivals(d: &GameData, profession: &str, seed: u64, count: usize) -> State {
        let mut s = State::new(d, profession, seed);
        s.rivals = generate(d, seed, count);
        for r in &mut s.rivals { r.stats.peak_nw = r.net_worth(); }
        s
    }

    /// Поменять местами портфель игрока и соперника i (рынок, макро и тик общие).
    pub fn swap_rival(&mut self, i: usize) {
        self.in_rival = !self.in_rival;
        let r = &mut self.rivals[i];
        std::mem::swap(&mut self.p, &mut r.p);
        std::mem::swap(&mut self.assets, &mut r.assets);
        std::mem::swap(&mut self.max_tier, &mut r.max_tier);
        std::mem::swap(&mut self.ev, &mut r.ev);
        std::mem::swap(&mut self.pending, &mut r.pending);
        std::mem::swap(&mut self.stats, &mut r.stats);
        std::mem::swap(&mut self.last, &mut r.last);
        std::mem::swap(&mut self.countries_hold, &mut r.countries_hold);
        std::mem::swap(&mut self.won, &mut r.won);
        std::mem::swap(&mut self.bankrupt, &mut r.bankrupt);
        std::mem::swap(&mut self.next_id, &mut r.next_id);
        std::mem::swap(&mut self.profession, &mut r.profession);
    }

    /// Ход одного соперника по общему рынку. Вызывать, только когда время идёт (конец тика).
    pub fn rival_act(&mut self, i: usize, d: &GameData) -> Vec<Notice> {
        if i >= self.rivals.len() || self.rivals[i].bankrupt { return vec![]; }
        let pers = self.rivals[i].personality.clone();
        let name = self.rivals[i].name.clone();
        let mut cfg = cfg_for(&pers);
        if pers == "sniper" && self.market.iter().any(|l| l.special) { cfg.activity = 1.0; }
        let before = self.rivals[i].assets.len();
        let market_before = self.market.clone();
        let prev_levels: Vec<(u32, u8)> = self.rivals[i].assets.iter().map(|a| (a.id, a.level)).collect();
        self.swap_rival(i);
        // события с выбором: осторожный / карьерист принимают L1 и L8, платят C10, если хватает
        if let Some(p) = self.pending.clone() {
            if p.needs_choice {
                let accept = match (p.id.as_str(), pers.as_str()) {
                    ("C10", "cautious" | "miser") => self.p.cash > self.lv() * 2.0,
                    ("C10", _) => self.p.cash > self.lv() * 4.0,
                    ("L1" | "L8", "miser") => false,
                    _ => true,
                };
                let _ = self.apply(d, crate::economy::Action::ResolveEvent { accept });
            } else {
                self.pending = None;
            }
        }
        let bought = bot::act_seeded(self, d, &cfg, self.rivals[i].id as u64);
        let kind = if bought { self.assets.last().map(|a| a.kind.clone()) } else { None };
        self.swap_rival(i);
        let mut out = vec![];
        let upgraded = self.rivals[i].assets.iter().find_map(|a| {
            let old = prev_levels.iter().find(|x| x.0 == a.id).map_or(a.level, |x| x.1);
            if a.level > old { Some((a.kind.clone(), a.level)) } else { None }
        });
        if let Some((up_kind, up_lvl)) = upgraded {
            let text = pick_speech("upgrade", &pers, self.seed, self.t, self.rivals[i].id as u64);
            self.rivals[i].speech = Some(Speech { text: text.clone(), t: self.t });
            out.push(Notice::RivalUpgraded { name: name.clone(), kind: up_kind, level: up_lvl });
            if !text.is_empty() { out.push(Notice::RivalSpeech { name, text }); }
        } else if bought && self.rivals[i].assets.len() > before {
            let text = pick_speech("buy", &pers, self.seed, self.t, self.rivals[i].id as u64);
            self.rivals[i].speech = Some(Speech { text: text.clone(), t: self.t });
            let gone = missing_listing(&market_before, &self.market);
            out.push(Notice::RivalBought {
                name: name.clone(),
                kind: kind.unwrap_or_default(),
                ask: gone.map(|l| l.ask).unwrap_or(0.0),
                quality: gone.map(|l| l.quality).unwrap_or(0.0),
            });
            if !text.is_empty() { out.push(Notice::RivalSpeech { name, text }); }
        } else if self.t > 0 && self.t % 6 == (self.rivals[i].id % 6) {
            let stale = self.rivals[i].speech.as_ref().map_or(true, |sp| self.t >= sp.t + 5);
            if stale && rng::hash01(self.seed, self.t, self.rivals[i].id as u64, 0x1D1E) < 0.35 {
                let text = pick_speech("idle", &pers, self.seed, self.t, self.rivals[i].id as u64);
                if !text.is_empty() { self.rivals[i].speech = Some(Speech { text, t: self.t }); }
            }
        }
        out
    }

    pub fn rivals_act(&mut self, d: &GameData) -> Vec<Notice> {
        let mut out = vec![];
        let n = self.rivals.len();
        // порядок ходов тоже от сида+тика, чтобы никто всегда не был первым
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| h64(self.seed, self.t, i as u64, 0x0AD));
        for i in order { out.extend(self.rival_act(i, d)); }
        out
    }

    /// Таблица: игрок + соперники, по убыванию чистой стоимости.
    pub fn leaderboard(&self) -> Vec<BoardRow> {
        let mut rows = vec![BoardRow {
            name: "Вы".into(), personality: String::new(), nw: self.net_worth(),
            passive: self.last.passive, is_player: true, bankrupt: self.bankrupt, free: self.p.free,
            look: Look::default(), rival_index: None,
        }];
        for (i, r) in self.rivals.iter().enumerate() {
            rows.push(BoardRow {
                name: r.name.clone(), personality: r.personality.clone(), nw: r.net_worth(),
                passive: r.last.passive, is_player: false, bankrupt: r.bankrupt, free: r.p.free,
                look: r.look.clone(), rival_index: Some(i),
            });
        }
        rows.sort_by(|a, b| b.nw.total_cmp(&a.nw).then(a.is_player.cmp(&b.is_player)));
        rows
    }
}

#[derive(Debug, Clone)]
pub struct BoardRow {
    pub name: String, pub personality: String, pub nw: f64, pub passive: f64,
    pub is_player: bool, pub bankrupt: bool, pub free: bool, pub look: Look, pub rival_index: Option<usize>,
}
