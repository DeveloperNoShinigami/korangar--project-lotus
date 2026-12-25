//! Item packets of the map server (w2-r03-items).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{ItemsEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    let event = NetworkEvent::Items;

    packet_handler.register(move |packet: UseItemAckPacket| {
        event(ItemsEvent::ItemUsed {
            index: packet.index,
            item_id: packet.item_id,
            account_id: packet.account_id,
            amount: packet.amount,
            success: packet.success != 0,
        })
    })?;
    packet_handler.register(move |packet: IdentifyListPacket| event(ItemsEvent::IdentifyList { indices: packet.indices }))?;
    packet_handler.register(move |packet: IdentifyAckPacket| {
        event(ItemsEvent::Identified {
            index: packet.index,
            success: packet.result == 0,
        })
    })?;
    packet_handler.register(move |packet: CompositionListPacket| event(ItemsEvent::CompositionList { indices: packet.indices }))?;
    packet_handler.register(move |packet: CompositionAckPacket| {
        event(ItemsEvent::Composed {
            equip_index: packet.equip_index,
            card_index: packet.card_index,
            success: packet.result == 0,
        })
    })?;
    packet_handler.register(move |packet: ReadBookPacket| {
        event(ItemsEvent::ReadBook {
            book_id: packet.book_id,
            page: packet.page,
        })
    })?;
    packet_handler.register(move |packet: BindOnEquipPacket| event(ItemsEvent::BoundOnEquip { index: packet.index }))?;
    packet_handler.register(move |packet: ItemListWindowOpenPacket| {
        event(ItemsEvent::ItemListWindow {
            window_type: packet.window_type,
        })
    })?;
    packet_handler.register(move |packet: InventoryTabPacket| {
        event(ItemsEvent::FavoriteChanged {
            index: packet.index,
            favorite: packet.favorite == 0, // inverted on the wire (rAthena clif_favorite_item): 0 = in the favorite tab
        })
    })?;
    packet_handler.register(move |packet: MergeItemOpenPacket| event(ItemsEvent::MergeList { indices: packet.indices }))?;
    packet_handler.register(move |packet: MergeItemAckPacket| {
        event(ItemsEvent::Merged {
            index: packet.raw_index.checked_sub(2).filter(|_| packet.reason == 0).map(InventoryIndex),
            amount: packet.amount,
            reason: packet.reason,
        })
    })?;
    packet_handler.register(move |packet: EquippableSwitchItemListPacket| {
        event(ItemsEvent::EquipSwitchList {
            items: packet.item_information.into_iter().map(|item| (item.index, item.position)).collect(),
        })
    })?;
    packet_handler.register(move |packet: EquipSwitchAddAckPacket| {
        event(ItemsEvent::EquipSwitchAdded {
            index: packet.index,
            position: packet.position,
            success: packet.failed == 0,
        })
    })?;
    packet_handler.register(move |packet: EquipSwitchRemoveAckPacket| {
        event(ItemsEvent::EquipSwitchRemoved {
            index: packet.index,
            position: packet.position,
            success: packet.failed == 0,
        })
    })?;
    packet_handler.register(move |packet: EquipSwitchReplyPacket| event(ItemsEvent::EquipSwitchDone { success: packet.failed == 0 }))?;
    packet_handler.register(move |packet: OpenExtendInventoryAckPacket| {
        event(ItemsEvent::ExtendInventoryAsk {
            result: packet.result,
            item_id: packet.item_id,
        })
    })?;
    packet_handler.register(move |packet: ExtendInventoryAckPacket| event(ItemsEvent::ExtendInventoryResult { result: packet.result }))?;
    packet_handler.register(move |packet: InventoryExpansionSizePacket| event(ItemsEvent::InventoryExpansion { size: packet.size }))?;
    packet_handler.register(move |packet: TakeOffAllAckPacket| event(ItemsEvent::TakeOffAllDone { success: packet.result == 0 }))?;
    packet_handler.register(move |packet: ChangeItemOptionPacket| {
        event(ItemsEvent::ItemOptionChanged {
            index: packet.index,
            refinement_level: packet.refinement_level,
            grade: packet.grade,
            cards: packet.slot,
        })
    })?;
    packet_handler.register(move |packet: UpdateAttackRangePacket| event(ItemsEvent::AttackRange { range: packet.attack_range }))?;
    packet_handler.register(move |packet: EquipAmmunitionPacket| {
        event(ItemsEvent::AmmunitionEquipped {
            index: packet.inventory_index,
        })
    })?;
    packet_handler.register(move |packet: CriticalWeightUpdatePacket| event(ItemsEvent::WeightLimit { percent: packet.weight }))?;
    packet_handler.register(move |packet: UpdateConfigurationPacket| {
        event(ItemsEvent::Configuration {
            config_type: packet.config_type,
            value: packet.value,
        })
    })?;
    packet_handler.register(move |packet: UpdateShowEquipPacket| {
        event(ItemsEvent::ShowEquip {
            open: packet.open_equip_window != 0,
        })
    })?;

    Ok(())
}
