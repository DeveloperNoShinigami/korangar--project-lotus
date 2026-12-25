//! Input events of the combat feature.

use super::state::CombatStatePathExt;
use crate::Client;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// An event triggered by the user (hotkeys, windows or MCP) for combat (`InputEvent::Combat`).
#[derive(Clone, Debug)]
pub enum CombatInput {
    /// Sit down (`true`) or stand up.
    Sit { sit: bool },
    /// Toggle sitting (the original Insert key).
    ToggleSit,
    /// Stop the continuous attack (0x0118) and forget the buffered attack.
    StopAttack,
    /// Turn the player (0x0361): body direction 0..7 as the server numbers it, head 0..2.
    Face { direction: u8, head_direction: u16 },
    /// GM: reset all skill cooldowns (0x0A88).
    ResetCooldowns,
    /// Answer the open skill choice: 0x0443 for 0x0442, 0x01CE for the 0x0AFB autospell list.
    SelectSkill { skill_id: ragnarok_packets::SkillId },
    /// /doridori (0x01E7).
    DoriDori,
    /// Super novice /explosion (0x01ED).
    ExplosionSpirits,
    /// Kaizel / Token of Siegfried revival (0x0292).
    AutoRevive,
    /// Close a blocking play screen (0x0447).
    BlockingPlayCancel,
}

impl Client {
    /// Handles one `InputEvent::Combat`.
    pub(crate) fn handle_combat_input(&mut self, event: CombatInput) {
        match event {
            CombatInput::Sit { sit } => {
                let _ = self.networking_system.sit_or_stand(sit);
            }
            CombatInput::ToggleSit => {
                let sit = !*self.client_state.follow(client_state().combat().sitting());
                let _ = self.networking_system.sit_or_stand(sit);
            }
            CombatInput::StopAttack => {
                *self.client_state.follow_mut(client_state().buffered_action()) = None;
                let _ = self.networking_system.stop_attack();
            }
            CombatInput::Face { direction, head_direction } => {
                let (direction, head_direction) = (direction & 7, head_direction.min(2));
                // The server tells only the other players (AREA_WOS), so the own sprite turns right away.
                if self.networking_system.change_direction(direction, head_direction).is_ok()
                    && let Some(player) = self.client_state.try_follow_mut(this_entity())
                {
                    player.set_server_direction(direction, usize::from(head_direction));
                }
            }
            CombatInput::ResetCooldowns => {
                let _ = self.networking_system.reset_cooldowns();
            }
            CombatInput::SelectSkill { skill_id } => {
                match self.client_state.follow_mut(client_state().combat().skill_select()).take() {
                    Some((u32::MAX, _)) => {
                        let _ = self.networking_system.select_autospell(skill_id);
                    }
                    Some((why, _)) => {
                        let _ = self.networking_system.select_skill(why, skill_id);
                    }
                    None => {}
                }
            }
            CombatInput::DoriDori => {
                let _ = self.networking_system.novice_doridori();
            }
            CombatInput::ExplosionSpirits => {
                let _ = self.networking_system.novice_explosion_spirits();
            }
            CombatInput::AutoRevive => {
                let _ = self.networking_system.auto_revive();
            }
            CombatInput::BlockingPlayCancel => {
                let _ = self.networking_system.blocking_play_cancel();
            }
        }
    }
}
