//! Guild packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{GuildEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: GuildRelationsPacket| NetworkEvent::Guild(GuildEvent::Relations(packet)))?;
    packet_handler.register(|packet: GuildMenuInterfacePacket| NetworkEvent::Guild(GuildEvent::MenuInterface(packet)))?;
    packet_handler.register(|packet: GuildEmblemPacket| NetworkEvent::Guild(GuildEvent::Emblem(packet)))?;
    packet_handler.register(|packet: GuildMemberPositionChangedPacket| NetworkEvent::Guild(GuildEvent::MemberPositionChanged(packet)))?;
    packet_handler.register(|packet: GuildDisbandResultPacket| NetworkEvent::Guild(GuildEvent::DisbandResult(packet)))?;
    packet_handler.register(|packet: GuildSkillsPacket| NetworkEvent::Guild(GuildEvent::Skills(packet)))?;
    packet_handler.register(|packet: GuildPositionNamesPacket| NetworkEvent::Guild(GuildEvent::PositionNames(packet)))?;
    packet_handler.register(|packet: GuildCreateResultPacket| NetworkEvent::Guild(GuildEvent::CreateResult(packet)))?;
    packet_handler.register(|packet: GuildInviteResultPacket| NetworkEvent::Guild(GuildEvent::InviteResult(packet)))?;
    packet_handler.register(|packet: GuildInvitedPacket| NetworkEvent::Guild(GuildEvent::Invited(packet)))?;
    packet_handler.register(|packet: GuildMemberStatusPacket| NetworkEvent::Guild(GuildEvent::MemberStatus(packet)))?;
    // 0x01F2 (unclaimed in packet-ownership.csv) is what rAthena sends for a member's login / logout.
    packet_handler.register(|packet: GuildMemberStatus2Packet| {
        NetworkEvent::Guild(GuildEvent::MemberStatus(GuildMemberStatusPacket {
            account_id: packet.account_id,
            character_id: packet.character_id,
            status: packet.status,
        }))
    })?;
    packet_handler.register(|packet: GuildNoticePacket| NetworkEvent::Guild(GuildEvent::Notice(packet)))?;
    packet_handler.register(|packet: GuildAllyRequestPacket| NetworkEvent::Guild(GuildEvent::AllyRequest(packet)))?;
    packet_handler.register(|packet: GuildAllyResultPacket| NetworkEvent::Guild(GuildEvent::AllyResult(packet)))?;
    packet_handler.register(|packet: GuildPositionInfoChangedPacket| NetworkEvent::Guild(GuildEvent::PositionInfoChanged(packet)))?;
    // 0x0160 (packet-ownership.csv: w3-r25-minimap, mislabelled as a minimap position packet), 0x01D6 and 0x099B (both
    // w4-r27, 0x099B was a no-op) are handled here: the position tab and the overhead emblems need them.
    packet_handler.register(|packet: GuildPositionListPacket| NetworkEvent::Guild(GuildEvent::PositionList(packet)))?;
    packet_handler.register(|packet: MapPropertyTypePacket| NetworkEvent::Guild(GuildEvent::MapPropertyType(packet)))?;
    packet_handler.register(|packet: MapTypePacket| NetworkEvent::Guild(GuildEvent::MapProperty(packet)))?;
    packet_handler.register(|packet: GuildChatMessagePacket| NetworkEvent::Guild(GuildEvent::Chat(packet)))?;
    packet_handler.register(|packet: GuildHostileResultPacket| NetworkEvent::Guild(GuildEvent::HostileResult(packet)))?;
    packet_handler.register(|packet: GuildRelationDeletedPacket| NetworkEvent::Guild(GuildEvent::RelationDeleted(packet)))?;
    packet_handler.register(|packet: GuildRelationAddedPacket| NetworkEvent::Guild(GuildEvent::RelationAdded(packet)))?;
    packet_handler.register(|packet: FixEntityPositionPacket| NetworkEvent::Guild(GuildEvent::MemberMapPosition(packet)))?;
    packet_handler.register(|packet: GuildBelongInfoPacket| NetworkEvent::Guild(GuildEvent::BelongInfo(packet)))?;
    packet_handler.register(|packet: GuildMemberLeftPacket| NetworkEvent::Guild(GuildEvent::MemberLeft(packet)))?;
    packet_handler.register(|packet: GuildMemberExpelledPacket| NetworkEvent::Guild(GuildEvent::MemberExpelled(packet)))?;
    packet_handler.register(|packet: GuildPositionTextPacket| NetworkEvent::Guild(GuildEvent::PositionText(packet)))?;
    packet_handler.register(|packet: GuildCastlesPacket| NetworkEvent::Guild(GuildEvent::Castles(packet)))?;
    packet_handler.register(|packet: GuildCastleInvestmentPacket| NetworkEvent::Guild(GuildEvent::CastleInvestment(packet)))?;
    packet_handler.register(|packet: GuildCastleMoveResultPacket| NetworkEvent::Guild(GuildEvent::CastleMoveResult(packet)))?;
    packet_handler.register(|packet: GuildEmblemChangedPacket| NetworkEvent::Guild(GuildEvent::EmblemChanged(packet)))?;
    packet_handler.register(|packet: GuildInfoPacket| NetworkEvent::Guild(GuildEvent::Info(packet)))?;
    packet_handler.register(|packet: GuildExpelListPacket| NetworkEvent::Guild(GuildEvent::ExpelList(packet)))?;
    packet_handler.register(|packet: GuildMembersPacket| NetworkEvent::Guild(GuildEvent::Members(packet)))?;

    Ok(())
}
