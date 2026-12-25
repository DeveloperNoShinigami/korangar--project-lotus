//! Party requests.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    AccountId, ChangePartyLeaderPacket, ChangePartyOptionsPacket, CreatePartyPacket, ExpelPartyMemberPacket, LeavePartyPacket,
    CharacterId, PartyBookingDeletePacket, PartyBookingRegisterPacket, PartyBookingSearchPacket, PartyBookingUpdatePacket, PartyConfigPacket,
    PartyId, PartyInviteAnswerPacket, PartyInviteByNamePacket, PartyJoinAnswerPacket, PartyJoinRequestPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    pub fn create_party(&mut self, name: String, item_pickup: u8, item_share: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CreatePartyPacket::new(name, item_pickup, item_share)),
        }
    }

    pub fn invite_to_party(&mut self, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PartyInviteByNamePacket::new(name)),
        }
    }

    pub fn answer_party_invite(&mut self, party_id: PartyId, accept: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PartyInviteAnswerPacket::new(party_id, accept as u8)),
        }
    }

    pub fn set_party_invite_refusal(&mut self, refuse: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PartyConfigPacket::new(refuse as u8)),
        }
    }

    pub fn leave_party(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(LeavePartyPacket::new()),
        }
    }

    pub fn expel_party_member(&mut self, account_id: AccountId, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ExpelPartyMemberPacket::new(account_id, name)),
        }
    }

    pub fn change_party_options(&mut self, experience: u32, item_pickup: u8, item_share: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_map_server_packet(ChangePartyOptionsPacket::new(experience, item_pickup, item_share))
            }
        }
    }

    pub fn change_party_leader(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ChangePartyLeaderPacket::new(account_id)),
        }
    }

    pub fn register_party_booking(&mut self, level: u16, map_id: u16, jobs: [u16; 6]) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PartyBookingRegisterPacket::new(level, map_id, jobs)),
        }
    }

    pub fn search_party_booking(&mut self, level: u16, map_id: u16, job: u16, last_index: u32, result_count: u16) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_map_server_packet(PartyBookingSearchPacket::new(level, map_id, job, last_index, result_count))
            }
        }
    }

    pub fn delete_party_booking(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PartyBookingDeletePacket::new()),
        }
    }

    pub fn update_party_booking(&mut self, jobs: [u16; 6]) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PartyBookingUpdatePacket::new(jobs)),
        }
    }

    pub fn request_party_join(&mut self, character_id: CharacterId, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PartyJoinRequestPacket::new(character_id, account_id)),
        }
    }

    pub fn answer_party_join(&mut self, character_id: CharacterId, account_id: AccountId, accept: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_map_server_packet(PartyJoinAnswerPacket::new(character_id, account_id, accept as u8))
            }
        }
    }
}