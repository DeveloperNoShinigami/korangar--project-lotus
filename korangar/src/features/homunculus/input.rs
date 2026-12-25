//! Input events of the homunculus: the info window (kro_c1.exe UIHomunInfoWnd, ctor 0xA55xxx, SendMsg 0xA5B4F0 region),
//! the hotkeys MSI_HK_HOMUNWND_ONOFF / MSI_HK_HOMUN_FOLLOW, the skill list and the requests of MCP.

use ragnarok_packets::{Direction, EntityId, SkillId, SkillLevel, TilePosition, WorldPosition};

use super::state::HomunculusStatePathExt;
use super::windows::{HomunculusConfirmWindow, HomunculusSkillWindow, HomunculusWindow};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::features::companion_ai::host::Kind;
use crate::features::homunculus::network::{FED, RED};
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// The question boxes of the info window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomunculusQuestion {
    /// MSI 0x3BB (0xA5B9D3): delete the homunculus.
    Delete,
    /// MSI 0xBA1 (0xA5B7CD): rename.
    Rename,
    /// MSI 0x259 (0xA5BA3A, the Feed button id 0x11A): "Are you sure that you want to feed your pet?"; only OK feeds.
    Feed,
}

/// An event triggered by the homunculus windows, the hotkeys or MCP (`InputEvent::Homunculus`).
#[derive(Clone, Debug)]
pub enum HomunculusInput {
    /// Alt+R (hotkey.lub MSI_HK_HOMUNWND_ONOFF): closes the info window, or opens it while a homunculus exists.
    ToggleWindow,
    /// The skill button: toggles the skill list window (MSI 0x3A9).
    ToggleSkillWindow,
    /// 0x022D command 0: the server answers with 0x0BA4.
    Info,
    /// The Feed button (SendMsg case 0x11A at 0xA5BA3A): opens the question 0x259.
    Feed,
    /// The delete button: the question 0x3BB.
    Delete,
    /// Enter in the name edit: the question 0xBA1 with the typed name.
    Rename,
    /// OK of a question box.
    Confirm(HomunculusQuestion),
    /// Cancel of a question box.
    Cancel(HomunculusQuestion),
    /// OK / cancel of whichever question box is open (MCP).
    Answer { ok: bool },
    /// The auto feeding check box ([0x113B5E4]).
    ToggleAutoFeed,
    /// The "+" of a skill row (0x0112 with the homunculus skill id).
    SkillUp { skill_id: u16 },
    /// A click on a row of the skill window ([+0xF8]).
    SelectSkill(usize),
    /// The arrows of a row (ids 0xF5.. / 0xFC..): the chosen level `-1` / `+1`.
    SkillLevel { index: usize, delta: i8 },
    /// The skill_up button of a row (ids 0xE7..): 0x0112.
    SkillUpRow(usize),
    /// `btn_use` (id 0xB0) of the skill window.
    UseSkill,
    /// The world click that follows a waiting skill (game mode msg 0x48): casts on the entity / tile, a right click cancels.
    SkillClick { entity: Option<u32>, tile: Option<(u16, u16)>, cancel: bool },
    /// `btn_close` (id 0xC1) of the skill window.
    CloseSkills,
    /// Alt+V (MSI_HK_HOMUN_FOLLOW) and MCP: 0x0234.
    Follow,
    /// MCP: 0x0232 to a cell.
    Move { x: u16, y: u16 },
    /// MCP: 0x0233 against an entity.
    Attack { target: u32 },
}

/// The longest name the rename prompt takes: "no longer than 23 letters" (MSI 0x3AA).
pub const NAME_LENGTH: usize = 23;

impl Client {
    pub(crate) fn homunculus_open_info(&mut self) {
        if !self.interface.is_window_with_class_open(WindowClass::Homunculus) {
            let title = self.msg_text(0x3A8);
            let labels = [0x197, 0x198, 0x3FB, 0x249, 0x24A].map(|id| self.msg_text(id));
            let grades = super::windows::GRADES.map(|id| self.msg_text(id));
            let auto_feeding = self.msg_text(0xCCF).replace("\\n", "\n");
            self.interface.open_window(HomunculusWindow {
                title,
                labels,
                auto_feeding,
                grades,
            });
        }
    }

