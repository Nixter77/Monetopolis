//! Форматирование чисел по-русски: «12 345 $», «1,25 млн $», «+120 $».

fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { out.push(' '); }
        out.push(ch);
    }
    out
}

/// Полная сумма до 10 млн, дальше — сокращённо.
pub fn money(x: f64) -> String {
    if !x.is_finite() { return "∞ $".into(); }
    let neg = x < 0.0;
    let a = x.abs();
    let body = if a < 10_000_000.0 { format!("{} $", group(a.round() as u64)) } else { short_abs(a) };
    if neg { format!("−{body}") } else { body }
}

fn short_abs(a: f64) -> String {
    let (v, unit) = if a >= 1e12 { (a / 1e12, "трлн") } else if a >= 1e9 { (a / 1e9, "млрд") } else if a >= 1e6 { (a / 1e6, "млн") } else if a >= 1e4 { (a / 1e3, "тыс.") } else { return format!("{} $", group(a.round() as u64)); };
    let s = if v >= 100.0 { format!("{v:.0}") } else if v >= 10.0 { format!("{v:.1}") } else { format!("{v:.2}") };
    format!("{} {unit} $", s.replace('.', ","))
}

/// Всегда сокращённо (для плашек и всплывающих чисел).
pub fn money_short(x: f64) -> String {
    if !x.is_finite() { return "∞ $".into(); }
    let body = short_abs(x.abs());
    if x < 0.0 { format!("−{body}") } else { body }
}

/// Со знаком: «+120 $» / «−45 $».
pub fn signed(x: f64) -> String {
    if x >= 0.0 { format!("+{}", money_short(x)) } else { money_short(x) }
}

pub fn pct(x: f64) -> String { format!("{:.1}%", x * 100.0).replace('.', ",") }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(money(12345.4), "12 345 $");
        assert_eq!(money(-560.0), "−560 $");
        assert_eq!(money(12_500_000.0), "12,5 млн $");
        assert_eq!(money_short(48_000.0), "48,0 тыс. $");
        assert_eq!(signed(120.0), "+120 $");
        assert_eq!(signed(-2_200.0), "−2 200 $");
        assert_eq!(money(1.5e12), "1,50 трлн $");
        assert_eq!(pct(0.0526), "5,3%");
    }
}
