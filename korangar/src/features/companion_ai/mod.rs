//! Client-hosted companion AI (w4-r29-companion-ai, kro_c1.exe): one Lua 5.1 state per companion (homunculus `AI\AI.lua`,
//! mercenary `AI\AI_M.lua`), the API of the exe (`host.rs`, one registration list) and the driver that feeds it the world,
//! runs `AI(myid)` every 140 ms and turns its calls into the packets rAthena waits for (`driver.rs`).
//!
//! `host.rs` has no dependency on the client: it takes a [`host::Snapshot`] and returns [`host::Action`]s, so it is unit tested
//! with small Lua scripts (the stock scripts run in the live test). Enhanced extends the three tables `API`, `V_TABLE` and `MSG_TABLE` and the single
//! `TICK_BUDGET`; nothing else has to change.

mod driver;
mod input;
pub mod host;
mod state;

pub use self::driver::note_attack;
pub use self::input::CompanionAiInput;
#[allow(unused_imports)]
pub use self::state::{CompanionAiState, CompanionAiStatePathExt};
