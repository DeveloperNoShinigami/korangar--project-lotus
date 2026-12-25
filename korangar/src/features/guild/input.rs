//! Input events of the guild windows.

use std::io::Write;

use ragnarok_packets::{AccountId, CharacterId, EntityId, SkillId, SkillLevel, SkillType, TilePosition};

use super::state::{GuildCombo, GuildStatePathExt};
use super::windows::{
    GuildHelperWindow, GuildMessageWindow, GuildNameWindow, GuildSkillInfoWindow, GuildTipWindow, GuildWindow, skill_descript,
};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::graphics::ScreenPosition;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// Tells `kg_events` about a skill tab request (the live test's proof of the sent packet).
macro_rules! guild_skill_event {
    ($client:expr, $kind:literal, $($json:tt)+) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($kind, serde_json::json!($($json)+));
        }
    };
}

/// An event triggered through the guild windows, Alt+G, `/guild` or MCP (`InputEvent::Guild`).
#[derive(Clone, Debug)]
pub enum GuildInput {
    /// Alt+G (hotkey.lub MSI_HK_GUILDWND_ONOFF). Opens UIGuildTotalInfoWnd while in a guild.
    ToggleWindow,
    /// A tab of the guild window: 0 info .. 4 expel list send `CZ_REQ_GUILD_MENU`, 5 announcement is client-side.
    /// Gated on the 0x014E menu flags like the exe's tab click.
    SelectTab { tab: u8 },
    /// `/guild Name`: `CZ_REQ_MAKE_GUILD`.
    Create { name: String },
    /// Invite by name (`CZ_REQ_JOIN_GUILD2`).
    Invite { name: String },
    /// Invite a player in view (the right-click menu's `CZ_REQ_JOIN_GUILD`).
    InviteAccount { account_id: u32 },
    /// Answer the open invitation (UIJoinGuildAcceptWnd OK / cancel).
    Answer { accept: bool },
    /// Answer the open alliance request (UIAllyGuildAcceptWnd OK / cancel).
    AnswerAlly { accept: bool },
    Leave { reason: String },
    Expel { account_id: u32, character_id: u32, reason: String },
    /// Info tab "Disband": `CZ_REQ_DISORGANIZE_GUILD` with the guild name as key.
    Disband,
    Notice { subject: String, body: String },
    /// Upload a 24x24 BMP as the emblem (zlib-compressed `CZ_REGISTER_GUILD_EMBLEM_IMG`).
    Emblem { bitmap: Vec<u8> },
    /// Alliance / antagonist request to the guild of the player with that account id.
    Ally { account_id: u32 },
    Hostile { account_id: u32 },
    DeleteRelation { guild_id: u32, relation: u32 },
    /// `CZ_REG_CHANGE_GUILD_POSITIONINFO` for one position.
    SetPosition { position_id: u32, name: String, mode: u32, pay_rate: u32 },
    /// `CZ_REQ_CHANGE_MEMBERPOS` for one member.
    SetMemberPosition { account_id: u32, character_id: u32, position_id: u32 },
    CastleMove { castle_id: u8 },
    CastleInvestment { castle_id: u8 },
    /// UIGuildHelperWnd btn_help: toggles UIGuildTipWnd (0xD6).
    ToggleTip,
    /// UIGuildHelperWnd create_guild: toggles UICreateGuildWnd (0xD5).
    ToggleCreate,
    /// UIGuildHelperWnd btn_ok: closes 0xD6, 0xD5 and 0xD4.
    HelperOk,
    /// btn_close / btn_cancel / message box OK.
    Close { class: WindowClass },
    /// btn_ok (or Enter) of UICreateGuildWnd / the disband window with the typed name.
    NameOk { disband: bool },
    /// Disband with this key (`CZ_REQ_DISORGANIZE_GUILD`), MCP `disband`.
    DisbandNamed { name: String },
    /// Info tab emblem edit (button 0x10E).
    EmblemEdit,
    /// Announcement tab edit (button 0x10D).
    NoticeEdit,
    /// Member tab position button of a row.
    PositionDropdown { row: usize },
    /// A row of the open combo list.
    ComboPick { index: usize },
    CloseCombo,
    /// Member tab btn_ok: the waiting position changes (0x0155).
    ApplyPositions,
    /// Member tab login status checkbox.
    ToggleLoginSort,
    /// Info tab right button release (slot 30 from UIWindowMgr 0x63FED6, 0x5F6520) at window point `at`: the ally /
    /// antagonist row under it opens the menu.
    RelationMenu { at: (f32, f32) },
    /// Skill tab left (slot 22, 0x5F5E60) or right (slot 29, 0x5F6460) button down at window point `at`: selects the
    /// row under it ([+0x114]).
    SkillPress { at: (f32, f32) },
    /// Skill tab right button release (slot 30 0x5F6620 -> msg 0x31) at window point `at`: the menu of the selection.
    SkillMenu { at: (f32, f32) },
    /// Left button down on the skill bar's thumb (UIScrollBar slot 22 0x55E220, part 2) at window y `y`.
    SkillThumb { y: f32 },
    /// The mouse at window y `y` with the thumb held (UIScrollBar slot 24 0x55FAB0).
    SkillThumbMove { y: f32 },
    /// The left button is up: the thumb is let go.
    SkillThumbEnd,
    /// `kg_guild skill_info`: the description window of any guild skill id, as "View Skill Info" opens it (the server
    /// lists only its own guild skill tree).
    SkillInfo { skill_id: u16 },
    /// Skill tab skill_up button of shown row `row` (ids 0xE7.., 0x5F9E55).
    SkillUp { row: usize },
    /// Skill tab scroll (msg 7, 0x5F9F86) by `delta` rows.
    SkillScroll { delta: isize },
    /// Skill tab use button (0xB0, 0x5F9DF3).
    UseSkill,
    /// A click outside the guild window closes its relation / skill menu (UIWindowMgr 0xAA633C closes UIMenuWnd 0x12).
    CloseMenu,
    /// The world click that targets the waiting guild skill (an entity or a tile); a right click cancels.
    SkillClick {
        entity: Option<u32>,
        tile: Option<(u16, u16)>,
        cancel: bool,
    },
}

