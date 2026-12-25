//! Packets of the packet gaps package (w3-f15-packet-gaps). 0x07E1 is the 0x010E skill update with an `inf` field and
//! shares its event; 0x018B moved here from `version_20220406.rs` (the exe answers it with a program exit, not a logout).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, PacketGapsEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: NpcBuyResultPacket| NetworkEvent::PacketGaps(PacketGapsEvent::NpcBuyResult { result: packet.result }))?;
    packet_handler.register(|packet: RequestStatUpResponsePacket| {
        NetworkEvent::PacketGaps(PacketGapsEvent::StatUpAck {
            stat_type: packet.staus_type,
            success: packet.success == RequestStatUpResult::Success,
            value: packet.value,
        })
    })?;
    packet_handler.register(|packet: DisconnectResponsePacket| {
        NetworkEvent::PacketGaps(PacketGapsEvent::QuitAnswer {
            accepted: packet.result == DisconnectResponseStatus::Ok,
        })
    })?;
    packet_handler.register(|packet: ActorParameterPacket| {
        NetworkEvent::PacketGaps(PacketGapsEvent::ActorParameter {
            entity_id: packet.entity_id,
            param: packet.param,
            value: packet.value,
        })
    })?;
    packet_handler.register(|packet: SkillUnitTriggerPacket| {
        NetworkEvent::PacketGaps(PacketGapsEvent::SkillUnitTrigger { entity_id: packet.entity_id })
    })?;
    packet_handler.register(|packet: UpdateSkillInfPacket| NetworkEvent::UpdateSkill {
        skill_id: packet.skill_id,
        skill_level: packet.skill_level,
        spell_point_cost: packet.spell_point_cost,
        attack_range: packet.attack_range,
        upgradable: packet.upgradable != 0,
    })?;
    packet_handler.register(|packet: ServerSoundPacket| {
        NetworkEvent::PacketGaps(PacketGapsEvent::Sound {
            name: packet.name,
            action: packet.action,
            term: packet.term,
            entity_id: packet.entity_id,
        })
    })?;
    packet_handler.register(|packet: EffectWithValuePacket| {
        NetworkEvent::PacketGaps(PacketGapsEvent::EffectWithValue {
            entity_id: packet.entity_id,
            effect_id: packet.effect_id,
            value: packet.value,
        })
    })?;
    packet_handler.register(|packet: ActorSnapPacket| {
        NetworkEvent::PacketGaps(PacketGapsEvent::ActorSnap {
            entity_id: packet.entity_id,
            position: packet.position,
        })
    })?;
    packet_handler.register(|packet: RemoveEffectPacket| {
        NetworkEvent::PacketGaps(PacketGapsEvent::RemoveEffect {
            entity_id: packet.entity_id,
            effect_id: packet.effect_id,
        })
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::ByteReader;
    use ragnarok_packets::handler::{HandlerResult, NoPacketCallback};
    use ragnarok_packets::{EntityId, SkillId, TilePosition};

    use crate::{NetworkEvent, NetworkingSystem, PacketGapsEvent, SupportedPacketVersion};

    fn events(bytes: &[u8]) -> Vec<NetworkEvent> {
        let mut handler = NetworkingSystem::create_map_server_packet_handler(NoPacketCallback, SupportedPacketVersion::_20220406).unwrap();
        let mut reader = ByteReader::without_metadata(bytes);
        let HandlerResult::Ok(events) = handler.process_one(&mut reader) else {
            panic!("packet {bytes:02X?} was not handled");
        };
        events.0.into_iter().collect()
    }

    #[test]
    fn every_gap_packet_yields_its_event() {
        use PacketGapsEvent as E;
        let one = |bytes: &[u8]| match events(bytes).pop() {
            Some(NetworkEvent::PacketGaps(event)) => event,
            other => panic!("unexpected {other:?}"),
        };
        assert!(matches!(one(&[0xCA, 0x00, 11]), E::NpcBuyResult { result: 11 }));
        assert!(matches!(one(&[0xBC, 0x00, 13, 0, 1, 42]), E::StatUpAck { stat_type: 13, success: true, value: 42 }));
        assert!(matches!(one(&[0xBC, 0x00, 13, 0, 0, 42]), E::StatUpAck { success: false, .. }));
        assert!(matches!(one(&[0x8B, 0x01, 0, 0]), E::QuitAnswer { accepted: true }));
        assert!(matches!(one(&[0x8B, 0x01, 1, 0]), E::QuitAnswer { accepted: false }));
        assert!(matches!(
            one(&[0xAB, 0x01, 5, 0, 0, 0, 4, 0, 9, 0, 0, 0]),
            E::ActorParameter { entity_id: EntityId(5), param: 4, value: 9 }
        ));
        assert!(matches!(one(&[0xAC, 0x01, 6, 0, 0, 0]), E::SkillUnitTrigger { entity_id: EntityId(6) }));
        let mut sound = vec![0xD3, 0x01];
        let mut name = b"effect.wav".to_vec();
        name.resize(24, 0);
        sound.extend(name);
        sound.extend([2, 0, 0, 0, 0, 7, 0, 0, 0]);
        assert!(matches!(one(&sound), E::Sound { ref name, action: 2, term: 0, entity_id: EntityId(7) } if name == "effect.wav"));
        assert!(matches!(
            one(&[0x84, 0x02, 8, 0, 0, 0, 0x4B, 1, 0, 0, 50, 0, 0, 0]),
            E::EffectWithValue { entity_id: EntityId(8), effect_id: 0x14B, value: 50 }
        ));
        assert!(matches!(
            one(&[0xD2, 0x08, 9, 0, 0, 0, 3, 0, 4, 0]),
            E::ActorSnap { entity_id: EntityId(9), position: TilePosition { x: 3, y: 4 } }
        ));
        assert!(matches!(one(&[0x0D, 0x0B, 10, 0, 0, 0, 5, 0, 0, 0]), E::RemoveEffect { entity_id: EntityId(10), effect_id: 5 }));
    }

    #[test]
    fn skill_update_with_inf_shares_the_010e_event() {
        let events = events(&[0xE1, 0x07, 28, 0, 4, 0, 0, 0, 5, 0, 20, 0, 9, 0, 1]);
        assert!(matches!(events.as_slice(), [NetworkEvent::UpdateSkill { skill_id: SkillId(28), upgradable: true, .. }]), "{events:?}");
    }
}
