//! Party packets (w3-r10-party). Layouts from rAthena `packets_struct.hpp` / `clif.cpp` at PACKETVER 20220406.
//! 0x02C6, 0x02C9, 0x080E and 0x0ABD live in the crate root (`PartyInvitePacket`, `UpdatePartyInvitationStatePacket`,
//! `PartyMemberHealthPacket`, `PartyMemberInfoPacket`); the party chat sender 0x0108 is `PartyChatPacket` in `chat.rs`.

use crate::*;

/// `CZ_MAKE_GROUP2` 0x01E8: create a party (item pickup rule, item division rule).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01E8)]
pub struct CreatePartyPacket {
    #[length(24)]
    pub name: String,
    pub item_pickup: u8,
    pub item_share: u8,
}

/// `CZ_PARTY_JOIN_REQ` 0x02C4: invite a character by name.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02C4)]
pub struct PartyInviteByNamePacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_PARTY_JOIN_REQ_ACK` 0x02C7: answer an invitation (accept 1, reject 0).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02C7)]
pub struct PartyInviteAnswerPacket {
    pub party_id: PartyId,
    pub accept: u8,
}

/// `CZ_PARTY_CONFIG` 0x02C8: refuse (1) or allow (0) party invitations.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02C8)]
pub struct PartyConfigPacket {
    pub refuse: u8,
}

/// `CZ_REQ_LEAVE_GROUP` 0x0100.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0100)]
pub struct LeavePartyPacket {}

/// `CZ_REQ_EXPEL_GROUP_MEMBER` 0x0103.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0103)]
pub struct ExpelPartyMemberPacket {
    pub account_id: AccountId,
    #[length(24)]
    pub name: String,
}

/// `CZ_CHANGE_GROUPTYPE` 0x07D7 (exp share 0/1, item pickup 0/1, item share 0/1).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07D7)]
pub struct ChangePartyOptionsPacket {
    pub experience: u32,
    pub item_pickup: u8,
    pub item_share: u8,
}

/// `CZ_CHANGE_GROUP_MASTER` 0x07DA.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07DA)]
pub struct ChangePartyLeaderPacket {
    pub account_id: AccountId,
}

/// `ZC_ACK_MAKE_GROUP` 0x00FA.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00FA)]
pub struct PartyCreateResultPacket {
    pub result: u8,
}

/// `ZC_DELETE_MEMBER_FROM_GROUP` 0x0105 (result 0 left, 1 expelled, 2 cannot leave here, 3 cannot expel here).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0105)]
pub struct PartyMemberRemovedPacket {
    pub account_id: AccountId,
    #[length(24)]
    pub name: String,
    pub result: u8,
}

/// `ZC_NOTIFY_POSITION_TO_GROUPM` 0x0107 (-1/-1 hides the member).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0107)]
pub struct PartyMemberPositionPacket {
    pub account_id: AccountId,
    pub x: i16,
    pub y: i16,
}

/// `ZC_NOTIFY_CHAT_PARTY` 0x0109 ("Name : text").
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0109)]
#[variable_length]
pub struct PartyChatMessagePacket {
    pub account_id: AccountId,
    #[length_remaining]
    pub message: String,
}

/// `ZC_PARTY_JOIN_REQ_ACK` 0x02C5.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02C5)]
pub struct PartyInviteResultPacket {
    #[length(24)]
    pub name: String,
    pub result: u32,
}

/// `ZC_GROUPINFO_CHANGE` 0x07D8.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07D8)]
pub struct PartyOptionsPacket {
    pub experience: u32,
    pub item_pickup: u8,
    pub item_share: u8,
}

/// `ZC_CHANGE_GROUP_MASTER` 0x07FC.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07FC)]
pub struct PartyLeaderChangedPacket {
    pub old_leader: AccountId,
    pub new_leader: AccountId,
}

/// `ZC_GROUP_ISALIVE` 0x0AB2.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AB2)]
pub struct PartyMemberDeadPacket {
    pub account_id: AccountId,
    pub dead: u8,
}

/// `ZC_ADD_MEMBER_TO_GROUP` 0x0AE4 (`leader` and `offline`: 0 = leader / online).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AE4)]
pub struct PartyMemberAddedPacket {
    pub account_id: AccountId,
    pub character_id: CharacterId,
    pub leader: u32,
    pub job: u16,
    pub level: u16,
    pub x: i16,
    pub y: i16,
    pub offline: u8,
    #[length(24)]
    pub party_name: String,
    #[length(24)]
    pub name: String,
    #[length(16)]
    pub map_name: String,
    pub item_pickup: u8,
    pub item_share: u8,
}

/// One member of `ZC_GROUP_LIST` (`leader` and `offline`: 0 = leader / online).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct PartyListEntry {
    pub account_id: AccountId,
    pub character_id: CharacterId,
    #[length(24)]
    pub name: String,
    #[length(16)]
    pub map_name: String,
    pub leader: u8,
    pub offline: u8,
    pub job: u16,
    pub level: u16,
}

/// `ZC_GROUP_LIST` 0x0AE5.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AE5)]
#[variable_length]
pub struct PartyListPacket {
    #[length(24)]
    pub party_name: String,
    #[repeating_remaining]
    pub members: Vec<PartyListEntry>,
}

/// `ZC_ITEM_PICKUP_PARTY` 0x0B67.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B67)]
pub struct PartyItemPickupPacket {
    pub account_id: AccountId,
    pub item_id: ItemId,
    pub identified: u8,
    pub damaged: u8,
    pub cards: [u32; 4],
    pub location: u16,
    pub item_type: u8,
    pub refine: u8,
    pub grade: u8,
}

/// `CZ_PARTY_BOOKING_REQ_REGISTER` 0x0802 (sender 0x5DB197): recruit for `level` on `map_id` with six wanted jobs.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0802)]
pub struct PartyBookingRegisterPacket {
    pub level: u16,
    pub map_id: u16,
    pub jobs: [u16; 6],
}

/// `ZC_PARTY_BOOKING_ACK_REGISTER` 0x0803 (handler 0x7CE2E0): 0 ok, 2 already registered (msg 1941), else msg 1826.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0803)]
pub struct PartyBookingRegisterResultPacket {
    pub result: u16,
}

/// `CZ_PARTY_BOOKING_REQ_SEARCH` 0x0804 (sender 0x5DA2DE).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0804)]
pub struct PartyBookingSearchPacket {
    pub level: u16,
    pub map_id: u16,
    pub job: u16,
    pub last_index: u32,
    pub result_count: u16,
}

/// One recruitment of the booking board (48 bytes: `PACKET_ZC_PARTY_BOOKING_ACK_SEARCH` entry).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct PartyBookingEntry {
    pub index: u32,
    #[length(24)]
    pub name: String,
    pub expire_time: u32,
    pub level: u16,
    pub map_id: u16,
    pub jobs: [u16; 6],
}

/// `ZC_PARTY_BOOKING_ACK_SEARCH` 0x0805 (handler 0x7CE3A0: (length - 5) / 48 entries).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0805)]
#[variable_length]
pub struct PartyBookingSearchResultPacket {
    pub more_results: u8,
    #[repeating_remaining]
    pub entries: Vec<PartyBookingEntry>,
}

/// `CZ_PARTY_BOOKING_REQ_DELETE` 0x0806 (sender 0x5DB478, the cancel button of UISeekPartyWnd).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0806)]
pub struct PartyBookingDeletePacket {}

/// `ZC_PARTY_BOOKING_ACK_DELETE` 0x0807 (handler 0x7CE240): 0 / 1 closed, 2 msg 1828, 3 msg 1829.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0807)]
pub struct PartyBookingDeleteResultPacket {
    pub result: u16,
}

/// `CZ_PARTY_BOOKING_REQ_UPDATE` 0x0808 (sender 0x5D6765): new wanted jobs.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0808)]
pub struct PartyBookingUpdatePacket {
    pub jobs: [u16; 6],
}

/// `ZC_PARTY_BOOKING_NOTIFY_INSERT` 0x0809 (handler 0x7CE4C0).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0809)]
pub struct PartyBookingInsertPacket {
    pub entry: PartyBookingEntry,
}

/// `ZC_PARTY_BOOKING_NOTIFY_UPDATE` 0x080A (handler 0x7CE510).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x080A)]
pub struct PartyBookingUpdateNotifyPacket {
    pub index: u32,
    pub jobs: [u16; 6],
}

/// `ZC_PARTY_BOOKING_NOTIFY_DELETE` 0x080B (handler 0x7CE480).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x080B)]
pub struct PartyBookingDeleteNotifyPacket {
    pub index: u32,
}

/// `CZ_PARTY_REQ_MASTER_TO_JOIN` 0x0AE6 (sender 0x78FBCB): ask a recruiting leader to join.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AE6)]
pub struct PartyJoinRequestPacket {
    pub character_id: CharacterId,
    pub account_id: AccountId,
}

/// `ZC_PARTY_REQ_MASTER_TO_JOIN` 0x0AE7 (inline at 0x7A49E0 -> UIRequestJoinPartyMgr 0xA320C0): someone wants to join.
/// rAthena calls the last two words x / y and fills them with the base level and the class; the exe keeps them as the
/// level and the job (entry +0x22 / +0x20 at 0xA32112, icon_jobs_%lu at 0xA336CE).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AE7)]
pub struct PartyJoinRequestedPacket {
    pub character_id: CharacterId,
    pub account_id: AccountId,
    #[length(24)]
    pub name: String,
    pub level: u16,
    pub job: u16,
}

/// `CZ_PARTY_REQ_ACK_MASTER_TO_JOIN` 0x0AF8 (sender 0x78FB95): the leader's answer.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AF8)]
pub struct PartyJoinAnswerPacket {
    pub character_id: CharacterId,
    pub account_id: AccountId,
    pub accept: u8,
}

/// `ZC_PARTY_JOIN_REQ_ACK_FROM_MASTER` 0x0AFA (handler 0x7CE590, switch on `refused`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AFA)]
pub struct PartyJoinResultPacket {
    #[length(24)]
    pub player_name: String,
    #[length(24)]
    pub party_name: String,
    pub account_id: AccountId,
    pub refused: u32,
}
#[cfg(test)]
mod tests {
    use ragnarok_bytes::FixedByteSize;

    use super::*;

    #[test]
    fn party_packet_sizes() {
        // rAthena PACKET_ZC_GROUP_LIST_SUB.
        assert_eq!(PartyListEntry::size_in_bytes(), 54);
        assert_eq!(PartyBookingEntry::size_in_bytes(), 48);
    }
}
