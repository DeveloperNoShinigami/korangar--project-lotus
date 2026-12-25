//! Guild packets (w3-r11-guild). Layouts from rAthena `packets_struct.hpp` / `clif.cpp` at PACKETVER 20220406, checked
//! against the kro_c1.exe handlers. 0x0B7B (`GuildInfoPacket`) and 0x01EB (`FixEntityPositionPacket`, really
//! `ZC_NOTIFY_POSITION_TO_GUILDM`) live in the crate root; the guild chat sender 0x017E is `GuildChatPacket` in `chat.rs`.

use crate::*;

/// `CZ_REQ_GUILD_MENUINTERFACE` 0x014D: asks whether the player is the guild master (answer 0x014E).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x014D)]
pub struct GuildCheckMasterPacket {}

/// `CZ_REQ_GUILD_MENU` 0x014F: 0 info + alliances, 1 position names + members, 2 position names + rights, 3 skills,
/// 4 expel list.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x014F)]
pub struct GuildRequestInfoPacket {
    pub kind: u32,
}

/// `CZ_REQ_GUILD_EMBLEM_IMG1` 0x0151.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0151)]
pub struct GuildRequestEmblemPacket {
    pub guild_id: u32,
}

/// `CZ_REGISTER_GUILD_EMBLEM_IMG` 0x0153: zlib-compressed 24x24 BMP.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0153)]
#[variable_length]
pub struct GuildChangeEmblemPacket {
    #[repeating_remaining]
    pub data: Vec<u8>,
}

/// One entry of 0x0155 / 0x0156.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GuildMemberPositionEntry {
    pub account_id: AccountId,
    pub character_id: CharacterId,
    pub position_id: u32,
}

/// `CZ_REQ_CHANGE_MEMBERPOS` 0x0155.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0155)]
#[variable_length]
pub struct GuildChangeMemberPositionPacket {
    #[repeating_remaining]
    pub members: Vec<GuildMemberPositionEntry>,
}

/// `CZ_REQ_LEAVE_GUILD` 0x0159.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0159)]
pub struct GuildLeavePacket {
    pub guild_id: u32,
    pub account_id: AccountId,
    pub character_id: CharacterId,
    #[length(40)]
    pub reason: String,
}

/// `CZ_REQ_BAN_GUILD` 0x015B.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x015B)]
pub struct GuildExpelPacket {
    pub guild_id: u32,
    pub account_id: AccountId,
    pub character_id: CharacterId,
    #[length(40)]
    pub reason: String,
}

/// `CZ_REQ_DISORGANIZE_GUILD` 0x015D (the key is the guild name).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x015D)]
pub struct GuildDisbandPacket {
    #[length(40)]
    pub key: String,
}

/// One guild position with its rights (0x0161 / 0x0174; `mode` bit 0 invite, bit 4 expel, bit 8 storage).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GuildPositionInfoEntry {
    pub position_id: u32,
    pub mode: u32,
    pub ranking: u32,
    pub pay_rate: u32,
    #[length(24)]
    pub name: String,
}

/// `CZ_REG_CHANGE_GUILD_POSITIONINFO` 0x0161.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0161)]
#[variable_length]
pub struct GuildChangePositionInfoPacket {
    #[repeating_remaining]
    pub positions: Vec<GuildPositionInfoEntry>,
}

/// `CZ_REQ_MAKE_GUILD` 0x0165.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0165)]
pub struct GuildCreatePacket {
    pub character_id: CharacterId,
    #[length(24)]
    pub name: String,
}

/// `CZ_REQ_JOIN_GUILD` 0x0168 (invite the player with that account id).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0168)]
pub struct GuildInvitePacket {
    pub account_id: AccountId,
    pub inviter_account_id: AccountId,
    pub inviter_character_id: CharacterId,
}

