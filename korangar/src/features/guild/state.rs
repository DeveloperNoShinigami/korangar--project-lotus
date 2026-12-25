use korangar_interface::element::StateElement;
use rust_state::RustState;

/// One guild member (0x0B7D, kept up to date by 0x016D 0x0156 0x01EB).
#[derive(Clone, Debug, Default)]
pub struct GuildMember {
    pub account_id: u32,
    pub character_id: u32,
    pub name: String,
    pub job: u16,
    pub level: u16,
    pub sex: u16,
    pub position_id: u32,
    pub contribution: u32,
    pub online: bool,
    /// Unix time of the last login ("Access date: yy.mm.dd").
    pub last_login: u32,
    /// Tile position from 0x01EB (the minimap, w3-r25-minimap, draws the dots).
    pub map_position: Option<(u16, u16)>,
}

/// One guild position (0x0166 names, 0x0174 rights; `mode` bit 0 invite, bit 4 expel, bit 8 storage).
#[derive(Clone, Debug, Default)]
pub struct GuildPosition {
    pub position_id: u32,
    pub name: String,
    pub mode: u32,
    pub ranking: u32,
    pub pay_rate: u32,
    /// In the 0x0160 list (the position tab draws only listed rows, 0x5F49C0).
    pub listed: bool,
}

/// The open combo list of the guild window (UI window 0x1A over the guild window).
#[derive(Clone, Debug)]
pub enum GuildCombo {
    /// Emblem edit (0x5F77F0 button 0x10E): the BMP / GIF files of `<client>\emblem\`.
    Emblem(Vec<String>),
    /// Member tab position button of row `row` (0x5F81C0): the position names.
    Position { row: usize },
    /// Info tab right-click menu (UIMenuWnd 0x12, msg 0x31 0x5F7937) of ally (relation 0) / antagonist (1) row `row`,
    /// at window point `at` (the mouse + 1): MSI 351 "Delete".
    Relation { relation: u32, row: usize, at: (f32, f32) },
    /// Skill tab right-click menu (UIMenuWnd 0x12, msg 0x31 0x5FA0BB) of the selected skill at window point `at` (the
    /// mouse + 1): MSI 322 "View Skill Info" (item type 3).
    Skill { at: (f32, f32) },
}

/// What the appear packets (guild id, emblem version) and 0x0A30 (guild name, position) say about a player.
#[derive(Clone, Debug, Default)]
pub struct GuildPlayer {
    pub guild_id: u32,
    pub emblem_version: u16,
    pub guild_name: String,
    pub position: String,
}

/// One allied (relation 0) or antagonist (relation 1) guild (0x014C / 0x0185).
#[derive(Clone, Debug)]
pub struct GuildRelation {
    pub relation: u32,
    pub guild_id: u32,
    pub name: String,
}

/// One entry of the expel list (0x0B7C).
#[derive(Clone, Debug)]
pub struct GuildExpelled {
    pub name: String,
    pub reason: String,
}

/// One guild skill (0x0162).
#[derive(Clone, Debug)]
pub struct GuildSkill {
    pub skill_id: u16,
    /// 0 passive: the skill tab draws msgstringtable 286, otherwise `Sp : %d` (0x5F5302).
    pub kind: u32,
    pub level: u16,
    pub sp: u16,
    pub name: String,
    /// `유저인터페이스\item\<skill resource>.bmp` (0x5F5130 draws it at (44, 45 + 34 row)).
    pub icon: Option<std::sync::Arc<crate::graphics::Texture>>,
    /// 0x0162 upgradable (+0x18): the skill tab lists it (msg 0x17) and shows its skill_up button (0x5F6F70).
    pub upgradable: u8,
    /// What a drag from the skill tab carries to the hotbar (0x795460 type 8: id, name, level).
    pub learnable: crate::state::skills::LearnableSkill,
}

