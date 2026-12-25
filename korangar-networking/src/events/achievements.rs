//! Events of the achievement, title and ranking packets (`NetworkEvent::Achievements`).

use ragnarok_packets::{
    AchievementListPacket, AchievementRewardAckPacket, AchievementUpdatePacket, ChangeTitleAckPacket, RankingListPacket, RankingPointUpdatePacket,
};

#[derive(Debug)]
pub enum AchievementsEvent {
    /// 0x0A23: every achievement of the character (kro_c1.exe 0x7F90B0).
    List(AchievementListPacket),
    /// 0x0A24: one achievement changed (0x7F56F0).
    Update(AchievementUpdatePacket),
    /// 0x0A26: the answer to the reward button (0x7F5AD0).
    RewardAck(AchievementRewardAckPacket),
    /// 0x0A2F: the answer to a title change (0x7F68F0).
    TitleAck(ChangeTitleAckPacket),
    /// 0x0A30: the title id of a player (the player details packet, 0x7F0050).
    PlayerTitle { account_id: u32, title_id: u32 },
    /// 0x0AF6: a top-10 ranking (0x7B4560).
    Ranking(RankingListPacket),
    /// 0x097E: rank points received (0x7AF7F0).
    RankingPoints(RankingPointUpdatePacket),
}
