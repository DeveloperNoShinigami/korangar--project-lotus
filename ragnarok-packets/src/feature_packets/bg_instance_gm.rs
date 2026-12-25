//! Battleground, memorial dungeon (instance), PvP / map-type, family and GM packets (w4-r27-bg-instance-gm). Layouts are
//! those of rathena_2026 `clif.cpp` / `packets_struct.hpp` (PACKETVER 20220406) and the lengths of the exe table
//! (`exe-facts/packet-lengths.tsv`, kro_c1.exe 0x47A844 ...). The exe handler addresses of each packet are listed in
//! `work/phase2/w4/handoff-w4-r27-bg-instance-gm.md`; where it says "unproven" the address was not traced.
//!
//! 0x00CC, 0x0149, 0x01F9, 0x07F5 (`player_menu.rs`), 0x02DB (`chat.rs`), 0x01D6 (`guild.rs`) and 0x099B (`lib.rs`) already
//! exist and are not repeated here.

use crate::*;

// ---------------------------------------------------------------------------------------------------------------------
// Server to client
// ---------------------------------------------------------------------------------------------------------------------

/// `ZC_USER_COUNT` 0x00C2: answer of `/who` (`clif_user_count`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00C2)]
pub struct UserCountPacket {
    pub count: u32,
}

/// `clif_GM_kickack` 0x00CD: answer of `/kill` (the byte is 0 when the target is unknown, the rAthena comment says it is not an
/// account id).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00CD)]
pub struct GmKickAckPacket {
    pub result: u8,
}

/// `ZC_NOTIFY_MAPINFO` 0x0189 (`clif_skill_teleportmessage`): 0 = cannot teleport here, 1 = the save point cannot be memorized.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0189)]
pub struct MapInfoNoticePacket {
    pub info_type: u16,
}

/// `clif_pvpset` 0x019A: PvP rank and number of players of an actor.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x019A)]
pub struct PvpSetPacket {
    pub entity_id: EntityId,
    /// `u32::MAX` is shown as "--" (hidden actor).
    pub rank: u32,
    pub count: u32,
}

/// `clif_account_name` 0x01E0: answer of the GM account name request 0x01DF.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01E0)]
pub struct AccountNamePacket {
    pub account_id: u32,
    #[length(24)]
    pub name: String,
}

/// `clif_marriage_proposal` 0x01E2 (no longer sent by official servers).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01E2)]
pub struct MarriageProposalPacket {
    pub account_id: u32,
    pub character_id: u32,
    #[length(24)]
    pub name: String,
}

/// `clif_marriage_process` 0x01E4: header only.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01E4)]
pub struct MarriageProcessPacket {}

/// `ZC_COUPLENAME` 0x01E6: name of the partner.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01E6)]
pub struct CoupleNamePacket {
    #[length(24)]
    pub name: String,
}

/// `ZC_CONGRATULATION` 0x01EA: marriage congratulation (character id).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01EA)]
pub struct CongratulationPacket {
    pub character_id: u32,
}

/// `clif_Adopt_request` 0x01F6: adoption confirmation.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01F6)]
pub struct AdoptRequestPacket {
    pub account_id: u32,
    pub character_id: u32,
    #[length(24)]
    pub name: String,
}

/// `ZC_DIVORCE` 0x0205: notice of divorce with the former partner's name.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0205)]
pub struct DivorcePacket {
    #[length(24)]
    pub name: String,
}

/// `clif_PVPInfo` 0x0210: answer of `/pvpinfo`.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0210)]
pub struct PvpInfoPacket {
    pub character_id: u32,
    pub account_id: u32,
    pub won: u32,
    pub lost: u32,
    pub points: u32,
}

