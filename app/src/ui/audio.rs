//! SFX-банк (GDD §6): только звуки, без музыки. Троттлинг, ≤ 6 голосов, мастер-громкость 0,7, N — mute.
//! Файлы — WAV из assets/sfx (OGG не декодируется в Safari < 18.4, GDD §6.2).
//! `load_critical` — только клик UI до первого кадра; `load_rest` — остальные по одному файлу;
//! `load` — все 10, как раньше (main.rs зовёт его, пока координатор не переключит старт).
use macroquad::audio::{load_sound, play_sound, PlaySoundParams, Sound};
use macroquad::time::get_time;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    Buy,
    NewAsset,
    Gain,
    Loss,
    Sell,
    UiClick,
    Crisis,
    Lucky,
    BuildUpgrade,
    Escape,
}

/// Единственный файл на критическом пути титула (клик UI, ~2 КБ).
const CRITICAL: &str = "sfx_ui_click.wav";

const FILES: [(&str, f32, f64); 10] = [
    // (файл, длительность, мин. интервал между повторами, с)
    ("sfx_coin_click.wav", 0.15, 0.08),     // GDD: sfx_buy_asset
    ("sfx_new_asset_ding.wav", 0.60, 0.08), // GDD: sfx_new_asset
    ("sfx_balance_chime.wav", 0.80, 2.5),   // GDD: sfx_gain
    ("sfx_loss_hit.wav", 0.40, 2.0),        // GDD: sfx_loss
    ("sfx_sell_asset.wav", 0.25, 0.08),     // GDD: sfx_sell_asset
    (CRITICAL, 0.05, 0.05),                 // GDD: sfx_ui_click
    ("sfx_crisis.wav", 0.70, 1.5),          // GDD: sfx_crisis
    ("sfx_lucky.wav", 0.50, 1.5),           // GDD: sfx_lucky
    ("sfx_build_upgrade.wav", 0.90, 0.5),   // GDD: sfx_build_upgrade
    ("sfx_escape.wav", 1.80, 2.0),          // GDD: sfx_escape
];

pub struct Audio {
    bank: Vec<Option<Sound>>,
    last: [f64; 10],
    voices: Vec<f64>,
    pub master: f32,
    pub sfx_vol: f32,
    pub muted: bool,
    gain_quiet_until: f64,
    recent_gains: Vec<f64>,
    delayed: Vec<(f64, Sfx, f32)>,
    pub loaded: usize,
    /// Следующий индекс для `load_rest`. Уже заполненные слоты пропускаются.
    rest_i: usize,
    rest_done: bool,
}

async fn try_load(name: &str) -> Option<Sound> {
    #[cfg(target_arch = "wasm32")]
    let cands = [format!("assets/sfx/{name}")];
    #[cfg(not(target_arch = "wasm32"))]
    let cands = [format!("assets/sfx/{name}"), format!("../assets/sfx/{name}"), format!("dist/assets/sfx/{name}")];
    for c in cands.iter() {
        #[cfg(not(target_arch = "wasm32"))]
        if !std::path::Path::new(c).exists() { continue; }
        if let Ok(s) = load_sound(c).await { return Some(s); }
    }
    None
}

fn blank() -> Audio {
    debug_assert_eq!(FILES.len(), 10);
    Audio {
        bank: (0..FILES.len()).map(|_| None).collect(),
        last: [-10.0; 10],
        voices: vec![],
        master: 0.7,
        sfx_vol: 1.0,
        muted: false,
        gain_quiet_until: 0.0,
        recent_gains: vec![],
        delayed: vec![],
        loaded: 0,
        rest_i: 0,
        rest_done: false,
    }
}

impl Audio {
    /// Только `sfx_ui_click.wav`. Остальные слоты пустые, пока не позовут `load_rest`.
    pub async fn load_critical() -> Audio {
        let mut audio = blank();
        if let Some(i) = FILES.iter().position(|(name, _, _)| *name == CRITICAL) {
            audio.bank[i] = try_load(CRITICAL).await;
            audio.loaded = audio.bank.iter().filter(|b| b.is_some()).count();
        }
        audio
    }

    /// Один ещё не загруженный SFX за вызов (уже лежащие в банке пропускаются).
    /// `true` — догружать больше нечего; повторный вызов ничего не читает.
    /// Титул не должен ждать все девять декодов одним `await`: зовите раз в кадр.
    pub async fn load_rest(&mut self) -> bool {
        if self.rest_done { return true; }
        while self.rest_i < FILES.len() && self.bank[self.rest_i].is_some() {
            self.rest_i += 1;
        }
        if self.rest_i >= FILES.len() {
            self.rest_done = true;
            return true;
        }
        let i = self.rest_i;
        self.rest_i += 1;
        self.bank[i] = try_load(FILES[i].0).await;
        self.loaded = self.bank.iter().filter(|b| b.is_some()).count();
        self.rest_done = self.rest_i >= FILES.len();
        self.rest_done
    }

    /// Все 10 WAV. Пока `main.rs` зовёт именно это, игра и тесты не немеют.
    pub async fn load() -> Audio {
        let mut audio = Audio::load_critical().await;
        loop {
            if audio.load_rest().await { break; }
        }
        audio
    }

    pub fn play(&mut self, id: Sfx, vol: f32) {
        let now = get_time();
        let i = id as usize;
        if now - self.last[i] < FILES[i].2 { return; }
        if id == Sfx::Gain && now < self.gain_quiet_until { return; }
        self.voices.retain(|&end| end > now);
        let priority = matches!(id, Sfx::BuildUpgrade | Sfx::Escape);
        if !priority && self.voices.len() >= 6 { return; }
        let mut v = vol;
        if id == Sfx::Gain {
            // усталость: ≥ 3 перезвона за 10 с — каждый следующий на 20% тише
            self.recent_gains.retain(|&t| now - t < 10.0);
            v *= 0.8f32.powi(self.recent_gains.len().saturating_sub(2) as i32);
            self.recent_gains.push(now);
        }
        if matches!(id, Sfx::Loss | Sfx::Crisis) { self.gain_quiet_until = now + 0.3; }
        self.last[i] = now;
        self.voices.push(now + FILES[i].1 as f64);
        if self.muted { return; }
        if let Some(s) = &self.bank[i] {
            play_sound(s, PlaySoundParams { looped: false, volume: (v * self.sfx_vol * self.master).clamp(0.0, 1.0) });
        }
    }

    /// Звук с задержкой (ding через 150 мс после клика покупки, GDD §6.1).
    pub fn play_later(&mut self, id: Sfx, delay: f64, vol: f32) { self.delayed.push((get_time() + delay, id, vol)); }

    pub fn update(&mut self) {
        let now = get_time();
        let due: Vec<(f64, Sfx, f32)> = self.delayed.iter().copied().filter(|d| d.0 <= now).collect();
        self.delayed.retain(|d| d.0 > now);
        for (_, id, v) in due { self.play(id, v); }
    }

    /// Громкость перезвона по размеру прироста: 0,45 + 0,55 × clamp(log10(Δ/кэш×100)/2, 0, 1)
    pub fn gain_volume(delta: f64, cash: f64) -> f32 {
        let r = if cash > 1.0 { delta / cash * 100.0 } else { 100.0 };
        (0.45 + 0.55 * ((r.max(1e-9).log10()) / 2.0).clamp(0.0, 1.0)) as f32
    }
}
