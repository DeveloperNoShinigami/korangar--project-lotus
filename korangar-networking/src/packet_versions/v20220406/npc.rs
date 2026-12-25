//! NPC script packets of the map server (w2-r07-npc).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, NpcEvent, NpcInputKind};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: OpenNumberInputPacket| {
        NetworkEvent::Npc(NpcEvent::InputRequested {
            npc_id: packet.npc_id,
            kind: NpcInputKind::Number,
        })
    })?;
    packet_handler.register(|packet: OpenTextInputPacket| {
        NetworkEvent::Npc(NpcEvent::InputRequested {
            npc_id: packet.npc_id,
            kind: NpcInputKind::Text,
        })
    })?;
    packet_handler.register(|packet: DisplayImagePacket| {
        NetworkEvent::Npc(NpcEvent::Cutin {
            image_name: packet.image_name,
            location: packet.location,
        })
    })?;
    packet_handler.register(|packet: ProgressBarPacket| {
        NetworkEvent::Npc(NpcEvent::Progress {
            color: packet.color,
            seconds: packet.seconds,
        })
    })?;
    packet_handler.register(|_: ProgressBarCancelPacket| NetworkEvent::Npc(NpcEvent::ProgressCancel))?;
    packet_handler.register(|packet: UnitProgressBarPacket| {
        NetworkEvent::Npc(NpcEvent::UnitProgress {
            entity_id: packet.entity_id,
            color: packet.color,
            seconds: packet.seconds,
        })
    })?;
    packet_handler.register(|packet: TalkboxPacket| {
        NetworkEvent::Npc(NpcEvent::Talkbox {
            entity_id: packet.entity_id,
            message: packet.message,
        })
    })?;
    packet_handler.register(|packet: NpcSpriteChangePacket| {
        NetworkEvent::Npc(NpcEvent::SpriteChange {
            entity_id: packet.entity_id,
            change_type: packet.change_type,
            class: packet.class,
        })
    })?;
    packet_handler.register(|packet: ShowDigitPacket| {
        NetworkEvent::Npc(NpcEvent::ShowDigit {
            digit_type: packet.digit_type,
            value: packet.value,
        })
    })?;
    packet_handler.register(|packet: PlayNpcBgmPacket| NetworkEvent::Npc(NpcEvent::PlayBgm { name: packet.bgm }))?;
    packet_handler.register(|packet: ShowScriptPacket| {
        NetworkEvent::Npc(NpcEvent::ShowScript {
            entity_id: packet.entity_id,
            message: packet.message,
        })
    })?;
    packet_handler.register(|packet: ClearDialogPacket| NetworkEvent::Npc(NpcEvent::ClearDialog { npc_id: packet.npc_id }))?;
    packet_handler.register(|packet: DynamicNpcResultPacket| NetworkEvent::Npc(NpcEvent::DynamicNpcResult { result: packet.result }))?;
    packet_handler.register(|packet: NpcServerMovePacket| {
        NetworkEvent::Npc(NpcEvent::ServerMove {
            map_name: packet.map_name,
            x: packet.x,
            y: packet.y,
            ip: packet.ip,
            port: packet.port,
        })
    })?;
    packet_handler.register(|packet: UiOpenPacket| {
        NetworkEvent::Npc(NpcEvent::UiOpen {
            ui_type: packet.ui_type,
            data: u64::from(packet.data),
        })
    })?;
    packet_handler.register(|packet: UiOpen2Packet| {
        NetworkEvent::Npc(NpcEvent::UiOpen {
            ui_type: packet.ui_type,
            data: packet.data,
        })
    })?;
    packet_handler.register(|packet: DialogTextAlignPacket| NetworkEvent::Npc(NpcEvent::TextAlign { align: packet.align }))?;
    packet_handler.register(|packet: OpenMarketPacket| NetworkEvent::Npc(NpcEvent::MarketOpened { items: packet.items }))?;
    packet_handler.register(|packet: BarterItemListPacket| NetworkEvent::Npc(NpcEvent::BarterOpened { items: packet.items }))?;
    packet_handler.register(|packet: ExpandedBarterItemListPacket| NetworkEvent::Npc(NpcEvent::ExpandedBarterOpened { items: packet.items }))?;

    Ok(())
}
