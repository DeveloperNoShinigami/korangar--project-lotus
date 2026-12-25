//! Quest packets (w3-r17-quest). The list / add / hunt / remove packets (0x09F8 0x09F9 0x09FA 0x08FE 0x02B4) are the
//! existing structs of `lib.rs`; their 8-byte hunt id forms (0x0AFF 0x0B0C 0x0AFE) are here.

use crate::*;

/// CZ_ACTIVE_QUEST: the eye button of a quest row (UIRenewQuestWnd SendMsg 0xAC893C) and "Delete" of the tracker
/// menu (0xA696F0): `active` 1 shows the quest, 0 hides it.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02B6)]
pub struct QuestActivatePacket {
    pub quest_id: u32,
    pub active: u8,
}

/// ZC_ACTIVE_QUEST: the answer to 0x02B6 (0x7A5A31).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02B7)]
pub struct QuestActiveStatePacket {
    pub quest_id: u32,
    pub active: u8,
}

/// One objective of 0x0B0C: 0x09F9's objective with an 8-byte hunt id (0x7B5BC0, stride 46).
#[derive(Debug, Clone, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct ObjectiveDetails2 {
    pub hunt_identification: u32,
    pub hunt_identification2: u32,
    pub objective_type: u32,
    pub mob_id: u32,
    pub minimum_level: u16,
    pub maximum_level: u16,
    pub mob_count: u16,
    #[length(24)]
    pub mob_name: String,
}

/// ZC_ADD_QUEST (0x0B0C, 155 bytes): 0x09F9 with 8-byte hunt ids, handled by 0x7B5BC0 (dispatch case 0x7A5A8D).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B0C)]
pub struct QuestNotificationPacket2 {
    pub quest_id: u32,
    pub active: u8,
    pub start_time: u32,
    pub expire_time: u32,
    pub objective_count: u16,
    pub objective_details: [ObjectiveDetails2; 3],
}

/// One objective of 0x0AFF: 0x09F8's objective with an 8-byte hunt id (0x7F95E0, stride 48).
#[derive(Debug, Clone, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct QuestDetails2 {
    pub hunt_identification: u32,
    pub hunt_identification2: u32,
    pub objective_type: u32,
    pub mob_id: u32,
    pub minimum_level: u16,
    pub maximum_level: u16,
    pub kill_count: u16,
    pub total_count: u16,
    #[length(24)]
    pub mob_name: String,
}

#[derive(Debug, Clone, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct Quest2 {
    pub quest_id: u32,
    pub active: u8,
    pub remaining_time: u32,
    pub expire_time: u32,
    #[new_derive]
    pub objective_count: u16,
    #[repeating(objective_count)]
    pub objective_details: Vec<QuestDetails2>,
}

/// ZC_ALL_QUEST_LIST (0x0AFF): 0x09F8 with 8-byte hunt ids, handled by 0x7F95E0 (dispatch case 0x7A5A9E).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AFF)]
#[variable_length]
pub struct QuestListPacket2 {
    #[new_derive]
    pub quest_count: u32,
    #[repeating(quest_count)]
    pub quests: Vec<Quest2>,
}

/// One counter of 0x0AFE (16 bytes from +6): quest, 8-byte hunt id, total, count.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct HuntingObjective2 {
    pub quest_id: u32,
    pub hunt_identification: u32,
    pub hunt_identification2: u32,
    pub total_count: u16,
    pub current_count: u16,
}

/// ZC_UPDATE_MISSION_HUNT (0x0AFE): 0x09FA with 8-byte hunt ids, handled by 0x7D90B0 (dispatch case 0x7A5A7C,
/// entries (len - 6) >> 4).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AFE)]
#[variable_length]
pub struct HuntingQuestUpdateObjectivePacket2 {
    pub objective_count: u16,
    #[repeating_remaining]
    pub objective_details: Vec<HuntingObjective2>,
}

