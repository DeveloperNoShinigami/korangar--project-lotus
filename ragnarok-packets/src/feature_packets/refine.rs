//! Refine, repair, crafting, grade enchant, enchant, item reform and Laphine packets (w4-r22-refine-enchant).
//!
//! Layouts follow rathena_2026 `packets_struct.hpp` for PACKETVER 20220406 (main client): item ids and card ids are
//! 32 bit (`PACKETVER_MAIN_NUM >= 20181121`), `EQUIPSLOTINFO` is four 32 bit cards, `REPAIRITEM_INFO2` carries
//! `refine` and `grade` after the slots (`PACKETVER >= 20191224`). The lengths match `packet_lengths_20220406.rs`
//! (kro_c1.exe packet length table).

use crate::*;

// ---------------------------------------------------------------------------------------------------------------
// refine (UIRefiningWnd, window opened by `openrefineui`)

/// `ZC_OPEN_REFINING_UI` 0x0AA0 (2 bytes): opens the refine window.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AA0)]
pub struct RefiningOpenPacket {}

/// `CZ_REFINING_SELECT_ITEM` 0x0AA1 (4 bytes): the equipment chosen in the refine window.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AA1)]
pub struct RefiningSelectItemPacket {
    pub index: InventoryIndex,
}

/// One material row of 0x0AA2 (9 bytes).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct RefiningMaterial {
    pub item_id: ItemId,
    /// Success chance in percent.
    pub chance: u8,
    pub zeny: i32,
}

/// `ZC_REFINING_MATERIAL_LIST` 0x0AA2 (variable): the materials for the chosen equipment.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AA2)]
#[variable_length]
pub struct RefiningMaterialListPacket {
    pub index: InventoryIndex,
    /// Blacksmith's Blessing count the player owns (rAthena `blacksmithBlessing`).
    pub blessing: u8,
    #[repeating_remaining]
    pub materials: Vec<RefiningMaterial>,
}

/// `CZ_REQ_REFINING` 0x0AA3 (9 bytes): refine the equipment with the material, optionally with the Blessing.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AA3)]
pub struct RefiningRequestPacket {
    pub index: InventoryIndex,
    pub item_id: ItemId,
    pub blessing: u8,
}

/// `CZ_CLOSE_REFINING_UI` 0x0AA4 (2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AA4)]
pub struct RefiningClosePacket {}

/// `ZC_ACK_ITEMREFINING` 0x0188 (8 bytes): 0 success, 1 failure, 2 downgrade, 3 failure.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0188)]
pub struct RefineResultPacket {
    pub result: u16,
    pub index: InventoryIndex,
    pub refine: u16,
}

/// `ZC_BROADCAST_ITEMREFINING_RESULT` 0x0ADA (32 bytes).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0ADA)]
pub struct RefineAnnouncePacket {
    #[length(24)]
    pub name: String,
    pub item_id: ItemId,
    pub refine: i8,
    pub success: u8,
}

// ---------------------------------------------------------------------------------------------------------------
// weapon refine list (Upgrade Weapon skill), repair list

/// One row of 0x0221 (23 bytes).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct WeaponRefineEntry {
    pub index: InventoryIndex,
    pub item_id: ItemId,
    pub refine: u8,
    pub cards: [u32; 4],
}

/// `ZC_NOTIFY_WEAPONITEMLIST` 0x0221: the weapons that can be refined by the Upgrade Weapon skill.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0221)]
#[variable_length]
pub struct WeaponRefineListPacket {
    #[repeating_remaining]
    pub entries: Vec<WeaponRefineEntry>,
}

/// `parse_WeaponRefine` 0x0222 (6 bytes): the chosen weapon as an inventory index, `<index>.L` (kro_c1.exe sender 0x791A69).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0222)]
pub struct WeaponRefineRequestPacket {
    pub index: u32,
}

/// `ZC_ACK_WEAPONREFINE` 0x0223 (10 bytes): 0 and 1 refined, 2 skill too low, 3 material missing.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0223)]
pub struct WeaponRefineResultPacket {
    pub result: i32,
    pub item_id: ItemId,
}

/// One row of 0x0B65 (24 bytes, `REPAIRITEM_INFO2`).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct RepairEntry {
    pub index: InventoryIndex,
    pub item_id: ItemId,
    pub cards: [u32; 4],
    pub refine: u8,
    pub grade: u8,
}

/// `ZC_REPAIRITEMLIST` 0x0B65: the broken items of the repair target.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B65)]
#[variable_length]
pub struct RepairListPacket {
    #[repeating_remaining]
    pub entries: Vec<RepairEntry>,
}

/// `CZ_REQ_ITEMREPAIR2` 0x0B66 (26 bytes): repair the chosen item.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B66)]
pub struct RepairRequestPacket {
    pub entry: RepairEntry,
}

