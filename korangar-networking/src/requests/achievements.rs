//! Achievement, title and ranking requests.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{AchievementRewardRequestPacket, ChangeTitleRequestPacket, RankingRequestPacket};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0A25: take the reward of a completed achievement.
    pub fn achievement_request_reward(&mut self, achievement_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(AchievementRewardRequestPacket::new(achievement_id)),
        }
    }

    /// 0x0A2E: wear the title (0 takes it off).
    pub fn change_title(&mut self, title_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ChangeTitleRequestPacket::new(title_id)),
        }
    }

    /// 0x097C: ask for a top-10 ranking (0 blacksmith, 1 alchemist, 2 taekwon, 3 killer).
    pub fn request_ranking(&mut self, ranking_type: u16) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RankingRequestPacket::new(ranking_type)),
        }
    }
}
