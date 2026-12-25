//! Input of the player right-click menu: the right button trigger (CGameMode 0x77AC70 -> builder 0x773F70), the rows
//! (0x7744CE) and the command dispatch (mode msg 0x18, 0x78BA54).

use std::sync::atomic::{AtomicIsize, Ordering};

use korangar_interface::layout::MouseButton;
use korangar_networking::MessageColor;
use ragnarok_packets::{AccountId, JobId};

use super::exe_table::{self, PlayerMenuExe, sprintf};
use super::prohibit::{self, Erase, ProhibitRecord};
use super::state::PlayerMenuStatePathExt;
use super::windows::{self, ProhibitListWindow};
use super::{MenuCommand, MenuContext, menu_commands};
use crate::Client;
use crate::features::chat::{ChatChannel, TalkInput, TalkStatePathExt};
use crate::features::friends::{FriendsInput, FriendsStatePathExt};
use crate::features::guild::GuildInput;
use crate::features::guild::state::atoi;
use crate::features::party::windows::MenuWindow;
use crate::features::party::PartyInput;
use crate::features::trade::TradeInput;
use crate::features::vending::VendingStatePathExt;
use crate::graphics::{PickerTarget, ScreenPosition};
use crate::input::{InputEvent, InputReport};
use crate::interface::windows::{AmountBox, ChatWindowStatePathExt, LoginWindowStatePathExt, WindowClass};
use crate::loaders::ClientInfoPathExt;
use crate::state::skills::SkillTreePathExt;
use crate::state::{ClientStatePathExt, client_state, this_entity, this_player};
use crate::world::{EntityType, IsBabyJob};

/// The row under the mouse of the open player menu (UIMenuWnd +0x98, -1 = none), published by its layout.
static HOVER: AtomicIsize = AtomicIsize::new(-1);

/// msgstringtable 1923 colour of 0x78BB36 and "C-Code copied to clipboard" 0x64FFFF (COLORREF) of 0x78C49B.
const WHITE: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 255 };
const CODE_COLOR: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 100 };

/// An event of the player menu (`InputEvent::PlayerMenu`).
#[derive(Clone, Debug)]
pub enum PlayerMenuInput {
    /// Right button down over the world (RBtnDown position mode +0xE4 / +0xE8).
    Press { left: f32, top: f32 },
    /// Right button up over an entity.
    Open { entity_id: u32, left: f32, top: f32 },
    /// Left button up over the menu (LBtnUp 0x597260): the hovered row acts.
    Release,
    /// Run a row's command for the open menu's target.
    Command(MenuCommand),
    /// OK of the GM align box (button 0xB0: atoi of the edit, then mode msg 0x97 / 0x98).
    AlignConfirm,
    /// Tab of the viewed equipment window ([+0xCC]).
    ViewTab(usize),
    /// The arrow or the invisible button of the chat block list was released (control id 0x104): the popup opens.
    ProhibitPopup,
    /// A row of that popup was released (msg 0x27, index 0 mute / 1 unmute / 2 decrease).
    ProhibitPick(usize),
    /// A press elsewhere in the chat block list closes the popup.
    ProhibitDismiss,
}

/// The events of this frame's mouse buttons. `interface_hovered`: a window is under the mouse; `menu_hovered`: it is
/// the menu window (0x12); `shift`: either shift key (GetAsyncKeyState(0x10) at 0x773FD0).
pub fn pointer_events(report: &InputReport, interface_hovered: bool, menu_hovered: bool, shift: bool) -> Vec<PlayerMenuInput> {
    let (left, top) = (report.mouse_position.left, report.mouse_position.top);
    let mut events = Vec::new();
    if matches!(report.mouse_click, Some(MouseButton::Right | MouseButton::DoubleRight)) && !interface_hovered {
        events.push(PlayerMenuInput::Press { left, top });
    }
    // 0x773FB3: right button released, left not held, no Shift, no window under the mouse, an entity picked.
    if report.right_mouse_button_released
        && !report.left_mouse_button_down
        && !interface_hovered
        && !shift
        && let PickerTarget::Entity(entity_id) = report.mouse_target
    {
        events.push(PlayerMenuInput::Open {
            entity_id: entity_id.0,
            left,
            top,
        });
    }
    // ponytail: a left and a right release in the same frame count as the right one only; a separate left
    // release flag on `InputReport` if that ever matters.
    if report.mouse_button_released && !report.right_mouse_button_released && menu_hovered {
        events.push(PlayerMenuInput::Release);
    }
    // The chat block list (0x67): its popup rows and its arrow also act on the release (combo 0x55E5C0, button 0x52F7B0).
    if report.mouse_button_released && !report.right_mouse_button_released {
        if let Some(row) = windows::take_popup_hover() {
            events.push(PlayerMenuInput::ProhibitPick(row));
        } else if windows::take_button_release() {
            events.push(PlayerMenuInput::ProhibitPopup);
        }
    }
    events
}

