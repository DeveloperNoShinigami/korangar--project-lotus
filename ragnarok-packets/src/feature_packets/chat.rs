//! Chat packets (R8, w2-r08-chat): whisper, ignore list, channel chat senders, message table, font and manner messages.
//! The older chat packets (0x008D, 0x008E, 0x009A, 0x00F3, 0x01C3, 0x02C1, 0x00BF, 0x00C0) stay in the crate root.

use crate::*;

/// `CZ_WHISPER` 0x0096: whisper to a character by name.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0096)]
#[variable_length]
pub struct WhisperPacket {
    #[length(24)]
    pub name: String,
    #[length_remaining_off_by_one]
    pub message: String,
}

/// `ZC_WHISPER` 0x09DE: a whisper arrived.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09DE)]
#[variable_length]
pub struct WhisperReceivedPacket {
    pub sender_id: u32,
    #[length(24)]
    pub sender: String,
    pub is_admin: u8,
    #[length_remaining]
    pub message: String,
}

/// `ZC_ACK_WHISPER` 0x09DF: result of an own whisper (0 sent, 1 offline, 2 ignored by the target, 3 target ignores all).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09DF)]
pub struct WhisperResultPacket {
    pub result: u8,
    pub character_id: u32,
}

/// `CZ_SETTING_WHISPER_PC` 0x00CF: block (0) or allow (1) whispers of one character.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00CF)]
pub struct IgnorePlayerPacket {
    #[length(24)]
    pub name: String,
    pub kind: u8,
}

/// `CZ_SETTING_WHISPER_STATE` 0x00D0: block (0) or allow (1) whispers of everybody.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D0)]
pub struct IgnoreAllPacket {
    pub kind: u8,
}

/// `ZC_SETTING_WHISPER_PC` 0x00D1: answer to 0x00CF.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D1)]
pub struct IgnorePlayerResultPacket {
    pub kind: u8,
    pub result: u8,
}

/// `ZC_SETTING_WHISPER_STATE` 0x00D2: answer to 0x00D0.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D2)]
pub struct IgnoreAllResultPacket {
    pub kind: u8,
    pub result: u8,
}

/// `CZ_REQ_WHISPER_LIST` 0x00D3: ask for the ignore list.
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D3)]
pub struct RequestIgnoreListPacket {}

#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct IgnoredName {
    #[length(24)]
    pub name: String,
}

/// `ZC_WHISPER_LIST` 0x00D4: the ignore list.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D4)]
#[variable_length]
pub struct IgnoreListPacket {
    #[repeating_remaining]
    pub names: Vec<IgnoredName>,
}

/// `CZ_BROADCAST` 0x0099: GM broadcast (`/b`).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0099)]
#[variable_length]
pub struct GmBroadcastPacket {
    #[length_remaining_off_by_one]
    pub message: String,
}

/// `CZ_LOCALBROADCAST` 0x019C: GM map broadcast (`/lb`).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x019C)]
#[variable_length]
pub struct GmLocalBroadcastPacket {
    #[length_remaining_off_by_one]
    pub message: String,
}

// Channel chat senders. The ids are owned by the party/guild/clan/battleground packages (receivers come with them);
// R8 sends them from the chat input, see plan.md 3.3 "senders now, receivers exercised in W3".

/// `CZ_REQUEST_CHAT_PARTY` 0x0108 ("Name : text").
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0108)]
#[variable_length]
pub struct PartyChatPacket {
    #[length_remaining_off_by_one]
    pub message: String,
}

/// `CZ_GUILD_CHAT` 0x017E ("Name : text").
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x017E)]
#[variable_length]
pub struct GuildChatPacket {
    #[length_remaining_off_by_one]
    pub message: String,
}

/// `CZ_CLAN_CHAT` 0x098D ("Name : text").
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x098D)]
#[variable_length]
pub struct ClanChatPacket {
    #[length_remaining_off_by_one]
    pub message: String,
}

/// `CZ_BATTLEFIELD_CHAT` 0x02DB ("Name : text").
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02DB)]
#[variable_length]
pub struct BattleChatPacket {
    #[length_remaining_off_by_one]
    pub message: String,
}

/// `ZC_ACK_GIVE_MANNER_POINT` 0x014A.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x014A)]
pub struct MannerMessagePacket {
    pub result: u32,
}

/// `ZC_NOTIFY_MANNER_POINT_GIVEN` 0x014B: who changed the manner points (0 positive / unmute, 1 negative / mute).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x014B)]
pub struct MannerPointGivenPacket {
    pub kind: u8,
    #[length(24)]
    pub name: String,
}

/// `ZC_NOTIFY_FONT` 0x02EF: chat font of an entity.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02EF)]
pub struct FontPacket {
    pub account_id: u32,
    pub font: u16,
}

/// `ZC_MSG_VALUE` 0x07E2: msgstringtable line with one number.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07E2)]
pub struct MessageValuePacket {
    pub message_id: u16,
    pub value: i32,
}

/// `ZC_MSG_SKILL` 0x07E6: msgstringtable line about a skill.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07E6)]
pub struct MessageSkillPacket {
    pub skill_id: u16,
    pub message_id: u32,
}

/// `ZC_MSG_COLOR` 0x09CD: msgstringtable line in a colour (0x00RRGGBB as rAthena's colour table).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09CD)]
pub struct MessageColorPacket {
    pub message_id: u16,
    pub color: u32,
}
