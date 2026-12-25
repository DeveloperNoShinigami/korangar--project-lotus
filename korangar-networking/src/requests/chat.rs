//! Chat requests (R8, w2-r08-chat).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    BattleChatPacket, ClanChatPacket, GmBroadcastPacket, GmLocalBroadcastPacket, GuildChatPacket, IgnoreAllPacket, IgnorePlayerPacket,
    PartyChatPacket, RequestIgnoreListPacket, WhisperPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SendChannel, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    pub fn send_whisper(&mut self, name: String, message: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(WhisperPacket::new(name, message)),
        }
    }

    /// `ignore = true` blocks the whispers of `name` (0x00CF type 0), `false` allows them again (type 1).
    pub fn ignore_player(&mut self, name: String, ignore: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(IgnorePlayerPacket::new(name, if ignore { 0 } else { 1 })),
        }
    }

    pub fn ignore_all(&mut self, ignore: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(IgnoreAllPacket::new(if ignore { 0 } else { 1 })),
        }
    }

    pub fn request_ignore_list(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RequestIgnoreListPacket::default()),
        }
    }

    /// `line` is the full chat line ("Name : text" for the party/guild/clan/battle channels).
    pub fn send_channel_chat(&mut self, channel: SendChannel, line: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => match channel {
                SendChannel::Party => self.send_map_server_packet(PartyChatPacket::new(line)),
                SendChannel::Guild => self.send_map_server_packet(GuildChatPacket::new(line)),
                SendChannel::Clan => self.send_map_server_packet(ClanChatPacket::new(line)),
                SendChannel::Battle => self.send_map_server_packet(BattleChatPacket::new(line)),
                SendChannel::Broadcast => self.send_map_server_packet(GmBroadcastPacket::new(line)),
                SendChannel::LocalBroadcast => self.send_map_server_packet(GmLocalBroadcastPacket::new(line)),
            },
        }
    }
}