/// The hotbar cast type of a guild skill (0x0162 type +0xC); 0 passive and unknown types do not cast.
pub fn guild_skill_type(kind: u32) -> Option<ragnarok_packets::SkillType> {
    use ragnarok_packets::SkillType;
    match kind {
        1 => Some(SkillType::Attack),
        2 => Some(SkillType::Ground),
        4 => Some(SkillType::SelfCast),
        16 => Some(SkillType::Support),
        32 => Some(SkillType::Trap),
        _ => None,
    }
}

/// The decoded guild emblem: RGBA rows, magenta (FF00FF) already transparent.
#[derive(Clone, Debug, Default)]
pub struct GuildEmblem {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Everything the client knows about the own guild.
#[derive(Default, RustState, StateElement)]
pub struct GuildState {
    /// 0 while not in a guild.
    pub id: u32,
    pub name: String,
    pub master_name: String,
    pub is_master: bool,
    /// Invite right, 0x02F7 mode & 1 (0x1118B6C, written at 0x7A7A62 / 0x7A79B7 / 0x7E1E04): gates the player menu's
    /// guild invitation (w3-u2-player-menu).
    pub invite_right: bool,
    pub level: u32,
    pub member_count: u32,
    pub maximum_members: u32,
    pub average_level: u32,
    pub experience: u32,
    pub maximum_experience: u32,
    pub tax_points: u32,
    pub manage_land: String,
    pub emblem_version: u32,
    /// 0x014E menu flags (0x57 member, 0xD7 master).
    pub menu_flags: u32,
    #[hidden_element]
    pub members: Vec<GuildMember>,
    #[hidden_element]
    pub positions: Vec<GuildPosition>,
    #[hidden_element]
    pub relations: Vec<GuildRelation>,
    #[hidden_element]
    pub expelled: Vec<GuildExpelled>,
    #[hidden_element]
    pub skills: Vec<GuildSkill>,
    pub skill_point: u16,
    pub notice_subject: String,
    pub notice_body: String,
    #[hidden_element]
    pub emblem: Option<GuildEmblem>,
    #[hidden_element]
    pub castles: Vec<u8>,
    /// The open invitation (0x016A): guild id and name.
    #[hidden_element]
    pub invite: Option<(u32, String)>,
    /// The open alliance request (0x0171): inviter account id and guild name.
    #[hidden_element]
    pub ally_invite: Option<(u32, String)>,
    /// Selected tab of UIGuildTotalInfoWnd: 0 info, 1 member, 2 position, 3 skill, 4 expel list, 5 announcement.
    pub tab: u8,
    /// Emblem cache of every guild (0x0152, guild id -> emblem; 0x86C830 keeps all of them).
    #[hidden_element]
    pub emblems: std::collections::HashMap<u32, GuildEmblem>,
    /// 0x0AFD position titles by account id (drawn after the guild name of the player's name label).
    #[hidden_element]
    pub titles: std::collections::HashMap<u32, String>,
    /// Overhead guild emblems on (world +0x4C): 0x099B flag bit 2 or 0x01D6 map type 8 / 0x12; off on a map change.
    pub emblem_map: bool,
    /// World +0x48: 0x01D6 map type 5, 6 or 0x13 (0x7C6F79, 0x7C6F5D); with `emblem_map` it masks the names of players
    /// carrying EFST_UNKNOWN_NAME (the player menu, 0x774684). Off on a map change.
    pub unknown_name_map: bool,
    /// World +0x50: set with +0x48 by the 0x01D6 map type 0x13 (0x7C6F4E); the battleground score board (0x4E7BA0, 0x883A20) draws only while it is set.
    pub score_map: bool,
    /// Map types with property 9 in the map type table [0x111F2DC]: MapInfoTable.scp at start (0x87F590), then the
    /// 0x099B flag bit 2 of each type; kept across maps.
    #[hidden_element]
    pub emblem_map_types: std::collections::HashSet<u16>,
    /// [0x1138CC4]: property 0x10 of the current map type, reset and set only by 0x099B (0x7AF393 / 0x7AF3E1) from its
    /// flag bit 4; kept across maps. Class-4 actors (homunculi, mercenaries) can be attacked (w3-f1-npc-entity-type).
    pub map_property_16: bool,
    /// [0x1138CC8]: property 0x11 of the current map type (count-PK map), reset and set only by 0x099B (0x7AF39D / 0x7AF3FC) from its flag bit 5.
    /// The own-rank gate of 0x019A (0x7CA523) reads it (w4-r27-bg-instance-gm).
    pub map_property_17: bool,
    /// Players in view by account id (appear packets, 0x0A30); cleared on a map change.
    #[hidden_element]
    pub players: std::collections::HashMap<u32, GuildPlayer>,
    /// Guild ids whose emblem (0x0151) is asked for and not yet received.
    #[hidden_element]
    pub emblem_requests: std::collections::HashSet<u32>,
    /// Announcement tab edit boxes (subject +0xB0, body +0xB4 of the notice window).
    pub notice_subject_edit: String,
    pub notice_body_edit: String,
    /// The name edit of UICreateGuildWnd / the disband window.
    pub name_edit: String,
    #[hidden_element]
    pub combo: Option<GuildCombo>,
    /// Member tab position changes waiting for btn_ok: (account id, character id, position id).
    #[hidden_element]
    pub pending_positions: Vec<(u32, u32, u32)>,
    /// Member tab "login status" checkbox ([0x11399F4], off at start): online members first.
    pub login_sort: bool,
    /// UIGuildSkillWnd [+0x114]: the selected list row (left / right button down, 0x5EDEB0), drawn highlighted.
    #[hidden_element]
    pub skill_selected: Option<usize>,
    /// UIGuildSkillWnd [+0x118]: the first shown list row (0x5F6DF0 clamps it).
    pub skill_scroll: usize,
    /// The skill bar's thumb held by the left button (UIScrollBar capture, [+0x7C] = 6): the press y ([+0x90]) and the
    /// rows applied since ([+0x94]).
    #[hidden_element]
    pub skill_thumb: Option<(f32, isize)>,
    /// A guild skill of the use button waiting for its target click (game mode msg 0x71 -> 0x48 aim modes): skill id,
    /// level, skill type.
    #[hidden_element]
    pub skill_target: Option<(u16, u16, u32)>,
    /// The skill id UISkillDescribeWnd (0x2E) shows ([+0xE4]).
    #[hidden_element]
    pub skill_info: Option<u16>,
}

/// Rows of the skill tab ([+0x120] = (h - 62) / 32).
pub const SKILL_ROWS: usize = 7;

/// GetSkillName (0xA11290): ids 0x13B2 and 0x13B3 take the names of 0x13A4 and 0x13AC.
pub fn skill_name_id(skill_id: u16) -> u16 {
    match skill_id {
        0x13B2 => 0x13A4,
        0x13B3 => 0x13AC,
        id => id,
    }
}

/// 0x5EDEB0: the list row under window point (x, y): x >= 40, 41 <= y < 41 + 7 * 32 in 32 px steps, plus the scroll;
/// None past the list.
pub fn skill_row_at((x, y): (f32, f32), scroll: usize, rows: usize) -> Option<usize> {
    if x < 40.0 || y < 41.0 || y >= 41.0 + 32.0 * SKILL_ROWS as f32 {
        return None;
    }
    Some(scroll + ((y - 41.0) / 32.0) as usize).filter(|row| *row < rows)
}

/// Wheel 0x5F6AF0 (only with a scroll range): min(3, rows per page - 1) rows a notch (cmovle at 0x5F6B11).
pub const SKILL_WHEEL_ROWS: isize = if SKILL_ROWS <= 3 { SKILL_ROWS as isize - 1 } else { 3 };

/// The skill bar's track between its 13 px arrows (247 - 26).
pub const SKILL_TRACK: f32 = 221.0;

/// The skill bar's thumb length (the shared UIScrollBar 0x550950).
pub fn skill_thumb_length(rows: usize) -> f32 {
    crate::interface::skin::components::thumb_length(SKILL_TRACK, rows, SKILL_ROWS)
}

/// The skill bar's held thumb (the shared UIScrollBar 0x55FAB0).
pub fn skill_thumb_target(moved: i32, rows: usize) -> Option<isize> {
    crate::interface::skin::components::thumb_target(moved, SKILL_TRACK, rows, SKILL_ROWS)
}

/// 0x5F6DF0: the scroll stays within 0..=rows - 7.
pub fn clamp_skill_scroll(scroll: isize, rows: usize) -> usize {
    scroll.clamp(0, rows.saturating_sub(SKILL_ROWS) as isize) as usize
}

/// 0x5F5130: the selected row's fill, colorchip.bmp (6, 2) 709FED; (10, 2) B4B4B4 while unlearned; (14, 2) 70D7ED
/// for a skill without sp cost.
pub fn skill_highlight(level: u16, sp: u16) -> crate::graphics::Color {
    use crate::graphics::Color;
    match (level, sp) {
        (0, _) => Color::rgb_u8(0xB4, 0xB4, 0xB4),
        (_, 0) => Color::rgb_u8(0x70, 0xD7, 0xED),
        _ => Color::rgb_u8(0x70, 0x9F, 0xED),
    }
}

/// msg 0x17 (0x5F9FDE): the skill tab lists the skills that are learned (+0x10) or can be learned (+0x18).
pub fn skill_listed(level: u16, upgradable: u8) -> bool {
    level != 0 || upgradable != 0
}

impl GuildState {
    /// The skill tab list.
    pub fn skill_rows(&self) -> Vec<&GuildSkill> {
        self.skills.iter().filter(|skill| skill_listed(skill.level, skill.upgradable)).collect()
    }