/// `clif_check` 0x0214: answer of the GM `/check`: six (value, cost of the next point) byte pairs and 14 word values.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0214)]
pub struct CheckResultPacket {
    pub str_value: u8,
    pub str_cost: u8,
    pub agi_value: u8,
    pub agi_cost: u8,
    pub vit_value: u8,
    pub vit_cost: u8,
    pub int_value: u8,
    pub int_cost: u8,
    pub dex_value: u8,
    pub dex_cost: u8,
    pub luk_value: u8,
    pub luk_cost: u8,
    pub attack: u16,
    pub attack2: u16,
    pub magic_attack_max: u16,
    pub magic_attack_min: u16,
    pub defense: u16,
    pub defense2: u16,
    pub magic_defense: u16,
    pub magic_defense2: u16,
    pub hit: u16,
    pub flee: u16,
    pub flee2: u16,
    pub critical: u16,
    pub attack_speed: u16,
    pub plus_attack_speed: u16,
}

/// `clif_Adopt_reply` 0x0216: adoption refusal message (`ADOPT_REPLY_*`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0216)]
pub struct AdoptReplyPacket {
    pub reply: u32,
}

/// `clif_feel_req` 0x0253: opens the Star Gladiator "feel" place saving (skill level - 1).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0253)]
pub struct FeelRequestPacket {
    pub level: u8,
}

/// `clif_instance_create` 0x02CB: the memorial dungeon `name` was created, `waiting` is the position in the queue.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02CB)]
pub struct InstanceCreatePacket {
    #[length(61)]
    pub name: String,
    pub waiting: u16,
}

/// `clif_instance_changewait` 0x02CC: new queue position of the instance.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02CC)]
pub struct InstanceChangeWaitPacket {
    pub waiting: u16,
}

/// `clif_instance_status` 0x02CD: remaining time (`limit_time`) and the time at which nobody may enter any more (`idle_time`),
/// both as server time stamps in seconds.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02CD)]
pub struct InstanceStatusPacket {
    #[length(61)]
    pub name: String,
    pub limit_time: u32,
    pub idle_time: u32,
}

/// `clif_instance_changestatus` 0x02CE: `notify` is `e_instance_notify` (0 destroy by time out, 1 destroy by idle, 2 destroy by
/// command, 3 created) and `limit` the time stamp.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02CE)]
pub struct InstanceChangeStatusPacket {
    pub notify: u32,
    pub limit: u32,
}

/// `clif_bg_message` 0x02DC: battleground chat line (`name : text`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02DC)]
#[variable_length]
pub struct BattlegroundMessagePacket {
    pub source_id: u32,
    #[length(24)]
    pub name: String,
    #[length_remaining]
    pub message: String,
}

/// `clif_sendbgemblem_area` 0x02DD: the battleground (emblem) id of an actor.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02DD)]
pub struct BattlegroundEmblemPacket {
    pub entity_id: EntityId,
    #[length(24)]
    pub name: String,
    pub battleground_id: u16,
}

/// `clif_bg_updatescore` 0x02DE: scores of the two teams of the map.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02DE)]
pub struct BattlegroundScorePacket {
    pub lion: u16,
    pub eagle: u16,
}

/// `clif_bg_xy` 0x02DF: position of a team mate (`x`/`y` are 0xFFFF when the mate leaves).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02DF)]
pub struct BattlegroundPositionPacket {
    pub account_id: u32,
    #[length(24)]
    pub name: String,
    pub job: u16,
    pub x: u16,
    pub y: u16,
}

/// `bgqueue_ackType` 0x08D8: answer of the queue application (`result` 1 solo ... see `clif_bg_queue_apply_result`).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08D8)]
pub struct BattlegroundQueueAckPacket {
    pub result: u8,
    #[length(24)]
    pub battleground: String,
}

/// `bgqueue_updateinfoType` / `bgqueue_notify_entryType` 0x08D9: the queue position of the player.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08D9)]
pub struct BattlegroundQueueInfoPacket {
    #[length(24)]
    pub name: String,
    pub position: i32,
}

