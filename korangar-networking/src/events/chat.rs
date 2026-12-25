//! Events of the chat feature (`NetworkEvent::Talk`, R8 w2-r08-chat).

use ragnarok_packets::EntityId;

/// Channels that are sent with their own packet (`NetworkingSystem::send_channel_chat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendChannel {
    Party,
    Guild,
    Clan,
    Battle,
    /// GM `/b` (0x0099).
    Broadcast,
    /// GM `/lb` (0x019C).
    LocalBroadcast,
}

#[derive(Debug)]
pub enum TalkEvent {
    /// 0x008D (public chat of another player) or 0x02C1 (coloured entity message, `npctalk` / `dispbottom`).
    EntityChat {
        entity_id: EntityId,
        text: String,
        color: Option<(u8, u8, u8)>,
        packet: u16,
    },
    /// 0x008E: own public chat echo or a server/GM command message.
    OwnChat { text: String },
    /// 0x009A / 0x01C3 broadcast.
    Broadcast {
        text: String,
        color: Option<(u8, u8, u8)>,
        packet: u16,
    },
    /// 0x09DE.
    WhisperReceived { sender_id: u32, sender: String, text: String, is_admin: bool },
    /// 0x09DF.
    WhisperResult { result: u8, character_id: u32 },
    /// 0x00D1.
    IgnorePlayerResult { kind: u8, result: u8 },
    /// 0x00D2.
    IgnoreAllResult { kind: u8, result: u8 },
    /// 0x00D4.
    IgnoreList { names: Vec<String> },
    /// 0x0291 / 0x07E2 / 0x07E6 / 0x09CD: a msgstringtable line.
    Message {
        message_id: u32,
        value: Option<i32>,
        skill_id: Option<u16>,
        color: Option<(u8, u8, u8)>,
        packet: u16,
    },
    /// 0x02EF.
    Font { account_id: u32, font: u16 },
    /// 0x014A.
    Manner { result: u32 },
    /// 0x014B.
    MannerGiven { kind: u8, name: String },
}
