//! Network events of the mercenary and the elemental (kro_c1.exe handler addresses in the comments). None of them prints
//! a line; the contract-end lines (0x0291, MSI 1266..1269) are handled by the chat feature.

use korangar_networking::MercenaryEvent;
use ragnarok_packets::ClientTick;

use super::state::MercenarySkill;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::loaders::ImageType;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{SkillListInformation, Table};

impl Client {
    /// Handles one `NetworkEvent::Mercenary`.
    pub(crate) fn handle_mercenary_event(&mut self, event: MercenaryEvent, _client_tick: ClientTick) {
        let state = self.client_state.follow_mut(client_state().mercenary());
        match event {
            // 0x7C5010: stores the record, sets the active flag [0x1138F28].
            MercenaryEvent::Info(packet) => {
                #[cfg(feature = "mcp")]
                let level = packet.level;
                let skills = std::mem::take(&mut state.skills);
                *state = super::state::MercenaryState {
                    active: true,
                    entity_id: packet.entity_id.0,
                    name: packet.name,
                    level: packet.level,
                    attack: packet.attack,
                    magic_attack: packet.magic_attack,
                    hit: packet.hit,
                    critical: packet.critical,
                    defense: packet.defense,
                    magic_defense: packet.magic_defense,
                    flee: packet.flee,
                    attack_speed: packet.attack_speed,
                    health_points: packet.health_points,
                    maximum_health_points: packet.maximum_health_points,
                    spell_points: packet.spell_points,
                    maximum_spell_points: packet.maximum_spell_points,
                    expire_time: packet.expire_time,
                    faith: packet.faith,
                    calls: packet.calls,
                    kills: packet.kills,
                    attack_range: packet.attack_range,
                    skills,
                    skill_selected: state.skill_selected,
                    skill_target: state.skill_target,
                    elemental_active: state.elemental_active,
                    elemental_id: state.elemental_id,
                    elemental_health_points: state.elemental_health_points,
                    elemental_maximum_health_points: state.elemental_maximum_health_points,
                    elemental_spell_points: state.elemental_spell_points,
                    elemental_maximum_spell_points: state.elemental_maximum_spell_points,
                };
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("mercenary_info", serde_json::json!({ "id": packet.entity_id.0, "level": level }));
                }
            }
            // 0x7C5130: ignored while the active flag [0x1138F28] is 0 (0x7C5133); only these types change the record
            // (jump table 0x7C5294): DEF, MDEF, MATK, CRIT and calls updates are ignored.
            MercenaryEvent::Update(packet) if state.active => {
                let value = packet.value;
                match packet.variable {
                    5 => state.health_points = value,
                    6 => state.maximum_health_points = value,
                    7 => state.spell_points = value,
                    8 => state.maximum_spell_points = value,
                    41 => state.attack = value as u16,
                    49 => state.hit = value as u16,
                    53 => state.attack_speed = value as u16,
                    // 0x7C520F writes the flee slot [0x1138ED8] (rAthena SP_MERCFLEE).
                    165 => state.flee = value as u16,
                    189 => state.kills = value,
                    190 => state.faith = value as u16,
                    _ => {}
                }
            }
            MercenaryEvent::Update(_) => {}
            // 0x7A57C3: replaces the skill list of the skill window 0x7E.
            MercenaryEvent::Skills(packet) => {
                let previous = std::mem::take(&mut state.skills);
                let mut skills = Vec::with_capacity(packet.skills.len());
                for skill in packet.skills {
                    // 0x60F7F0 draws the skill table's name and the `item\<resource>.bmp` icon (0x8563A0), not the packet's.
                    let information = <SkillListInformation as Table>::try_get(&self.library, skill.skill_id);
                    let icon = information.and_then(|information| {
                        self.texture_loader
                            .get_or_load(&format!("유저인터페이스\\item\\{}.bmp", information.file_name), ImageType::Color)
                            .ok()
                    });
                    skills.push(MercenarySkill {
                        id: skill.skill_id.0,
                        kind: skill.skill_type,
                        level: skill.skill_level.0,
                        spell_points: skill.spell_point_cost,
                        name: information.map_or(skill.skill_name, |information| information.name.clone()),
                        icon,
                        // 0xA11F30: bSeperateLv of the skill table.
                        selectable: information.is_some_and(|information| information.can_select_level),
                        upgradable: skill.upgradable != 0,
                        // The chosen level of a skill is kept in a table by id (0x8541D0), not in the list.
                        chosen: previous.iter().find(|old| old.id == skill.skill_id.0).map_or(0, |old| old.chosen),
                        range: skill.attack_range.0,
                    });
                }
                state.skill_selected = state.skill_selected.filter(|&index| index < skills.len());
                state.skills = skills;
            }
            // 0x7BADE0 / 0x7BAE50: stored at 0x113943C..0x113944C, no window.
            MercenaryEvent::ElementalInfo(packet) => {
                state.elemental_active = true;
                state.elemental_id = packet.entity_id.0;
                state.elemental_health_points = packet.health_points;
                state.elemental_maximum_health_points = packet.maximum_health_points;
                state.elemental_spell_points = packet.spell_points;
                state.elemental_maximum_spell_points = packet.maximum_spell_points;
            }
            // 0x7BAE50 ignores the update while the elemental id [0x113943C] is -1 (0x7BAE53).
            MercenaryEvent::ElementalUpdate(_) if !state.elemental_active => {}
            MercenaryEvent::ElementalUpdate(packet) => match packet.variable {
                5 => state.elemental_health_points = packet.value,
                6 => state.elemental_maximum_health_points = packet.value,
                7 => state.elemental_spell_points = packet.value,
                8 => state.elemental_maximum_spell_points = packet.value,
                _ => {}
            },
        }
    }

    /// 0x752D00: the own mercenary leaves the view, both windows close and the record resets (the elemental stays).
    pub(crate) fn mercenary_entity_vanished(&mut self, entity_id: u32) {
        let state = self.client_state.follow_mut(client_state().mercenary());
        if state.active && state.entity_id == entity_id {
            state.active = false;
            state.skills.clear();
            state.skill_target = None;
            for class in [WindowClass::Mercenary, WindowClass::MercenarySkills, WindowClass::MercenaryConfirm] {
                self.interface.close_window_with_class(class);
            }
        } else if state.elemental_active && state.elemental_id == entity_id {
            state.elemental_active = false;
        }
    }
}