/// `bgqueue_notice_deleteType` 0x08DB: the queue entry was removed (`result` 1 leave, 2 cancel, 3 not enough players...).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08DB)]
pub struct BattlegroundQueueDeletePacket {
    pub result: u8,
    #[length(24)]
    pub battleground: String,
}

/// `bgqueue_battlebeginsType` 0x08DF: the battle of the queue is ready (to be confirmed with 0x08E0).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08DF)]
pub struct BattlegroundBeginsPacket {
    #[length(24)]
    pub battleground: String,
    #[length(24)]
    pub game_name: String,
}

/// `clif_bg_queue_ack_lobby` 0x08E1: answer of the confirmation 0x08E0.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08E1)]
pub struct BattlegroundLobbyAckPacket {
    pub result: u8,
    #[length(24)]
    pub battleground: String,
    #[length(24)]
    pub game_name: String,
}

/// `ZC_ENTRY_QUEUE_INIT` 0x090E: removes all battleground queue state when the player joins a battleground.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x090E)]
pub struct BattlegroundQueueInitPacket {}

/// `ZC_BATTLEFIELD_NOTIFY_HP` 0x0A0E: HP of a battlefield object or team mate.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A0E)]
pub struct BattlefieldHpPacket {
    pub account_id: u32,
    pub hp: i32,
    pub max_hp: i32,
}

/// `ZC_ACK_PLAYER_AID_IN_RANGE` 0x0A6D: the account ids of the players in range of the request 0x0A6C.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A6D)]
#[variable_length]
pub struct PlayersInRangePacket {
    #[repeating_remaining]
    pub account_ids: Vec<EntityId>,
}

/// `ZC_ACK_REQNAME_BYGID` 0x0AF7 (`clif_solved_charname`): `flag` 3 = name found, 2 = unknown id.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AF7)]
pub struct CharacterNameByIdPacket {
    pub flag: u16,
    pub character_id: u32,
    #[length(24)]
    pub name: String,
}

/// `ZC_NOTIFY_ACTORINIT` 0x0B1B: map-load notification, header only (no UI).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B1B)]
pub struct ActorInitNoticePacket {}

// ---------------------------------------------------------------------------------------------------------------------
// Client to server
// ---------------------------------------------------------------------------------------------------------------------

/// `CZ_REQ_USER_COUNT` 0x00C1 (`/who`).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00C1)]
pub struct UserCountRequestPacket {}

/// `CZ_DISCONNECT_ALL_CHARACTER` 0x00CE (`/killall`, GM).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00CE)]
pub struct GmKickAllPacket {}

/// `CZ_CHANGE_MAPTYPE` 0x0198 (`/changemaptype`, GM): `cell_type` 0 not walkable, 1 walkable.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0198)]
pub struct GmChangeMapTypePacket {
    pub position: TilePosition,
    pub cell_type: u16,
}

/// `CZ_CHANGE_EFFECTSTATE` 0x019D (`/hide`, GM): the value is ignored by rAthena.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x019D)]
pub struct GmHidePacket {
    pub effect_state: u32,
}

/// `CZ_REMOVE_AID` 0x01BA (`/remove`, GM): warps to the character `name`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01BA)]
pub struct GmRemovePacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_SHIFT` 0x01BB (`/shift`, GM): warps to the character `name`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01BB)]
pub struct GmShiftPacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_RECALL` 0x01BC (`/recall`, GM, by account name).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01BC)]
pub struct GmRecallByAccountPacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_RECALL` 0x01BD (`/recall`, GM, by character name).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01BD)]
pub struct GmRecallPacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_REQ_ACCOUNTNAME` 0x01DF (right-click GM menu): asks the account name of `account_id`; answered with 0x01E0.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01DF)]
pub struct GmRequestAccountNamePacket {
    pub account_id: u32,
}

/// `CZ_JOIN_BABY` 0x01F7: answer to the adoption confirmation 0x01F6 (`accepted` 1 yes, 0 no).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01F7)]
pub struct JoinBabyPacket {
    pub account_id: u32,
    pub character_id: u32,
    pub accepted: u32,
}

