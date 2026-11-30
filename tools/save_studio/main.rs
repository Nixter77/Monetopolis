//! CLI студии сохранений. Логика в `studio.rs`.
mod studio;

use studio::{
    bake, build_report, fixtures_dir, fuzz, help_text, inspect_state, load_input, migrate_raw, read_text,
    replay_check, whatif, LogFile, StudioError, WhatIf,
};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(StudioError::Mismatch(s)) => {
            eprintln!("{s}");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

fn run() -> studio::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") && args.len() == 1 || args.first().map(String::as_str) == Some("help") {
        println!("{}", help_text());
        return Ok(());
    }
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("{}", help_text());
        return Ok(());
    }
    let cmd = args[0].as_str();
    let rest = &args[1..];
    match cmd {
        "--help" | "-h" | "help" => {
            println!("{}", help_text());
            Ok(())
        }
        "inspect" => cmd_inspect(rest),
        "migrate" => cmd_migrate(rest),
        "replay" => cmd_replay(rest),
        "whatif" => cmd_whatif(rest),
        "fuzz" => cmd_fuzz(rest),
        "report" => cmd_report(rest),
        "bake" => cmd_bake(rest),
        other => Err(StudioError::Usage(format!("неизвестная команда {other}. Запустите save_studio --help"))),
    }
}

fn positional(args: &[String]) -> studio::Result<PathBuf> {
    let mut skip = false;
    let mut found = None;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if matches!(a.as_str(), "--out" | "--at-tick" | "--action" | "--n" | "--salt" | "--dir") {
            skip = true;
            continue;
        }
        if a.starts_with('-') {
            return Err(StudioError::Usage(format!("неизвестный флаг {a}")));
        }
        if found.is_some() {
            return Err(StudioError::Usage("лишний аргумент".into()));
        }
        found = Some(PathBuf::from(a));
    }
    found.ok_or_else(|| StudioError::Usage("нужен путь к сейву или логу".into()))
}

fn flag<'a>(args: &'a [String], name: &str) -> studio::Result<Option<&'a str>> {
    let mut iter = args.iter();
    while let Some(a) = iter.next() {
        if a == name {
            return iter.next().map(String::as_str).map(Some).ok_or_else(|| StudioError::Usage(format!("{name} без значения")));
        }
    }
    Ok(None)
}

fn cmd_inspect(args: &[String]) -> studio::Result<()> {
    let path = positional(args)?;
    let loaded = load_input(&read_text(&path)?)?;
    print_inspect(&inspect_state(&loaded.state));
    Ok(())
}

fn print_inspect(i: &studio::Inspect) {
    println!("версия: {}", i.version);
    println!("сид: {}", i.seed);
    println!("профессия: {}", i.profession);
    println!("тик: {}", i.tick);
    println!("касса: {:.2}", i.cash);
    println!("чистая стоимость: {:.2}", i.net_worth);
    println!("тир: {}", i.max_tier);
    println!("активов: {}", i.assets);
    println!("стран: {}", i.countries);
    println!("банкрот: {}", if i.bankrupt { "да" } else { "нет" });
    println!("свободен: {}", if i.free { "да" } else { "нет" });
    if let Some(p) = &i.pending {
        println!("модалка: {p}");
    }
    println!("соперников: {}", i.rivals);
    println!("FNV: {:#x}", i.fnv);
}

fn cmd_migrate(args: &[String]) -> studio::Result<()> {
    let path = positional(args)?;
    let raw = read_text(&path)?;
    let out = migrate_raw(&raw)?;
    let dest = match flag(args, "--out")? {
        Some(p) => PathBuf::from(p),
        None => {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("save");
            path.with_file_name(format!("{stem}.migrated.json"))
        }
    };
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| StudioError::Io(e.to_string()))?;
        }
    }
    fs::write(&dest, &out).map_err(|e| StudioError::Io(e.to_string()))?;
    let loaded = load_input(&out)?;
    println!("записан {}", dest.display());
    print_inspect(&inspect_state(&loaded.state));
    Ok(())
}