/// EFST_UNKNOWN_NAME: the status icon id whose message sets actor +0x2FC (0x75C4E9).
const EFST_UNKNOWN_NAME: u16 = 672;

/// 0x774684-0x774699 (also 0x77293A, 0x773205): `[actor+0x2FC] == 1 && ([world+0x48] == 1 || [world+0x4C] == 1)`.
fn masked(unknown_name: bool, world_48: bool, world_4c: bool) -> bool {
    unknown_name && (world_48 || world_4c)
}

/// 0x8699B0: a player job (novice .. 30, 4001 .. 5999).
fn player_job(job: u16) -> bool {
    job <= 30 || (4001..=5999).contains(&job)
}

/// Move 0x5809F0: a menu that would leave the screen flips above (`y += -2 - height`) and then left of
/// (`x += -2 - width`) the mouse. `position` is the mouse + 1 (0x7750B0), sizes in pixels.
fn flip_at_edges((x, y): (f32, f32), (width, height): (f32, f32), (screen_width, screen_height): (f32, f32)) -> (f32, f32) {
    let y = if y > screen_height - height { y - 2.0 - height } else { y };
    let x = if x > screen_width - width { x - 2.0 - width } else { x };
    (x, y)
}

/// 0x88DB00(GID): own base level >= 70 ([0x1135240]), own job not IsDwarf (0x883960 on 0x8539E0), skill 336 learned
/// ([0x1138CD4]), the target actor in view (0x875CD0), the target in the own party (0x855A10), its level <= 50
/// (actor +0x214), and the GID itself not IsDwarf (0x88DBD8) and not 4001 .. 4021 (0x88DBE7). The exe never looks at the
/// target's job: both last checks run on the GID.
fn adoption_allowed(own_level: usize, own_baby: bool, skill: bool, target_in_view: bool, target_in_party: bool, target_level: u16, gid_baby: bool, gid: u32) -> bool {
    own_level >= 70 && !own_baby && skill && target_in_view && target_in_party && target_level <= 50 && !gid_baby && !(4001..=4021).contains(&gid)
}

impl Client {
    /// Handles one `InputEvent::PlayerMenu`.
    pub(crate) fn handle_player_menu_input(&mut self, event: PlayerMenuInput) {
        match event {
            PlayerMenuInput::Press { left, top } => {
                *self.client_state.follow_mut(client_state().player_menu().press()) = Some((left, top));
            }
            PlayerMenuInput::Open { entity_id, left, top } => {
                // 0x77446C: the RBtnDown position must equal the mouse (no drag).
                if self.client_state.follow_mut(client_state().player_menu().press()).take() == Some((left, top)) {
                    // w4-r19-pets: the own pet has its own menu (info, feed, performance, accessory, egg).
                    match self.pets_is_own_pet(entity_id) {
                        true => self.pets_open_menu(left, top),
                        false => self.open_player_menu(entity_id, left, top),
                    }
                }
            }
            PlayerMenuInput::Release => {
                // ponytail: one static for the single menu slot; a separator or -1 leaves the menu open (0x597260).
                let Ok(index) = usize::try_from(HOVER.swap(-1, Ordering::Relaxed)) else {
                    return;
                };
                let command = self.client_state.follow(client_state().player_menu().rows()).get(index).copied().flatten();
                if let Some(command) = command {
                    self.player_menu_command(command);
                }
            }
            PlayerMenuInput::Command(command) => self.player_menu_command(command),
            PlayerMenuInput::AlignConfirm => self.player_menu_align_confirm(),
            // [+0xCC]: the active tab picks the item list of the slots and of the doll (0x57E840).
            PlayerMenuInput::ViewTab(tab) => {
                let state = self.client_state.follow_mut(client_state().player_menu());
                if let Some(key) = state.viewed_keys.get(tab) {
                    state.viewed_key = *key;
                    state.viewed_tab = tab;
                }
            }
            PlayerMenuInput::ProhibitPopup => {
                // 0x5A3621: MakeWindow(0x1A) (re-created and refilled when it is already open), row 0 highlighted.
                windows::reset_popup();
                *self.client_state.follow_mut(client_state().player_menu().prohibit_popup()) = true;
            }
            PlayerMenuInput::ProhibitPick(row) => self.player_menu_prohibit_pick(row),
            PlayerMenuInput::ProhibitDismiss => *self.client_state.follow_mut(client_state().player_menu().prohibit_popup()) = false,
        }
    }