/// `CZ_REQ_PVPPOINT` 0x020F (`/pvpinfo`).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x020F)]
pub struct PvpInfoRequestPacket {
    pub character_id: u32,
    pub account_id: u32,
}

/// `CZ_REQ_GIVE_MANNER_BYNAME` 0x0212 (`/rc`, GM): mutes the character `name` for 60 minutes.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0212)]
pub struct GmRcPacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_REQ_STATUS_GM` 0x0213 (`/check`, GM): asks the status of the character `name`; answered with 0x0214.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0213)]
pub struct GmCheckPacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_AGREE_STARPLACE` 0x0254: the Star Gladiator chose the place (0 sun, 1 moon, 2 star).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0254)]
pub struct FeelSaveOkPacket {
    pub place: u8,
}

/// `CZ_MEMORIALDUNGEON_COMMAND` 0x02CF: `command` 3 destroys the instance (the exe sends 3) (answered with 0x02CE).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02CF)]
pub struct MemorialDungeonCommandPacket {
    pub command: u32,
}

/// `CZ_RECALL_SSO` 0x0842 (`/recall` from the right-click menu, GM).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0842)]
pub struct GmRecallSsoPacket {
    pub account_id: u32,
}

/// `CZ_REMOVE_AID_SSO` 0x0843 (`/remove` from the right-click menu, GM).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0843)]
pub struct GmRemoveSsoPacket {
    pub account_id: u32,
}

/// `CZ_REQ_ENTRY_QUEUE_APPLY` 0x08D7: `queue_type` 1 solo, 2 party, 4 guild.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08D7)]
pub struct BattlegroundQueueApplyPacket {
    pub queue_type: u16,
    #[length(24)]
    pub battleground: String,
}

/// `CZ_REQ_ENTRY_QUEUE_CANCEL` 0x08DA: leaves the queue.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08DA)]
pub struct BattlegroundQueueCancelPacket {
    #[length(24)]
    pub battleground: String,
}

/// `CZ_ENTRY_QUEUE_APPLY_ACK` 0x08E0: accepts (`result` 1) or declines (0) the ready battle of 0x08DF.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08E0)]
pub struct BattlegroundBeginAckPacket {
    pub result: u8,
    #[length(24)]
    pub battleground: String,
    #[length(24)]
    pub game_name: String,
}

/// `CZ_REQ_ENTRY_QUEUE_RANKING` 0x090A: asks the queue position; answered with 0x08D9.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x090A)]
pub struct BattlegroundQueueStatePacket {
    #[length(24)]
    pub battleground: String,
}

/// `/item` / `/monster` of the GM (0x09CE, name of 100 bytes).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09CE)]
pub struct GmItemMonsterPacket {
    #[length(100)]
    pub name: String,
}

/// `CZ_REQ_PLAYER_AID_IN_RANGE` 0x0A6C: asks the account ids of the players around (`x`, `y`) within `radius` cells.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A6C)]
pub struct PlayersInRangeRequestPacket {
    pub position: TilePosition,
    pub radius: i8,
}

/// `CZ_REQ_APPLY_MACRO_DETECTOR` 0x0A56: the OK button of the macro reporter window (0xABDAE2) reports one account id.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A56)]
pub struct MacroReportRequestPacket {
    pub account_id: u32,
}

/// `ZC_ACK_APPLY_MACRO_DETECTOR` 0x0A57 (handler 0x7F67D0): 0 / 1 / 2 print msgstringtable 2877 / 2878 / 2879 in red.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A57)]
pub struct MacroReportAckPacket {
    pub status: u32,
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::{ByteReader, ByteWriter};

    use super::*;

    fn bytes(packet: &impl Packet) -> Vec<u8> {
        let mut writer = ByteWriter::new();
        packet.packet_to_bytes(&mut writer).expect("the packet serializes");
        writer.into_inner()
    }

