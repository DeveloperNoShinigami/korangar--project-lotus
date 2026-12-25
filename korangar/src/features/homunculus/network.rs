//! Network events of the homunculus (kro_c1.exe handler addresses in the comments).

use korangar_networking::{HomunculusEvent, InventoryItemDetails, MessageColor};
use ragnarok_packets::{ClientTick, ItemId};

use super::state::{HomunculusSkill, HomunculusStatePathExt};
use crate::loaders::ImageType;
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{ItemName, ItemNameKey, SkillListInformation, Table};

/// 0x7CFF40 starving line: 0x642FB0(1, MSI 0x3FA, 0xFF).
pub(super) const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 };
/// 0x7BDC70: 0xFFFF64.
pub(super) const FED: MessageColor = MessageColor::Rgb { red: 100, green: 255, blue: 255 };
/// 0x7BDD0C (failure): 0x1E1EF5.
const NOT_FED: MessageColor = MessageColor::Rgb { red: 245, green: 30, blue: 30 };

/// The printf of the exe's message strings: each `%s` / `%d` takes the next argument.
pub(super) fn fill(format: &str, arguments: &[String]) -> String {
    let mut arguments = arguments.iter();
    let mut text = String::new();
    let mut rest = format;
    while let Some(position) = rest.find('%') {
        text.push_str(&rest[..position]);
        match rest.as_bytes().get(position + 1) {
            Some(b's' | b'd') => {
                text.push_str(arguments.next().map(String::as_str).unwrap_or_default());
                rest = &rest[position + 2..];
            }
            _ => {
                text.push('%');
                rest = &rest[position + 1..];
            }
        }
    }
    text.push_str(rest);
    text
}