/// `CZ_REQ_JOIN_GUILD2` 0x0916 (invite by name).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0916)]
pub struct GuildInviteByNamePacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_JOIN_GUILD` 0x016B (answer 1 accept, 0 reject).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x016B)]
pub struct GuildInviteAnswerPacket {
    pub guild_id: u32,
    pub answer: u32,
}

/// `CZ_GUILD_NOTICE` 0x016E.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x016E)]
pub struct GuildChangeNoticePacket {
    pub guild_id: u32,
    #[length(60)]
    pub subject: String,
    #[length(120)]
    pub notice: String,
}

/// `CZ_REQ_ALLY_GUILD` 0x0170.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0170)]
pub struct GuildAllyPacket {
    pub account_id: AccountId,
    pub inviter_account_id: AccountId,
    pub inviter_character_id: CharacterId,
}

/// `CZ_ALLY_GUILD` 0x0172 (answer 1 accept, 0 reject).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0172)]
pub struct GuildAllyAnswerPacket {
    pub inviter_account_id: AccountId,
    pub answer: u32,
}

/// `CZ_REQ_HOSTILE_GUILD` 0x0180.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0180)]
pub struct GuildHostilePacket {
    pub account_id: AccountId,
}

/// `CZ_REQ_DELETE_RELATED_GUILD` 0x0183 (relation 0 ally, 1 antagonist).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0183)]
pub struct GuildDeleteRelationPacket {
    pub guild_id: u32,
    pub relation: u32,
}

/// `CZ_REQ_MOVE_GUILD_AGIT` 0x0B28.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B28)]
pub struct GuildCastleMovePacket {
    pub castle_id: u8,
}

/// `CZ_REQ_AGIT_INVESTMENT` 0x0B2C.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B2C)]
pub struct GuildCastleInvestmentRequestPacket {
    pub castle_id: u8,
}

/// `CZ_REQ_GUILD_EMBLEM_IMG3` 0x0B46.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B46)]
pub struct GuildRequestEmblemVersionPacket {
    pub guild_id: u32,
    pub emblem_id: u32,
}

/// One related guild of 0x014C (relation 0 ally, 1 antagonist).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GuildRelationEntry {
    pub relation: u32,
    pub guild_id: u32,
    #[length(24)]
    pub name: String,
}

/// `ZC_MYGUILD_BASIC_INFO` 0x014C.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x014C)]
#[variable_length]
pub struct GuildRelationsPacket {
    #[repeating_remaining]
    pub relations: Vec<GuildRelationEntry>,
}

/// `ZC_ACK_GUILD_MENUINTERFACE` 0x014E (0x57 member, 0xD7 master).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x014E)]
pub struct GuildMenuInterfacePacket {
    pub flags: u32,
}

/// `ZC_GUILD_EMBLEM_IMG` 0x0152: zlib-compressed BMP.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0152)]
#[variable_length]
pub struct GuildEmblemPacket {
    pub guild_id: u32,
    pub emblem_id: u32,
    #[repeating_remaining]
    pub data: Vec<u8>,
}

/// `ZC_ACK_REQ_CHANGE_MEMBERS` 0x0156.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0156)]
#[variable_length]
pub struct GuildMemberPositionChangedPacket {
    #[repeating_remaining]
    pub members: Vec<GuildMemberPositionEntry>,
}

/// `ZC_ACK_DISORGANIZE_GUILD_RESULT` 0x015E.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x015E)]
pub struct GuildDisbandResultPacket {
    pub reason: u32,
}

/// One guild skill of 0x0162.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GuildSkillEntry {
    pub skill_id: u16,
    pub kind: u32,
    pub level: u16,
    pub sp: u16,
    pub range: u16,
    #[length(24)]
    pub name: String,
    pub upgradable: u8,
}

/// `ZC_GUILD_SKILLINFO` 0x0162.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0162)]
#[variable_length]
pub struct GuildSkillsPacket {
    pub skill_point: u16,
    #[repeating_remaining]
    pub skills: Vec<GuildSkillEntry>,
}

/// One position name of 0x0166.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GuildPositionNameEntry {
    pub position_id: u32,
    #[length(24)]
    pub name: String,
}

/// `ZC_POSITION_ID_NAME_INFO` 0x0166.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0166)]
#[variable_length]
pub struct GuildPositionNamesPacket {
    #[repeating_remaining]
    pub positions: Vec<GuildPositionNameEntry>,
}

/// `ZC_RESULT_MAKE_GUILD` 0x0167.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0167)]
pub struct GuildCreateResultPacket {
    pub result: u8,
}

/// `ZC_ACK_REQ_JOIN_GUILD` 0x0169.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0169)]
pub struct GuildInviteResultPacket {
    pub result: u8,
}

/// `ZC_REQ_JOIN_GUILD` 0x016A.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x016A)]
pub struct GuildInvitedPacket {
    pub guild_id: u32,
    #[length(24)]
    pub guild_name: String,
}

/// `ZC_UPDATE_CHARSTAT` 0x016D (status 1 online, 0 offline).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x016D)]
pub struct GuildMemberStatusPacket {
    pub account_id: AccountId,
    pub character_id: CharacterId,
    pub status: u32,
}

/// `ZC_UPDATE_CHARSTAT2` 0x01F2: 0x016D with the member's look (rAthena sends this one from PACKETVER 20040705). The exe
/// registers it with length 20 (0x47AFB0) and prints the same MSI 485 / 486 line.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01F2)]
pub struct GuildMemberStatus2Packet {
    pub account_id: AccountId,
    pub character_id: CharacterId,
    pub status: u32,
    pub sex: u16,
    pub hair_style: u16,
    pub hair_color: u16,
}

/// `ZC_GUILD_NOTICE` 0x016F.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x016F)]
pub struct GuildNoticePacket {
    #[length(60)]
    pub subject: String,
    #[length(120)]
    pub notice: String,
}

/// `ZC_REQ_ALLY_GUILD` 0x0171.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0171)]
pub struct GuildAllyRequestPacket {
    pub inviter_account_id: AccountId,
    #[length(24)]
    pub guild_name: String,
}

/// `ZC_ACK_REQ_ALLY_GUILD` 0x0173.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0173)]
pub struct GuildAllyResultPacket {
    pub result: u8,
}

/// `ZC_ACK_CHANGE_GUILD_POSITIONINFO` 0x0174.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0174)]
#[variable_length]
pub struct GuildPositionInfoChangedPacket {
    #[repeating_remaining]
    pub positions: Vec<GuildPositionInfoEntry>,
}

/// One row of `ZC_POSITION_INFO` 0x0160 (rAthena: id, rights, ranking = id, pay rate).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GuildPositionListEntry {
    pub position_id: u32,
    pub mode: u32,
    pub ranking: u32,
    pub pay_rate: u32,
}

/// `ZC_POSITION_INFO` 0x0160: the whole position rights list (answer to `CZ_REQ_GUILD_MENU` 2).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0160)]
#[variable_length]
pub struct GuildPositionListPacket {
    #[repeating_remaining]
    pub positions: Vec<GuildPositionListEntry>,
}

/// `ZC_NOTIFY_MAPPROPERTY2` 0x01D6: the map type (8 agit and 0x12 turn the overhead guild emblems on in the exe).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01D6)]
pub struct MapPropertyTypePacket {
    pub map_type: u16,
}

/// `ZC_GUILD_CHAT` 0x017F ("Name : text").
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x017F)]
#[variable_length]
pub struct GuildChatMessagePacket {
    #[length_remaining]
    pub message: String,
}

/// `ZC_ACK_REQ_HOSTILE_GUILD` 0x0181.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0181)]
pub struct GuildHostileResultPacket {
    pub result: u8,
}

/// `ZC_DELETE_RELATED_GUILD` 0x0184.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0184)]
pub struct GuildRelationDeletedPacket {
    pub guild_id: u32,
    pub relation: u32,
}

/// `ZC_ADD_RELATED_GUILD` 0x0185.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0185)]
pub struct GuildRelationAddedPacket {
    pub relation: u32,
    pub guild_id: u32,
    #[length(24)]
    pub name: String,
}

/// `ZC_UPDATE_GDID` 0x02F7: the guild the player belongs to.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02F7)]
pub struct GuildBelongInfoPacket {
    pub guild_id: u32,
    pub emblem_version: u32,
    pub mode: u32,
    pub is_master: u8,
    pub inter_sid: u32,
    #[length(24)]
    pub guild_name: String,
    pub master_character_id: u32,
}

/// `ZC_ACK_LEAVE_GUILD2` 0x0A83 (kro_c1.exe 0x7DB5D0: character id at +2, reason at +6).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A83)]
pub struct GuildMemberLeftPacket {
    pub character_id: CharacterId,
    #[length(40)]
    pub reason: String,
}

/// `ZC_ACK_BAN_GUILD3` 0x0A82 (kro_c1.exe 0x7DA4C0: reason at +2, character id at +0x2A).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A82)]
pub struct GuildMemberExpelledPacket {
    #[length(40)]
    pub reason: String,
    pub character_id: CharacterId,
}

/// `ZC_GUILD_POSITION` 0x0AFD: position title of a player (shown under the name).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AFD)]
#[variable_length]
pub struct GuildPositionTextPacket {
    pub account_id: AccountId,
    #[length_remaining]
    pub position: String,
}

/// `ZC_GUILD_AGIT_INFO` 0x0B27: the castles owned.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B27)]
#[variable_length]
pub struct GuildCastlesPacket {
    #[repeating_remaining]
    pub castles: Vec<u8>,
}

/// `ZC_REQ_ACK_AGIT_INVESTMENT` 0x0B2D.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B2D)]
pub struct GuildCastleInvestmentPacket {
    pub castle_id: u8,
    pub economy: u32,
    pub defense: u32,
}

/// `ZC_REQ_ACK_MOVE_GUILD_AGIT` 0x0B2E.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B2E)]
pub struct GuildCastleMoveResultPacket {
    pub result: u16,
}

/// `ZC_CHANGE_GUILD` 0x0B47: a player's guild / emblem version changed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B47)]
pub struct GuildEmblemChangedPacket {
    pub guild_id: u32,
    pub emblem_id: u32,
    pub account_id: AccountId,
}

/// One entry of `ZC_BAN_LIST` 0x0B7C.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GuildExpelEntry {
    pub character_id: CharacterId,
    #[length(40)]
    pub reason: String,
    #[length(24)]
    pub name: String,
}

/// `ZC_BAN_LIST` 0x0B7C: the expel list.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B7C)]
#[variable_length]
pub struct GuildExpelListPacket {
    #[repeating_remaining]
    pub entries: Vec<GuildExpelEntry>,
}

/// One member of `ZC_MEMBERMGR_INFO` 0x0B7D.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct GuildMemberEntry {
    pub account_id: AccountId,
    pub character_id: CharacterId,
    pub head: u16,
    pub head_palette: u16,
    pub sex: u16,
    pub job: u16,
    pub level: u16,
    pub contribution: u32,
    pub online: u32,
    pub position_id: u32,
    pub last_login: u32,
    #[length(24)]
    pub name: String,
}

/// `ZC_MEMBERMGR_INFO` 0x0B7D.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B7D)]
#[variable_length]
pub struct GuildMembersPacket {
    #[repeating_remaining]
    pub members: Vec<GuildMemberEntry>,
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::FixedByteSize;

    use super::*;

    #[test]
    fn guild_entry_sizes() {
        // rAthena GUILD_MEMBER_INFO (20200902+), GUILD_SKILLDATA, RELATED_GUILD_INFO, PACKET_ZC_BAN_LIST_sub.
        assert_eq!(GuildMemberEntry::size_in_bytes(), 58);
        assert_eq!(GuildSkillEntry::size_in_bytes(), 37);
        assert_eq!(GuildRelationEntry::size_in_bytes(), 32);
        assert_eq!(GuildExpelEntry::size_in_bytes(), 68);
        assert_eq!(GuildPositionInfoEntry::size_in_bytes(), 40);
        assert_eq!(GuildPositionListEntry::size_in_bytes(), 16);
    }
}
