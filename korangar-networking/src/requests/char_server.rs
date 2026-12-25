//! Character server extras: requests (w4-r26-charserver).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    AccountId, CharacterId, CheckCharacterNamePacket, PincodeAnswerPacket, PincodeChangePacket, PincodeCreatePacket, PincodeRequestPacket,
    RenameCharacterPacket, SelectAccessibleMapPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x08FC `CH_REQ_CHANGE_CHARNAME`.
    pub fn rename_character(&mut self, character_id: CharacterId, name: String) -> Result<(), NotConnectedError> {
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_character_server_packet(RenameCharacterPacket::new(character_id, name)),
        }
    }

    /// 0x028D `CH_REQ_IS_VALID_CHARNAME` (the exe never sends it; kept for the dev tool).
    pub fn check_character_name(&mut self, account_id: AccountId, character_id: CharacterId, name: String) -> Result<(), NotConnectedError> {
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_character_server_packet(CheckCharacterNamePacket::new(account_id, character_id, name))
            }
        }
    }

    /// 0x0841 `CH_SELECT_ACCESSIBLE_MAPNAME`.
    pub fn select_accessible_map(&mut self, slot: u8, map_number: u8) -> Result<(), NotConnectedError> {
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_character_server_packet(SelectAccessibleMapPacket::new(slot, map_number)),
        }
    }

    /// 0x08C5 `CH_AVAILABLE_SECOND_PASSWD`.
    pub fn request_pincode_window(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_character_server_packet(PincodeRequestPacket::new(account_id)),
        }
    }

    /// 0x08B8 `CH_SECOND_PASSWD_ACK` (`pin`: the key positions as ASCII digits).
    pub fn answer_pincode(&mut self, account_id: AccountId, pin: [u8; 4]) -> Result<(), NotConnectedError> {
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_character_server_packet(PincodeAnswerPacket::new(account_id, pin)),
        }
    }

    /// 0x08BA `CH_MAKE_SECOND_PASSWD`.
    pub fn create_pincode(&mut self, account_id: AccountId, pin: [u8; 4]) -> Result<(), NotConnectedError> {
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_character_server_packet(PincodeCreatePacket::new(account_id, pin)),
        }
    }

    /// 0x08BE `CH_EDIT_SECOND_PASSWD`.
    pub fn change_pincode(&mut self, account_id: AccountId, old_pin: [u8; 4], new_pin: [u8; 4]) -> Result<(), NotConnectedError> {
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_character_server_packet(PincodeChangePacket::new(account_id, old_pin, new_pin)),
        }
    }
}
