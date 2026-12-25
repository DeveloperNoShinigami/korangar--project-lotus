//! Registration of the battleground / instance / GM packets (w4-r27-bg-instance-gm).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{BattlegroundEvent, BgInstanceGmEvent, FamilyEvent, InstanceEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    use BgInstanceGmEvent as E;

    packet_handler.register(|packet: UserCountPacket| NetworkEvent::BgInstanceGm(E::UserCount { count: packet.count }))?;
    packet_handler.register(|packet: GmKickAckPacket| NetworkEvent::BgInstanceGm(E::GmKickAck { result: packet.result }))?;
    packet_handler.register(|packet: MapInfoNoticePacket| NetworkEvent::BgInstanceGm(E::MapInfoNotice { info_type: packet.info_type }))?;
    packet_handler.register(|packet: ChangeMapCellPacket| {
        NetworkEvent::BgInstanceGm(E::MapCell {
            position: packet.position,
            cell_type: packet.cell_type,
            map_name: packet.map_name,
        })
    })?;
    packet_handler.register(|packet: PvpSetPacket| {
        NetworkEvent::BgInstanceGm(E::PvpSet {
            entity_id: packet.entity_id,
            rank: packet.rank,
            count: packet.count,
        })
    })?;
    packet_handler.register(|packet: PvpInfoPacket| {
        NetworkEvent::BgInstanceGm(E::PvpInfo {
            won: packet.won,
            lost: packet.lost,
            points: packet.points,
        })
    })?;
    packet_handler.register(|packet: AccountNamePacket| {
        NetworkEvent::BgInstanceGm(E::AccountName {
            account_id: packet.account_id,
            name: packet.name,
        })
    })?;
    packet_handler.register(|packet: CharacterNameByIdPacket| {
        NetworkEvent::BgInstanceGm(E::CharacterName {
            flag: packet.flag,
            character_id: packet.character_id,
            name: packet.name,
        })
    })?;
    packet_handler.register(|packet: CheckResultPacket| {
        NetworkEvent::BgInstanceGm(E::Check {
            stats: [
                (packet.str_value, packet.str_cost),
                (packet.agi_value, packet.agi_cost),
                (packet.vit_value, packet.vit_cost),
                (packet.int_value, packet.int_cost),
                (packet.dex_value, packet.dex_cost),
                (packet.luk_value, packet.luk_cost),
            ],
            values: [
                packet.attack,
                packet.attack2,
                packet.magic_attack_max,
                packet.magic_attack_min,
                packet.defense,
                packet.defense2,
                packet.magic_defense,
                packet.magic_defense2,
                packet.hit,
                packet.flee,
                packet.flee2,
                packet.critical,
                packet.attack_speed,
                packet.plus_attack_speed,
            ],
        })
    })?;
    packet_handler.register(|packet: MarriageProposalPacket| {
        NetworkEvent::BgInstanceGm(E::Family(FamilyEvent::MarriageProposal {
            account_id: packet.account_id,
            character_id: packet.character_id,
            name: packet.name,
        }))
    })?;
    packet_handler.register(|_: MarriageProcessPacket| NetworkEvent::BgInstanceGm(E::Family(FamilyEvent::MarriageProcess)))?;
    packet_handler.register(|packet: CoupleNamePacket| NetworkEvent::BgInstanceGm(E::Family(FamilyEvent::CoupleName { name: packet.name })))?;
    packet_handler.register(|packet: CongratulationPacket| {
        NetworkEvent::BgInstanceGm(E::Family(FamilyEvent::Congratulation { character_id: packet.character_id }))
    })?;
    packet_handler.register(|packet: AdoptRequestPacket| {
        NetworkEvent::BgInstanceGm(E::Family(FamilyEvent::AdoptRequest {
            account_id: packet.account_id,
            character_id: packet.character_id,
            name: packet.name,
        }))
    })?;
    packet_handler.register(|packet: AdoptReplyPacket| NetworkEvent::BgInstanceGm(E::Family(FamilyEvent::AdoptReply { reply: packet.reply })))?;
    packet_handler.register(|packet: DivorcePacket| NetworkEvent::BgInstanceGm(E::Family(FamilyEvent::Divorce { name: packet.name })))?;
    packet_handler.register(|packet: FeelRequestPacket| NetworkEvent::BgInstanceGm(E::Family(FamilyEvent::FeelRequest { level: packet.level })))?;
    packet_handler.register(|packet: InstanceCreatePacket| {
        NetworkEvent::BgInstanceGm(E::Instance(InstanceEvent::Created {
            name: packet.name,
            waiting: packet.waiting,
        }))
    })?;
    packet_handler.register(|packet: InstanceChangeWaitPacket| {
        NetworkEvent::BgInstanceGm(E::Instance(InstanceEvent::WaitChanged { waiting: packet.waiting }))
    })?;
    packet_handler.register(|packet: InstanceStatusPacket| {
        NetworkEvent::BgInstanceGm(E::Instance(InstanceEvent::Status {
            name: packet.name,
            limit_time: packet.limit_time,
            idle_time: packet.idle_time,
        }))
    })?;
    packet_handler.register(|packet: InstanceChangeStatusPacket| {
        NetworkEvent::BgInstanceGm(E::Instance(InstanceEvent::StatusChanged {
            notify: packet.notify,
            limit: packet.limit,
        }))
    })?;
    packet_handler.register(|packet: BattlegroundMessagePacket| {
        NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::Message {
            source_id: packet.source_id,
            name: packet.name,
            message: packet.message,
        }))
    })?;
    packet_handler.register(|packet: BattlegroundEmblemPacket| {
        NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::Emblem {
            entity_id: packet.entity_id,
            name: packet.name,
            battleground_id: packet.battleground_id,
        }))
    })?;
    packet_handler.register(|packet: BattlegroundScorePacket| {
        NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::Score {
            lion: packet.lion,
            eagle: packet.eagle,
        }))
    })?;
    packet_handler.register(|packet: BattlegroundPositionPacket| {
        NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::Position {
            account_id: packet.account_id,
            name: packet.name,
            job: packet.job,
            x: packet.x,
            y: packet.y,
        }))
    })?;
    packet_handler.register(|packet: BattlegroundQueueAckPacket| {
        NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::QueueAck {
            result: packet.result,
            battleground: packet.battleground,
        }))
    })?;
    packet_handler.register(|packet: BattlegroundQueueInfoPacket| {
        NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::QueueInfo {
            name: packet.name,
            position: packet.position,
        }))
    })?;
    packet_handler.register(|packet: BattlegroundQueueDeletePacket| {
        NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::QueueDelete {
            result: packet.result,
            battleground: packet.battleground,
        }))
    })?;
    packet_handler.register(|packet: BattlegroundBeginsPacket| {
        NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::Begins {
            battleground: packet.battleground,
            game_name: packet.game_name,
        }))
    })?;
    packet_handler.register(|packet: BattlegroundLobbyAckPacket| {
        NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::LobbyAck {
            result: packet.result,
            battleground: packet.battleground,
            game_name: packet.game_name,
        }))
    })?;
    packet_handler.register(|_: BattlegroundQueueInitPacket| NetworkEvent::BgInstanceGm(E::Battleground(BattlegroundEvent::QueueInit)))?;
    packet_handler.register(|packet: BattlefieldHpPacket| {
        NetworkEvent::BgInstanceGm(E::BattlefieldHp {
            account_id: packet.account_id,
            hp: packet.hp,
            max_hp: packet.max_hp,
        })
    })?;
    packet_handler.register(|packet: PlayersInRangePacket| NetworkEvent::BgInstanceGm(E::PlayersInRange { account_ids: packet.account_ids }))?;
    packet_handler.register(|packet: MacroReportAckPacket| NetworkEvent::BgInstanceGm(E::MacroReportAck { status: packet.status }))?;
    Ok(())
}