    /// 0x5F6F70: skill_up shows for the master while skill points are left and the skill can be raised.
    pub fn skill_up_shown(&self, upgradable: u8) -> bool {
        self.is_master && self.skill_point != 0 && upgradable != 0
    }

    pub fn member_by_character(&self, character_id: u32) -> Option<&GuildMember> {
        self.members.iter().find(|member| member.character_id == character_id)
    }

    pub fn member_mut(&mut self, account_id: u32) -> Option<&mut GuildMember> {
        self.members.iter_mut().find(|member| member.account_id == account_id)
    }

    pub fn position_name(&self, position_id: u32) -> &str {
        self.positions
            .iter()
            .find(|position| position.position_id == position_id)
            .map_or("", |position| position.name.as_str())
    }

    /// The member tab rows: the 0x0B7D order, online members first while the login checkbox is set (stable sort
    /// on +0x70, 0x5E8EE0).
    pub fn member_rows(&self) -> Vec<&GuildMember> {
        let mut rows: Vec<&GuildMember> = self.members.iter().collect();
        if self.login_sort {
            rows.sort_by_key(|member| !member.online);
        }
        rows
    }

    /// The position a member shows: a pending dropdown pick, else the server's.
    pub fn shown_position(&self, member: &GuildMember) -> u32 {
        self.pending_positions
            .iter()
            .find(|(account_id, ..)| *account_id == member.account_id)
            .map_or(member.position_id, |(.., position_id)| *position_id)
    }

