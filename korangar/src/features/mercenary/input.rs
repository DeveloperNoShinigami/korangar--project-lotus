//! Input events of the mercenary window (UIMerInfoWnd 0x7D) and the player menu's "View Status".

use ragnarok_packets::{EntityId, SkillId, SkillLevel, TilePosition};

use super::state::MercenaryStatePathExt;
use super::windows::{MercenaryConfirmWindow, MercenarySkillsWindow, MercenaryWindow};
use crate::Client;
use crate::features::companion_ai::host::Kind;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// An event triggered by the user for the mercenary (`InputEvent::Mercenary`).
#[derive(Clone, Debug)]
pub enum MercenaryInput {
    /// Ctrl+R (hotkey.lub MSI_HK_MERWND_ONOFF, dispatch 0x63E620 case 0x63EDEE): needs the active flag [0x1138F28].
    ToggleWindow,
    /// `btn_skill` (id 0x155): toggles the skill window 0x7E.
    ToggleSkills,
    /// `btn_fired` (id 0x156): the confirm box with MSI 1370.
    AskDismiss,
    /// OK of the confirm box: C2S 0x029F {2}, closes both windows and clears the active flag (0x85DD20).
    ConfirmDismiss,
    /// Cancel of the confirm box.
    CancelDismiss,
    /// Close button (id 0xC1).
    Close,
    /// Player menu "View Status": C2S 0x029F {1}.
    RequestInfo,
    /// A click on a row of the skill window ([+0xF8]).
    SelectSkill(usize),
    /// The arrows of a row (ids 0xF5.. / 0xFC..): the chosen level `-1` / `+1`.
    SkillLevel { index: usize, delta: i8 },
    /// `btn_use` (id 0xB0) of the skill window.
    UseSkill,
    /// The world click that follows a waiting skill (game mode msg 0x48): casts on the entity / tile, a right click cancels.
    SkillClick { entity: Option<u32>, tile: Option<(u16, u16)>, cancel: bool },
    /// `btn_close` (id 0xC1) of the skill window.
    CloseSkills,
}

impl Client {
    /// Handles one `InputEvent::Mercenary`.
    pub(crate) fn handle_mercenary_input(&mut self, event: MercenaryInput) {
        match event {
            MercenaryInput::ToggleWindow => {
                if self.client_state.try_follow(this_entity()).is_none() || !self.client_state.follow(client_state().mercenary()).active {
                    return;
                }
                if self.interface.is_window_with_class_open(WindowClass::Mercenary) {
                    self.interface.close_window_with_class(WindowClass::Mercenary);
                    return;
                }
                self.open_mercenary_window();
            }
            MercenaryInput::ToggleSkills => {
                if self.interface.is_window_with_class_open(WindowClass::MercenarySkills) {
                    self.interface.close_window_with_class(WindowClass::MercenarySkills);
                } else {
                    self.interface.open_window(MercenarySkillsWindow {
                        title: self.msg_text(1262),
                        passive: self.msg_text(286),
                    });
                }
            }
            MercenaryInput::AskDismiss => {
                if !self.interface.is_window_with_class_open(WindowClass::MercenaryConfirm) {
                    self.interface.open_window(MercenaryConfirmWindow { text: self.msg_text(1370) });
                }
            }
            MercenaryInput::ConfirmDismiss => {
                let _ = self.networking_system.mercenary_command(2);
                for class in [WindowClass::Mercenary, WindowClass::MercenarySkills, WindowClass::MercenaryConfirm] {
                    self.interface.close_window_with_class(class);
                }
                self.client_state.follow_mut(client_state().mercenary()).active = false;
            }
            MercenaryInput::CancelDismiss => self.interface.close_window_with_class(WindowClass::MercenaryConfirm),
            MercenaryInput::Close => self.interface.close_window_with_class(WindowClass::Mercenary),
            MercenaryInput::RequestInfo => {
                let _ = self.networking_system.mercenary_command(1);
            }
            MercenaryInput::SelectSkill(index) => {
                let state = self.client_state.follow_mut(client_state().mercenary());
                if index < state.skills.len() {
                    state.skill_selected = Some(index);
                }
            }
            MercenaryInput::SkillLevel { index, delta } => {
                if let Some(skill) = self.client_state.follow_mut(client_state().mercenary()).skills.get_mut(index) {
                    skill.step_level(delta);
                }
            }
            MercenaryInput::UseSkill => self.use_mercenary_skill(),
            MercenaryInput::SkillClick { entity, tile, cancel } => {
                if let Some(pending) = self.client_state.follow_mut(client_state().mercenary().skill_target()).take()
                    && !cancel
                {
                    self.cast_mercenary_skill(pending, entity, tile);
                }
            }
            MercenaryInput::CloseSkills => self.interface.close_window_with_class(WindowClass::MercenarySkills),
        }
    }

