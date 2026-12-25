//! Chat room requests (kro_c1.exe game mode messages 0x2B..0x30, 0x789F10).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    ChangeChatRoomPacket, ChatRoomKickPacket, ChatRoomRolePacket, CreateChatRoomPacket, JoinChatRoomPacket, LeaveChatRoomPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

/// The 8 password bytes of 0x00D5 / 0x00D9 / 0x00DE (zeros when there is none, cut at 8).
pub fn password_bytes(password: &str) -> [u8; 8] {
    let mut bytes = [0; 8];
    for (slot, byte) in bytes.iter_mut().zip(password.bytes()) {
        *slot = byte;
    }
    bytes
}

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x00D5 (mode msg 0x2B).
    pub fn create_chat_room(&mut self, title: &str, password: &str, limit: u16, kind: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CreateChatRoomPacket::new(
                limit,
                kind,
                password_bytes(password),
                title.as_bytes().to_vec(),
            )),
        }
    }

    /// 0x00DE (mode msg 0x2C).
    pub fn change_chat_room(&mut self, title: &str, password: &str, limit: u16, kind: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ChangeChatRoomPacket::new(
                limit,
                kind,
                password_bytes(password),
                title.as_bytes().to_vec(),
            )),
        }
    }

    /// 0x00D9 (mode msg 0x2D).
    pub fn join_chat_room(&mut self, room_id: u32, password: &str) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(JoinChatRoomPacket::new(room_id, password_bytes(password))),
        }
    }

    /// 0x00E0 (mode msg 0x2E).
    pub fn chat_room_role(&mut self, role: u32, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ChatRoomRolePacket::new(role, name)),
        }
    }

    /// 0x00E2 (mode msg 0x2F).
    pub fn chat_room_kick(&mut self, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ChatRoomKickPacket::new(name)),
        }
    }

    /// 0x00E3 (mode msg 0x30).
    pub fn leave_chat_room(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(LeaveChatRoomPacket::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn password_is_eight_bytes() {
        assert_eq!(super::password_bytes(""), [0; 8]);
        assert_eq!(super::password_bytes("abcd"), *b"abcd\0\0\0\0");
        assert_eq!(super::password_bytes("123456789"), *b"12345678");
    }
}
