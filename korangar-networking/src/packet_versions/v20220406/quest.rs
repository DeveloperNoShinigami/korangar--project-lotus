//! Quest packets of the map server. The 8-byte hunt id forms 0x0AFF / 0x0B0C / 0x0AFE (handlers 0x7F95E0 /
//! 0x7B5BC0 / 0x7D90B0) are 0x09F8 / 0x09F9 / 0x09FA (0x7F9160 / 0x7B5EB0 / 0x7D9610) with a wider hunt id.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{HuntCounter, NetworkEvent, QuestData, QuestEvent, QuestObjective};

/// A 4-byte hunt id as 0x7F9160 / 0x7B5EB0 store it (`cdq`).
fn sign_extended(hunt: u32) -> u64 {
    hunt as i32 as i64 as u64
}

fn wide(low: u32, high: u32) -> u64 {
    u64::from(low) | (u64::from(high) << 32)
}

fn hunt_counters(objectives: impl IntoIterator<Item = (u32, u64, u16, u16)>) -> Vec<HuntCounter> {
    objectives
        .into_iter()
        .map(|(quest_id, key, total, count)| HuntCounter { quest_id, key, total, count })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn objective(hunt_id: u64, objective_type: u32, mob_id: u32, levels: (u16, u16), count: u16, total: u16, mob_name: String) -> QuestObjective {
    QuestObjective {
        hunt_id,
        objective_type,
        mob_id,
        minimum_level: levels.0 as i16,
        maximum_level: levels.1 as i16,
        count,
        total,
        mob_name,
    }
}

/// 0x7B5EB0 / 0x7B5BC0: objective_count is read as a byte at +0xF; at most 3 entries follow.
fn added(header: u16, quest_id: u32, active: u8, expire_time: u32, objective_count: u16, objectives: impl Iterator<Item = QuestObjective>) -> NetworkEvent {
    NetworkEvent::Quest(QuestEvent::Added {
        header,
        quest: QuestData {
            quest_id,
            active: active != 0,
            expire_time,
            objectives: objectives.take(usize::from(objective_count as u8).min(3)).collect(),
        },
    })
}

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: QuestListPacket| {
        let quests = packet
            .quests
            .into_iter()
            .map(|quest| QuestData {
                quest_id: quest.quest_id,
                active: quest.active != 0,
                expire_time: quest.expire_time,
                objectives: quest
                    .objective_details
                    .into_iter()
                    .map(|d| {
                        let levels = (d.minimum_level, d.maximum_level);
                        objective(sign_extended(d.hunt_identification), d.objective_type, d.mob_id, levels, d.kill_count, d.total_count, d.mob_name)
                    })
                    .collect(),
            })
            .collect();
        NetworkEvent::Quest(QuestEvent::List { quests, header: 0x09F8 })
    })?;
    packet_handler.register(|packet: QuestListPacket2| {
        let quests = packet
            .quests
            .into_iter()
            .map(|quest| QuestData {
                quest_id: quest.quest_id,
                active: quest.active != 0,
                expire_time: quest.expire_time,
                objectives: quest
                    .objective_details
                    .into_iter()
                    .map(|d| {
                        let hunt_id = wide(d.hunt_identification, d.hunt_identification2);
                        let levels = (d.minimum_level, d.maximum_level);
                        objective(hunt_id, d.objective_type, d.mob_id, levels, d.kill_count, d.total_count, d.mob_name)
                    })
                    .collect(),
            })
            .collect();
        NetworkEvent::Quest(QuestEvent::List { quests, header: 0x0AFF })
    })?;
    packet_handler.register(|packet: QuestNotificationPacket1| {
        let objectives = packet.objective_details.into_iter().map(|d| {
            let levels = (d.minimum_level, d.maximum_level);
            objective(sign_extended(d.hunt_identification), d.objective_type, d.mob_id, levels, d.mob_count, 0, d.mob_name)
        });
        added(0x09F9, packet.quest_id, packet.active, packet.expire_time, packet.objective_count, objectives)
    })?;
    packet_handler.register(|packet: QuestNotificationPacket2| {
        let objectives = packet.objective_details.into_iter().map(|d| {
            let hunt_id = wide(d.hunt_identification, d.hunt_identification2);
            objective(hunt_id, d.objective_type, d.mob_id, (d.minimum_level, d.maximum_level), d.mob_count, 0, d.mob_name)
        });
        added(0x0B0C, packet.quest_id, packet.active, packet.expire_time, packet.objective_count, objectives)
    })?;
    packet_handler.register(|packet: HuntingQuestUpdateObjectivePacket| {
        // 0x7D96CB: the 4-byte hunt id is zero-extended for the compare.
        let counters = packet
            .objective_details
            .into_iter()
            .map(|o| (o.quest_id, u64::from(o.mob_id), o.total_count, o.current_count));
        NetworkEvent::Quest(QuestEvent::Hunt {
            counters: hunt_counters(counters),
            chat: true,
            header: 0x09FA,
        })
    })?;
    packet_handler.register(|packet: HuntingQuestUpdateObjectivePacket2| {
        let counters = packet.objective_details.into_iter().map(|o| {
            let key = wide(o.hunt_identification, o.hunt_identification2);
            (o.quest_id, key, o.total_count, o.current_count)
        });
        NetworkEvent::Quest(QuestEvent::Hunt {
            counters: hunt_counters(counters),
            chat: true,
            header: 0x0AFE,
        })
    })?;
    packet_handler.register(|packet: HuntingQuestNotificationPacket| {
        // 0x7BF5E6: the second field is compared with the record's mob ids.
        let counters = packet
            .objective_details
            .into_iter()
            .map(|o| (o.quest_id, u64::from(o.mob_id), o.total_count, o.current_count));
        NetworkEvent::Quest(QuestEvent::Hunt {
            counters: hunt_counters(counters),
            chat: false,
            header: 0x08FE,
        })
    })?;
    packet_handler.register(|packet: QuestRemovedPacket| NetworkEvent::Quest(QuestEvent::Removed { quest_id: packet.quest_id }))?;
    packet_handler.register(|packet: QuestActiveStatePacket| {
        NetworkEvent::Quest(QuestEvent::Active {
            quest_id: packet.quest_id,
            active: packet.active != 0,
        })
    })?;
    // The exe has no handler for 0x02B2 (dispatcher default case 0x7AAB1F).
    packet_handler.register_noop::<QuestMissionListPacket>()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{sign_extended, wide};

    #[test]
    fn hunt_ids() {
        assert_eq!(sign_extended(7_001_000), 7_001_000);
        assert_eq!(sign_extended(0x8000_0000), 0xFFFF_FFFF_8000_0000);
        assert_eq!(wide(7_001_000, 1), 0x1_0000_0000 + 7_001_000);
    }
}
