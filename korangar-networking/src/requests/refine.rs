//! Requests of refine, repair, crafting, grade enchant, enchant, item reform and Laphine (w4-r22-refine-enchant).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::*;

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

macro_rules! map_request {
    ($(#[$meta:meta])* $name:ident($($arg:ident: $ty:ty),*) => $packet:expr) => {
        $(#[$meta])*
        pub fn $name(&mut self, $($arg: $ty),*) -> Result<(), NotConnectedError> {
            match self.map_server_packet_version()? {
                SupportedPacketVersion::_20220406 => self.send_map_server_packet($packet),
            }
        }
    };
}

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    map_request!(/** 0x0AA1 */ refining_select_item(index: InventoryIndex) => RefiningSelectItemPacket { index });
    map_request!(/** 0x0AA3 */ refining_request(index: InventoryIndex, item_id: ItemId, blessing: u8) => RefiningRequestPacket { index, item_id, blessing });
    map_request!(/** 0x0AA4 */ refining_close() => RefiningClosePacket::default());
    map_request!(/** 0x0222 */ weapon_refine_request(index: u32) => WeaponRefineRequestPacket { index });
    map_request!(/** 0x0B66 */ repair_request(entry: RepairEntry) => RepairRequestPacket { entry });
    map_request!(/** 0x018E */ make_item_request(item_id: ItemId, materials: [u32; 3]) => MakeItemRequestPacket { item_id, materials });
    map_request!(/** 0x01AE */ making_arrow_request(item_id: ItemId) => MakingArrowRequestPacket { item_id });
    map_request!(/** 0x025B */ making_item_request(kind: u16, item_id: ItemId) => MakingItemRequestPacket { kind, item_id });
    map_request!(/** 0x0B59 */ grade_select(index: InventoryIndex) => GradeSelectPacket { index });
    map_request!(/** 0x0B5B */ grade_request(index: InventoryIndex, material_index: i32, blessing_flag: u8, blessing_amount: i32, protect_flag: u8)
        => GradeRequestPacket { index, material_index, blessing_flag, blessing_amount, protect_flag });
    map_request!(/** 0x0B5C */ grade_close() => GradeClosePacket::default());
    map_request!(/** 0x0B90 */ reform_close() => ReformClosePacket::default());
    map_request!(/** 0x0B91 */ reform_request(item_id: ItemId, index: InventoryIndex) => ReformRequestPacket { item_id, index });
    map_request!(/** 0x0B9B */ enchant_random(group: u64, index: InventoryIndex) => EnchantRandomPacket { group, index });
    map_request!(/** 0x0B9C */ enchant_perfect(group: u64, index: InventoryIndex, item_id: ItemId) => EnchantPerfectPacket { group, index, item_id });
    map_request!(/** 0x0B9D */ enchant_upgrade(group: u64, index: InventoryIndex, slot: i16) => EnchantUpgradePacket { group, index, slot });
    map_request!(/** 0x0B9E */ enchant_reset(group: u64, index: InventoryIndex) => EnchantResetPacket { group, index });
    map_request!(/** 0x0BA0 */ enchant_close() => EnchantClosePacket::default());
    map_request!(/** 0x0A4F */ laphine_synthesis_request(item_id: ItemId, materials: Vec<LaphineMaterial>) => LaphineSynthesisRequestPacket { item_id, materials });
    map_request!(/** 0x0A70 */ laphine_synthesis_close() => LaphineSynthesisClosePacket::default());
    map_request!(/** 0x0AB5 */ laphine_upgrade_close() => LaphineUpgradeClosePacket::default());
    map_request!(/** 0x0AB6 */ laphine_upgrade_request(item_id: ItemId, index: InventoryIndex) => LaphineUpgradeRequestPacket { item_id, index });
}