    /// 0x099B (0x7AF240): flag bit 2 is property 9 of `map_type` in the persistent map type table; the map becomes
    /// the current type and turns overhead emblems on (world +0x4C = 1, never cleared here) when it has property 9.
    pub fn map_property(&mut self, map_type: u16, flags: u32) {
        if flags & 4 != 0 {
            self.emblem_map_types.insert(map_type);
        } else {
            self.emblem_map_types.remove(&map_type);
        }
        if self.emblem_map_types.contains(&map_type) {
            self.emblem_map = true;
        }
        self.map_property_16 = flags & 0x10 != 0;
        self.map_property_17 = flags & 0x20 != 0;
    }

    /// 0x01D6 (0x7C6ED0): types 5 and 6 set world +0x48 only; 0xB and 0xC nothing; otherwise property 9, type 8 or type
    /// 0x12 turn emblems on (+0x4C), and type 0x13 sets +0x48 (and +0x50, not modelled).
    pub fn map_type(&mut self, map_type: u16) {
        match map_type {
            5 | 6 => self.unknown_name_map = true,
            0xB | 0xC => {}
            8 | 0x12 => self.emblem_map = true,
            _ if self.emblem_map_types.contains(&map_type) => self.emblem_map = true,
            0x13 => {
                self.unknown_name_map = true;
                self.score_map = true;
            }
            _ => {}
        }
    }