    fn homunculus_present(&self) -> Option<EntityId> {
        let homunculus = client_state().homunculus();
        match *self.client_state.follow(homunculus.present()) {
            true => Some(EntityId(*self.client_state.follow(homunculus.entity_id()))),
            false => None,
        }
    }

    fn homunculus_open_question(&mut self, question: HomunculusQuestion) {
        self.interface.close_window_with_class(WindowClass::HomunculusConfirm);
        let homunculus = client_state().homunculus();
        let text = match question {
            HomunculusQuestion::Delete => {
                // 0xA5B9BD..0xA5B9E8: MSI 0x3BB as it is (no name filled in), in the 280 x 120 box.
                self.msg_text(0x3BB)
            }
            HomunculusQuestion::Rename => {
                let name = self.client_state.follow(homunculus.pending_name()).clone();
                super::network::fill(&self.msg_text(0xBA1), &[name])
            }
            HomunculusQuestion::Feed => self.msg_text(0x259),
        };
        self.client_state.follow_mut(client_state().homunculus().question()).replace(question);
        self.interface.open_window(HomunculusConfirmWindow { text, question });
    }

    /// Handles one `InputEvent::Homunculus`.
    pub(crate) fn handle_homunculus_input(&mut self, event: HomunculusInput) {
        if self.client_state.try_follow(this_entity()).is_none() {
            return;
        }
        let homunculus = client_state().homunculus();
        match event {
            HomunculusInput::ToggleWindow => match self.interface.is_window_with_class_open(WindowClass::Homunculus) {
                true => self.interface.close_window_with_class(WindowClass::Homunculus),
                false if self.homunculus_present().is_some() => self.homunculus_open_info(),
                false => {}
            },
            HomunculusInput::ToggleSkillWindow => match self.interface.is_window_with_class_open(WindowClass::HomunculusSkill) {
                true => self.interface.close_window_with_class(WindowClass::HomunculusSkill),
                false => {
                    self.interface.open_window(HomunculusSkillWindow {
                        title: self.msg_text(0x3A9),
                        passive: self.msg_text(286),
                        footer: self.msg_text(284),
                    });
                }
            },
            HomunculusInput::Info => {
                let _ = self.networking_system.homunculus_menu(0);
            }
            HomunculusInput::Feed => {
                if self.homunculus_present().is_some() {
                    self.homunculus_open_question(HomunculusQuestion::Feed);
                }
            }
            HomunculusInput::Delete => {
                if self.homunculus_present().is_some() {
                    self.homunculus_open_question(HomunculusQuestion::Delete);
                }
            }
            HomunculusInput::Rename => {
                let name = self.client_state.follow(homunculus.name_edit()).trim().to_owned();
                // The name can be set once (bit 0 of the 0x0BA4 flags); the edit takes 23 letters (MSI 0x3AA).
                if name.is_empty() || name.chars().count() > NAME_LENGTH || self.client_state.follow(homunculus.flags()) & 1 != 0 {
                    return;
                }
                self.client_state.follow_mut(homunculus.pending_name()).clone_from(&name);
                self.homunculus_open_question(HomunculusQuestion::Rename);
            }
            HomunculusInput::Confirm(question) => {
                self.client_state.follow_mut(client_state().homunculus().question()).take();
                self.interface.close_window_with_class(WindowClass::HomunculusConfirm);
                match question {
                    HomunculusQuestion::Delete => {
                        if self.homunculus_present().is_some() {
                            let _ = self.networking_system.homunculus_menu(2);
                            // The delete button clears [0x1138E84].
                            self.client_state.follow_mut(homunculus.present()).clone_from(&false);
                            self.interface.close_window_with_class(WindowClass::Homunculus);
                            self.interface.close_window_with_class(WindowClass::HomunculusSkill);
                        }
                    }
                    HomunculusQuestion::Rename => {
                        let name = self.client_state.follow(homunculus.pending_name()).clone();
                        let _ = self.networking_system.homunculus_rename(name);
                    }
                    HomunculusQuestion::Feed => {
                        // OK (message 0x1E0, answer 0xB3, 0xA5B93E..0xA5B991): only the trade window [0xEE8A30] (UIWindowMgr
                        // + 0x268, MakeWindow id 0x1F) stops the feed with MSI 0xDDF in red (0x642FB0, colour 0xFF);
                        // otherwise game-mode message 0xB8(1) = 0x022D 1.
                        if self.homunculus_present().is_none() {
                            return;
                        }
                        if self.interface.is_window_with_class_open(WindowClass::Exchange) {
                            let text = self.msg_text(0xDDF);
                            self.talk_line(text, RED, ChatChannel::System, 0x022F);
                        } else {
                            let _ = self.networking_system.homunculus_menu(1);
                        }
                    }
                }
            }
            HomunculusInput::Cancel(_) => {
                self.client_state.follow_mut(client_state().homunculus().question()).take();
                self.interface.close_window_with_class(WindowClass::HomunculusConfirm);
            }
            HomunculusInput::Answer { ok } => {
                if let Some(question) = *self.client_state.follow(client_state().homunculus().question()) {
                    self.handle_homunculus_input(match ok {
                        true => HomunculusInput::Confirm(question),
                        false => HomunculusInput::Cancel(question),
                    });
                }
            }
            HomunculusInput::ToggleAutoFeed => {
                // The check box (SendMsg 0xA5B6D9..0xA5B6F3 -> 0x8995D0) only asks the server: CZ_CONFIG 0x02D8 type 3.
                // The flag [0x113B5E4] and the chat line (MSI 0xCD2 / 0xCD3) follow the server's 0x02D9 answer.
                let on = !*self.client_state.follow(homunculus.auto_feed());
                let _ = self.networking_system.homunculus_auto_feed(on);
            }
            HomunculusInput::SkillUp { skill_id } => {
                let skills = self.client_state.follow(homunculus.skills());
                let upgradable = skills.iter().any(|skill| skill.id == skill_id && skill.upgradable);
                if upgradable && *self.client_state.follow(homunculus.skill_points()) > 0 {
                    let _ = self.networking_system.level_up_skill(SkillId(skill_id));
                }
            }
            HomunculusInput::SelectSkill(index) => {
                let state = self.client_state.follow_mut(client_state().homunculus());
                if index < state.skills.len() {
                    state.skill_selected = Some(index);
                }
            }
            HomunculusInput::SkillLevel { index, delta } => {
                if let Some(skill) = self.client_state.follow_mut(client_state().homunculus()).skills.get_mut(index) {
                    skill.step_level(delta);
                }
            }
            HomunculusInput::SkillUpRow(index) => {
                if let Some(skill_id) = self.client_state.follow(homunculus.skills()).get(index).map(|skill| skill.id) {
                    self.handle_homunculus_input(HomunculusInput::SkillUp { skill_id });
                }
            }
            HomunculusInput::UseSkill => self.use_homunculus_skill(),
            HomunculusInput::SkillClick { entity, tile, cancel } => {
                if let Some(pending) = self.client_state.follow_mut(client_state().homunculus()).skill_target.take()
                    && !cancel
                {
                    self.cast_homunculus_skill(pending, entity, tile);
                }
            }
            HomunculusInput::CloseSkills => self.interface.close_window_with_class(WindowClass::HomunculusSkill),
            HomunculusInput::Follow => {
                if let Some(entity_id) = self.homunculus_present() {
                    let _ = self.networking_system.homunculus_follow(entity_id);
                }
            }
            HomunculusInput::Move { x, y } => {
                if let Some(entity_id) = self.homunculus_present() {
                    let _ = self.networking_system.request_move_npc(entity_id, WorldPosition { x, y, direction: Direction::North });
                }
            }
            HomunculusInput::Attack { target } => {
                if let Some(entity_id) = self.homunculus_present() {
                    let _ = self.networking_system.homunculus_attack(entity_id, EntityId(target));
                }
            }
        }
    }

