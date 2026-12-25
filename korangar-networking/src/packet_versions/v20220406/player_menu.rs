//! Player right-click menu packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{InventoryItem, InventoryItemDetails, NetworkEvent, NoMetadata, PlayerMenuEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: EquipmentViewPacket| {
        // 0x7BCA61: a record with an empty wear mask (+0xB) is skipped.
        let items = packet
            .items
            .into_iter()
            .filter(|item| !item.equipped_position.is_empty())
            .map(|item| InventoryItem {
                index: InventoryIndex(item.index),
                metadata: NoMetadata,
                item_id: item.item_id,
                item_type: item.item_type,
                slot: item.slot,
                hire_expiration_date: item.hire_expiration_date,
                details: InventoryItemDetails::Equippable {
                    equip_position: item.equip_position,
                    equipped_position: item.equipped_position,
                    bind_on_equip_type: item.bind_on_equip_type,
                    w_item_sprite_number: item.w_item_sprite_number,
                    option_count: item.option_count,
                    option_data: item.option_data,
                    refinement_level: item.refinement_level,
                    enchantment_level: item.enchantment_level,
                    flags: item.flags,
                },
            })
            .collect();
        NetworkEvent::PlayerMenu(PlayerMenuEvent::EquipmentView {
            name: packet.name,
            job: packet.job,
            head: packet.head,
            hair_color: packet.hair_color,
            body_palette: packet.body_palette,
            body: packet.body,
            sex: packet.sex,
            items,
        })
    })?;
    Ok(())
}
