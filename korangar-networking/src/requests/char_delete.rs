//! Timed character delete requests (w2-r26a-char-delete): 0x0827 reserve, 0x082B cancel, 0x0829 final delete.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{CancelDeleteCharacterPacket, CharacterId, ConfirmDeleteCharacterPacket, ReserveDeleteCharacterPacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0827 `CH_DELETE_CHAR3_RESERVED`.
    pub fn reserve_delete_character(&mut self, character_id: CharacterId) -> Result<(), NotConnectedError> {
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_character_server_packet(ReserveDeleteCharacterPacket::new(character_id)),
        }
    }

    /// 0x082B `CH_DELETE_CHAR3_CANCEL`.
    pub fn cancel_delete_character(&mut self, character_id: CharacterId) -> Result<(), NotConnectedError> {
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_character_server_packet(CancelDeleteCharacterPacket::new(character_id)),
        }
    }

    /// 0x0829 `CH_DELETE_CHAR3` with the first 6 bytes of `key` (zero padded, like `strncpy` in the exe).
    pub fn confirm_delete_character(&mut self, character_id: CharacterId, key: &str) -> Result<(), NotConnectedError> {
        let mut birth_date = [0u8; 6];
        key.bytes().take(6).enumerate().for_each(|(index, byte)| birth_date[index] = byte);
        match self.character_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_character_server_packet(ConfirmDeleteCharacterPacket::new(character_id, birth_date))
            }
        }
    }
}
