//! Events of NPC scripts (`NetworkEvent::Npc`, w2-r07-npc).

use ragnarok_packets::{BarterItemInformation, EntityId, ExpandedBarterItemInformation, ImageLocation, MarketItemInformation, ServerAddress};

/// What kind of value an NPC asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcInputKind {
    Number,
    Text,
}

#[derive(Debug)]
pub enum NpcEvent {
    /// `input` in a script (0x0142 / 0x01D4).
    InputRequested { npc_id: EntityId, kind: NpcInputKind },
    /// `cutin` (0x01B3); `ImageLocation::ClearAll` removes the image.
    Cutin { image_name: String, location: ImageLocation },
    /// Own casting bar (0x02F0).
    Progress { color: u32, seconds: u32 },
    /// Casting bar aborted (0x02F2).
    ProgressCancel,
    /// Bar over an entity (0x09D1).
    UnitProgress { entity_id: EntityId, color: u32, seconds: u32 },
    /// Talkie box text (0x0191).
    Talkbox { entity_id: EntityId, message: String },
    /// `setnpcdisplay` (0x01B0).
    SpriteChange { entity_id: EntityId, change_type: u8, class: u32 },
    /// `showdigit` (0x01B1).
    ShowDigit { digit_type: u8, value: i32 },
    /// `playBGM` (0x07FE).
    PlayBgm { name: String },
    /// `showscript` (0x08B3).
    ShowScript { entity_id: EntityId, message: String },
    /// `clear` (0x08D6).
    ClearDialog { npc_id: EntityId },
    /// Dynamic NPC creation result (0x0A17).
    DynamicNpcResult { result: u32 },
    /// Map server move ordered by an NPC (0x0AC7).
    ServerMove {
        map_name: String,
        x: u16,
        y: u16,
        ip: ServerAddress,
        port: u16,
    },
    /// Open a client UI (0x0AE2 / 0x0B9A).
    UiOpen { ui_type: u8, data: u64 },
    /// `setdialogalign` (0x0BA1).
    TextAlign { align: u8 },
    /// NPC market (0x0B7A).
    MarketOpened { items: Vec<MarketItemInformation> },
    /// Barter shop (0x0B78).
    BarterOpened { items: Vec<BarterItemInformation> },
    /// Extended barter shop (0x0B79).
    ExpandedBarterOpened { items: Vec<ExpandedBarterItemInformation> },
}
