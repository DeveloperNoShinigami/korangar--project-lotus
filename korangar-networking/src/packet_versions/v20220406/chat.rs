//! Chat packets of the map server (R8, w2-r08-chat).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, TalkEvent};

/// rAthena swaps RGB to BGR on the wire (clif_messagecolor_target): 0x00BBGGRR -> rgb.
fn rgb(color: u32) -> (u8, u8, u8) {
    (color as u8, (color >> 8) as u8, (color >> 16) as u8)
}

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: OverheadMessagePacket| {
        NetworkEvent::Talk(TalkEvent::EntityChat {
            entity_id: packet.entity_id,
            text: packet.message,
            color: None,
            packet: 0x008D,
        })
    })?;
    packet_handler.register(|packet: EntityMessagePacket| {
        // rAthena sends a COLORREF (bytes R, G, B; it converts RGB to BGR first), which ColorBGRA reads in reverse.
        // Drop the alpha channel because it might be 0.
        NetworkEvent::Talk(TalkEvent::EntityChat {
            entity_id: packet.entity_id,
            text: packet.message,
            color: Some((packet.color.blue, packet.color.green, packet.color.red)),
            packet: 0x02C1,
        })
    })?;
    packet_handler.register(|packet: ServerMessagePacket| NetworkEvent::Talk(TalkEvent::OwnChat { text: packet.message }))?;
    packet_handler.register(|packet: BroadcastMessagePacket| {
        NetworkEvent::Talk(TalkEvent::Broadcast {
            text: packet.message,
            color: None,
            packet: 0x009A,
        })
    })?;
    packet_handler.register(|packet: Broadcast2MessagePacket| {
        NetworkEvent::Talk(TalkEvent::Broadcast {
            text: packet.message,
            // The u32 is 0x00RRGGBB (little endian), which ColorRGBA reads in reverse.
            color: Some((packet.font_color.blue, packet.font_color.green, packet.font_color.red)),
            packet: 0x01C3,
        })
    })?;
    packet_handler.register(|packet: WhisperReceivedPacket| {
        NetworkEvent::Talk(TalkEvent::WhisperReceived {
            sender_id: packet.sender_id,
            sender: packet.sender,
            text: packet.message,
            is_admin: packet.is_admin != 0,
        })
    })?;
    packet_handler.register(|packet: WhisperResultPacket| {
        NetworkEvent::Talk(TalkEvent::WhisperResult {
            result: packet.result,
            character_id: packet.character_id,
        })
    })?;
    packet_handler.register(|packet: IgnorePlayerResultPacket| {
        NetworkEvent::Talk(TalkEvent::IgnorePlayerResult {
            kind: packet.kind,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: IgnoreAllResultPacket| {
        NetworkEvent::Talk(TalkEvent::IgnoreAllResult {
            kind: packet.kind,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: IgnoreListPacket| {
        NetworkEvent::Talk(TalkEvent::IgnoreList {
            names: packet.names.into_iter().map(|entry| entry.name).collect(),
        })
    })?;
    packet_handler.register(|packet: MessageTablePacket| {
        NetworkEvent::Talk(TalkEvent::Message {
            message_id: packet.message_id as u32,
            value: None,
            skill_id: None,
            color: None,
            packet: 0x0291,
        })
    })?;
    packet_handler.register(|packet: MessageValuePacket| {
        NetworkEvent::Talk(TalkEvent::Message {
            message_id: packet.message_id as u32,
            value: Some(packet.value),
            skill_id: None,
            color: None,
            packet: 0x07E2,
        })
    })?;
    packet_handler.register(|packet: MessageSkillPacket| {
        NetworkEvent::Talk(TalkEvent::Message {
            message_id: packet.message_id,
            value: None,
            skill_id: Some(packet.skill_id),
            color: None,
            packet: 0x07E6,
        })
    })?;
    packet_handler.register(|packet: MessageColorPacket| {
        NetworkEvent::Talk(TalkEvent::Message {
            message_id: packet.message_id as u32,
            value: None,
            skill_id: None,
            color: Some(rgb(packet.color)),
            packet: 0x09CD,
        })
    })?;
    packet_handler.register(|packet: FontPacket| {
        NetworkEvent::Talk(TalkEvent::Font {
            account_id: packet.account_id,
            font: packet.font,
        })
    })?;
    packet_handler.register(|packet: MannerMessagePacket| NetworkEvent::Talk(TalkEvent::Manner { result: packet.result }))?;
    packet_handler.register(|packet: MannerPointGivenPacket| {
        NetworkEvent::Talk(TalkEvent::MannerGiven {
            kind: packet.kind,
            name: packet.name,
        })
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::{ByteReader, ByteWriter};
    use ragnarok_packets::handler::{HandlerResult, NoPacketCallback};
    use ragnarok_packets::*;

    use crate::{NetworkEvent, NetworkingSystem, SupportedPacketVersion, TalkEvent};

    fn parse(bytes: &[u8]) -> Vec<NetworkEvent> {
        let mut handler = NetworkingSystem::create_map_server_packet_handler(NoPacketCallback, SupportedPacketVersion::_20220406).unwrap();
        let mut reader = ByteReader::without_metadata(bytes);
        let HandlerResult::Ok(events) = handler.process_one(&mut reader) else {
            panic!("packet was not handled");
        };
        events.0
    }

    #[test]
    fn whisper_send_layout() {
        let mut writer = ByteWriter::new();
        WhisperPacket::new("Bob".to_owned(), "hi".to_owned()).packet_to_bytes(&mut writer).unwrap();
        let bytes = writer.as_slice();
        // header, length, name[24], "hi\0"
        assert_eq!(&bytes[..4], &[0x96, 0x00, 31, 0]);
        assert_eq!(&bytes[4..7], b"Bob");
        assert_eq!(&bytes[28..], b"hi\0");
    }

    #[test]
    fn message_packets() {
        // 0x07E2 msg 1862 value 7
        let events = parse(&[0xE2, 0x07, 0x46, 0x07, 7, 0, 0, 0]);
        assert!(matches!(events.as_slice(), [NetworkEvent::Talk(TalkEvent::Message {
            message_id: 1862,
            value: Some(7),
            ..
        })]));
        // 0x09CD msg 52, COLOR_RED: rAthena sends 0x0000FF (BGR)
        let events = parse(&[0xCD, 0x09, 52, 0, 0xFF, 0x00, 0x00, 0x00]);
        assert!(matches!(events.as_slice(), [NetworkEvent::Talk(TalkEvent::Message {
            message_id: 52,
            color: Some((255, 0, 0)),
            ..
        })]));
        // 0x09DF result 1
        let events = parse(&[0xDF, 0x09, 1, 0, 0, 0, 0]);
        assert!(matches!(events.as_slice(), [NetworkEvent::Talk(TalkEvent::WhisperResult { result: 1, .. })]));
    }
}