    /// Whether `account_id` is in the `<aid>` (0xB05DA0, [0x1226A34]) or `<yellow>` (0xB05DE0, [0x12269EC]) GM list of
    /// the selected clientinfo service.
    pub(crate) fn player_menu_gm(&self, account_id: u32, yellow: bool) -> bool {
        let service_id = *self.client_state.follow(client_state().login_window().selected_service());
        self.client_state
            .follow(client_state().client_info().services())
            .iter()
            .find(|service| service.service_id() == service_id)
            .is_some_and(|service| {
                let list = match yellow {
                    true => &service.game_master_yellow_ids,
                    false => &service.game_master_accounts,
                };
                list.iter().any(|gm| gm.account_id == Some(account_id as i32))
            })
    }

    /// Own actor option (vcall +0x34 of the own actor).
    fn player_menu_own_option(&self) -> u32 {
        self.client_state
            .try_follow(this_entity())
            .map_or(0, |entity| entity.get_common().look.options)
    }

    /// The builder 0x773F70 for a player target: preconditions 0x77446C, rows 0x7744CE, Move(mouse + 1) 0x7750B0.
    fn open_player_menu(&mut self, entity_id: u32, left: f32, top: f32) {
        // 0x77ADF3 ([0xEE8A30] = mgr + 0x268, the trade window 0x1F) and 0x774013 ([0xEE8A38] = mgr + 0x270, the storage
        // window 0x21): no menu while either is open.
        if self.interface.is_window_with_class_open(WindowClass::Exchange) || self.interface.is_window_with_class_open(WindowClass::Storage) {
            return;
        }
        let own = self.own_account_id();
        let own_gm = self.player_menu_gm(own, false);
        if entity_id == own {
            return;
        }
        let Some((job, object_type, name)) = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id().0 == entity_id && entity.get_entity_type() == EntityType::Player)
            .map(|entity| {
                let common = entity.get_common();
                (common.job_id.0, common.look.object_type, entity.get_details().cloned().unwrap_or_default())
            })
        else {
            return;
        };
        // 0x8699B0 player job, 0x890430 object types 1 / 6 / 12, a name unless GM.
        if !player_job(job) || matches!(object_type, 1 | 6 | 12) || (name.is_empty() && !own_gm) {
            return;
        }

        // The name the rows show (0x774636-0x7746AB); the commands fetch the real one by GID again (0x76EA10).
        let exe = self.player_menu_exe();
        let label_name = match self.player_menu_masked(entity_id) {
            true => exe.masked_name.text.clone(),
            false => name.clone(),
        };
        let (character_id, level) = self
            .client_state
            .follow(client_state().player_menu().entities())
            .get(&entity_id)
            .copied()
            .unwrap_or_default();
        let party = self.client_state.follow(client_state().party());
        let party_leader = party.member(own).is_some_and(|member| member.leader);
        let target_in_party = party.members.iter().any(|member| member.name == name);
        let guild = self.client_state.follow(client_state().guild());
        let target_guild = guild.players.get(&entity_id).map_or(0, |player| player.guild_id);
        let context = MenuContext {
            own_gm,
            hidden: self.player_menu_own_option() & 0x6 != 0,
            party_leader,
            target_in_party,
            adoption: self.player_menu_adoption(entity_id, target_in_party, level),
            guild_id: guild.id,
            invite_right: guild.invite_right,
            guild_master: guild.is_master,
            target_guild,
            target_gm: self.player_menu_gm(entity_id, false),
            target_friend: self
                .client_state
                .follow(client_state().friends().list())
                .iter()
                .any(|friend| friend.name == name),
            blocked: self.client_state.follow(client_state().chat().ignore_list()).contains(&name),
            vending: self.player_menu_target_vending(entity_id),
            c_code: true,
        };
        let commands = menu_commands(&context);
        if commands.is_empty() {
            return;
        }

        // 0x875630(GID): the records of this server and this actor; -1 (actor not in view) cannot happen here, the
        // menu opened on the actor.
        let server_name = self.player_menu_server_name();
        let record_count = prohibit::count(self.client_state.follow(client_state().player_menu().prohibit()), &server_name, entity_id);
        let rows = commands
            .iter()
            .map(|row| {
                row.map(|command| {
                    let label = match (command, command.label()) {
                        (_, Some(id)) => self
                            .msg_text(id)
                            .replacen("%s", &label_name, 1)
                            .replacen("%d", &record_count.to_string(), 1),
                        // 0xD32F1C with the selected server's name [0x1138DAC] (not the character's, see player-menu.md);
                        // 0xD32F30 + the code of 0x8506B0.
                        (MenuCommand::CopyGid, None) => sprintf(&exe.gid_row.text, &[&server_name, &entity_id, &label_name]),
                        _ => format!("{}{}", exe.c_code_row.text, crate::features::chat::character_code(character_id)),
                    };
                    (label, InputEvent::PlayerMenu(PlayerMenuInput::Command(command)))
                })
            })
            .collect();
        let menu = MenuWindow {
            rows,
            release: Some(&HOVER),
            class: WindowClass::PartyMenu,
        };