/// ZC_ALL_QUEST_MISSION: the exe has no handler for it (dispatcher default case 0x7AAB1F), so it is only parsed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02B2)]
#[variable_length]
pub struct QuestMissionListPacket {
    #[repeating_remaining]
    pub data: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::{ByteReader, FixedByteSize};

    use super::*;

    fn objective(bytes: &mut Vec<u8>, hunt: [u32; 2], kind: u32, mob: u32, levels: [u16; 2], counts: &[u16], name: &str) {
        for value in [hunt[0], hunt[1], kind, mob] {
            bytes.extend(value.to_le_bytes());
        }
        for value in levels.iter().chain(counts) {
            bytes.extend(value.to_le_bytes());
        }
        let mut field = [0u8; 24];
        field[..name.len()].copy_from_slice(name.as_bytes());
        bytes.extend(field);
    }

    #[test]
    fn hunt_id_quest_packets() {
        // 0x0B0C: 17 bytes of header fields + 3 x 46 (0x7B5BC0 strides 0x2E) = 155 with the header.
        let mut bytes = vec![0x0C, 0x0B];
        bytes.extend(7001u32.to_le_bytes());
        bytes.push(1);
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(1_800_000_000u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        objective(&mut bytes, [7_001_000, 5], 0x20010, 0x7CFF, [10, 0xFFFF], &[2], "Water Small");
        for _ in 0..2 {
            objective(&mut bytes, [0, 0], 0, 0, [0, 0], &[0], "");
        }
        assert_eq!(bytes.len(), 155);
        let packet = QuestNotificationPacket2::packet_from_bytes(&mut ByteReader::without_metadata(&bytes)).unwrap();
        let first = &packet.objective_details[0];
        assert_eq!((packet.quest_id, packet.active, packet.expire_time), (7001, 1, 1_800_000_000));
        assert_eq!((first.hunt_identification, first.hunt_identification2, first.objective_type), (7_001_000, 5, 0x20010));
        assert_eq!((first.mob_id, first.minimum_level as i16, first.maximum_level as i16, first.mob_count), (0x7CFF, 10, -1, 2));
        assert_eq!(first.mob_name, "Water Small");

        // 0x0AFF: one quest with one objective (stride 0x30 = 48).
        let mut bytes = vec![0xFF, 0x0A, 0, 0];
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(7001u32.to_le_bytes());
        bytes.push(0);
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        objective(&mut bytes, [7_001_000, 1], 0, 1002, [0, 0], &[3, 10], "Poring");
        let length = bytes.len() as u16;
        bytes[2..4].copy_from_slice(&length.to_le_bytes());
        assert_eq!(length, 8 + 15 + 48);
        let packet = QuestListPacket2::packet_from_bytes(&mut ByteReader::without_metadata(&bytes)).unwrap();
        let details = &packet.quests[0].objective_details[0];
        assert_eq!((details.hunt_identification, details.hunt_identification2, details.mob_id), (7_001_000, 1, 1002));
        assert_eq!((details.kill_count, details.total_count, details.mob_name.as_str()), (3, 10, "Poring"));

        // 0x0AFE: (len - 6) >> 4 entries from +6.
        assert_eq!(HuntingObjective2::size_in_bytes(), 16);
        let mut bytes = vec![0xFE, 0x0A, 22, 0, 1, 0];
        for value in [7001u32, 7_001_000, 1] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(10u16.to_le_bytes());
        bytes.extend(4u16.to_le_bytes());
        let packet = HuntingQuestUpdateObjectivePacket2::packet_from_bytes(&mut ByteReader::without_metadata(&bytes)).unwrap();
        let counter = &packet.objective_details[0];
        assert_eq!((counter.quest_id, counter.hunt_identification, counter.hunt_identification2), (7001, 7_001_000, 1));
        assert_eq!((counter.total_count, counter.current_count), (10, 4));
    }
}