    fn parse<T: Packet>(bytes: &[u8]) -> T {
        T::packet_from_bytes(&mut ByteReader::without_metadata(bytes)).expect("the packet parses")
    }

    fn name(text: &str, length: usize) -> Vec<u8> {
        let mut raw = text.as_bytes().to_vec();
        raw.resize(length, 0);
        raw
    }

    /// Every client packet has the length of the exe table (packet-ownership.csv `length`).
    #[test]
    fn client_packets_have_the_table_lengths() {
        assert_eq!(bytes(&UserCountRequestPacket {}), [0xC1, 0x00]);
        assert_eq!(bytes(&GmKickAllPacket {}), [0xCE, 0x00]);
        assert_eq!(bytes(&GmChangeMapTypePacket { position: TilePosition { x: 5, y: 6 }, cell_type: 1 }), [0x98, 0x01, 5, 0, 6, 0, 1, 0]);
        assert_eq!(bytes(&GmHidePacket { effect_state: 0 }).len(), 6);
        assert_eq!(bytes(&GmShiftPacket { name: "a".into() }).len(), 26);
        assert_eq!(bytes(&GmRemovePacket { name: "a".into() }).len(), 26);
        assert_eq!(bytes(&GmRecallPacket { name: "a".into() }).len(), 26);
        assert_eq!(bytes(&GmRecallByAccountPacket { name: "a".into() }).len(), 26);
        assert_eq!(bytes(&GmRequestAccountNamePacket { account_id: 2_000_001 }), [0xDF, 0x01, 0x81, 0x84, 0x1E, 0x00]);
        assert_eq!(bytes(&JoinBabyPacket { account_id: 1, character_id: 2, accepted: 1 }).len(), 14);
        assert_eq!(bytes(&PvpInfoRequestPacket { character_id: 1, account_id: 2 }).len(), 10);
        assert_eq!(bytes(&GmRcPacket { name: "a".into() }).len(), 26);
        assert_eq!(bytes(&GmCheckPacket { name: "okbot1".into() }).len(), 26);
        assert_eq!(bytes(&FeelSaveOkPacket { place: 2 }), [0x54, 0x02, 2]);
        assert_eq!(bytes(&MemorialDungeonCommandPacket { command: 3 }), [0xCF, 0x02, 3, 0, 0, 0]);
        assert_eq!(bytes(&GmRecallSsoPacket { account_id: 1 }).len(), 6);
        assert_eq!(bytes(&GmRemoveSsoPacket { account_id: 1 }).len(), 6);
        assert_eq!(bytes(&BattlegroundQueueApplyPacket { queue_type: 1, battleground: "bg_tierra".into() }).len(), 28);
        assert_eq!(bytes(&BattlegroundQueueCancelPacket { battleground: "bg_tierra".into() }).len(), 26);
        assert_eq!(bytes(&BattlegroundBeginAckPacket { result: 1, battleground: "a".into(), game_name: "b".into() }).len(), 51);
        assert_eq!(bytes(&BattlegroundQueueStatePacket { battleground: "a".into() }).len(), 26);
        assert_eq!(bytes(&GmItemMonsterPacket { name: "Poring".into() }).len(), 102);
        assert_eq!(bytes(&PlayersInRangeRequestPacket { position: TilePosition { x: 1, y: 2 }, radius: 14 }), [0x6C, 0x0A, 1, 0, 2, 0, 14]);
        assert_eq!(bytes(&MacroReportRequestPacket { account_id: 7 }), [0x56, 0x0A, 7, 0, 0, 0]);
        let apply = bytes(&BattlegroundQueueApplyPacket { queue_type: 2, battleground: "bg_tierra".into() });
        assert_eq!(&apply[..4], [0xD7, 0x08, 2, 0]);
        assert_eq!(&apply[4..13], b"bg_tierra");
    }

