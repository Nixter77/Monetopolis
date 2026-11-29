//! rdg_core — чистое ядро игры без зависимости от macroquad.
//! Используется игрой (src/main.rs), балансным симулятором (tools/balance_sim) и тестами.
pub mod bot;
pub mod data;
pub mod economy;
pub mod format;
pub mod model;
pub mod rivals;
pub mod rng;
pub mod save;

pub use data::GameData;
pub use economy::{Action, ActionError, Notice};
pub use model::State;