        // Move 0x5809F0: flipped above / left of the mouse when it would leave the screen.
        // The mouse is in screen pixels, the menu is placed and measured in interface pixels.
        let factor = self.interface_factor();
        let (x, y) = flip_at_edges((left / factor + 1.0, top / factor + 1.0), menu.size(), self.quest_screen());

        self.interface.close_window_with_class(WindowClass::PartyMenu);
        let state = self.client_state.follow_mut(client_state().player_menu());
        state.target = entity_id;
        state.target_name = name;
        state.rows = commands;
        HOVER.store(-1, Ordering::Relaxed);
        self.interface.open_window_at(menu, ScreenPosition { left: x, top: y });

        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("player_menu", serde_json::json!({ "target": entity_id, "left": x, "top": y }));
        }
    }

    /// 0x88DB00(GID), see [`adoption_allowed`]. The target actor is in view (the menu opened on it).
    fn player_menu_adoption(&self, gid: u32, target_in_party: bool, target_level: u16) -> bool {
        let Some(own_job) = self.client_state.try_follow(this_entity()).map(|entity| entity.get_common().job_id) else {
            return false;
        };
        let own_level = self.client_state.try_follow(this_player()).map_or(0, |player| player.base_level);
        let skill = self
            .client_state
            .follow(client_state().skill_tree().skills())
            .iter()
            .any(|skill| skill.skill_id.0 == 336);
        // IsDwarf(GID) (0x88DBD8): a GID above the job id range is no job.
        let gid_baby = u16::try_from(gid).is_ok_and(|id| self.library.get::<IsBabyJob>(JobId(id)).0);
        adoption_allowed(
            own_level,
            self.library.get::<IsBabyJob>(own_job).0,
            skill,
            true,
            target_in_party,
            target_level,
            gid_baby,
            gid,
        )
    }

    /// The exe-baked text of the menu (`data\korangar\exe\player_menu.ron`).
    fn player_menu_exe(&self) -> &'static PlayerMenuExe {
        exe_table::table(&self.game_file_loader)
    }

    /// 0x76EA10(GID): the name of a player in view; commands use it, not the (possibly masked) label name.
    fn player_menu_name(&self, account_id: u32) -> Option<String> {
        self.client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id().0 == account_id && entity.get_entity_type() == EntityType::Player)
            .and_then(|entity| entity.get_details().cloned())
    }

    /// Mode msg 0x18 (0x78BA54): the menu closes, then the command of the row runs for the target (mode +0x2F0).
    fn player_menu_command(&mut self, command: MenuCommand) {
        self.interface.close_window_with_class(WindowClass::PartyMenu);
        let state = self.client_state.follow_mut(client_state().player_menu());
        state.rows.clear();
        let target = state.target;
        // 0x78BA54: [0xEE8A38] (mgr + 0x270, the storage window 0x21) set -> the command is ignored.
        if self.interface.is_window_with_class_open(WindowClass::Storage) {
            return;
        }
        // The commands that carry a name fetch it by GID (0x76EA10 at 0x78BBAE, 0x78BC1C, 0x78BC62, 0x78BDAB, 0x78BDEF,
        // 0x78C4D9): the real name, whatever the rows showed. A target out of view keeps the name of the menu.
        let name = self.player_menu_name(target).unwrap_or_else(|| self.client_state.follow(client_state().player_menu().target_name()).clone());
        let account_id = AccountId(target);

        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "player_menu_command",
                serde_json::json!({ "command": format!("{command:?}"), "id": command.id(), "target": target }),
            );
        }

        match command {
            MenuCommand::Kill => _ = self.networking_system.gm_kick(account_id),
            MenuCommand::ViewEquipment => _ = self.networking_system.request_equipment_view(account_id),
            MenuCommand::Trade => {
                // 0x78BAD6: not while browsing a shop (mode +0x24C), an NPC dialog ([0xEE89A0]) or choice ([0xEE89A4])
                // is open; nothing while the own option is 2.
                let busy = self.player_menu_shop_browse()
                    || self.interface.is_window_with_class_open(WindowClass::Dialog)
                    || self.interface.is_window_with_class_open(WindowClass::NpcChoice);
                if busy {
                    self.talk_line(self.msg_text(1923), WHITE, ChatChannel::System, 0);
                } else if self.player_menu_own_option() != 2 {
                    self.input_event_buffer.push(InputEvent::Trade(TradeInput::Request { account_id, name }));
                }
            }
            MenuCommand::PartyInvite => self.input_event_buffer.push(InputEvent::Party(PartyInput::Invite { name })),
            MenuCommand::Adoption => _ = self.networking_system.request_adoption(account_id),
            // 0x791674: the target actor must exist and not carry the clan flag (+0x309).
            MenuCommand::GuildInvite => {
                if !self.player_menu_target_clan(target) {
                    self.input_event_buffer
                        .push(InputEvent::Guild(GuildInput::InviteAccount { account_id: target }));
                }
            }
            MenuCommand::Alliance => self.input_event_buffer.push(InputEvent::Guild(GuildInput::Ally { account_id: target })),
            MenuCommand::Antagonist => self
                .input_event_buffer
                .push(InputEvent::Guild(GuildInput::Hostile { account_id: target })),
            // 0x78BC53-0x78BD6F: 0x642FB0(0xE, name, tag, code, 0). The tag is the friend tag (MSI 102, the chat window
            // finds it) or, for an own-guild member (0x867F70), "GuildMember" (0xD25830); the code is 0x8506B0 of the
            // target's character id.
            MenuCommand::Whisper => {
                let character_id = self.player_menu_character_id(target);
                let guild = self.client_state.follow(client_state().guild());
                let guild_member = guild.id != 0 && guild.members.iter().any(|member| member.account_id == target);
                let tag = guild_member.then(|| self.player_menu_exe().guild_member_tag.text.clone());
                self.open_whisper_window_tagged(&name, character_id, tag);
            }
            MenuCommand::Friend => self
                .input_event_buffer
                .push(InputEvent::Friends(FriendsInput::Add { character_name: name })),
            MenuCommand::Mail => self.player_menu_send_mail(&name),
            MenuCommand::Block | MenuCommand::Unblock => self.input_event_buffer.push(InputEvent::Talk(TalkInput::Ignore {
                name,
                ignore: command == MenuCommand::Block,
            })),
            MenuCommand::RemoveEquipment => _ = self.networking_system.gm_remove_equipment(account_id),
            MenuCommand::AlignGood | MenuCommand::AlignBad => {
                // 0x78BE5E / 0x78BF42: good needs the `<yellow>` list, bad the `<aid>` list (own account id).
                let bad = command == MenuCommand::AlignBad;
                if self.player_menu_gm(self.own_account_id(), !bad) {
                    self.player_menu_open_align(bad);
                }
            }
            MenuCommand::BlockRecord => self.player_menu_prohibit_list(target),
            MenuCommand::CopyGid => {
                // 0x78C14D: "%s : %d (GID)" (0xD33318) with the server name [0x1138DAC] and the GID, into the chat input
                // line (0xB02BA0 on [0x122694C]).
                let server_name = self.player_menu_server_name();
                *self.client_state.follow_mut(client_state().chat_window().current_text()) =
                    sprintf(&self.player_menu_exe().gid_input.text, &[&server_name, &target]);
            }
            MenuCommand::CCode => {
                let character_id = self.player_menu_character_id(target);
                if copy_to_clipboard(self.window.as_deref(), &crate::features::chat::character_code(character_id)) {
                    // 0x78C48B-0x78C4AC: 0x642FB0(3) shows and raises the chat window, then the line (0xD218B4) in
                    // RGB(255,255,100).
                    self.show_chat_window();
                    let text = self.player_menu_exe().c_code_copied.text.clone();
                    self.talk_line(text, CODE_COLOR, ChatChannel::System, 0);
                }
            }
            MenuCommand::CloseShop => _ = self.networking_system.gm_close_shop(account_id),
        }
    }

    /// Align box OK (UICntWnd button 0xB0 -> mode msg 0x97 good / 0x98 bad, value = atoi of the edit text, 0xA5B435):
    /// msg 0x75 (0x7917E0) sends 0x0149 with the value clamped to 0 .. 30000, then the chat-prohibit store loses
    /// (0x874F50, msg 0x97) or gains (0x874590, msg 0x98) a record of the target. The store gets the raw value.
    fn player_menu_align_confirm(&mut self) {
        self.interface.close_window_with_class(WindowClass::PlayerMenuAlign);
        let state = self.client_state.follow(client_state().player_menu());
        let value = atoi(state.align_text.as_bytes()) as i32;
        let (kind, target) = (state.align_kind, state.target);
        self.player_menu_align_apply(kind, target, value);
    }

    /// The GM align box (UICntWnd 182 x 46, ctor 0xA46EE0, Create(0xB6, 0x2E)) with the edit text "1": `bad` is the
    /// "Align with a Bad Point" box (reply msg 0x98), else the good one (0x97). A second one stacks (no duplicate guard).
    fn player_menu_open_align(&mut self, bad: bool) {
        let state = self.client_state.follow_mut(client_state().player_menu());
        state.align_kind = u8::from(bad);
        state.align_text = "1".to_owned();
        AmountBox {
            name: self.msg_text(if bad { 390 } else { 389 }),
            text: client_state().player_menu().align_text(),
            confirm: InputEvent::PlayerMenu(PlayerMenuInput::AlignConfirm),
            class: WindowClass::PlayerMenuAlign,
        }
        .open(&mut self.interface);
    }

    /// CMode msg 0x97 (`kind` 0, good) / 0x98 (1, bad) with `value` for `target` (mode +0x2F0): msg 0x75 sends 0x0149 with
    /// the value clamped to 0 .. 30000, then the store gets the raw value.
    fn player_menu_align_apply(&mut self, kind: u8, target: u32, value: i32) {
        let _ = self.networking_system.gm_manner_point(AccountId(target), kind, value.clamp(0, 30000) as u16);

        let exe = self.player_menu_exe();
        match kind {
            0 => {
                let outcome = prohibit::erase(self.client_state.follow_mut(client_state().player_menu().prohibit()), target, value as u32);
                // 0x874FB8: the result in the 280x120 "Message" box (0x62E260), in every case.
                let text = match outcome {
                    Erase::Missing => &exe.erase_missing,
                    Erase::Shorter => &exe.erase_shorter,
                    Erase::Done => &exe.erase_done,
                };
                self.guild_message(text.text.clone(), &exe.message_title.text, (280.0, 120.0));
            }
            // 0x8745C2: no actor in view, no record (and no file write).
            _ => {
                let Some(target_name) = self.player_menu_name(target) else {
                    return;
                };
                let (date, time) = prohibit::local_time_packed();
                let record = ProhibitRecord {
                    gid: target,
                    actor_id: target,
                    value: value as u32,
                    date,
                    time,
                    target_name,
                    server_name: self.player_menu_server_name(),
                };
                self.client_state.follow_mut(client_state().player_menu().prohibit()).push(record.clone());
                prohibit::append_to_file(&prohibit::path(&exe.prohibit_file.text), &record);
            }
        }
    }

    /// The name of the character server selected at login ([0x1138DAC], set from the server list entry at 0x82442C).
    fn player_menu_server_name(&self) -> String {
        self.saved_character_server
            .as_ref()
            .map(|server| server.server_name.clone())
            .unwrap_or_default()
    }

    /// Character id of a player in view (the id the C-Code of 0x8506B0 is made of); 0 for an unknown one.
    fn player_menu_character_id(&self, account_id: u32) -> u32 {
        self.client_state
            .follow(client_state().player_menu().entities())
            .get(&account_id)
            .map_or(0, |(character_id, _)| *character_id)
    }

    /// 0x87F300 at process start (WinMain): the records of `ProhibitionLog.gd`.
    pub(crate) fn player_menu_load_prohibit_records(&mut self) {
        let path = prohibit::path(&self.player_menu_exe().prohibit_file.text);
        *self.client_state.follow_mut(client_state().player_menu().prohibit()) = prohibit::load(&path);
    }

    /// Character id and base level of a player from its appear packet (C-Code and adoption rows).
    pub(crate) fn player_menu_entity_appeared(&mut self, entity_id: u32, character_id: u32, level: u16, is_player: bool) {
        if is_player {
            let state = self.client_state.follow_mut(client_state().player_menu());
            state.entities.insert(entity_id, (character_id, level));
            // 0x74D314: +0x2FC is 0 in a new actor.
            state.unknown_name.remove(&entity_id);
        }
    }

    /// The player left the view.
    pub(crate) fn player_menu_entity_vanished(&mut self, entity_id: u32) {
        let state = self.client_state.follow_mut(client_state().player_menu());
        state.entities.remove(&entity_id);
        state.unknown_name.remove(&entity_id);
    }

    /// A new map: the entities of the old one are gone.
    pub(crate) fn player_menu_change_map(&mut self) {
        let state = self.client_state.follow_mut(client_state().player_menu());
        state.entities.clear();
        state.unknown_name.clear();
    }

    /// Status message 0x6E (SendMsg 0x751C70) of one status icon: EFST_UNKNOWN_NAME (672, 0x75C4E9 -> 0x758092) sets
    /// actor +0x2FC to `on`; no other id touches it. The own account never gets the message (0x7E659C, 0x7FD371) and a
    /// missing actor ignores it (0x65C580 null), so only the players in view are tracked.
    pub(crate) fn player_menu_status_change(&mut self, entity_id: u32, index: u16, active: bool) {
        if index != EFST_UNKNOWN_NAME || entity_id == self.own_account_id() {
            return;
        }
        let state = self.client_state.follow_mut(client_state().player_menu());
        if !state.entities.contains_key(&entity_id) {
            return;
        }
        match active {
            true => _ = state.unknown_name.insert(entity_id),
            false => _ = state.unknown_name.remove(&entity_id),
        };
    }

    // Hooks for state other batch 2 packages own, wired at staging (batch2-staging-notes.md).

    /// Target vending shop open (actor +0x3E4 == 1, 0x77458F; meaning inferred, player-menu.md): the target has a shop
    /// sign of w3-r14-cart-vending (actor message 0x37 from 0x0131 / 0x0814).
    fn player_menu_target_vending(&self, account_id: u32) -> bool {
        self.client_state
            .follow(client_state().vending().signs())
            .iter()
            .any(|sign| sign.account_id == account_id)
    }

    /// Own shop browse (mode +0x24C == 1; w3-r14-cart-vending): trade is refused. +0x24C is set with the shop windows
    /// 0x2B / 0x2C (0x0B3D, 0x803E10) and 0x2D (0x0A28 0x7A6AB5, 0x0A8D 0x7FC390) and cleared when mode messages 0x28 /
    /// 0xF5 (0x78AD9E / 0x78AF14) delete them, so it is "one of those windows is open".
    fn player_menu_shop_browse(&self) -> bool {
        [WindowClass::VendShop, WindowClass::VendPurchase, WindowClass::VendMyShop]
            .into_iter()
            .any(|class| self.interface.is_window_with_class_open(class))
    }

    /// Target clan flag (actor +0x309; w3-r18-friends-clan): the guild invitation is not sent. Only the own actor's
    /// +0x309 is ever written (0x75ECF0 from 0x0989 and the own-player status change at 0x7E6847, friends-clan.md), so
    /// a target never carries it.
    fn player_menu_target_clan(&self, _account_id: u32) -> bool {
        false
    }

    /// Masked name (actor +0x2FC == 1 and world +0x48 or +0x4C == 1): the rows show "??????" (0xD32E9C). The hover label
    /// 0x7728A0 and the name label 0x773180 use the same test.
    pub(crate) fn player_menu_masked(&self, account_id: u32) -> bool {
        let guild = self.client_state.follow(client_state().guild());
        let unknown_name = self.client_state.follow(client_state().player_menu().unknown_name()).contains(&account_id);
        masked(unknown_name, guild.unknown_name_map, guild.emblem_map)
    }

    /// "Send a mail" (cmd 0x3A, 0x78C4CA): RODEX compose to `name` via mode msg 0x10C -> 0x0A08 (w3-r16-rodex).
    fn player_menu_send_mail(&mut self, name: &str) {
        self.handle_rodex_input(crate::features::rodex::RodexInput::Write { name: name.to_owned() });
    }

    /// "Chat block record" (cmd 0x23, 0x78BFF3): MakeWindow(0x67), then SendMsg 0x22 with the target (+0x98). An open
    /// window is only shown again (no move, no new object): `open_window` ignores an open class.
    fn player_menu_prohibit_list(&mut self, account_id: u32) {
        let was_open = self.interface.is_window_with_class_open(WindowClass::ProhibitList);
        let state = self.client_state.follow_mut(client_state().player_menu());
        state.prohibit_target = account_id;
        if !was_open {
            // A new object: its popup (window 0x1A) is not open.
            state.prohibit_popup = false;
        }
        let window = ProhibitListWindow {
            title: self.msg_text(714),
            labels: [self.msg_text(719), self.msg_text(720), self.msg_text(721)],
            server_name: self.player_menu_server_name(),
            exe: self.player_menu_exe(),
        };
        self.interface.open_window(window);
    }

    /// The popup of the chat block list (msg 0x27 of window 0x1A, 0x5A3405): the popup closes in every case; the gates
    /// are tested when a row is picked. The actions use the current right-click target (mode +0x2F0), not the listed one.
    fn player_menu_prohibit_pick(&mut self, row: usize) {
        *self.client_state.follow_mut(client_state().player_menu().prohibit_popup()) = false;
        let own = self.own_account_id();
        match row {
            // 0x5A3548: gate 0xB05DE0 (`<yellow>`), the bad-point box.
            0 if self.player_menu_gm(own, true) => self.player_menu_open_align(true),
            // 0x5A3516: gate 0xB05DA0 (`<aid>`), msg 0x97 with 30000 at once (0x5A3530), no box.
            1 if self.player_menu_gm(own, false) => {
                let target = *self.client_state.follow(client_state().player_menu().target());
                self.player_menu_align_apply(0, target, 30000);
            }
            // 0x5A3435: gate 0xB05DA0, the good-point box.
            2 if self.player_menu_gm(own, false) => self.player_menu_open_align(false),
            _ => {}
        }
    }
}