    /// btn_use (0x61F64F), as the mercenary and the guild skill tab: the selected learned skill with its chosen level
    /// (msg 0x71, 0x78FE8E): type 4 casts at once on the own character, 1 / 2 / 16 / 32 wait for the target click.
    fn use_homunculus_skill(&mut self) {
        let state = self.client_state.follow_mut(client_state().homunculus());
        state.skill_target = None;
        let pending = state
            .skill_selected
            .and_then(|index| state.skills.get(index))
            .filter(|skill| skill.level != 0)
            .map(|skill| (skill.id, skill.chosen_level(), skill.kind));
        match pending {
            Some(pending) if pending.2 == 4 => self.cast_homunculus_skill(pending, None, None),
            Some(pending) if matches!(pending.2, 1 | 2 | 16 | 32) => {
                self.client_state.follow_mut(client_state().homunculus()).skill_target = Some(pending);
            }
            _ => {}
        }
    }

    /// Msg 0x45 / the target click: self casts on the own entity, attack on the clicked entity, support on the clicked
    /// entity or else the own one, ground / trap on the clicked tile.
    fn cast_homunculus_skill(&mut self, (skill_id, level, kind): (u16, u16, u32), entity: Option<u32>, tile: Option<(u16, u16)>) {
        let own = self.client_state.try_follow(this_entity()).map(|player| player.get_entity_id());
        let (skill_id, level) = (SkillId(skill_id), SkillLevel(level));
        let target = match kind {
            4 => own,
            // 0x77B3B5: a clicked target goes into the AI queue as SKILL_OBJECT_CMD; the exe casts nothing itself.
            1 | 16 => {
                let clicked = if kind == 1 { entity.map(EntityId) } else { entity.map(EntityId).or(own) };
                if let Some(target) = clicked {
                    self.companion_ai_skill_object(Kind::Homunculus, skill_id.0, level.0, target.0);
                }
                return;
            }
            2 | 32 => {
                if let Some((x, y)) = tile {
                    let _ = self.networking_system.cast_ground_skill(skill_id, level, TilePosition { x, y });
                }
                return;
            }
            _ => None,
        };
        if let Some(target) = target {
            let _ = self.networking_system.cast_skill(skill_id, level, target);
        }
    }

