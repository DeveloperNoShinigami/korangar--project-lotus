//! Achievement, title and ranking packets of w4-r24-achievements. The list (0x0A23) and update (0x0A24) packets are
//! the existing structs of `lib.rs` (`AchievementListPacket`, `AchievementUpdatePacket`).

use crate::*;

/// `CZ_REQ_ACH_REWARD` 0x0A25 (6 bytes, rathena `clif_parse_AchievementCheckReward`): the reward button of the achievement
/// view. Senders are in the UIAchViewWnd code (kro_c1.exe length row 0x47EBC8).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A25)]
pub struct AchievementRewardRequestPacket {
    pub achievement_id: u32,
}

/// `ZC_REQ_ACH_REWARD_ACK` 0x0A26 (7 bytes): byte result at +2 (0 = reward given), dword achievement id at +3
/// (kro_c1.exe dispatcher 0x7A9CB3 -> 0x7F5AD0(result, id)).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A26)]
pub struct AchievementRewardAckPacket {
    pub result: u8,
    pub achievement_id: u32,
}

/// `CZ_REQ_CHANGE_TITLE` 0x0A2E (6 bytes): the title id to wear, 0 takes the title off (rathena
/// `clif_parse_change_title`).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A2E)]
pub struct ChangeTitleRequestPacket {
    pub title_id: u32,
}

/// `ZC_ACK_CHANGE_TITLE` 0x0A2F (7 bytes): byte result at +2 (0 = changed), dword title id at +3 (kro_c1.exe
/// dispatcher 0x7A9CCD -> 0x7F68F0(result, id)).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A2F)]
pub struct ChangeTitleAckPacket {
    pub result: u8,
    pub title_id: u32,
}

/// `CZ_REQ_RANKING` 0x097C (4 bytes): word ranking type (0 blacksmith, 1 alchemist, 2 taekwon, 3 killer).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x097C)]
pub struct RankingRequestPacket {
    pub ranking_type: u16,
}

/// `ZC_UPDATE_RANKING_POINT` 0x097E (12 bytes): word type at +2 (0..3), dword points at +4, dword total at +8 (kro_c1.exe
/// dispatcher 0x7A3288 -> 0x7AF7F0, a chat line per type).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x097E)]
pub struct RankingPointUpdatePacket {
    pub ranking_type: u16,
    pub points: u32,
    pub total: u32,
}

/// `ZC_ACK_RANKING2` 0x0AF6 (88 bytes, rathena `clif_ranklist`): word type at +2, ten character ids at +4, ten point
/// values at +0x2C, the own points at +0x54 (kro_c1.exe dispatcher 0x7AA5C2 -> 0x7B4560 -> 0x899C30 -> CShowRankingScheduler
/// 0x908A40).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AF6)]
pub struct RankingListPacket {
    pub ranking_type: u16,
    pub character_ids: [u32; 10],
    pub points: [u32; 10],
    pub own_points: u32,
}
