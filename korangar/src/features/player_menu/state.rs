use std::collections::{HashMap, HashSet};

use korangar_interface::element::StateElement;
use korangar_networking::InventoryItem;
use rust_state::RustState;

use super::MenuCommand;
use super::prohibit::ProhibitRecord;
use crate::interface::skin::preview::PreviewKey;
use crate::world::ResourceMetadata;

/// The player right-click menu and the viewed equipment window.
#[derive(Default, RustState, StateElement)]
pub struct PlayerMenuState {
    /// Right button down position over the world (mode +0xE4 / +0xE8): the release opens the menu only there.
    #[hidden_element]
    pub press: Option<(f32, f32)>,
    /// Target account id of the open menu (mode +0x2F0) and the name of its rows.
    pub target: u32,
    pub target_name: String,
    /// Command of each row of the open menu (the vector at mode +0x1CC; `None` = separator, not in the vector).
    #[hidden_element]
    pub rows: Vec<Option<MenuCommand>>,
    /// Character id and base level by account id, players in view only (appear packets); C-Code and adoption rows.
    #[hidden_element]
    pub entities: HashMap<u32, (u32, u16)>,
    /// Players in view with EFST_UNKNOWN_NAME (672) on: actor +0x2FC == 1 (0x75809C), false at creation.
    #[hidden_element]
    pub unknown_name: HashSet<u32>,
    /// The chat-prohibit records of the store (+0x6F4, 0x54 bytes each), loaded from `ProhibitionLog.gd` at start.
    #[hidden_element]
    pub prohibit: Vec<ProhibitRecord>,
    /// Chat block list (window 0x67): the account id it lists (SendMsg 0x22 -> +0x98) and whether its command popup (window
    /// 0x1A) is open.
    pub prohibit_target: u32,
    pub prohibit_popup: bool,
    /// GM align box: the edit text (SendMsg 0x51: "1") and the kind (0 good / msg 0x97, 1 bad / msg 0x98).
    pub align_text: String,
    pub align_kind: u8,
    /// Viewed equipment (0x0B37): the name (title MSI 1361), the worn items, the doll of each tab (General, Costume)
    /// and the tab ([+0xCC]).
    pub viewed_name: String,
    #[hidden_element]
    pub viewed_items: Vec<InventoryItem<ResourceMetadata>>,
    #[hidden_element]
    pub viewed_keys: [Option<PreviewKey>; 2],
    /// The doll of the active tab.
    #[hidden_element]
    pub viewed_key: Option<PreviewKey>,
    pub viewed_tab: usize,
}
