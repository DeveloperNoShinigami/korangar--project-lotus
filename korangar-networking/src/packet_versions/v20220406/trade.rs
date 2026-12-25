//! Player trade packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, TradeEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: TradeRequestPacket| {
        NetworkEvent::Trade(TradeEvent::Requested {
            name: packet.name,
            character_id: packet.character_id,
            level: packet.level,
        })
    })?;
    packet_handler.register(|packet: TradeRequestResultPacket| {
        NetworkEvent::Trade(TradeEvent::RequestResult {
            result: packet.result,
            character_id: packet.character_id,
            level: packet.level,
        })
    })?;
    packet_handler.register(|packet: TradeAddItemResultPacket| {
        NetworkEvent::Trade(TradeEvent::AddItemResult {
            index: packet.index,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: TradeLockedPacket| NetworkEvent::Trade(TradeEvent::Locked { who: packet.who }))?;
    packet_handler.register(|_: TradeCancelledPacket| NetworkEvent::Trade(TradeEvent::Cancelled))?;
    packet_handler.register(|packet: TradeCompletedPacket| NetworkEvent::Trade(TradeEvent::Completed { result: packet.result }))?;
    // The exe ignores 0x00F1 (0x7A445B: gated by a flag that is never set).
    packet_handler.register_noop::<TradeUndoPacket>()?;
    packet_handler.register(|packet: TradeItemAddedPacket| {
        NetworkEvent::Trade(TradeEvent::ItemAdded {
            item_id: packet.item_id,
            item_type: packet.item_type,
            amount: packet.amount,
            identified: packet.identified != 0,
            damaged: packet.damaged != 0,
            refine: packet.refine,
            cards: packet.cards,
        })
    })?;

    Ok(())
}