    /// 0x899510 (called from the server config path 0x7FAC4A): stores the flag [0x113B5E4], MSI 0xCD2 on / 0xCD3 off.
    pub(crate) fn homunculus_auto_feed_answer(&mut self, enabled: bool) {
        self.client_state.follow_mut(client_state().homunculus().auto_feed()).clone_from(&enabled);
        let text = self.msg_text(if enabled { 0xCD2 } else { 0xCD3 });
        self.talk_line(text, FED, ChatChannel::System, 0x02D9);
    }

    /// The client auto feed check 0x907C00 (vtable 0xD49958), run when the hunger changes: a homunculus, the flag set
    /// and hunger below 30; the RODEX compose window [0xEE8BE4] (mgr + 0x41C) gives MSI 0xCD0 in red, the trade window
    /// [0xEE8A30] MSI 0xDDF in red, otherwise it feeds (0x022D 1).
    pub(crate) fn homunculus_auto_feed_check(&mut self) {
        let homunculus = client_state().homunculus();
        if !*self.client_state.follow(homunculus.present())
            || !*self.client_state.follow(homunculus.auto_feed())
            || *self.client_state.follow(homunculus.hunger()) >= 30
        {
            return;
        }
        if self.interface.is_window_with_class_open(WindowClass::RodexCompose) {
            let text = self.msg_text(0xCD0);
            self.talk_line(text, RED, ChatChannel::System, 0x022F);
        } else if self.interface.is_window_with_class_open(WindowClass::Exchange) {
            let text = self.msg_text(0xDDF);
            self.talk_line(text, RED, ChatChannel::System, 0x022F);
        } else {
            let _ = self.networking_system.homunculus_menu(1);
        }
    }
}

impl From<HomunculusInput> for InputEvent {
    fn from(input: HomunculusInput) -> Self {
        InputEvent::Homunculus(input)
    }
}
