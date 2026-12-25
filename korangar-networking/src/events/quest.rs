//! Events of the quest list (`NetworkEvent::Quest`).

/// One hunting objective as 0x09F8 / 0x09F9 / 0x0AFF / 0x0B0C carry it.
#[derive(Debug, Clone)]
pub struct QuestObjective {
    /// The 8-byte hunt id of the record: 0x09F8 / 0x09F9 sign-extend their 4-byte id (`cdq`, 0x7F9160 / 0x7B5EB0),
    /// 0x0AFF / 0x0B0C carry low and high words.
    pub hunt_id: u64,
    /// The condition flags of a 0x7CFF objective (0x91E050).
    pub objective_type: u32,
    pub mob_id: u32,
    pub minimum_level: i16,
    pub maximum_level: i16,
    /// Killed so far.
    pub count: u16,
    /// Needed (0x09F9 / 0x0B0C have none: 0 until 0x08FE / 0x09FA / 0x0AFE).
    pub total: u16,
    pub mob_name: String,
}

/// One quest of 0x09F8 / 0x09F9 / 0x0AFF / 0x0B0C.
#[derive(Debug, Clone)]
pub struct QuestData {
    pub quest_id: u32,
    pub active: bool,
    /// Unix time of the deadline (0 = none).
    pub expire_time: u32,
    pub objectives: Vec<QuestObjective>,
}

/// One counter of 0x08FE / 0x09FA / 0x0AFE.
#[derive(Debug, Clone)]
pub struct HuntCounter {
    pub quest_id: u32,
    /// The hunt id (0x09FA zero-extends its 4-byte id, 0x7D96CE) or, for 0x08FE, the mob id (0x7BF5F0 compares it
    /// with the record's mob ids).
    pub key: u64,
    pub total: u16,
    pub count: u16,
}

/// `header`: the packet that carried the event.
#[derive(Debug)]
pub enum QuestEvent {
    /// 0x09F8 / 0x0AFF: all quests at log in.
    List { quests: Vec<QuestData>, header: u16 },
    /// 0x09F9 / 0x0B0C: a quest was added.
    Added { quest: QuestData, header: u16 },
    /// 0x09FA / 0x0AFE (`chat`: the progress line MSI 1610, matched by hunt id) and 0x08FE (no chat, matched by mob
    /// id).
    Hunt { counters: Vec<HuntCounter>, chat: bool, header: u16 },
    /// 0x02B4.
    Removed { quest_id: u32 },
    /// 0x02B7.
    Active { quest_id: u32, active: bool },
}