/// 0x5F6520: the relation row under window point (x, y): x in 201..=287, allies 157 < y < 205, antagonists
/// 231 < y < 279, 16 px rows; only rows with a relation count.
pub(crate) fn relation_row(at: (f32, f32), counts: [usize; 2]) -> Option<(u32, usize)> {
    let (x, y) = (at.0 as i32, at.1 as i32);
    if !(201..=287).contains(&x) {
        return None;
    }
    let (relation, top) = match y {
        158..=204 => (0, 157),
        232..=278 => (1, 231),
        _ => return None,
    };
    let row = ((y - top) / 16) as usize;
    (row < counts[relation as usize]).then_some((relation, row))
}

/// 0x5F7E6A: an emblem file above the emblem manager's limit (+0x30) shows MSI 3587 like a wrong size.
pub(crate) fn emblem_error(data: &[u8]) -> Option<u32> {
    let fits = data.len() <= super::state::EMBLEM_FILE_LIMIT
        && image::load_from_memory(data).is_ok_and(|image| image.width() == 24 && image.height() == 24);
    (!fits).then_some(3587)
}

/// `<client>\emblem\`, where the emblem edit looks for BMP / GIF files.
pub(crate) fn emblem_folder() -> std::path::PathBuf {
    std::env::current_dir().unwrap_or_default().join("emblem")
}