#[cfg(test)]
mod tests {
    use ragnarok_bytes::ByteReader;
    use ragnarok_packets::handler::{HandlerResult, NoPacketCallback};

    use crate::{BattlegroundEvent, BgInstanceGmEvent, InstanceEvent, NetworkEvent, NetworkingSystem, SupportedPacketVersion};

    fn events(bytes: &[u8]) -> Vec<NetworkEvent> {
        let mut handler = NetworkingSystem::create_map_server_packet_handler(NoPacketCallback, SupportedPacketVersion::_20220406).unwrap();
        let mut reader = ByteReader::without_metadata(bytes);
        let HandlerResult::Ok(events) = handler.process_one(&mut reader) else {
            panic!("packet {bytes:02X?} was not handled");
        };
        events.0.into_iter().collect()
    }

    fn name(text: &str, length: usize) -> Vec<u8> {
        let mut raw = text.as_bytes().to_vec();
        raw.resize(length, 0);
        raw
    }

    #[test]
    fn instance_and_battleground_packets_yield_their_events() {
        let mut raw = vec![0xCB, 0x02];
        raw.extend(name("Endless Tower", 61));
        raw.extend([3, 0]);
        assert!(matches!(
            events(&raw).as_slice(),
            [NetworkEvent::BgInstanceGm(BgInstanceGmEvent::Instance(InstanceEvent::Created { waiting: 3, .. }))]
        ));
        let mut raw = vec![0xD8, 0x08, 1];
        raw.extend(name("bg_tierra", 24));
        assert!(matches!(
            events(&raw).as_slice(),
            [NetworkEvent::BgInstanceGm(BgInstanceGmEvent::Battleground(BattlegroundEvent::QueueAck { result: 1, .. }))]
        ));
        assert!(matches!(
            events(&[0x0E, 0x09]).as_slice(),
            [NetworkEvent::BgInstanceGm(BgInstanceGmEvent::Battleground(BattlegroundEvent::QueueInit))]
        ));
        assert!(matches!(
            events(&[0xC2, 0x00, 5, 0, 0, 0]).as_slice(),
            [NetworkEvent::BgInstanceGm(BgInstanceGmEvent::UserCount { count: 5 })]
        ));
    }

    #[test]
    fn the_map_cell_packet_is_handled_not_ignored() {
        let mut raw = vec![0x92, 0x01, 5, 0, 6, 0, 1, 0];
        raw.extend(name("prontera", 16));
        assert!(matches!(
            events(&raw).as_slice(),
            [NetworkEvent::BgInstanceGm(BgInstanceGmEvent::MapCell { cell_type: 1, .. })]
        ));
    }
}