    /// btn_use (0x61F64F): the selected learned skill goes to self msg 0x3A (0x61F59A), which sends the game mode msg 0x71
    /// with the chosen level (0x8541D0), the same path as the guild skill tab. Msg 0x71 (0x78FE8E) first cancels a waiting
    /// skill (msg 0x47), then casts a type 4 skill at once on the own character (msg 0x45); 1 / 2 / 16 / 32 wait for the
    /// target click (msg 0x48, `SkillClick`); 0 (passive) does nothing.
    fn use_mercenary_skill(&mut self) {
        let state = self.client_state.follow_mut(client_state().mercenary());
        state.skill_target = None;
        let pending = state
            .skill_selected
            .and_then(|index| state.skills.get(index))
            .filter(|skill| skill.level != 0)
            .map(|skill| (skill.id, skill.chosen_level(), skill.kind));
        match pending {
            Some(pending) if pending.2 == 4 => self.cast_mercenary_skill(pending, None, None),
            Some(pending) if matches!(pending.2, 1 | 2 | 16 | 32) => {
                *self.client_state.follow_mut(client_state().mercenary().skill_target()) = Some(pending);
            }
            _ => {}
        }
    }

    /// Msg 0x45 / the target click: self casts on the own entity, attack on the clicked entity, support on the clicked
    /// entity or else the own one, ground / trap on the clicked tile.
    fn cast_mercenary_skill(&mut self, (skill_id, level, kind): (u16, u16, u32), entity: Option<u32>, tile: Option<(u16, u16)>) {
        let own = self.client_state.try_follow(this_entity()).map(|player| player.get_entity_id());
        let (skill_id, level) = (SkillId(skill_id), SkillLevel(level));
        let target = match kind {
            4 => own,
            // 0x77B5A9: a clicked target goes into the AI queue as SKILL_OBJECT_CMD; the exe casts nothing itself.
            1 | 16 => {
                let clicked = if kind == 1 { entity.map(EntityId) } else { entity.map(EntityId).or(own) };
                if let Some(target) = clicked {
                    self.companion_ai_skill_object(Kind::Mercenary, skill_id.0, level.0, target.0);
                }
                return;
            }
            2 | 32 => {
                // 0x77A8CA: with the AI loaded the ground click is SKILL_AREA_CMD (type 8) of the mercenary's queue.
                if let Some(tile) = tile
                    && self.companion_ai_skill_area(Kind::Mercenary, skill_id.0, level.0, tile)
                {
                    return;
                }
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

    /// The title is job dependent (MSI 1181 archer 6017..6026, 1183 spearman 6027..6036, 1182 swordman 6037..6046, else 1367)
    /// and so are the labels (MSI 407 408 1184 1185 1186 1187).
    fn open_mercenary_window(&mut self) {
        let id = self.client_state.follow(client_state().mercenary()).entity_id;
        let job = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id().0 == id)
            .map(|entity| entity.get_job_id().0);
        let title = self.msg_text(match job {
            Some(6017..=6026) => 1181,
            Some(6027..=6036) => 1183,
            Some(6037..=6046) => 1182,
            _ => 1367,
        });
        let labels = [407, 408, 1184, 1185, 1186, 1187].map(|id| self.msg_text(id));
        self.interface.open_window(MercenaryWindow {
            title,
            labels,
            time_format: self.msg_text(1260),
        });
    }
}