    /// Every fixed length server packet parses from exactly the table length (rAthena field order).
    #[test]
    fn server_packets_follow_the_rathena_field_order() {
        assert_eq!(parse::<UserCountPacket>(&[0xC2, 0, 7, 0, 0, 0]).count, 7);
        assert_eq!(parse::<GmKickAckPacket>(&[0xCD, 0, 1]).result, 1);
        assert_eq!(parse::<MapInfoNoticePacket>(&[0x89, 0x01, 1, 0]).info_type, 1);
        let packet = parse::<PvpSetPacket>(&[0x9A, 0x01, 1, 0, 0, 0, 3, 0, 0, 0, 9, 0, 0, 0]);
        assert_eq!((packet.entity_id, packet.rank, packet.count), (EntityId(1), 3, 9));
        let mut raw = vec![0xE0, 0x01, 5, 0, 0, 0];
        raw.extend(name("acc", 24));
        let packet = parse::<AccountNamePacket>(&raw);
        assert_eq!((packet.account_id, packet.name.as_str()), (5, "acc"));
        let mut raw = vec![0xF6, 0x01, 1, 0, 0, 0, 2, 0, 0, 0];
        raw.extend(name("parent", 24));
        assert_eq!(raw.len(), 34);
        assert_eq!(parse::<AdoptRequestPacket>(&raw).name, "parent");
        let mut raw = vec![0xE6, 0x01];
        raw.extend(name("partner", 24));
        assert_eq!(parse::<CoupleNamePacket>(&raw).name, "partner");
        assert_eq!(parse::<CongratulationPacket>(&[0xEA, 0x01, 4, 0, 0, 0]).character_id, 4);
        let packet = parse::<PvpInfoPacket>(&[0x10, 0x02, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0]);
        assert_eq!((packet.won, packet.lost, packet.points), (3, 4, 5));
        assert_eq!(parse::<AdoptReplyPacket>(&[0x16, 0x02, 2, 0, 0, 0]).reply, 2);
        assert_eq!(parse::<FeelRequestPacket>(&[0x53, 0x02, 2]).level, 2);
        // 0x0214: 42 bytes.
        let mut raw = vec![0x14, 0x02];
        raw.extend((1..=12).map(|value| value as u8));
        for value in 1..=14_u16 {
            raw.extend((value * 10).to_le_bytes());
        }
        assert_eq!(raw.len(), 42);
        let packet = parse::<CheckResultPacket>(&raw);
        assert_eq!((packet.str_value, packet.luk_cost, packet.attack, packet.plus_attack_speed), (1, 12, 10, 140));
    }