    /// A new map: the world object (+0x48, +0x4C) and everything in view are new; the map type table stays.
    pub fn change_map(&mut self) {
        self.emblem_map = false;
        self.unknown_name_map = false;
        self.score_map = false;
        self.players.clear();
        self.skill_target = None;
    }

    /// The guild of a player in view: own guild members the own guild, everybody else the appear packet's.
    pub fn entity_guild(&self, account_id: u32) -> Option<u32> {
        match self.id != 0 && self.members.iter().any(|member| member.account_id == account_id) {
            true => Some(self.id),
            false => self.players.get(&account_id).map(|player| player.guild_id).filter(|id| *id != 0),
        }
    }

    /// The hover line "%s [%s]": guild name and position (own members: the 0x0AFD title, else the position name;
    /// others: 0x0A30's guild and position names).
    pub fn hover_line(&self, account_id: u32) -> Option<String> {
        if self.id != 0
            && let Some(member) = self.members.iter().find(|member| member.account_id == account_id)
        {
            let title = self
                .titles
                .get(&account_id)
                .map_or_else(|| self.position_name(member.position_id), String::as_str);
            return Some(format!("{} [{}]", self.name, title));
        }
        self.players
            .get(&account_id)
            .filter(|player| player.guild_id != 0 && !player.guild_name.is_empty())
            .map(|player| format!("{} [{}]", player.guild_name, player.position))
    }

