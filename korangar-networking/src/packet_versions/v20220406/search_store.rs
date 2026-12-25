//! Store search packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, SearchStoreEvent, SearchStoreRow};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: SearchStoreOpenPacket| {
        NetworkEvent::SearchStore(SearchStoreEvent::Open {
            effect: packet.effect,
            uses: packet.uses,
        })
    })?;
    packet_handler.register(|packet: SearchStoreFailedPacket| NetworkEvent::SearchStore(SearchStoreEvent::Failed { reason: packet.reason }))?;
    packet_handler.register(|packet: SearchStoreResultPacket| {
        NetworkEvent::SearchStore(SearchStoreEvent::Results {
            first_page: packet.first_page != 0,
            next_page: packet.next_page != 0,
            uses: packet.uses,
            rows: packet
                .results
                .into_iter()
                .map(|result| SearchStoreRow {
                    store_id: result.store_id,
                    account_id: result.account_id,
                    shop_name: result.shop_name,
                    item: super::storage::added_item(StorageItemAddedPacket {
                        index: 2,
                        amount: u32::from(result.amount),
                        item_id: result.item_id,
                        item_type: result.item_type,
                        identified: 1,
                        damaged: 0,
                        cards: result.cards,
                        options: result.options,
                        refine: result.refine,
                        grade: result.grade,
                    }),
                    amount: result.amount,
                    price: result.price,
                })
                .collect(),
        })
    })?;
    packet_handler.register(|packet: SearchStoreClickAckPacket| NetworkEvent::SearchStore(SearchStoreEvent::ClickAck { x: packet.x, y: packet.y }))?;

    Ok(())
}
