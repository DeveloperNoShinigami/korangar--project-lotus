use korangar_interface::element::StateElement;
use rust_state::RustState;

/// The three toggles of kro_c1.exe: [0x1138E8C] (/hoai, homunculus), [0x1138F1C] (/merai, mercenary) and [0x1138E88] (/traceai).
/// The Lua states, command queues and counters live in `host.rs` / `driver.rs` (main thread only).
#[derive(Default, RustState, StateElement)]
pub struct CompanionAiState {
    pub homunculus_custom: bool,
    pub mercenary_custom: bool,
    pub trace: bool,
}