    /// Leaves the guild: everything but the window tab, the emblem cache, the titles, the map state, the players in
    /// view and the checkbox is reset.
    pub fn clear(&mut self) {
        let kept = (
            self.tab,
            std::mem::take(&mut self.emblems),
            std::mem::take(&mut self.titles),
            self.emblem_map,
            self.unknown_name_map,
            std::mem::take(&mut self.emblem_map_types),
            std::mem::take(&mut self.players),
            self.map_property_16,
            self.login_sort,
        );
        *self = Self::default();
        (
            self.tab,
            self.emblems,
            self.titles,
            self.emblem_map,
            self.unknown_name_map,
            self.emblem_map_types,
            self.players,
            self.map_property_16,
            self.login_sort,
        ) = kept;
    }
}

/// The map types whose property 9 is set at start: 0x87F590 (called from 0x8A6230) reads `MapInfoTable.scp`
/// (0xD3D99C) into the table [0x111F2DC].
pub fn map_info_types(loader: &crate::loaders::GameFileLoader) -> std::collections::HashSet<u16> {
    use korangar_loaders::FileLoader;
    loader.get("data\\mapinfotable.scp").map(|bytes| parse_map_info(&bytes)).unwrap_or_default()
}

/// The CRT `atoi`: leading blanks, a sign, digits; anything else ends the number (shared with the player menu's align
/// box, 0xA5B360).
pub fn atoi(token: &[u8]) -> i64 {
    let token = token.trim_ascii_start();
    let (negative, digits) = match token.first() {
        Some(b'-') => (true, &token[1..]),
        Some(b'+') => (false, &token[1..]),
        _ => (false, token),
    };
    let value = digits
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .fold(0i64, |value, byte| value.saturating_mul(10).saturating_add(i64::from(byte - b'0')));
    if negative { -value } else { value }
}

/// 0x87F590's scan: `//` skips to the line feed, `/*` to the next `*/`; spaces, tabs and CR (plus the byte after
/// it) separate tokens; each token goes to 0x7469C0(row, column, atoi) (0x87F6C0), 27 columns a row (0x87F6CF),
/// at most 30 rows (0x87F6E6). The last byte of the file is never a token start (0x87F63C). Returns the rows whose
/// column 9 is non-zero.
pub fn parse_map_info(bytes: &[u8]) -> std::collections::HashSet<u16> {
    let length = bytes.len();
    let byte = |at: usize| bytes.get(at).copied().unwrap_or(0);
    let mut types = std::collections::HashSet::new();
    let (mut row, mut column) = (0u16, 0u16);
    let mut current = byte(0);
    let mut at = 1;
    if at >= length {
        return types;
    }
    loop {
        match current {
            b'/' if byte(at) == b'/' => loop {
                at += 1;
                if byte(at - 1) == b'\n' || at >= length {
                    break;
                }
            },
            b'/' if byte(at) == b'*' => loop {
                at += 1;
                if (byte(at - 1) == b'*' && byte(at) == b'/') || at >= length {
                    break;
                }
            },
            b'/' | b' ' | b'\t' => {}
            b'\r' => at += 1,
            _ => {
                let mut token = Vec::new();
                while current != b' ' && current != b'\t' && at <= length {
                    token.push(current);
                    current = byte(at);
                    at += 1;
                    if current == b'\r' {
                        at += 1;
                        break;
                    }
                }
                if column == 9 && atoi(&token) != 0 {
                    types.insert(row);
                }
                column += 1;
                if column >= 27 {
                    row += 1;
                    column = 0;
                    if row >= 30 || at >= length {
                        break;
                    }
                    current = byte(at);
                    at += 1;
                    if at >= length {
                        break;
                    }
                    continue;
                }
            }
        }
        current = byte(at);
        at += 1;
        if at >= length {
            break;
        }
    }
    types
}

/// The largest emblem file (emblem manager +0x30 = 0xC800, set at 0x913E5A; 0x5F7E6A shows MSI 3587 above it).
pub const EMBLEM_FILE_LIMIT: usize = 0xC800;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolls_the_skill_list_like_the_wheel_and_the_thumb() {
        assert_eq!(SKILL_WHEEL_ROWS, 3);
        // 19 rows: range 12, thumb 221 * 7 / 19 = 81, travel 140; (dy * 13 / 140) truncated toward 0.
        assert_eq!(skill_thumb_length(19), 81.0);
        assert_eq!(skill_thumb_target(10, 19), Some(0));
        assert_eq!(skill_thumb_target(11, 19), Some(1));
        assert_eq!(skill_thumb_target(140, 19), Some(13));
        assert_eq!(skill_thumb_target(-11, 19), Some(-1));
        // No range, no drag; the thumb is at least 8 long.
        assert_eq!(skill_thumb_target(50, 7), None);
        assert_eq!(skill_thumb_length(1000), 8.0);
    }