/// `ZC_ACK_ITEMREPAIR` 0x01FE (5 bytes): 0 repaired, 1 failed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01FE)]
pub struct RepairResultPacket {
    pub index: u16,
    pub failed: u8,
}

// ---------------------------------------------------------------------------------------------------------------
// crafting lists (Pharmacy, Arrow Crafting, Create Elemental Converter / Cooking style lists)

/// One row of 0x018D (16 bytes): the product and its three materials.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct MakableEntry {
    pub item_id: ItemId,
    pub materials: [u32; 3],
}

/// `ZC_MAKABLEITEMLIST` 0x018D: the items the Pharmacy skill can make.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x018D)]
#[variable_length]
pub struct MakableItemListPacket {
    #[repeating_remaining]
    pub entries: Vec<MakableEntry>,
}

/// `CZ_REQMAKINGITEM` 0x018E (18 bytes): product and materials.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x018E)]
pub struct MakeItemRequestPacket {
    pub item_id: ItemId,
    pub materials: [u32; 3],
}

/// `ZC_ACK_REQMAKINGITEM` 0x018F (8 bytes): 0 success, 1 failure.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x018F)]
pub struct MakeItemResultPacket {
    pub result: u16,
    pub item_id: ItemId,
}

/// `ZC_MAKINGARROW_LIST` 0x01AD: the arrows Arrow Crafting can make (one item id per row).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01AD)]
#[variable_length]
pub struct MakingArrowListPacket {
    #[repeating_remaining]
    pub item_ids: Vec<ItemId>,
}

/// `CZ_REQ_MAKINGARROW` 0x01AE (6 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01AE)]
pub struct MakingArrowRequestPacket {
    pub item_id: ItemId,
}

/// `ZC_MAKINGITEM_LIST` 0x025A: the item list of a making skill (`make_item` kind, then one id per row).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x025A)]
#[variable_length]
pub struct MakingItemListPacket {
    pub kind: u16,
    #[repeating_remaining]
    pub item_ids: Vec<ItemId>,
}

/// `CZ_REQ_MAKINGITEM` 0x025B (8 bytes): kind and chosen item.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x025B)]
pub struct MakingItemRequestPacket {
    pub kind: u16,
    pub item_id: ItemId,
}

// ---------------------------------------------------------------------------------------------------------------
// grade enchant (UIGradeEnchantWnd, `ZC_UI_OPEN` type 8)

/// `CZ_GRADE_ENCHANT_SELECT_EQUIPMENT` 0x0B59 (4 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B59)]
pub struct GradeSelectPacket {
    pub index: InventoryIndex,
}

/// The Blessing block of 0x0B5A (16 bytes).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GradeBlessing {
    pub item_id: i32,
    pub amount: i32,
    pub maximum: i32,
    /// Chance increase per step.
    pub bonus: i32,
}

/// One material row of 0x0B5A (17 bytes).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GradeMaterial {
    pub item_id: i32,
    pub amount: i32,
    pub price: i32,
    pub downgrade: i32,
    pub breakable: u8,
}

/// `ZC_GRADE_ENCHANT_MATERIAL_LIST` 0x0B5A (variable).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B5A)]
#[variable_length]
pub struct GradeMaterialListPacket {
    /// -1 when the selection was refused.
    pub index: i16,
    pub success_chance: i32,
    pub blessing: GradeBlessing,
    pub protect_item_id: i32,
    pub protect_amount: i32,
    #[repeating_remaining]
    pub materials: Vec<GradeMaterial>,
}

/// `CZ_GRADE_ENCHANT_REQUEST` 0x0B5B (14 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B5B)]
pub struct GradeRequestPacket {
    pub index: InventoryIndex,
    pub material_index: i32,
    pub blessing_flag: u8,
    pub blessing_amount: i32,
    pub protect_flag: u8,
}

/// `CZ_GRADE_ENCHANT_CLOSE_UI` 0x0B5C (2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B5C)]
pub struct GradeClosePacket {}

/// `ZC_GRADE_ENCHANT_ACK` 0x0B5D (10 bytes): 0 upgraded, 1 failed, 2 level decreased, 3 destroyed, 4 protected.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B5D)]
pub struct GradeResultPacket {
    pub index: InventoryIndex,
    pub grade: i16,
    pub result: i32,
}

/// `ZC_GRADE_ENCHANT_BROADCAST_RESULT` 0x0B5E (33 bytes).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B5E)]
pub struct GradeAnnouncePacket {
    #[length(24)]
    pub name: String,
    pub item_id: ItemId,
    pub grade: i16,
    pub success: u8,
}

// ---------------------------------------------------------------------------------------------------------------
// item reform (UIItemReformWnd)

/// `ZC_OPEN_REFORM_UI` 0x0B8F (6 bytes): the reform item that opened the window.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B8F)]
pub struct ReformOpenPacket {
    pub item_id: ItemId,
}

/// `CZ_CLOSE_REFORM_UI` 0x0B90 (2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B90)]
pub struct ReformClosePacket {}

