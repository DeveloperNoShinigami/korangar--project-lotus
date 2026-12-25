//! Cash shop, NPC cash shop and limited sale packets of the map server (w4-r23-cash-bank-misc).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::NetworkEvent;

use crate::CashShopEvent;

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: CashShopOpenedPacket| {
        NetworkEvent::CashShop(CashShopEvent::Opened {
            cash_points: packet.cash_points,
            kafra_points: packet.kafra_points,
            tab: packet.tab,
        })
    })?;
    packet_handler.register(|packet: CashShopTabItemsPacket| {
        NetworkEvent::CashShop(CashShopEvent::TabItems {
            tab: packet.tab,
            items: packet.items,
        })
    })?;
    packet_handler.register(|packet: CashShopBuyResultPacket| {
        NetworkEvent::CashShop(CashShopEvent::BuyResult {
            item_id: packet.item_id,
            result: packet.result,
            cash_points: packet.cash_points,
            kafra_points: packet.kafra_points,
        })
    })?;
    packet_handler.register(|packet: CashItemTimePacket| {
        NetworkEvent::CashShop(CashShopEvent::ItemTime {
            item_id: packet.item_id,
            seconds: packet.seconds,
        })
    })?;
    packet_handler.register(|packet: CashItemExpiredPacket| {
        NetworkEvent::CashShop(CashShopEvent::ItemExpired {
            index: packet.index,
            item_id: packet.item_id,
        })
    })?;
    packet_handler.register(|packet: NpcCashShopListPacket| {
        NetworkEvent::CashShop(CashShopEvent::NpcList {
            cash_points: packet.cash_points,
            kafra_points: packet.kafra_points,
            items: packet.items,
        })
    })?;
    packet_handler.register(|packet: NpcCashShopResultPacket| {
        NetworkEvent::CashShop(CashShopEvent::NpcResult {
            cash_points: packet.cash_points,
            kafra_points: packet.kafra_points,
            error: packet.error,
        })
    })?;
    packet_handler.register(|_: SaleOpenedPacket| NetworkEvent::CashShop(CashShopEvent::SaleTool { open: true }))?;
    packet_handler.register(|_: SaleClosedPacket| NetworkEvent::CashShop(CashShopEvent::SaleTool { open: false }))?;
    packet_handler.register(|packet: SaleSearchResultPacket| {
        NetworkEvent::CashShop(CashShopEvent::SaleSearch {
            result: packet.result,
            item_id: packet.item_id,
            price: packet.price,
        })
    })?;
    packet_handler.register(|packet: SaleAddResultPacket| NetworkEvent::CashShop(CashShopEvent::SaleAdd { result: packet.result }))?;
    packet_handler.register(|packet: SaleRemoveResultPacket| {
        NetworkEvent::CashShop(CashShopEvent::SaleRemove { failed: packet.failed != 0 })
    })?;
    packet_handler.register(|packet: SaleStartedPacket| {
        NetworkEvent::CashShop(CashShopEvent::SaleStarted {
            item_id: packet.item_id,
            remaining_time: packet.remaining_time,
        })
    })?;
    packet_handler.register(|packet: SaleEndedPacket| NetworkEvent::CashShop(CashShopEvent::SaleEnded { item_id: packet.item_id }))?;
    packet_handler.register(|packet: SaleAmountPacket| {
        NetworkEvent::CashShop(CashShopEvent::SaleAmount {
            item_id: packet.item_id,
            amount: packet.amount,
        })
    })?;

    Ok(())
}
