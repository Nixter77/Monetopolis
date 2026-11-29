//! Dev-инструмент: прогнать бота до нужного тика и выдать сохранение (для тестов UI).
//! cargo run --example make_save -- <seed> <tick> [modal|escape] [rivals] > save.txt
//! Затем в консоли браузера: localStorage.setItem("monetopolis.save", <содержимое>) и перезагрузить.
use rdg_core::bot::{self, BotCfg};
use rdg_core::{save, GameData, State};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let tick: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(100);
    let flags: Vec<String> = a.iter().skip(3).cloned().collect();
    let mode = flags.iter().find(|x| *x == "modal" || *x == "escape").cloned().unwrap_or_default();
    let with_rivals = flags.iter().any(|x| x == "rivals");
    let d = GameData::load_embedded().unwrap();
    let mut s = if with_rivals { State::with_rivals(&d, "teacher", seed, 4) } else { State::new(&d, "teacher", seed) };
    let cfg = BotCfg::default();
    loop {
        if s.t >= tick {
            if mode == "modal" && s.pending.is_some() { break; }
            if mode == "escape" && s.p.exit_streak == 2 { break; }
            if mode.is_empty() { break; }
        }
        if mode != "modal" || s.t < tick { s.pending = None; }
        bot::act(&mut s, &d, &cfg);
        s.tick(&d);
        if s.t > tick + 3000 { eprintln!("не нашёл состояние"); break; }
    }
    eprintln!("t={} free={} assets={} rivals={} pending={:?} streak={}", s.t, s.p.free, s.assets.len(), s.rivals.len(), s.pending.as_ref().map(|p| &p.id), s.p.exit_streak);
    print!("{}", save::to_string(&s));
}
