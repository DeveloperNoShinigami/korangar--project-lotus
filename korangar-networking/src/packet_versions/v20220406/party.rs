//! Party packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, PartyEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: PartyCreateResultPacket| NetworkEvent::Party(PartyEvent::CreateResult(packet)))?;
    packet_handler.register(|packet: PartyMemberRemovedPacket| NetworkEvent::Party(PartyEvent::MemberRemoved(packet)))?;
    packet_handler.register(|packet: PartyMemberPositionPacket| NetworkEvent::Party(PartyEvent::MemberPosition(packet)))?;
    packet_handler.register(|packet: PartyChatMessagePacket| NetworkEvent::Party(PartyEvent::Chat(packet)))?;
    packet_handler.register(|packet: PartyInviteResultPacket| NetworkEvent::Party(PartyEvent::InviteResult(packet)))?;
    packet_handler.register(|packet: PartyInvitePacket| NetworkEvent::Party(PartyEvent::Invited(packet)))?;
    packet_handler.register(|packet: UpdatePartyInvitationStatePacket| NetworkEvent::Party(PartyEvent::InviteConfig(packet)))?;
    packet_handler.register(|packet: PartyOptionsPacket| NetworkEvent::Party(PartyEvent::Options(packet)))?;
    packet_handler.register(|packet: PartyLeaderChangedPacket| NetworkEvent::Party(PartyEvent::LeaderChanged(packet)))?;
    packet_handler.register(|packet: PartyMemberHealthPacket| NetworkEvent::Party(PartyEvent::MemberHealth(packet)))?;
    packet_handler.register(|packet: PartyMemberDeadPacket| NetworkEvent::Party(PartyEvent::MemberDead(packet)))?;
    packet_handler.register(|packet: PartyMemberInfoPacket| NetworkEvent::Party(PartyEvent::MemberInfo(packet)))?;
    packet_handler.register(|packet: PartyMemberAddedPacket| NetworkEvent::Party(PartyEvent::MemberAdded(packet)))?;
    packet_handler.register(|packet: PartyListPacket| NetworkEvent::Party(PartyEvent::List(packet)))?;
    packet_handler.register(|packet: PartyItemPickupPacket| NetworkEvent::Party(PartyEvent::ItemPickup(packet)))?;
    packet_handler.register(|packet: PartyBookingRegisterResultPacket| NetworkEvent::Party(PartyEvent::BookingRegisterResult(packet)))?;
    packet_handler.register(|packet: PartyBookingSearchResultPacket| NetworkEvent::Party(PartyEvent::BookingSearchResult(packet)))?;
    packet_handler.register(|packet: PartyBookingDeleteResultPacket| NetworkEvent::Party(PartyEvent::BookingDeleteResult(packet)))?;
    packet_handler.register(|packet: PartyBookingInsertPacket| NetworkEvent::Party(PartyEvent::BookingInsert(packet)))?;
    packet_handler.register(|packet: PartyBookingUpdateNotifyPacket| NetworkEvent::Party(PartyEvent::BookingUpdate(packet)))?;
    packet_handler.register(|packet: PartyBookingDeleteNotifyPacket| NetworkEvent::Party(PartyEvent::BookingDelete(packet)))?;
    packet_handler.register(|packet: PartyJoinRequestedPacket| NetworkEvent::Party(PartyEvent::JoinRequested(packet)))?;
    packet_handler.register(|packet: PartyJoinResultPacket| NetworkEvent::Party(PartyEvent::JoinResult(packet)))?;

    Ok(())
}
