//! Achievement, title and ranking packets of the map server (w4-r24-achievements).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{AchievementsEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: AchievementListPacket| NetworkEvent::Achievements(AchievementsEvent::List(packet)))?;
    packet_handler.register(|packet: AchievementUpdatePacket| NetworkEvent::Achievements(AchievementsEvent::Update(packet)))?;
    packet_handler.register(|packet: AchievementRewardAckPacket| NetworkEvent::Achievements(AchievementsEvent::RewardAck(packet)))?;
    packet_handler.register(|packet: ChangeTitleAckPacket| NetworkEvent::Achievements(AchievementsEvent::TitleAck(packet)))?;
    packet_handler.register(|packet: RankingListPacket| NetworkEvent::Achievements(AchievementsEvent::Ranking(packet)))?;
    packet_handler.register(|packet: RankingPointUpdatePacket| NetworkEvent::Achievements(AchievementsEvent::RankingPoints(packet)))?;

    Ok(())
}
