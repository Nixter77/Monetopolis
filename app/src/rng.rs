//! Детерминированная «случайность»: каждое значение — чистая функция (seed, тик, id, ключ).
//! Перезагрузка сохранения на том же тике даёт те же события (анти save-scumming, GDD §3.4).

pub const K_PI: u64 = 1;
pub const K_BASE: u64 = 2;
pub const K_VALUE: u64 = 3;
pub const K_VAC: u64 = 4;
pub const K_EVENT: u64 = 5;
pub const K_EVENT_PICK: u64 = 6;
pub const K_LISTING_PRICE: u64 = 7;
pub const K_LISTING_QUALITY: u64 = 8;
pub const K_BOT: u64 = 9;

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

pub fn h64(seed: u64, t: u32, id: u64, key: u64) -> u64 {
    let a = splitmix(seed ^ 0xA076_1D64_78BD_642F);
    let b = splitmix(a ^ (t as u64).wrapping_mul(0xE703_7ED1_A0B4_28DB));
    let c = splitmix(b ^ id.wrapping_mul(0x8EBC_6AF0_9C88_C6E3));
    splitmix(c ^ key.wrapping_mul(0x5899_65CC_7537_4CC3))
}

/// Равномерно в [0, 1).
pub fn hash01(seed: u64, t: u32, id: u64, key: u64) -> f64 {
    (h64(seed, t, id, key) >> 11) as f64 / (1u64 << 53) as f64
}

pub fn uniform(seed: u64, t: u32, id: u64, key: u64, lo: f64, hi: f64) -> f64 {
    lo + (hi - lo) * hash01(seed, t, id, key)
}

/// Приближённо нормальное N(0,1): сумма 4 равномерных (Ирвин–Холл), только + − ×.
/// GDD §9.4: в симуляции не используем exp/ln/sin — их результат может отличаться между wasm и нативом.
pub fn gauss(seed: u64, t: u32, id: u64, key: u64) -> f64 {
    const SQRT3: f64 = 1.732_050_807_568_877_2;
    let mut s = 0.0;
    for i in 0..4u64 { s += hash01(seed, t, id, key.wrapping_add(i << 32)); }
    (s - 2.0) * SQRT3
}

pub fn str_id(s: &str) -> u64 {
    // FNV-1a 64
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deterministic_and_in_range() {
        for t in 0..1000 {
            let a = hash01(42, t, 7, K_EVENT);
            assert_eq!(a, hash01(42, t, 7, K_EVENT));
            assert!((0.0..1.0).contains(&a));
        }
        let mean: f64 = (0..20000).map(|t| gauss(1, t, 0, K_PI)).sum::<f64>() / 20000.0;
        assert!(mean.abs() < 0.05, "gauss mean {mean}");
    }
}
