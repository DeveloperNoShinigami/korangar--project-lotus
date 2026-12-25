//! RODEX mail packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, RodexAttachedItem, RodexEvent, RodexListedMail};

fn old_list(box_type: u8, is_end: u8, mails: Vec<RodexOldMailEntry>, replace: bool) -> NetworkEvent {
    NetworkEvent::Rodex(RodexEvent::MailList {
        mails: mails
            .into_iter()
            .map(|mail| RodexListedMail {
                box_type,
                mail_id: mail.mail_id,
                read: mail.read != 0,
                flags: mail.flags,
                sender: mail.sender,
                expire_seconds: mail.expire_seconds,
                title: mail.title,
            })
            .collect(),
        is_end: is_end != 0,
        select_box: Some(box_type),
        replace,
    })
}

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: NewMailStatusPacket| {
        NetworkEvent::Rodex(RodexEvent::Unread {
            unread: packet.new_available == 1,
        })
    })?;
    packet_handler.register(|packet: RodexWriteResultPacket| NetworkEvent::Rodex(RodexEvent::WriteResult { result: packet.result }))?;
    packet_handler.register(|packet: RodexMailListPacket| {
        NetworkEvent::Rodex(RodexEvent::MailList {
            mails: packet
                .mails
                .into_iter()
                .map(|mail| RodexListedMail {
                    box_type: mail.box_type,
                    mail_id: mail.mail_id,
                    read: mail.read != 0,
                    flags: mail.flags,
                    sender: mail.sender,
                    expire_seconds: mail.expire_seconds,
                    title: mail.title,
                })
                .collect(),
            is_end: packet.is_end != 0,
            select_box: None,
            replace: false,
        })
    })?;
    packet_handler.register(|packet: RodexOldMailListPacket| old_list(packet.box_type, packet.is_end, packet.mails, false))?;
    packet_handler.register(|packet: RodexOldMailList2Packet| old_list(packet.box_type, packet.is_end, packet.mails, true))?;
    packet_handler.register(|packet: RodexReturnResultPacket| {
        NetworkEvent::Rodex(RodexEvent::Returned {
            mail_id: packet.mail_id,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: RodexZenyResultPacket| {
        NetworkEvent::Rodex(RodexEvent::ZenyResult {
            mail_id: packet.mail_id,
            box_type: packet.box_type,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: RodexItemsResultPacket| {
        NetworkEvent::Rodex(RodexEvent::ItemsResult {
            mail_id: packet.mail_id,
            box_type: packet.box_type,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: RodexDeletedPacket| {
        NetworkEvent::Rodex(RodexEvent::Deleted {
            box_type: packet.box_type,
            mail_id: packet.mail_id,
        })
    })?;
    packet_handler.register(|packet: RodexAddItemResultPacket| {
        NetworkEvent::Rodex(RodexEvent::AddItemResult {
            result: packet.result,
            item: RodexAttachedItem {
                index: packet.index,
                amount: packet.amount,
                item_id: packet.item_id,
                item_type: packet.item_type,
                identified: packet.identified != 0,
                damaged: packet.damaged != 0,
                refine: packet.refine,
                cards: packet.cards,
                grade: packet.grade,
            },
            weight: packet.weight,
        })
    })?;
    packet_handler.register(|packet: RodexAddItemOldResultPacket| {
        NetworkEvent::Rodex(RodexEvent::AddItemResult {
            result: packet.result,
            item: RodexAttachedItem {
                index: packet.index,
                amount: packet.amount,
                item_id: packet.item_id,
                item_type: packet.item_type,
                identified: packet.identified != 0,
                damaged: packet.damaged != 0,
                refine: packet.refine,
                cards: packet.cards,
                grade: 0,
            },
            weight: packet.weight,
        })
    })?;
    packet_handler.register(|packet: RodexRemoveItemResultPacket| {
        NetworkEvent::Rodex(RodexEvent::RemoveItemResult {
            result: packet.result,
            index: packet.index,
            amount: packet.amount,
            weight: packet.weight,
        })
    })?;
    packet_handler.register(|packet: RodexOpenWriteResultPacket| {
        NetworkEvent::Rodex(RodexEvent::OpenWriteResult {
            name: packet.name,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: RodexCheckNameResultPacket| {
        NetworkEvent::Rodex(RodexEvent::CheckNameResult {
            character_id: packet.character_id,
            class: packet.class,
            base_level: packet.base_level,
            name: packet.name,
        })
    })?;
    packet_handler.register(|packet: RodexReadResultPacket| {
        NetworkEvent::Rodex(RodexEvent::Read {
            box_type: packet.box_type,
            mail_id: packet.mail_id,
            text: packet.text,
            zeny: packet.zeny,
            items: packet.items,
        })
    })?;
    // Ignored by the exe: 0x09EB is the loop top 0x7A0818, the others the default case 0x7AAB1F.
    packet_handler.register_noop::<RodexOldReadResultPacket>()?;
    packet_handler.register_noop::<MailWindowPacket>()?;
    packet_handler.register_noop::<MailReturnResultPacket>()?;
    packet_handler.register_noop::<RodexOldCheckNameResultPacket>()?;
    packet_handler.register_noop::<RodexOpenFailedPacket>()?;

    Ok(())
}