fn cmd_replay(args: &[String]) -> studio::Result<()> {
    let path = positional(args)?;
    let loaded = load_input(&read_text(&path)?)?;
    let diffs = replay_check(&loaded.state)?;
    if diffs.is_empty() {
        let i = inspect_state(&loaded.state);
        println!("повтор совпал, тик {}, FNV {:#x}", i.tick, i.fnv);
        Ok(())
    } else {
        for d in &diffs {
            println!("{}: сейв {} / повтор {}", d.field, d.live, d.replay);
        }
        Err(StudioError::Mismatch(format!("расхождений: {}", diffs.len())))
    }
}

fn cmd_whatif(args: &[String]) -> studio::Result<()> {
    let path = positional(args)?;
    let at: u32 = flag(args, "--at-tick")?.ok_or_else(|| StudioError::Usage("нужен --at-tick".into()))?.parse().map_err(|_| StudioError::Usage("--at-tick не число".into()))?;
    let action = WhatIf::parse(flag(args, "--action")?.ok_or_else(|| StudioError::Usage("нужен --action".into()))?)?;
    let raw = read_text(&path)?;
    let log: LogFile = serde_json::from_str(&raw).map_err(|e| StudioError::Load(format!("лог: {e}")))?;
    let rep = whatif(&log, at, action)?;
    println!("{}", serde_json::to_string_pretty(&rep).map_err(|e| StudioError::Io(e.to_string()))?);
    if let Some(err) = &rep.alt_error {
        println!("вариант не доигрался: {err}");
    } else if rep.same {
        println!("состояние не изменилось");
    } else if let (Some(alt_cash), Some(alt_nw)) = (rep.alt_cash, rep.alt_nw) {
        println!("касса {:.2} → {:.2}, ЧС {:.2} → {:.2}", rep.base_cash, alt_cash, rep.base_nw, alt_nw);
        if !rep.same {
            if let Some(alt) = rep.alt_fnv {
                println!("FNV {:#x} → {:#x}", rep.base_fnv, alt);
            }
        }
    }
    Ok(())
}

fn cmd_fuzz(args: &[String]) -> studio::Result<()> {
    let path = positional(args)?;
    let n: u32 = flag(args, "--n")?.unwrap_or("20").parse().map_err(|_| StudioError::Usage("--n не число".into()))?;
    let salt: u64 = flag(args, "--salt")?.unwrap_or("1").parse().map_err(|_| StudioError::Usage("--salt не число".into()))?;
    let raw = read_text(&path)?;
    let rep = fuzz(&raw, n, salt);
    println!("порч: {}", rep.n);
    println!("открылось: {}", rep.opened);
    println!("отвергнуто: {}", rep.rejected);
    println!("соль: {}", rep.salt);
    println!("виды: {}", rep.kinds.join(", "));
    Ok(())
}

fn cmd_report(args: &[String]) -> studio::Result<()> {
    let path = positional(args)?;
    let out = PathBuf::from(flag(args, "--out")?.ok_or_else(|| StudioError::Usage("нужен --out".into()))?);
    let loaded = load_input(&read_text(&path)?)?;
    let rep = build_report(&loaded)?;
    studio::write_report(&rep, &out)?;
    println!("отчёт: {}", out.display());
    println!("вех: {}, точек кассы: {}, расхождений: {}", rep.milestones.len(), rep.cash_curve.len(), rep.diffs.len());
    Ok(())
}

fn cmd_bake(args: &[String]) -> studio::Result<()> {
    let dir = match flag(args, "--dir")? {
        Some(p) => PathBuf::from(p),
        None => fixtures_dir(),
    };
    let manifest = bake(&dir)?;
    println!("фикстур: {}", manifest.fixtures.len());
    println!("каталог: {}", dir.display());
    for item in &manifest.fixtures {
        println!("- {}  {}  FNV {}", item.id, item.file, item.fnv_after_migrate);
    }
    Ok(())
}