/// 0x78C41A: GlobalAlloc(0x42, len + 1), copy, OpenClipboard(game window [0x113B810]), EmptyClipboard,
/// SetClipboardData(CF_TEXT), CloseClipboard. False when the clipboard cannot be opened (the chat line is skipped,
/// 0x78C46C).
#[cfg(windows)]
fn copy_to_clipboard(window: Option<&winit::window::Window>, text: &str) -> bool {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GHND, GlobalAlloc, GlobalLock, GlobalUnlock};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let hwnd = match window.and_then(|window| window.window_handle().ok()).map(|handle| handle.as_raw()) {
        Some(RawWindowHandle::Win32(handle)) => handle.hwnd.get() as *mut std::ffi::c_void,
        _ => std::ptr::null_mut(),
    };
    let bytes = text.as_bytes();
    // SAFETY: the block is `len + 1` zeroed bytes, written while locked; the clipboard owns it after
    // SetClipboardData.
    unsafe {
        let handle = GlobalAlloc(GHND, bytes.len() + 1);
        if handle.is_null() {
            return false;
        }
        let pointer = GlobalLock(handle).cast::<u8>();
        if !pointer.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
            GlobalUnlock(handle);
        }
        if OpenClipboard(hwnd) == 0 {
            windows_sys::Win32::Foundation::GlobalFree(handle);
            return false;
        }
        EmptyClipboard();
        SetClipboardData(1, handle);
        CloseClipboard();
    }
    true
}

