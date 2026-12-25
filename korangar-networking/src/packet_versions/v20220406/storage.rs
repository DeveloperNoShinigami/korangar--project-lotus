//! Kafra storage packets of the map server. The item lists (0x0B08..0x0B0B, type 2/3) are routed in
//! `version_20220406.rs`, which owns those handlers.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{InventoryItem, InventoryItemDetails, NetworkEvent, NoMetadata, StorageEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: StorageCountPacket| {
        NetworkEvent::Storage(StorageEvent::Count {
            current: packet.current,
            maximum: packet.maximum,
        })
    })?;
    packet_handler.register(|packet: StorageItemRemovedPacket| {
        NetworkEvent::Storage(StorageEvent::ItemRemoved {
            index: packet.index.wrapping_sub(1),
            amount: packet.amount,
        })
    })?;
    packet_handler.register(|_: StorageClosedPacket| NetworkEvent::Storage(StorageEvent::Closed))?;
    packet_handler.register(|packet: StorageItemAddedPacket| {
        NetworkEvent::Storage(StorageEvent::ItemAdded {
            index: packet.index.wrapping_sub(1),
            item: added_item(packet),
        })
    })?;
    packet_handler.register(|packet: GuildStorageLogPacket| {
        NetworkEvent::Storage(StorageEvent::GuildLog {
            result: packet.result,
            entries: packet.entries,
        })
    })?;
    // 0x0194 is registered once by the shared item name slice (item_name.rs), which also feeds the storage names.
    // The exe has no case for 0x023A / 0x023C in its dispatcher (0x7A0570 default) and never sends 0x023B.
    packet_handler.register_noop::<StoragePasswordPacket>()?;
    packet_handler.register_noop::<StoragePasswordResultPacket>()?;

    Ok(())
}

/// 0x0B44 carries no location: armor (4), weapon (5) and shadow gear (12) are equippable, as rAthena sends them in
/// the equip list. Also converts the cart add 0x0B45 (same layout).
pub(crate) fn added_item(packet: StorageItemAddedPacket) -> InventoryItem<NoMetadata> {
    let details = match packet.item_type {
        4 | 5 | 12 => InventoryItemDetails::Equippable {
            equip_position: EquipPosition::empty(),
            equipped_position: EquipPosition::empty(),
            bind_on_equip_type: 0,
            w_item_sprite_number: 0,
            option_count: packet.options.iter().filter(|option| option.index != 0).count() as u8,
            option_data: packet.options,
            refinement_level: packet.refine,
            enchantment_level: packet.grade,
            flags: {
                let mut flags = EquippableItemFlags::empty();
                flags.set(EquippableItemFlags::IDENTIFIED, packet.identified != 0);
                flags.set(EquippableItemFlags::IS_BROKEN, packet.damaged != 0);
                flags
            },
        },
        _ => InventoryItemDetails::Regular {
            amount: packet.amount.min(u32::from(u16::MAX)) as u16,
            equipped_position: EquipPosition::NONE,
            flags: {
                let mut flags = RegularItemFlags::empty();
                flags.set(RegularItemFlags::IDENTIFIED, packet.identified != 0);
                flags
            },
            // 0x7B5700 / 0x7B589D: the grade byte is stored for every item type.
            grade: packet.grade,
        },
    };
    InventoryItem {
        metadata: NoMetadata,
        // Same convention as the storage lists: the wire index - 2.
        index: InventoryIndex(packet.index.wrapping_sub(2)),
        item_id: packet.item_id,
        item_type: packet.item_type,
        slot: packet.cards,
        hire_expiration_date: 0,
        details,
    }
}

#[cfg(test)]
mod tests {
    use ragnarok_packets::{ItemId, ItemOptions, StorageItemAddedPacket};

    use crate::InventoryItemDetails;

    #[test]
    fn added_item_keeps_the_grade_of_a_stackable() {
        // 0x7B5700 / 0x7B589D: byte +0x39 is stored as the item's grade for every type, a stackable (type 2) too.
        let packet = StorageItemAddedPacket {
            index: 3,
            amount: 5,
            item_id: ItemId(501),
            item_type: 2,
            identified: 1,
            damaged: 0,
            cards: [0; 4],
            options: std::array::from_fn(|_| ItemOptions { index: 0, value: 0, parameter: 0 }),
            refine: 0,
            grade: 3,
        };
        let item = super::added_item(packet);
        assert!(matches!(item.details, InventoryItemDetails::Regular { amount: 5, grade: 3, .. }), "{:?}", item.details);
    }
}