    #[test]
    fn lists_and_picks_guild_skills_like_the_skill_tab() {
        // GetSkillName remap.
        assert_eq!(skill_name_id(0x13B2), 0x13A4);
        assert_eq!(skill_name_id(0x13B3), 0x13AC);
        assert_eq!(skill_name_id(10000), 10000);
        // msg 0x17: GD_GLORYGUILD (level 0, not upgradable) is not listed.
        assert!(!skill_listed(0, 0));
        assert!(skill_listed(0, 1) && skill_listed(1, 0));
        // 0x5EDEB0: 32 px rows from y 41, x from 40, plus the scroll, None past the list.
        assert_eq!(skill_row_at((40.0, 41.0), 0, 6), Some(0));
        assert_eq!(skill_row_at((39.0, 41.0), 0, 6), None);
        assert_eq!(skill_row_at((300.0, 72.9), 0, 6), Some(0));
        assert_eq!(skill_row_at((300.0, 73.0), 0, 6), Some(1));
        assert_eq!(skill_row_at((399.0, 264.0), 0, 6), None);
        assert_eq!(skill_row_at((300.0, 264.0), 2, 9), Some(8));
        assert_eq!(skill_row_at((300.0, 265.0), 0, 20), None);
        assert_eq!(skill_row_at((300.0, 40.0), 0, 6), None);
        // 0x5F6DF0.
        assert_eq!(clamp_skill_scroll(-1, 9), 0);
        assert_eq!(clamp_skill_scroll(5, 9), 2);
        assert_eq!(clamp_skill_scroll(1, 6), 0);
        // 0x5F5130 colorchip cells.
        use crate::graphics::Color;
        assert_eq!(skill_highlight(1, 10), Color::rgb_u8(0x70, 0x9F, 0xED));
        assert_eq!(skill_highlight(0, 10), Color::rgb_u8(0xB4, 0xB4, 0xB4));
        assert_eq!(skill_highlight(1, 0), Color::rgb_u8(0x70, 0xD7, 0xED));
        // 0x5F6F70.
        let mut state = GuildState { is_master: true, skill_point: 1, ..Default::default() };
        assert!(state.skill_up_shown(1) && !state.skill_up_shown(0));
        state.skill_point = 0;
        assert!(!state.skill_up_shown(1));
        state.skill_point = 1;
        state.is_master = false;
        assert!(!state.skill_up_shown(1));
    }

    #[test]
    fn map_property_bit_2_turns_emblems_on() {
        let mut state = GuildState::default();
        state.map_property(1, 0x1);
        assert!(!state.emblem_map);
        state.map_property(1, 0x4);
        assert!(state.emblem_map);
        // Never cleared by 0x099B itself, only by a map change.
        state.map_property(1, 0);
        assert!(state.emblem_map);
        state.change_map();
        assert!(!state.emblem_map);
    }

    #[test]
    fn map_type_uses_the_persistent_table() {
        let mut state = GuildState::default();
        state.map_property(3, 0x4);
        state.change_map();
        state.map_type(3);
        assert!(state.emblem_map);
        state.change_map();
        state.map_type(1);
        assert!(!state.emblem_map);
        state.map_type(8);
        assert!(state.emblem_map);
        state.change_map();
        state.map_property(6, 0x4);
        state.change_map();
        state.map_type(6);
        assert!(!state.emblem_map);
        state.map_type(0x12);
        assert!(state.emblem_map);
    }

    #[test]
    fn map_type_sets_the_unknown_name_flag() {
        // World +0x48 (0x7C6F79, 0x7C6F5D): types 5, 6 and 0x13; the emblem flag (+0x4C) stays as it was.
        for (map_type, flag_48, flag_4c) in [(5, true, false), (6, true, false), (0x13, true, false), (0xB, false, false), (0xC, false, false), (8, false, true), (0x12, false, true), (2, false, false)] {
            let mut state = GuildState::default();
            state.map_type(map_type);
            assert_eq!((state.unknown_name_map, state.emblem_map), (flag_48, flag_4c), "type {map_type:#x}");
            // Cleared by the next map, kept by leaving the guild.
            state.clear();
            assert_eq!((state.unknown_name_map, state.emblem_map), (flag_48, flag_4c), "type {map_type:#x} after clear");
            state.change_map();
            assert!(!state.unknown_name_map && !state.emblem_map);
        }
        // Property 9 wins over 0x13 (the 0x13 branch is only reached without it, 0x7C6F2F before 0x7C6F4C).
        let mut state = GuildState::default();
        state.map_property(0x13, 0x4);
        state.map_type(0x13);
        assert!(state.emblem_map && !state.unknown_name_map);
    }

