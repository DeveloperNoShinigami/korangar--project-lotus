//! Pushcart packets of the map server. The cart item lists (0x0B08..0x0B0B, type 1) are routed in
//! `version_20220406.rs`, which owns those handlers.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{CartEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: CartCountPacket| {
        NetworkEvent::Cart(CartEvent::Count {
            count: packet.count,
            maximum: packet.maximum,
            weight: packet.weight,
            maximum_weight: packet.maximum_weight,
        })
    })?;
    packet_handler.register(|packet: CartItemRemovedPacket| {
        NetworkEvent::Cart(CartEvent::ItemRemoved {
            index: packet.index.0,
            amount: packet.amount,
        })
    })?;
    packet_handler.register(|_: CartOffPacket| NetworkEvent::Cart(CartEvent::Off))?;
    packet_handler.register(|packet: CartAddFailedPacket| NetworkEvent::Cart(CartEvent::AddFailed { result: packet.result }))?;
    packet_handler.register(|packet: CartItemAddedPacket| {
        // Same 58 byte layout as the storage add 0x0B44: one conversion for both.
        let item = super::storage::added_item(StorageItemAddedPacket {
            index: packet.index,
            amount: packet.amount,
            item_id: packet.item_id,
            item_type: packet.item_type,
            identified: packet.identified,
            damaged: packet.damaged,
            cards: packet.cards,
            options: packet.options,
            refine: packet.refine,
            grade: packet.grade,
        });
        NetworkEvent::Cart(CartEvent::ItemAdded { item })
    })?;
    packet_handler.register(|packet: SelectCartPacket| {
        NetworkEvent::Cart(CartEvent::SelectCart {
            identity: packet.identity,
            carts: packet.carts,
        })
    })?;
    packet_handler.register(|packet: GuildStorageOpenPacket| {
        NetworkEvent::Cart(CartEvent::GuildStorageOpen {
            result: packet.result,
            permission: packet.permission,
        })
    })?;
    packet_handler.register(|packet: GuildStorageClosePacket| NetworkEvent::Cart(CartEvent::GuildStorageClose { result: packet.result }))?;

    Ok(())
}