    #[test]
    fn instance_and_battleground_packets_follow_the_rathena_field_order() {
        let mut raw = vec![0xCB, 0x02];
        raw.extend(name("Endless Tower", 61));
        raw.extend([2, 0]);
        assert_eq!(raw.len(), 65);
        let packet = parse::<InstanceCreatePacket>(&raw);
        assert_eq!((packet.name.as_str(), packet.waiting), ("Endless Tower", 2));
        assert_eq!(parse::<InstanceChangeWaitPacket>(&[0xCC, 0x02, 3, 0]).waiting, 3);
        let mut raw = vec![0xCD, 0x02];
        raw.extend(name("Endless Tower", 61));
        raw.extend(1000_u32.to_le_bytes());
        raw.extend(500_u32.to_le_bytes());
        assert_eq!(raw.len(), 71);
        let packet = parse::<InstanceStatusPacket>(&raw);
        assert_eq!((packet.limit_time, packet.idle_time), (1000, 500));
        let packet = parse::<InstanceChangeStatusPacket>(&[0xCE, 0x02, 3, 0, 0, 0, 9, 0, 0, 0]);
        assert_eq!((packet.notify, packet.limit), (3, 9));
        // 0x02DC: u16 length, u32 source id, name[24], text.
        let mut raw = vec![0xDC, 0x02, 0, 0, 7, 0, 0, 0];
        raw.extend(name("okbot1", 24));
        raw.extend(b"hello\0");
        let length = raw.len() as u16;
        raw[2..4].copy_from_slice(&length.to_le_bytes());
        let packet = parse::<BattlegroundMessagePacket>(&raw);
        assert_eq!((packet.source_id, packet.name.as_str()), (7, "okbot1"));
        assert!(packet.message.starts_with("hello"));
        let mut raw = vec![0xDD, 0x02, 1, 0, 0, 0];
        raw.extend(name("okbot1", 24));
        raw.extend([9, 0]);
        assert_eq!(raw.len(), 32);
        assert_eq!(parse::<BattlegroundEmblemPacket>(&raw).battleground_id, 9);
        let packet = parse::<BattlegroundScorePacket>(&[0xDE, 0x02, 3, 0, 4, 0]);
        assert_eq!((packet.lion, packet.eagle), (3, 4));
        let mut raw = vec![0xDF, 0x02, 1, 0, 0, 0];
        raw.extend(name("okbot1", 24));
        raw.extend([4, 0, 10, 0, 20, 0]);
        assert_eq!(raw.len(), 36);
        let packet = parse::<BattlegroundPositionPacket>(&raw);
        assert_eq!((packet.job, packet.x, packet.y), (4, 10, 20));
        let mut raw = vec![0xD8, 0x08, 1];
        raw.extend(name("bg_tierra", 24));
        assert_eq!(raw.len(), 27);
        assert_eq!(parse::<BattlegroundQueueAckPacket>(&raw).battleground, "bg_tierra");
        let mut raw = vec![0xD9, 0x08];
        raw.extend(name("bg_tierra", 24));
        raw.extend(4_i32.to_le_bytes());
        assert_eq!(raw.len(), 30);
        assert_eq!(parse::<BattlegroundQueueInfoPacket>(&raw).position, 4);
        let mut raw = vec![0xDB, 0x08, 2];
        raw.extend(name("bg_tierra", 24));
        assert_eq!(parse::<BattlegroundQueueDeletePacket>(&raw).result, 2);
        let mut raw = vec![0xDF, 0x08];
        raw.extend(name("bg_tierra", 24));
        raw.extend(name("game1", 24));
        assert_eq!(raw.len(), 50);
        assert_eq!(parse::<BattlegroundBeginsPacket>(&raw).game_name, "game1");
        let mut raw = vec![0xE1, 0x08, 1];
        raw.extend(name("bg_tierra", 24));
        raw.extend(name("game1", 24));
        assert_eq!(raw.len(), 51);
        assert_eq!(parse::<BattlegroundLobbyAckPacket>(&raw).result, 1);
        parse::<BattlegroundQueueInitPacket>(&[0x0E, 0x09]);
        let packet = parse::<BattlefieldHpPacket>(&[0x0E, 0x0A, 1, 0, 0, 0, 50, 0, 0, 0, 100, 0, 0, 0]);
        assert_eq!((packet.hp, packet.max_hp), (50, 100));
        let packet = parse::<PlayersInRangePacket>(&[0x6D, 0x0A, 16, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]);
        assert_eq!(packet.account_ids, [EntityId(1), EntityId(2), EntityId(3)]);
        assert_eq!(parse::<MacroReportAckPacket>(&[0x57, 0x0A, 2, 0, 0, 0]).status, 2);
        let mut raw = vec![0xF7, 0x0A, 3, 0, 9, 0, 0, 0];
        raw.extend(name("okbot1", 24));
        assert_eq!(raw.len(), 32);
        let packet = parse::<CharacterNameByIdPacket>(&raw);
        assert_eq!((packet.flag, packet.character_id, packet.name.as_str()), (3, 9, "okbot1"));
        parse::<ActorInitNoticePacket>(&[0x1B, 0x0B]);
    }
}



