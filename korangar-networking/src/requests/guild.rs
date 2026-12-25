//! Guild requests.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::*;

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    pub fn guild_check_master(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildCheckMasterPacket::new()),
        }
    }

    pub fn request_guild_info(&mut self, kind: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildRequestInfoPacket::new(kind)),
        }
    }

    pub fn request_guild_emblem_by_id(&mut self, guild_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildRequestEmblemPacket::new(guild_id)),
        }
    }

    /// `data` is the zlib-compressed BMP.
    pub fn change_guild_emblem(&mut self, data: Vec<u8>) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildChangeEmblemPacket::new(data)),
        }
    }

    pub fn change_guild_member_positions(&mut self, members: Vec<GuildMemberPositionEntry>) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildChangeMemberPositionPacket::new(members)),
        }
    }

    pub fn leave_guild(
        &mut self,
        guild_id: u32,
        account_id: AccountId,
        character_id: CharacterId,
        reason: String,
    ) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_map_server_packet(GuildLeavePacket::new(guild_id, account_id, character_id, reason))
            }
        }
    }

    pub fn expel_guild_member(
        &mut self,
        guild_id: u32,
        account_id: AccountId,
        character_id: CharacterId,
        reason: String,
    ) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_map_server_packet(GuildExpelPacket::new(guild_id, account_id, character_id, reason))
            }
        }
    }

    pub fn disband_guild(&mut self, key: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildDisbandPacket::new(key)),
        }
    }

    pub fn change_guild_positions(&mut self, positions: Vec<GuildPositionInfoEntry>) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildChangePositionInfoPacket::new(positions)),
        }
    }

    pub fn create_guild(&mut self, character_id: CharacterId, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildCreatePacket::new(character_id, name)),
        }
    }

    pub fn invite_to_guild(
        &mut self,
        account_id: AccountId,
        inviter_account_id: AccountId,
        inviter_character_id: CharacterId,
    ) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_map_server_packet(GuildInvitePacket::new(account_id, inviter_account_id, inviter_character_id))
            }
        }
    }

    pub fn invite_to_guild_by_name(&mut self, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildInviteByNamePacket::new(name)),
        }
    }

    pub fn answer_guild_invite(&mut self, guild_id: u32, accept: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildInviteAnswerPacket::new(guild_id, accept as u32)),
        }
    }

    pub fn change_guild_notice(&mut self, guild_id: u32, subject: String, notice: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildChangeNoticePacket::new(guild_id, subject, notice)),
        }
    }

    pub fn request_guild_alliance(
        &mut self,
        account_id: AccountId,
        inviter_account_id: AccountId,
        inviter_character_id: CharacterId,
    ) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_map_server_packet(GuildAllyPacket::new(account_id, inviter_account_id, inviter_character_id))
            }
        }
    }

    pub fn answer_guild_alliance(&mut self, inviter_account_id: AccountId, accept: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => {
                self.send_map_server_packet(GuildAllyAnswerPacket::new(inviter_account_id, accept as u32))
            }
        }
    }

    pub fn request_guild_hostility(&mut self, account_id: AccountId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildHostilePacket::new(account_id)),
        }
    }

    pub fn delete_guild_relation(&mut self, guild_id: u32, relation: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildDeleteRelationPacket::new(guild_id, relation)),
        }
    }

    pub fn move_to_guild_castle(&mut self, castle_id: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildCastleMovePacket::new(castle_id)),
        }
    }

    pub fn request_guild_castle_investment(&mut self, castle_id: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(GuildCastleInvestmentRequestPacket::new(castle_id)),
        }
    }
}
