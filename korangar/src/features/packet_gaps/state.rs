use std::time::{Duration, Instant};

use hashbrown::{HashMap, HashSet};
use korangar_interface::element::StateElement;
use ragnarok_packets::EntityId;
use rust_state::RustState;

/// One looping server sound (0x01D3 action 1): the exe keeps name, actor and the next play time (`timeGetTime + term`,
/// 0x7D4A4E) in the list at `[mode+0x1E4]` and replays it when the time has come.
#[derive(Debug, Clone)]
pub struct SoundLoop {
    pub name: String,
    pub entity_id: EntityId,
    pub term: Duration,
    pub next: Instant,
}

#[derive(Default, RustState, StateElement)]
pub struct PacketGapsState {
    /// The running sound loops (0x01D3 action 1), removed by name with action 2.
    #[hidden_element]
    pub sound_loops: Vec<SoundLoop>,
    /// The manner of the actors (0x01AB param 4, actor vtable +0xA0).
    #[hidden_element]
    pub manner: HashMap<u32, i32>,
    /// Skill units whose trigger (0x01AC, actor message 0x77) already ran: the exe plays it only once ([unit+0xA1]).
    #[hidden_element]
    pub triggered: HashSet<u32>,
}
