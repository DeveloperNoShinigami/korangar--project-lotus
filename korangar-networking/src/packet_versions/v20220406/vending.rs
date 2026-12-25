//! Player vending and buying store packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, ShopRow, VendingEvent};

/// A row as the storage add 0x0B44 would carry it (one item conversion for every list); `index` is zero based.
#[allow(clippy::too_many_arguments)]
fn row(
    index: u16,
    amount: u32,
    price: u32,
    item_id: ItemId,
    item_type: u8,
    identified: u8,
    damaged: u8,
    cards: [u32; 4],
    options: [ItemOptions; 5],
    refine: u8,
    grade: u8,
) -> ShopRow {
    let item = super::storage::added_item(StorageItemAddedPacket {
        index: index.wrapping_add(2),
        amount,
        item_id,
        item_type,
        identified,
        damaged,
        cards,
        options,
        refine,
        grade,
    });
    ShopRow { item, amount, price }
}

/// A buying store row (0x0813 / 0x0818): no index, identified, no cards.
fn wanted(index: usize, item: &BuyingStoreItem) -> ShopRow {
    let empty = || ItemOptions {
        index: 0,
        value: 0,
        parameter: 0,
    };
    row(
        index as u16,
        u32::from(item.amount),
        item.price,
        item.item_id,
        item.item_type,
        1,
        0,
        [0; 4],
        [empty(), empty(), empty(), empty(), empty()],
        0,
        0,
    )
}

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: OpenStorePacket| NetworkEvent::Vending(VendingEvent::OpenStore { count: packet.count }))?;
    packet_handler.register(|packet: StoreEntryPacket| {
        NetworkEvent::Vending(VendingEvent::Sign {
            account_id: packet.account_id.0,
            name: packet.name,
            buying: false,
        })
    })?;
    packet_handler.register(|packet: VendingBuyResultPacket| {
        NetworkEvent::Vending(VendingEvent::BuyResult {
            index: packet.index.wrapping_sub(2),
            amount: packet.amount,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: VendingSoldPacket| {
        NetworkEvent::Vending(VendingEvent::Sold {
            index: packet.index.0,
            amount: packet.amount,
            buyer: 0,
            date: 0,
            zeny: 0,
        })
    })?;
    packet_handler.register(|packet: VendingSold2Packet| {
        NetworkEvent::Vending(VendingEvent::Sold {
            index: packet.index.0,
            amount: packet.amount,
            buyer: packet.buyer,
            date: packet.date,
            zeny: packet.zeny,
        })
    })?;
    packet_handler.register(|packet: OpenStoreResultPacket| NetworkEvent::Vending(VendingEvent::OpenResult { result: packet.result }))?;
    packet_handler.register(|packet: VendingListPacket| {
        let rows = packet
            .items
            .into_iter()
            .map(|item| {
                row(
                    item.index.0,
                    u32::from(item.amount),
                    item.price,
                    item.item_id,
                    item.item_type,
                    item.identified,
                    item.damaged,
                    item.cards,
                    item.options,
                    item.refine,
                    item.grade,
                )
            })
            .collect();
        NetworkEvent::Vending(VendingEvent::List {
            account_id: packet.account_id.0,
            vender_id: packet.vender_id,
            rows,
        })
    })?;
    packet_handler.register(|packet: MyVendingListPacket| {
        let rows = packet
            .items
            .into_iter()
            .map(|item| {
                row(
                    item.index.0,
                    u32::from(item.amount),
                    item.price,
                    item.item_id,
                    item.item_type,
                    item.identified,
                    item.damaged,
                    item.cards,
                    item.options,
                    item.refine,
                    item.grade,
                )
            })
            .collect();
        NetworkEvent::Vending(VendingEvent::MyList {
            account_id: packet.account_id.0,
            rows,
            packet: 0x0B40,
        })
    })?;
    // 0x7E0BF0: the same list as 0x0B40 in 57-byte rows (no grade).
    packet_handler.register(|packet: MyVendingListOldPacket| {
        let rows = packet
            .items
            .into_iter()
            .map(|item| {
                row(
                    item.index.0,
                    u32::from(item.amount),
                    item.price,
                    item.item_id,
                    item.item_type,
                    item.identified,
                    item.damaged,
                    item.cards,
                    item.options,
                    item.refine,
                    0,
                )
            })
            .collect();
        NetworkEvent::Vending(VendingEvent::MyList {
            account_id: packet.account_id.0,
            rows,
            packet: 0x0136,
        })
    })?;
    packet_handler.register(|packet: BuyingStoreOpenPacket| NetworkEvent::Vending(VendingEvent::BuyingOpen { count: packet.count }))?;
    packet_handler.register(|packet: BuyingStoreOpenFailedPacket| {
        NetworkEvent::Vending(VendingEvent::BuyingOpenFailed {
            result: packet.result,
            weight: packet.weight,
        })
    })?;
    packet_handler.register(|packet: MyBuyingStorePacket| {
        NetworkEvent::Vending(VendingEvent::MyBuyingList {
            account_id: packet.account_id.0,
            zeny_limit: packet.zeny_limit,
            rows: packet.items.iter().enumerate().map(|(index, item)| wanted(index, item)).collect(),
        })
    })?;
    packet_handler.register(|packet: BuyingStoreEntryPacket| {
        NetworkEvent::Vending(VendingEvent::Sign {
            account_id: packet.account_id.0,
            name: packet.name,
            buying: true,
        })
    })?;
    packet_handler.register(|packet: BuyingStoreDisappearPacket| {
        NetworkEvent::Vending(VendingEvent::SignRemoved {
            account_id: packet.account_id.0,
            buying: true,
        })
    })?;
    packet_handler.register(|packet: BuyingStoreListPacket| {
        NetworkEvent::Vending(VendingEvent::BuyingList {
            account_id: packet.account_id.0,
            store_id: packet.store_id,
            zeny_limit: packet.zeny_limit,
            rows: packet.items.iter().enumerate().map(|(index, item)| wanted(index, item)).collect(),
        })
    })?;
    packet_handler.register(|packet: BuyingStoreBuyerFailedPacket| NetworkEvent::Vending(VendingEvent::BuyingBuyerFailed { result: packet.result }))?;
    packet_handler.register(|packet: BuyingStoreItemDeletePacket| {
        NetworkEvent::Vending(VendingEvent::BuyingItemDelete {
            index: packet.index.0,
            amount: packet.amount,
            price: packet.price,
        })
    })?;
    packet_handler.register(|packet: BuyingStoreSellerFailedPacket| {
        NetworkEvent::Vending(VendingEvent::BuyingSellerFailed {
            result: packet.result,
            item_id: packet.item_id,
        })
    })?;
    packet_handler.register(|packet: BuyingStoreUpdatePacket| {
        NetworkEvent::Vending(VendingEvent::BuyingUpdate {
            item_id: packet.item_id,
            amount: packet.amount,
            zeny: packet.zeny,
            zeny_limit: packet.zeny_limit,
            seller: packet.seller,
            date: packet.date,
        })
    })?;
    packet_handler.register(|packet: ReopenStorePacket| {
        NetworkEvent::Vending(VendingEvent::Reopen {
            slots: packet.slots,
            indices: packet.indices.iter().map(|index| index.0).collect(),
        })
    })?;
    packet_handler.register(|packet: ReopenBuyingStorePacket| NetworkEvent::Vending(VendingEvent::ReopenBuying { slots: packet.slots }))?;
    packet_handler.register(|packet: ReopenResultPacket| {
        NetworkEvent::Vending(VendingEvent::ReopenResult {
            buying: packet.kind == 0x65,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: StoreActorRemovedPacket| NetworkEvent::Vending(VendingEvent::StoreActorRemoved { id: packet.id }))?;
    packet_handler.register(|packet: TimedVendingListPacket| {
        let rows = packet
            .items
            .into_iter()
            .map(|item| {
                row(
                    item.index.0,
                    u32::from(item.amount),
                    item.price,
                    item.item_id,
                    item.item_type,
                    item.identified,
                    item.damaged,
                    item.cards,
                    item.options,
                    item.refine,
                    0,
                )
            })
            .collect();
        NetworkEvent::Vending(VendingEvent::TimedList {
            account_id: packet.account_id.0,
            store_id: packet.store_id,
            own: packet.own == 1,
            milliseconds: packet.milliseconds,
            rows,
            packet: 0x0A8D,
        })
    })?;
    packet_handler.register(|packet: TimedVendingList2Packet| {
        let rows = packet
            .items
            .into_iter()
            .map(|item| {
                row(
                    item.index.0,
                    u32::from(item.amount),
                    item.price,
                    item.item_id,
                    item.item_type,
                    item.identified,
                    item.damaged,
                    item.cards,
                    item.options,
                    item.refine,
                    item.grade,
                )
            })
            .collect();
        NetworkEvent::Vending(VendingEvent::TimedList {
            account_id: packet.account_id.0,
            store_id: packet.store_id,
            own: packet.own == 1,
            milliseconds: packet.milliseconds,
            rows,
            packet: 0x0B62,
        })
    })?;
    // 0x7FBCC0: the item index of a row is its row number (1 based on the wire, `wanted` takes the zero based one).
    packet_handler.register(|packet: TimedBuyingListPacket| {
        NetworkEvent::Vending(VendingEvent::TimedBuyingList {
            account_id: packet.account_id.0,
            store_id: packet.store_id,
            own: packet.own == 1,
            milliseconds: packet.milliseconds,
            zeny_limit: packet.zeny_limit,
            rows: packet.items.iter().enumerate().map(|(index, item)| wanted(index, item)).collect(),
        })
    })?;

    Ok(())
}
