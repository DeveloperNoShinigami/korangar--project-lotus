//! Events of the player right-click menu (`NetworkEvent::PlayerMenu`).

use crate::{InventoryItem, NoMetadata};

#[derive(Debug)]
pub enum PlayerMenuEvent {
    /// 0x0B37: the viewed player's look and worn items (opens window 0x8B).
    EquipmentView {
        name: String,
        job: u16,
        head: u16,
        hair_color: u16,
        body_palette: u16,
        body: u16,
        sex: u8,
        items: Vec<InventoryItem<NoMetadata>>,
    },
}
