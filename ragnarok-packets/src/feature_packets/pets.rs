//! Pet packets (w4-r19-pets). Layouts: rathena_2026 `clif.cpp` / `packets_struct.hpp` at PACKETVER 20220406; lengths
//! checked against the kro_c1.exe table (`call 0x478A90`). Handlers: jump table 0x7AAB40 (`[0x7AAB40 + (id - 0x73) * 4]`).

use crate::*;

/// `ZC_START_CAPTURE` 0x019E (length 2): kro_c1.exe 0x806100 sets the taming mode (+0x400 = 2, +0x404 = 10000, +0x408 = 5).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x019E)]
pub struct PetCaptureStartPacket {}

/// `CZ_TRYCAPTURE_MONSTER` 0x019F (length 6): the monster picked in the taming mode.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x019F)]
pub struct PetCaptureTryPacket {
    pub entity_id: EntityId,
}

/// `ZC_TRYCAPTURE_MONSTER` 0x01A0 (length 3): kro_c1.exe 0x8066E0, `result` 0 fails, anything else succeeds.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01A0)]
pub struct PetCaptureResultPacket {
    pub result: u8,
}

/// `CZ_COMMAND_PET` 0x01A1 (length 3): 0 info, 1 feed, 2 performance, 3 return to egg, 4 unequip accessory
/// (kro_c1.exe 0x791FE4, mode message 0x96).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01A1)]
pub struct PetCommandPacket {
    pub command: u8,
}

/// `ZC_PROPERTY_PET` 0x01A2 (length 37): kro_c1.exe 0x7D02C0.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01A2)]
pub struct PetPropertyPacket {
    #[length(24)]
    pub name: String,
    /// 0 when the pet can still be renamed.
    pub renamed: u8,
    pub level: u16,
    pub hunger: u16,
    pub intimacy: u16,
    pub accessory: u16,
    pub job: u16,
}

/// `ZC_FEED_PET` 0x01A3 (length 7, `itemId` is a u32 since PACKETVER 20181121): kro_c1.exe 0x7BD8F0.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01A3)]
pub struct PetFeedResultPacket {
    pub result: u8,
    pub item_id: u32,
}

/// `ZC_CHANGESTATE_PET` 0x01A4 (length 11): kro_c1.exe 0x7B9D90 (type table 0x7BA0B0).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01A4)]
pub struct PetStatePacket {
    pub state: u8,
    pub entity_id: EntityId,
    pub data: u32,
}

/// `CZ_RENAME_PET` 0x01A5 (length 26).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01A5)]
pub struct PetRenamePacket {
    #[length(24)]
    pub name: String,
}

/// `ZC_PETEGG_LIST` 0x01A6 (variable): the egg indices of the inventory (kro_c1.exe 0x7CF660).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01A6)]
#[variable_length]
pub struct PetEggListPacket {
    #[repeating_remaining]
    pub eggs: Vec<InventoryIndex>,
}

/// `CZ_SELECT_PETEGG` 0x01A7 (length 4).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01A7)]
pub struct PetSelectEggPacket {
    pub index: InventoryIndex,
}

/// `CZ_PET_ACT` 0x01A9 (length 6): the pet talk request (the server answers with 0x01AA to the area).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01A9)]
pub struct PetActPacket {
    pub data: u32,
}

/// `ZC_PET_ACT` 0x01AA (length 10): kro_c1.exe 0x7CF780.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01AA)]
pub struct PetActNotifyPacket {
    pub entity_id: EntityId,
    pub data: u32,
}

#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct PetEvolutionItem {
    pub index: InventoryIndex,
    pub amount: u16,
}

/// `CZ_PET_EVOLUTION` 0x09FB (variable, min 8).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09FB)]
#[variable_length]
pub struct PetEvolutionPacket {
    pub evolved_egg_id: u32,
    #[repeating_remaining]
    pub items: Vec<PetEvolutionItem>,
}

/// `ZC_PET_EVOLUTION_RESULT` 0x09FC (length 6): kro_c1.exe 0x7CF930, 0 to 5 print a red line, 6 is the success.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09FC)]
pub struct PetEvolutionResultPacket {
    pub result: u32,
}
