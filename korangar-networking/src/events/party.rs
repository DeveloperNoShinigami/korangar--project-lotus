//! Events of the party (`NetworkEvent::Party`): the received packets, interpreted by `korangar::features::party`.

use ragnarok_packets::*;

#[derive(Debug)]
pub enum PartyEvent {
    CreateResult(PartyCreateResultPacket),
    MemberRemoved(PartyMemberRemovedPacket),
    MemberPosition(PartyMemberPositionPacket),
    Chat(PartyChatMessagePacket),
    InviteResult(PartyInviteResultPacket),
    Invited(PartyInvitePacket),
    InviteConfig(UpdatePartyInvitationStatePacket),
    Options(PartyOptionsPacket),
    LeaderChanged(PartyLeaderChangedPacket),
    MemberHealth(PartyMemberHealthPacket),
    MemberDead(PartyMemberDeadPacket),
    MemberInfo(PartyMemberInfoPacket),
    MemberAdded(PartyMemberAddedPacket),
    List(PartyListPacket),
    ItemPickup(PartyItemPickupPacket),
    BookingRegisterResult(PartyBookingRegisterResultPacket),
    BookingSearchResult(PartyBookingSearchResultPacket),
    BookingDeleteResult(PartyBookingDeleteResultPacket),
    BookingInsert(PartyBookingInsertPacket),
    BookingUpdate(PartyBookingUpdateNotifyPacket),
    BookingDelete(PartyBookingDeleteNotifyPacket),
    JoinRequested(PartyJoinRequestedPacket),
    JoinResult(PartyJoinResultPacket),
}
