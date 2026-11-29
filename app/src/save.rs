//! Сохранение: конверт {v, crc, body} (GDD §9.5). body — JSON состояния, crc — FNV-1a64(body).
use crate::model::{State, SAVE_VERSION};
use serde::{Deserialize, Serialize};

pub const SAVE_KEY: &str = "monetopolis.save";
pub const SETTINGS_KEY: &str = "monetopolis.settings";

#[derive(Serialize, Deserialize)]
struct Envelope { v: u32, crc: String, body: String }

#[derive(Debug, PartialEq)]
pub enum LoadError { Parse(String), Corrupt, TooNew(u32) }

pub fn fnv1a64(b: &[u8]) -> u64 { crate::rng::str_id(std::str::from_utf8(b).unwrap_or("")) }

fn crc_of(body: &str) -> String { format!("{:016x}", crate::rng::str_id(body)) }

pub fn to_string(s: &State) -> String {
    let body = serde_json::to_string(s).expect("state serializes");
    serde_json::to_string(&Envelope { v: SAVE_VERSION, crc: crc_of(&body), body }).expect("envelope")
}

pub fn from_str(raw: &str) -> Result<State, LoadError> {
    let env: Envelope = serde_json::from_str(raw).map_err(|e| LoadError::Parse(e.to_string()))?;
    if crc_of(&env.body) != env.crc { return Err(LoadError::Corrupt); }
    match env.v {
        1 => serde_json::from_str(&env.body).map_err(|e| LoadError::Parse(e.to_string())),
        v => Err(LoadError::TooNew(v)),
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() % 4 != 0 { return None; }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    let val = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    for chunk in clean.chunks_exact(4) {
        let v0 = val(chunk[0])?;
        let v1 = val(chunk[1])?;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        if pad2 && !pad3 { return None; }
        let v2 = if pad2 { 0 } else { val(chunk[2])? };
        let v3 = if pad3 { 0 } else { val(chunk[3])? };
        let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((n >> 16) & 255) as u8);
        if !pad2 { out.push(((n >> 8) & 255) as u8); }
        if !pad3 { out.push((n & 255) as u8); }
    }
    Some(out)
}

/// Короткий код для переноса: история обрезана до 60 точек, обычные объявления не едут с кодом.
pub fn export_code(s: &State) -> String {
    let mut slim = s.clone();
    if slim.history.len() > 60 {
        let drop_n = slim.history.len() - 60;
        slim.history.drain(0..drop_n);
    }
    slim.market.retain(|l| l.special);
    b64_encode(to_string(&slim).as_bytes())
}

pub fn import_code(code: &str) -> Result<State, LoadError> {
    let bytes = b64_decode(code).ok_or_else(|| LoadError::Parse("некорректный base64".into()))?;
    let raw = String::from_utf8(bytes).map_err(|_| LoadError::Parse("некорректная кодировка".into()))?;
    let mut s = from_str(&raw)?;
    let d = crate::GameData::load_embedded().map_err(LoadError::Parse)?;
    let specials: Vec<_> = s.market.iter().filter(|l| l.special).cloned().collect();
    // Как в тике: витрина по максимальному открытому тиру в партии, тир игрока не растёт.
    let saved_tier = s.max_tier;
    let world_tier = saved_tier.max(s.rivals.iter().map(|r| r.max_tier).max().unwrap_or(1));
    s.max_tier = world_tier;
    s.refresh_market(&d);
    s.max_tier = saved_tier;
    for listing in specials.into_iter().rev() {
        s.market.insert(0, listing);
    }
    Ok(s)
}

/// FNV-1a64 канонического JSON состояния. Для сверки native и wasm.
pub fn state_fnv(s: &State) -> u64 {
    let body = serde_json::to_string(s).expect("state serializes");
    crate::rng::str_id(&body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GameData, State};
    #[test]
    fn roundtrip_and_corruption() {
        let d = GameData::load_embedded().unwrap();
        let mut s = State::new(&d, "teacher", 7);
        for _ in 0..50 { s.tick(&d); }
        let raw = to_string(&s);
        assert!(from_str(&raw).unwrap() == s, "roundtrip должен быть бит-в-бит");
        let bad = raw.replacen("\\\"t\\\":50", "\\\"t\\\":51", 1);
        assert_ne!(bad, raw, "подмена должна сработать");
        assert_eq!(from_str(&bad), Err(LoadError::Corrupt));
        assert!(matches!(from_str("{oops"), Err(LoadError::Parse(_))));
        let future = raw.replacen("\"v\":1", "\"v\":9", 1);
        assert_eq!(from_str(&future), Err(LoadError::TooNew(9)));
    }
}
