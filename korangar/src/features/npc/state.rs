use std::time::Instant;

use korangar_interface::element::StateElement;
pub use korangar_networking::NpcInputKind;
use ragnarok_packets::{BarterItemInformation, EntityId, ExpandedBarterItemInformation, MarketItemInformation};
use rust_state::RustState;

/// An open NPC input box (0x0142 number / 0x01D4 text).
#[derive(Clone, Debug)]
pub struct NpcInputRequest {
    pub npc_id: EntityId,
    pub kind: NpcInputKind,
}

/// A cutin image (0x01B3). `location`: 0 bottom left, 1 bottom middle, 2 bottom right, 3 middle floating, 4 middle colorless.
#[derive(Clone, Debug)]
pub struct NpcCutin {
    /// Name without extension, e.g. "kafra_01" (`data\texture\유저인터페이스\illust\<name>.bmp`).
    pub image_name: String,
    pub location: u8,
}

/// A running progress bar (0x02F0 own character, 0x09D1 over an entity).
#[derive(Clone, Debug)]
pub struct NpcProgress {
    /// Entity the bar is drawn over; `None` = the own character (0x02F0).
    pub entity_id: Option<EntityId>,
    /// 0x00RRGGBB.
    pub color: u32,
    pub seconds: u32,
    pub started: Instant,
}

impl NpcProgress {
    /// 0.0 at the start, 1.0 when complete.
    pub fn fraction(&self) -> f32 {
        match self.seconds {
            0 => 1.0,
            seconds => (self.started.elapsed().as_secs_f32() / seconds as f32).min(1.0),
        }
    }
}

/// Everything the NPC script feature keeps (dialog text itself stays in `ClientState::dialog_window`).
#[derive(Default, RustState, StateElement)]
pub struct NpcState {
    #[hidden_element]
    pub input: Option<NpcInputRequest>,
    #[hidden_element]
    pub cutin: Option<NpcCutin>,
    #[hidden_element]
    pub progress: Option<NpcProgress>,
    #[hidden_element]
    pub unit_progress: Vec<NpcProgress>,
    #[hidden_element]
    pub market: Vec<MarketItemInformation>,
    pub market_open: bool,
    #[hidden_element]
    pub barter: Vec<BarterItemInformation>,
    pub barter_open: bool,
    #[hidden_element]
    pub expanded_barter: Vec<ExpandedBarterItemInformation>,
    pub expanded_barter_open: bool,
    /// 0x0BA1: 0 left, 1 center, 2 right (rAthena `setdialogalign`).
    pub text_align: u8,
    /// 0x01B1 `showdigit`: (type, value).
    #[hidden_element]
    pub digit: Option<(u8, i32)>,
    #[hidden_element]
    pub bgm: Option<String>,
    /// Last 0x0AE2/0x0B9A request: (ui_type, data).
    #[hidden_element]
    pub last_ui_open: Option<(u8, u64)>,
    /// Last 0x0A17 result.
    #[hidden_element]
    pub dynamic_npc_result: Option<u32>,
    /// Last 0x0191 talkie box / 0x08B3 showscript: (entity, text).
    #[hidden_element]
    pub talkbox: Option<(EntityId, String)>,
    #[hidden_element]
    pub show_script: Option<(EntityId, String)>,
    /// Number of 0x02F1 sent (progress completed), for the tools.
    pub progress_done_count: u32,
    /// Number of 0x0AE2/0x0B9A received, for the tools.
    pub ui_open_count: u32,
}