    #[test]
    fn map_property_bit_4_is_property_16() {
        // 0x7AF393 resets [0x1138CC4] and 0x7AF3E1 sets it from property 0x10 = flag bit 4; a map change and leaving
        // the guild keep it.
        let mut state = GuildState::default();
        state.map_property(1, 0x10 | 0x4);
        assert!(state.map_property_16);
        state.change_map();
        state.clear();
        assert!(state.map_property_16);
        state.map_property(1, 0x4);
        assert!(!state.map_property_16);
    }

    #[test]
    fn clear_keeps_the_map_table_and_players() {
        let mut state = GuildState::default();
        state.map_property(3, 0x4);
        state.players.insert(7, GuildPlayer { guild_id: 9, ..Default::default() });
        state.id = 5;
        state.clear();
        assert_eq!(state.id, 0);
        assert!(state.emblem_map && state.emblem_map_types.contains(&3));
        assert_eq!(state.entity_guild(7), Some(9));
    }

    #[test]
    fn other_players_show_their_guild() {
        let mut state = GuildState::default();
        state.players.insert(7, GuildPlayer {
            guild_id: 9,
            emblem_version: 1,
            guild_name: "Rivals".into(),
            position: "Boss".into(),
        });
        state.players.insert(8, GuildPlayer::default());
        assert_eq!(state.entity_guild(7), Some(9));
        assert_eq!(state.hover_line(7).as_deref(), Some("Rivals [Boss]"));
        assert_eq!(state.entity_guild(8), None);
        assert_eq!(state.hover_line(8), None);
        state.id = 3;
        state.name = "Lotus".into();
        state.members.push(GuildMember { account_id: 8, ..Default::default() });
        state.titles.insert(8, "Lead".into());
        assert_eq!(state.entity_guild(8), Some(3));
        assert_eq!(state.hover_line(8).as_deref(), Some("Lotus [Lead]"));
    }

    #[test]
    fn reads_the_map_info_table() {
        // The value rows of data\mapinfotable.scp (data.grf, 1509 bytes, sha256 ED0437FD...), behind a CP949 comment
        // line: 110 values, 27 to a row, so column 9 of rows 0..3 are values 9, 36, 63 and 90.
        let rows = concat!(
            "    0        1      1          0           0                   0      0         0         0         0\r\n",
            "    0        0      0          0           0                   0      0         0         0         0\r\n",
            "    0        1      1          0           1                   0      1         0         0         0\r\n",
            "    0        1      0          0           1                   0      1         0         0         0\r\n",
            "    0        0      0          0           0                   1      0         0         0         0\r\n",
            "    1        1      0          1           1                   1      1         1         0         0\r\n",
            "    1        0      0          0           0                   1      1         1         0         0\r\n",
            "    1        0      0          0           0                   1      1         0         1         1\r\n",
            "    1        0      0          0           0                   1      1         0         1         1\r\n",
            "    1        1      0          0           1                   0      1         0         1         0\r\n",
            "    0        0      0          0           1                   0      1         0         0         0\r\n",
        );
        let file = [b"//0.\t\xb8\xb6\xc0\xbb\t \t \r\n\r\n// PK /x\r\n".as_slice(), rows.as_bytes()].concat();
        assert_eq!(parse_map_info(&file), std::collections::HashSet::from([1, 3]));
        // Block comments and the 30 row limit.
        let mut values = String::from("/* 1 1 */\r\n");
        for row in 0..32 {
            values += &format!("{}\r\n", (0..27).map(|column| if column == 9 && row % 2 == 0 { "1" } else { "0" }).collect::<Vec<_>>().join(" "));
        }
        let types = parse_map_info(values.as_bytes());
        assert_eq!(types.len(), 15);
        assert!(types.contains(&28) && !types.contains(&30) && !types.contains(&1));

        let mut state = GuildState { emblem_map_types: parse_map_info(&file), ..Default::default() };
        state.map_type(3);
        assert!(state.emblem_map);
    }
}