/// `CZ_ITEM_REFORM` 0x0B91 (8 bytes): the reform item and the inventory item to reform.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B91)]
pub struct ReformRequestPacket {
    pub item_id: ItemId,
    pub index: InventoryIndex,
}

/// `ZC_ITEM_REFORM_ACK` 0x0B92 (5 bytes): result 0 success (the client closes the window).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B92)]
pub struct ReformResultPacket {
    pub index: InventoryIndex,
    pub result: u8,
}

// ---------------------------------------------------------------------------------------------------------------
// enchant (UIEnchantWnd, `ZC_UI_OPEN` type 10 with the client lua group)

/// `CZ_REQUEST_RANDOM_ENCHANT` 0x0B9B (12 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B9B)]
pub struct EnchantRandomPacket {
    pub group: u64,
    pub index: InventoryIndex,
}

/// `CZ_REQUEST_PERFECT_ENCHANT` 0x0B9C (16 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B9C)]
pub struct EnchantPerfectPacket {
    pub group: u64,
    pub index: InventoryIndex,
    pub item_id: ItemId,
}

/// `CZ_REQUEST_UPGRADE_ENCHANT` 0x0B9D (14 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B9D)]
pub struct EnchantUpgradePacket {
    pub group: u64,
    pub index: InventoryIndex,
    pub slot: i16,
}

/// `CZ_REQUEST_RESET_ENCHANT` 0x0B9E (12 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B9E)]
pub struct EnchantResetPacket {
    pub group: u64,
    pub index: InventoryIndex,
}

/// `ZC_RESPONSE_ENCHANT` 0x0B9F (10 bytes): the message id (3857 success, 3858 failure) and the enchant item.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B9F)]
pub struct EnchantResponsePacket {
    pub message_id: i32,
    pub item_id: ItemId,
}

/// `CZ_CLOSE_UI_ENCHANT` 0x0BA0 (2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0BA0)]
pub struct EnchantClosePacket {}

// ---------------------------------------------------------------------------------------------------------------
// Laphine synthesis (UILapineBoxWnd) and upgrade (UILapineUpgradeBoxWnd)

/// `ZC_RANDOM_COMBINE_ITEM_UI_OPEN` 0x0A4E (6 bytes): the synthesis box item.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A4E)]
pub struct LaphineSynthesisOpenPacket {
    pub item_id: ItemId,
}

/// One material of 0x0A4F: inventory index and amount.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct LaphineMaterial {
    pub index: InventoryIndex,
    pub amount: u16,
}

/// `CZ_REQ_RANDOM_COMBINE_ITEM` 0x0A4F (variable).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A4F)]
#[variable_length]
pub struct LaphineSynthesisRequestPacket {
    pub item_id: ItemId,
    #[repeating_remaining]
    pub materials: Vec<LaphineMaterial>,
}

/// `ZC_ACK_RANDOM_COMBINE_ITEM` 0x0A50 (4 bytes): 0 success, 5 amount, 7 item.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A50)]
pub struct LaphineSynthesisResultPacket {
    pub result: i16,
}

/// `CZ_RANDOM_COMBINE_ITEM_UI_CLOSE` 0x0A70 (2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A70)]
pub struct LaphineSynthesisClosePacket {}

/// `ZC_RANDOM_UPGRADE_ITEM_UI_OPEN` 0x0AB4 (6 bytes): the upgrade box item.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AB4)]
pub struct LaphineUpgradeOpenPacket {
    pub item_id: ItemId,
}

/// `CZ_RANDOM_UPGRADE_ITEM_UI_CLOSE` 0x0AB5 (2 bytes).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AB5)]
pub struct LaphineUpgradeClosePacket {}

/// `CZ_REQ_RANDOM_UPGRADE_ITEM` 0x0AB6 (8 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AB6)]
pub struct LaphineUpgradeRequestPacket {
    pub item_id: ItemId,
    pub index: InventoryIndex,
}

/// `ZC_ACK_RANDOM_UPGRADE_ITEM` 0x0AB7 (4 bytes): 0 success, 1 failed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AB7)]
pub struct LaphineUpgradeResultPacket {
    pub result: u16,
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::ByteWriter;

    use super::*;

    #[test]
    fn repair_cancel_puts_0xffff_on_the_wire() {
        // kro_c1.exe 0x791A21: the cancel form is the header plus the 0xFFFF index; InventoryIndex stores wire - 2.
        let cancel = RepairEntry { index: InventoryIndex(0xFFFD), item_id: ItemId(0), cards: [0; 4], refine: 0, grade: 0 };
        let mut writer = ByteWriter::new();
        RepairRequestPacket { entry: cancel }.packet_to_bytes(&mut writer).expect("the packet serializes");
        let bytes = writer.into_inner();
        assert_eq!(bytes[..4], [0x66, 0x0B, 0xFF, 0xFF]);
    }
}