impl Client {
    /// Handles one `NetworkEvent::Homunculus`.
    pub(crate) fn handle_homunculus_event(&mut self, event: HomunculusEvent, _client_tick: ClientTick) {
        match event {
            // 0x7CFF40: copies the record, then the starving warning at hunger 1, 5 or 10 once per value (MSI 0x3FA).
            HomunculusEvent::Property(packet) => {
                let starving = matches!(packet.hunger, 1 | 5 | 10)
                    && self.client_state.follow(client_state().homunculus().starving_warned()).ne(&packet.hunger);
                let homunculus = self.client_state.follow_mut(client_state().homunculus());
                homunculus.name = packet.name.trim_end_matches('\0').to_owned();
                homunculus.flags = packet.flags;
                homunculus.level = packet.level;
                homunculus.hunger = packet.hunger;
                homunculus.intimacy = packet.intimacy;
                homunculus.attack = packet.attack;
                homunculus.magic_attack = packet.magic_attack;
                homunculus.hit = packet.hit;
                homunculus.critical = packet.critical;
                homunculus.defense = packet.defense;
                homunculus.magic_defense = packet.magic_defense;
                homunculus.flee = packet.flee;
                homunculus.attack_motion = packet.attack_motion;
                homunculus.health_points = packet.health_points;
                homunculus.maximum_health_points = packet.maximum_health_points;
                homunculus.spell_points = packet.spell_points;
                homunculus.maximum_spell_points = packet.maximum_spell_points;
                homunculus.experience = packet.experience;
                homunculus.experience_next = packet.experience_next;
                homunculus.skill_points = packet.skill_points;
                homunculus.attack_range = packet.attack_range;
                // The rename edit shows the stored name (OnCreate 0xA4F070).
                homunculus.name_edit = homunculus.name.clone();
                if starving {
                    homunculus.starving_warned = packet.hunger;
                    let text = self.msg_text(0x3FA);
                    self.talk_line(text, RED, ChatChannel::System, 0x0BA4);
                }
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("homunculus_info", serde_json::json!({ "level": packet.level, "hunger": packet.hunger }));
                }
                self.homunculus_auto_feed_check();
            }
            // 0x7BF3C0: type 1 experience, 5 health points, 7 spell points; any other type changes nothing.
            HomunculusEvent::ParameterChange(packet) => {
                let homunculus = self.client_state.follow_mut(client_state().homunculus());
                match packet.kind {
                    1 => homunculus.experience = packet.value as i64,
                    5 => homunculus.health_points = packet.value as u32,
                    7 => homunculus.spell_points = packet.value as u32,
                    _ => {}
                }
            }
            // 0x7B9BB0: state 0 makes the homunculus current, 1 intimacy, 2 hunger, 3 accessory.
            HomunculusEvent::State(packet) => {
                let homunculus = self.client_state.follow_mut(client_state().homunculus());
                match packet.state {
                    0 => {
                        homunculus.entity_id = packet.entity_id.0;
                        homunculus.present = true;
                    }
                    1 => homunculus.intimacy = packet.data as u16,
                    2 => homunculus.hunger = packet.data as u16,
                    3 => homunculus.accessory = packet.data,
                    _ => {}
                }
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event(
                        "homunculus_state",
                        serde_json::json!({ "state": packet.state, "data": packet.data, "entity_id": packet.entity_id.0 }),
                    );
                }
                if packet.state == 2 {
                    self.homunculus_auto_feed_check();
                }
            }
            // 0x7BD8F0: success MSI 0xCD1 (name, remaining) in 0xFFFF64; failure MSI 0x24F (the item name) in 0x1E1EF5.
            HomunculusEvent::Feed(packet) => {
                let item_id = ItemId(packet.item_id);
                let name = self.library.get::<ItemName>(ItemNameKey { item_id, is_identified: true }).to_string();
                if packet.result != 0 {
                    // ponytail: the exe's %d source (0x853220 record +0x10) is not traced; the inventory amount stands in for it.
                    let remaining: u32 = self
                        .client_state
                        .follow(client_state().inventory().items())
                        .iter()
                        .filter(|item| item.item_id == item_id)
                        .map(|item| match item.details {
                            InventoryItemDetails::Regular { amount, .. } => u32::from(amount),
                            InventoryItemDetails::Equippable { .. } => 1,
                        })
                        .sum();
                    let text = fill(&self.msg_text(0xCD1), &[name, remaining.to_string()]);
                    self.talk_line(text, FED, ChatChannel::System, 0x022F);
                } else {
                    let text = fill(&self.msg_text(0x24F), &[name]);
                    self.talk_line(text, NOT_FED, ChatChannel::System, 0x022F);
                }
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("homunculus_feed", serde_json::json!({ "result": packet.result, "item_id": packet.item_id }));
                }
            }
            // 0x7A57C3: every entry is stored (the list is replaced by the packet).
            HomunculusEvent::SkillList(packet) => {
                let previous = std::mem::take(&mut self.client_state.follow_mut(client_state().homunculus()).skills);
                let skills = packet
                    .skills
                    .iter()
                    .map(|skill| {
                        // 0x60F7F0 draws the skill table's name and the `item\<resource>.bmp` icon (0x8563A0), not the packet's.
                        let information = <SkillListInformation as Table>::try_get(&self.library, skill.skill_id);
                        let icon = information.and_then(|information| {
                            self.texture_loader
                                .get_or_load(&format!("유저인터페이스\\item\\{}.bmp", information.file_name), ImageType::Color)
                                .ok()
                        });
                        HomunculusSkill {
                            id: skill.skill_id.0,
                            kind: skill.skill_type as u32,
                            level: skill.skill_level.0,
                            spell_points: skill.spell_point_cost,
                            name: information.map_or_else(|| skill.skill_name.clone(), |information| information.name.clone()),
                            icon,
                            // 0xA11F30: bSeperateLv of the skill table.
                            selectable: information.is_some_and(|information| information.can_select_level),
                            upgradable: skill.upgradable != 0,
                            chosen: previous.iter().find(|old| old.id == skill.skill_id.0).map_or(0, |old| old.chosen),
                            range: skill.attack_range.0,
                        }
                    })
                    .collect::<Vec<_>>();
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("homunculus_skills", serde_json::json!({ "count": skills.len() }));
                }
                let state = self.client_state.follow_mut(client_state().homunculus());
                state.skill_selected = state.skill_selected.filter(|&index| index < skills.len());
                state.skills = skills;
            }
            // 0x7D46A0: the row of that skill id is replaced (or added).
            HomunculusEvent::SkillUpdate(packet) => {
                let skill = HomunculusSkill {
                    id: packet.skill_id.0,
                    level: packet.skill_level.0,
                    spell_points: packet.spell_point_cost,
                    upgradable: packet.upgradable != 0,
                    ..HomunculusSkill::default()
                };
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("homunculus_skill_update", serde_json::json!({ "id": skill.id, "level": skill.level }));
                }
                let skills = &mut self.client_state.follow_mut(client_state().homunculus()).skills;
                match skills.iter_mut().find(|row| row.id == skill.id) {
                    Some(row) => {
                        row.level = skill.level;
                        row.spell_points = skill.spell_points;
                        row.upgradable = skill.upgradable;
                    }
                    None => skills.push(skill),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fill_takes_arguments_in_order() {
        let text = super::fill("Fed. '%s' - %d remaining", &["Pet Food".to_owned(), "3".to_owned()]);
        assert_eq!(text, "Fed. 'Pet Food' - 3 remaining");
        assert_eq!(super::fill("100%", &[]), "100%");
    }
}