#[cfg(not(windows))]
fn copy_to_clipboard(_: Option<&winit::window::Window>, _: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::{adoption_allowed, atoi, flip_at_edges, masked, player_job};

    #[test]
    fn masked_needs_the_effect_and_a_world_flag() {
        // 0x774636-0x774699: all four combinations of the world flags, with and without the effect.
        for world_48 in [false, true] {
            for world_4c in [false, true] {
                assert!(!masked(false, world_48, world_4c));
                assert_eq!(masked(true, world_48, world_4c), world_48 || world_4c);
            }
        }
    }

    #[test]
    fn atoi_like_the_crt() {
        // The shared helper (features::guild::state::atoi), as the align box calls it on its edit text.
        assert_eq!(atoi(b"1"), 1);
        assert_eq!(atoi(b"  42abc"), 42);
        assert_eq!(atoi(b"-5"), -5);
        assert_eq!(atoi(b"x"), 0);
        assert_eq!(atoi(b""), 0);
    }

    #[test]
    fn player_jobs() {
        assert!(player_job(0) && player_job(30) && player_job(4001) && player_job(5999));
        assert!(!player_job(31) && !player_job(1002) && !player_job(6000));
    }

    #[test]
    fn edge_flip_per_axis() {
        // Move 0x5809F0: `y > H - h` -> `y += -2 - h`; `x > W - w` -> `x += -2 - w`. Screen 1024x768, menu 100x50.
        let screen = (1024.0, 768.0);
        let size = (100.0, 50.0);
        // Inside: unchanged, also exactly on the limit (the compare is strict).
        assert_eq!(flip_at_edges((10.0, 20.0), size, screen), (10.0, 20.0));
        assert_eq!(flip_at_edges((924.0, 718.0), size, screen), (924.0, 718.0));
        // Past the right edge only: x flips to x - 2 - width.
        assert_eq!(flip_at_edges((925.0, 20.0), size, screen), (925.0 - 102.0, 20.0));
        // Past the bottom edge only: y flips to y - 2 - height.
        assert_eq!(flip_at_edges((10.0, 719.0), size, screen), (10.0, 719.0 - 52.0));
        // Past the corner: both.
        assert_eq!(flip_at_edges((1000.0, 760.0), size, screen), (898.0, 708.0));
    }

    #[test]
    fn adoption_ignores_the_target_job() {
        // 0x88DB00: level >= 70, own not baby, skill 336, target in view and in the party, target level <= 50, the GID
        // not IsDwarf and not 4001 .. 4021. There is no target-job input: a baby or job-4001 target in the party with an
        // ordinary account id (the first row) gets the Adoption row.
        assert!(adoption_allowed(70, false, true, true, true, 50, false, 2_000_001));
        assert!(!adoption_allowed(69, false, true, true, true, 50, false, 2_000_001));
        assert!(!adoption_allowed(70, true, true, true, true, 50, false, 2_000_001));
        assert!(!adoption_allowed(70, false, false, true, true, 50, false, 2_000_001));
        assert!(!adoption_allowed(70, false, true, true, false, 50, false, 2_000_001));
        assert!(!adoption_allowed(70, false, true, true, true, 51, false, 2_000_001));
        assert!(!adoption_allowed(70, false, true, true, true, 50, true, 2_000_001));
        assert!(!adoption_allowed(70, false, true, true, true, 50, false, 4001));
        assert!(!adoption_allowed(70, false, true, true, true, 50, false, 4021));
        assert!(adoption_allowed(70, false, true, true, true, 50, false, 4022));
    }
}