/// The BMP / GIF file names of the emblem folder, sorted.
fn emblem_files() -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(emblem_folder())
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| {
                    let lower = name.to_ascii_lowercase();
                    lower.ends_with(".bmp") || lower.ends_with(".gif")
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// The name check of UICreateGuildWnd OK: MSI 2080 for an empty name, MSI 2812 for an item link tag.
pub(crate) fn name_error(name: &str) -> Option<u32> {
    match name.is_empty() {
        true => Some(2080),
        false => (name.contains("</ITEML>") || name.contains("</iteml>")).then_some(2812),
    }
}

impl Client {
    /// `/guild Name` of the chat box. Returns `true` when the line was consumed.
    pub(crate) fn guild_chat_command(&mut self, text: &str) -> bool {
        let Some(name) = text.strip_prefix("/guild ") else {
            return false;
        };
        // The exe sent nothing for a quoted name (social.md section 4).
        let name = name.trim();
        if !name.is_empty() && !name.contains('"') {
            self.handle_guild_input(GuildInput::Create { name: name.to_owned() });
        }
        true
    }

    /// Shows tab `tab` (0..5); 0..4 ask the server for their data (`CZ_REQ_GUILD_MENU`).
    fn open_guild_tab(&mut self, tab: u8) {
        let guild = self.client_state.follow_mut(client_state().guild());
        guild.tab = tab.min(5);
        guild.combo = None;
        if tab < 5 {
            let _ = self.networking_system.request_guild_info(u32::from(tab));
        } else {
            // The announcement edit boxes start with the stored notice.
            guild.notice_subject_edit = guild.notice_subject.clone();
            guild.notice_body_edit = guild.notice_body.clone();
        }
    }

    fn toggle_window(&mut self, class: WindowClass, open: impl FnOnce(&mut Self)) {
        match self.interface.is_window_with_class_open(class) {
            true => self.interface.close_window_with_class(class),
            false => open(self),
        }
    }

    fn open_name_window(&mut self, disband: bool, at: Option<ScreenPosition>) {
        self.client_state.follow_mut(client_state().guild().name_edit()).clear();
        let (title, label) = match disband {
            true => (self.msg_text(2088), self.msg_text(2089)),
            false => (self.msg_text(2076), self.msg_text(2077)),
        };
        match (disband, at) {
            (true, _) => self.interface.open_window(GuildNameWindow::<true> { title, label }),
            (false, Some(at)) => self.interface.open_window_at(GuildNameWindow::<false> { title, label }, at),
            (false, None) => self.interface.open_window(GuildNameWindow::<false> { title, label }),
        }
    }

    /// A message box of the guild (0x62E260); an open one is replaced.
    pub(crate) fn guild_message(&mut self, text: String, title: &str, size: (f32, f32)) {
        self.interface.close_window_with_class(WindowClass::GuildMessage);
        self.interface.open_window(GuildMessageWindow {
            title: title.to_owned(),
            text,
            size,
        });
    }

    /// Handles one `InputEvent::Guild`.
    pub(crate) fn handle_guild_input(&mut self, event: GuildInput) {
        let guild_id = self.client_state.follow(client_state().guild()).id;
        let own_account = AccountId(self.guild_account_id());
        let own_character = CharacterId(self.guild_character_id());
        match event {
            GuildInput::ToggleWindow => {
                if self.client_state.try_follow(this_entity()).is_none() {
                    return;
                }
                if guild_id == 0 {
                    // Without a guild Alt+G (0x63E9BD) toggles UIGuildHelperWnd.
                    self.toggle_window(WindowClass::GuildHelper, |client| {
                        let (title, text) = (client.msg_text(2074), client.msg_text(2075));
                        client.interface.open_window(GuildHelperWindow { title, text });
                    });
                } else if self.interface.is_window_with_class_open(WindowClass::Guild) {
                    self.interface.close_window_with_class(WindowClass::Guild);
                } else {
                    let texts = super::windows::guild_texts(|id| self.msg_text(id));
                    self.interface.open_window(GuildWindow { texts });
                    let _ = self.networking_system.guild_check_master();
                    // 0x3B opens the saved tab's window without the 0x45 flag check.
                    let tab = self.client_state.follow(client_state().guild()).tab;
                    self.open_guild_tab(tab);
                }
            }
            GuildInput::SelectTab { tab } => {
                // SendMsg 0x45 (0x5FA5A9, jump table 0x5FA740): Member / Position / Expel List / Announcement open only
                // when their 0x014E bit is set; Info and Skill always. A refused tab does nothing.
                const MASKS: [u32; 6] = [0, 0x01, 0x02, 0, 0x10, 0x80];
                let tab = tab.min(5);
                let flags = self.client_state.follow(client_state().guild()).menu_flags;
                if MASKS[usize::from(tab)] & !flags == 0 {
                    self.open_guild_tab(tab);
                }
            }
            GuildInput::Create { name } => {
                let _ = self.networking_system.create_guild(own_character, name);
            }
            GuildInput::Invite { name } => {
                let _ = self.networking_system.invite_to_guild_by_name(name);
            }
            GuildInput::InviteAccount { account_id } => {
                let _ = self
                    .networking_system
                    .invite_to_guild(AccountId(account_id), own_account, own_character);
            }
            GuildInput::Answer { accept } => {
                self.interface.close_window_with_class(WindowClass::GuildAccept);
                if let Some((invite_id, _)) = self.client_state.follow_mut(client_state().guild().invite()).take() {
                    let _ = self.networking_system.answer_guild_invite(invite_id, accept);
                }
            }
            GuildInput::AnswerAlly { accept } => {
                self.interface.close_window_with_class(WindowClass::GuildAllyAccept);
                if let Some((inviter, _)) = self.client_state.follow_mut(client_state().guild().ally_invite()).take() {
                    let _ = self.networking_system.answer_guild_alliance(AccountId(inviter), accept);
                }
            }
            GuildInput::Leave { reason } => {
                let _ = self.networking_system.leave_guild(guild_id, own_account, own_character, reason);
            }
            GuildInput::Expel {
                account_id,
                character_id,
                reason,
            } => {
                let _ = self
                    .networking_system
                    .expel_guild_member(guild_id, AccountId(account_id), CharacterId(character_id), reason);
            }
            GuildInput::Disband => {
                // Info tab disband (button 0x1B9): the storage warning MSI 2564 and the disband window (0xD7).
                let warning = self.msg_text(2564);
                self.guild_message(warning, "Message", (280.0, 120.0));
                self.open_name_window(true, None);
            }
            GuildInput::DisbandNamed { name } => {
                let _ = self.networking_system.disband_guild(name);
            }
            GuildInput::ToggleTip => self.toggle_window(WindowClass::GuildTip, |client| {
                let title = client.msg_text(2078);
                client.interface.open_window(GuildTipWindow { title });
            }),
            // 0x5F7763: 0xD5 opens 2 px right of the helper, top aligned (Move(helper x + w + 2, helper y)).
            GuildInput::ToggleCreate => self.toggle_window(WindowClass::GuildCreate, |client| {
                let at = client
                    .interface
                    .windows_info()
                    .into_iter()
                    .find(|(class, ..)| *class == Some(WindowClass::GuildHelper))
                    .map(|(_, _, helper)| ScreenPosition {
                        left: helper.left + helper.width + 2.0,
                        top: helper.top,
                    });
                client.open_name_window(false, at);
            }),
            GuildInput::HelperOk => {
                for class in [WindowClass::GuildTip, WindowClass::GuildCreate, WindowClass::GuildHelper] {
                    self.interface.close_window_with_class(class);
                }
            }
            GuildInput::Close { class } => self.interface.close_window_with_class(class),
            GuildInput::NameOk { disband } => {
                let name = self.client_state.follow(client_state().guild().name_edit()).clone();
                if let Some(error) = name_error(&name) {
                    self.guild_line(error, super::network::RED, ChatChannel::System, 0);
                } else if disband {
                    // SendMsg 0x6A, then 0xD7 closes.
                    let _ = self.networking_system.disband_guild(name);
                    self.interface.close_window_with_class(WindowClass::GuildDisband);
                } else {
                    // SendMsg 0x70; the window stays open until 0x0167 0.
                    let _ = self.networking_system.create_guild(own_character, name);
                }
            }
            GuildInput::EmblemEdit => {
                let files = emblem_files();
                if files.is_empty() {
                    self.client_state.follow_mut(client_state().guild().combo()).take();
                    let text = self.msg_text(3037);
                    self.guild_message(text, "Caution", (280.0, 120.0));
                } else {
                    self.client_state
                        .follow_mut(client_state().guild().combo())
                        .replace(GuildCombo::Emblem(files));
                }
            }
            GuildInput::NoticeEdit => {
                // 0x5F95A0: the bad-word filter (0x66EBE0) over subject, then body: MSI 14 in "Message" 280x120.
                let guild = self.client_state.follow(client_state().guild());
                let words = super::manner::words(&self.game_file_loader);
                if super::manner::notice_has_bad_word(&guild.notice_subject_edit, &guild.notice_body_edit, words) {
                    let text = self.msg_text(14);
                    self.guild_message(text, "Message", (280.0, 120.0));
                } else if guild.is_master {
                    let (subject, body) = (guild.notice_subject_edit.clone(), guild.notice_body_edit.clone());
                    let _ = self.networking_system.change_guild_notice(guild_id, subject, body);
                }
            }
            GuildInput::PositionDropdown { row } => {
                let combo = self.client_state.follow_mut(client_state().guild().combo());
                *combo = match combo {
                    Some(GuildCombo::Position { row: open }) if *open == row => None,
                    _ => Some(GuildCombo::Position { row }),
                };
            }
            GuildInput::CloseCombo => {
                self.client_state.follow_mut(client_state().guild().combo()).take();
            }
            GuildInput::ComboPick { index } => {
                let guild = self.client_state.follow_mut(client_state().guild());
                match guild.combo.take() {
                    Some(GuildCombo::Emblem(files)) => {
                        if let Some(file) = files.get(index) {
                            self.pick_emblem(file);
                        }
                    }
                    Some(GuildCombo::Position { row }) => {
                        let mut positions: Vec<u32> = guild.positions.iter().map(|position| position.position_id).collect();
                        positions.sort();
                        let member = guild.member_rows().get(row).map(|member| (member.account_id, member.character_id));
                        if let (Some((account_id, character_id)), Some(&position_id)) = (member, positions.get(index)) {
                            guild.pending_positions.retain(|(account, ..)| *account != account_id);
                            guild.pending_positions.push((account_id, character_id, position_id));
                        }
                    }
                    // msg 0x30 (0x5F7845): tag 0x1B is the row-th guild of that relation (of at most 3): 0x0183.
                    Some(GuildCombo::Relation { relation, row, .. }) => {
                        let guild_id = guild
                            .relations
                            .iter()
                            .filter(|entry| entry.relation == relation)
                            .take(3)
                            .nth(row)
                            .map(|entry| entry.guild_id);
                        if let Some(guild_id) = guild_id
                            && index == 0
                        {
                            let _ = self.networking_system.delete_guild_relation(guild_id, relation);
                        }
                    }
                    // msg 0x30 (0x5FA290): item type 3 opens UISkillDescribeWnd. Type 0xE (window 0x37) is never added.
                    Some(GuildCombo::Skill { .. }) => {
                        if index == 0 {
                            self.open_skill_info();
                        }
                    }
                    None => {}
                }
            }
            GuildInput::SkillPress { at } => {
                let guild = self.client_state.follow_mut(client_state().guild());
                let rows = guild.skill_rows().len();
                guild.skill_selected = super::state::skill_row_at(at, guild.skill_scroll, rows);
            }
            GuildInput::SkillMenu { at } => {
                // msg 0x31 (0x5FA0BB): an open menu closes; MSI 322 is added while a row is selected, and the menu
                // opens at the mouse + 1 when it has an item.
                let guild = self.client_state.follow_mut(client_state().guild());
                if matches!(guild.combo, Some(GuildCombo::Skill { .. })) {
                    guild.combo = None;
                }
                if guild.skill_selected.is_some() {
                    guild.combo = Some(GuildCombo::Skill {
                        at: (at.0 + 1.0, at.1 + 1.0),
                    });
                }
            }
            GuildInput::SkillThumb { y } => {
                *self.client_state.follow_mut(client_state().guild().skill_thumb()) = Some((y, 0));
            }
            GuildInput::SkillThumbMove { y } => {
                // 0x55FAB0: the change to the target row goes to msg 7, which returns the rows it applied after the
                // clamp (0x5F6DF0); [+0x94] adds them.
                let guild = self.client_state.follow_mut(client_state().guild());
                let rows = guild.skill_rows().len();
                if let Some((grab, applied)) = guild.skill_thumb
                    && let Some(target) = super::state::skill_thumb_target(y.floor() as i32 - grab.floor() as i32, rows)
                    && target != applied
                {
                    let old = guild.skill_scroll;
                    guild.skill_scroll = super::state::clamp_skill_scroll(old as isize + target - applied, rows);
                    guild.skill_thumb = Some((grab, applied + guild.skill_scroll as isize - old as isize));
                }
            }
            GuildInput::SkillThumbEnd => {
                *self.client_state.follow_mut(client_state().guild().skill_thumb()) = None;
            }
            GuildInput::SkillInfo { skill_id } => self.show_skill_info(skill_id),
            GuildInput::CloseMenu => {
                let combo = self.client_state.follow_mut(client_state().guild().combo());
                if matches!(combo, Some(GuildCombo::Relation { .. } | GuildCombo::Skill { .. })) {
                    *combo = None;
                }
            }
            GuildInput::SkillUp { row } => {
                // 0x5F9E55: needs skill points; the row's skill goes to game mode msg 0x43 -> 0x0112.
                let guild = self.client_state.follow(client_state().guild());
                let skill_id = guild
                    .skill_rows()
                    .get(guild.skill_scroll + row)
                    .filter(|_| guild.skill_point != 0)
                    .map(|skill| skill.skill_id);
                if let Some(skill_id) = skill_id {
                    let _ = self.networking_system.level_up_skill(SkillId(skill_id));
                    guild_skill_event!(self, "guild_skill_up", { "skill_id": skill_id });
                }
            }
            GuildInput::SkillScroll { delta } => {
                let guild = self.client_state.follow_mut(client_state().guild());
                let rows = guild.skill_rows().len();
                guild.skill_scroll = super::state::clamp_skill_scroll(guild.skill_scroll as isize + delta, rows);
                guild_skill_event!(self, "guild_skill_scroll", { "delta": delta, "scroll": self.client_state.follow(client_state().guild()).skill_scroll });
            }
            GuildInput::UseSkill => {
                // 0x5F9DF3: a selected learned skill goes to self msg 0x3A (0x5FA333), which sends game mode msg 0x71
                // with level 0x8563C0(id): 0 for guild ids (their table +0x6B0 is never written; rAthena raises a
                // level below 1 to 1). Msg 0x71 (0x78FE8E) first cancels a waiting skill (msg 0x47), then by type:
                // 4 casts at once on the own character (msg 0x45), 1 / 2 / 16 / 32 wait for the target click (msg
                // 0x48), 0 (passive) does nothing.
                let guild = self.client_state.follow_mut(client_state().guild());
                guild.skill_target = None;
                let rows = guild.skill_rows();
                let pending = guild
                    .skill_selected
                    .and_then(|index| rows.get(index))
                    .filter(|skill| skill.level != 0)
                    .map(|skill| (skill.skill_id, 0, skill.kind));
                match pending.and_then(|pending| Some((pending, super::guild_skill_type(pending.2)?))) {
                    Some((pending, SkillType::SelfCast)) => self.cast_guild_skill(pending, None, None),
                    Some((_, SkillType::Passive)) | None => {}
                    Some((pending, _)) => *self.client_state.follow_mut(client_state().guild().skill_target()) = Some(pending),
                }
            }
            GuildInput::SkillClick { entity, tile, cancel } => {
                if let Some(pending) = self.client_state.follow_mut(client_state().guild().skill_target()).take()
                    && !cancel
                {
                    self.cast_guild_skill(pending, entity, tile);
                }
            }
            GuildInput::ApplyPositions => {
                let guild = self.client_state.follow_mut(client_state().guild());
                if guild.is_master && !guild.pending_positions.is_empty() {
                    let entries = std::mem::take(&mut guild.pending_positions)
                        .into_iter()
                        .map(|(account_id, character_id, position_id)| ragnarok_packets::GuildMemberPositionEntry {
                            account_id: AccountId(account_id),
                            character_id: CharacterId(character_id),
                            position_id,
                        })
                        .collect();
                    let _ = self.networking_system.change_guild_member_positions(entries);
                }
            }
            GuildInput::ToggleLoginSort => {
                let login_sort = self.client_state.follow_mut(client_state().guild().login_sort());
                *login_sort = !*login_sort;
            }
            GuildInput::RelationMenu { at } => {
                // 0x5F6520 resets both selections and closes an open menu; msg 0x31 (0x5F7937) adds MSI 351 "Delete"
                // only for the master and opens UIMenuWnd 0x12 at the mouse + 1 when it has an item.
                let guild = self.client_state.follow_mut(client_state().guild());
                if matches!(guild.combo, Some(GuildCombo::Relation { .. })) {
                    guild.combo = None;
                }
                let counts = [0, 1].map(|relation| guild.relations.iter().filter(|entry| entry.relation == relation).count().min(3));
                if let Some((relation, row)) = relation_row(at, counts)
                    && guild.is_master
                {
                    guild.combo = Some(GuildCombo::Relation {
                        relation,
                        row,
                        at: (at.0 + 1.0, at.1 + 1.0),
                    });
                }
            }
            GuildInput::Notice { subject, body } => {
                let _ = self.networking_system.change_guild_notice(guild_id, subject, body);
            }
            GuildInput::Emblem { bitmap } => {
                let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                if encoder.write_all(&bitmap).is_ok()
                    && let Ok(data) = encoder.finish()
                {
                    let _ = self.networking_system.change_guild_emblem(data);
                }
            }
            GuildInput::Ally { account_id } => {
                let _ = self
                    .networking_system
                    .request_guild_alliance(AccountId(account_id), own_account, own_character);
            }
            GuildInput::Hostile { account_id } => {
                let _ = self.networking_system.request_guild_hostility(AccountId(account_id));
            }
            GuildInput::DeleteRelation { guild_id, relation } => {
                let _ = self.networking_system.delete_guild_relation(guild_id, relation);
            }
            GuildInput::SetPosition {
                position_id,
                name,
                mode,
                pay_rate,
            } => {
                let ranking = position_id;
                let _ = self.networking_system.change_guild_positions(vec![ragnarok_packets::GuildPositionInfoEntry {
                    position_id,
                    mode,
                    ranking,
                    pay_rate,
                    name,
                }]);
            }
            GuildInput::SetMemberPosition {
                account_id,
                character_id,
                position_id,
            } => {
                let _ = self
                    .networking_system
                    .change_guild_member_positions(vec![ragnarok_packets::GuildMemberPositionEntry {
                        account_id: AccountId(account_id),
                        character_id: CharacterId(character_id),
                        position_id,
                    }]);
            }
            GuildInput::CastleMove { castle_id } => {
                let _ = self.networking_system.move_to_guild_castle(castle_id);
            }
            GuildInput::CastleInvestment { castle_id } => {
                let _ = self.networking_system.request_guild_castle_investment(castle_id);
            }
        }
    }

    /// The pick of the emblem list (0x5F7CB7): `..\..\emblem\<file>` must be 24x24 (else MSI 3587), then the file is
    /// compressed and sent (0x0153).
    fn pick_emblem(&mut self, file: &str) {
        let data = std::fs::read(emblem_folder().join(file)).unwrap_or_default();
        match emblem_error(&data) {
            None => self.handle_guild_input(GuildInput::Emblem { bitmap: data }),
            Some(error) => {
                let text = self.msg_text(error);
                self.guild_message(text, "Message", (280.0, 120.0));
            }
        }
    }

    /// "View Skill Info" of the selected skill: MakeWindow 0x2E, then msg 0x3D (0x5A7000), which does nothing when that
    /// skill is already shown.
    fn open_skill_info(&mut self) {
        let guild = self.client_state.follow(client_state().guild());
        let rows = guild.skill_rows();
        if let Some(skill_id) = guild.skill_selected.and_then(|index| rows.get(index)).map(|skill| skill.skill_id) {
            self.show_skill_info(skill_id);
        }
    }

    fn show_skill_info(&mut self, skill_id: u16) {
        let guild = self.client_state.follow(client_state().guild());
        let shown = guild.skill_info == Some(skill_id);
        if shown && self.interface.is_window_with_class_open(WindowClass::GuildSkillInfo) {
            return;
        }
        self.interface.close_window_with_class(WindowClass::GuildSkillInfo);
        // [0x113521C]: the player's job.
        let job = self.client_state.try_follow(this_entity()).map_or(0, |player| player.get_job_id().0);
        let text = skill_descript(&self.game_file_loader, job, skill_id);
        self.interface.open_window(GuildSkillInfoWindow { text });
        *self.client_state.follow_mut(client_state().guild().skill_info()) = Some(skill_id);
    }

    /// Casts a guild skill of the use button on an entity / tile per its type (game mode msg 0x45 / the 0x48 aim).
    fn cast_guild_skill(&mut self, (skill_id, level, kind): (u16, u16, u32), entity: Option<u32>, tile: Option<(u16, u16)>) {
        let own = self.client_state.try_follow(this_entity()).map(|player| player.get_entity_id());
        let (skill_id, level) = (SkillId(skill_id), SkillLevel(level));
        let target = match super::guild_skill_type(kind) {
            None | Some(SkillType::Passive) => return,
            Some(SkillType::SelfCast) => own,
            Some(SkillType::Attack) => entity.map(EntityId),
            Some(SkillType::Support) => entity.map(EntityId).or(own),
            Some(SkillType::Ground | SkillType::Trap) => {
                if let Some((x, y)) = tile {
                    let _ = self.networking_system.cast_ground_skill(skill_id, level, TilePosition { x, y });
                    guild_skill_event!(self, "guild_skill_use", { "skill_id": skill_id.0, "level": level.0, "tile": [x, y] });
                }
                return;
            }
        };
        if let Some(target) = target {
            let _ = self.networking_system.cast_skill(skill_id, level, target);
            guild_skill_event!(self, "guild_skill_use", { "skill_id": skill_id.0, "level": level.0, "target": target.0 });
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn checks_the_guild_name() {
        assert_eq!(super::name_error(""), Some(2080));
        assert_eq!(super::name_error("a</ITEML>"), Some(2812));
        assert_eq!(super::name_error("a</iteml>"), Some(2812));
        assert_eq!(super::name_error("Lotus"), None);
    }

    #[test]
    fn casts_guild_skills_by_type() {
        use ragnarok_packets::SkillType;

        use crate::features::guild::guild_skill_type;
        assert_eq!(guild_skill_type(0), None);
        assert_eq!(guild_skill_type(3), None);
        assert_eq!(guild_skill_type(1), Some(SkillType::Attack));
        assert_eq!(guild_skill_type(2), Some(SkillType::Ground));
        assert_eq!(guild_skill_type(4), Some(SkillType::SelfCast));
        assert_eq!(guild_skill_type(16), Some(SkillType::Support));
        assert_eq!(guild_skill_type(32), Some(SkillType::Trap));
    }

    #[test]
    fn finds_the_relation_row() {
        use super::relation_row;
        assert_eq!(relation_row((240.0, 160.0), [1, 0]), Some((0, 0)));
        assert_eq!(relation_row((240.0, 175.0), [1, 0]), None);
        assert_eq!(relation_row((240.0, 175.0), [2, 0]), Some((0, 1)));
        assert_eq!(relation_row((240.0, 239.0), [0, 1]), Some((1, 0)));
        assert_eq!(relation_row((200.0, 239.0), [0, 1]), None);
        assert_eq!(relation_row((288.0, 239.0), [0, 1]), None);
        assert_eq!(relation_row((240.0, 157.0), [3, 3]), None);
        assert_eq!(relation_row((240.0, 205.0), [3, 3]), None);
    }

    #[test]
    fn limits_the_emblem_file() {
        let mut bitmap = Vec::new();
        image::RgbImage::new(24, 24)
            .write_to(&mut std::io::Cursor::new(&mut bitmap), image::ImageFormat::Bmp)
            .unwrap();
        assert_eq!(super::emblem_error(&bitmap), None);
        let mut large = bitmap.clone();
        large.resize(super::super::state::EMBLEM_FILE_LIMIT, 0);
        assert_eq!(super::emblem_error(&large), None);
        large.push(0);
        assert_eq!(super::emblem_error(&large), Some(3587));
        let mut small = Vec::new();
        image::RgbImage::new(16, 16)
            .write_to(&mut std::io::Cursor::new(&mut small), image::ImageFormat::Bmp)
            .unwrap();
        assert_eq!(super::emblem_error(&small), Some(3587));
    }
}
