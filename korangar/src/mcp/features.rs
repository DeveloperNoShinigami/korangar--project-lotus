//! Game features of the dev client that MCP wraps one to one: equipment,
//! skills, stats, emotions and NPC shops (friends moved to `tools/friends.rs`).
//!
//! Every operation queues the same [`InputEvent`] that the matching window
//! emits (equipment drag and drop, stat "+" button, shop carts, friend list),
//! except casting skills, which sends the request of the hotbar cast without
//! needing a hotbar slot and mouse position.

use korangar_networking::{InventoryItem, InventoryItemDetails, ItemQuantity, ShopItem};
use ragnarok_packets::{
    BuyOrSellOption, EntityId, EquipPosition, HotbarSlot, InventoryIndex, ShopId, SkillId, SkillLevel, SkillType, SoldItemInformation,
    StatUpType, TilePosition,
};
use serde_json::{Value, json};

use super::{ItemSelector, Op, SkillTarget, efst};
use crate::Client;
use crate::input::InputEvent;
use crate::interface::resource::{ItemSource, SkillSource};
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::skills::{SkillTreeLayoutPathExt, SkillTreePathExt};
use crate::state::{ClientStatePathExt, client_state, this_entity, this_player};
use crate::world::{Entity, ResourceMetadata};

/// Single equipment slots with the names used by the tools.
const SLOT_NAMES: &[(&str, EquipPosition)] = &[
    ("head_top", EquipPosition::HEAD_TOP),
    ("head_middle", EquipPosition::HEAD_MIDDLE),
    ("head_lower", EquipPosition::HEAD_LOWER),
    ("right_hand", EquipPosition::RIGHT_HAND),
    ("left_hand", EquipPosition::LEFT_HAND),
    ("armor", EquipPosition::ARMOR),
    ("shoes", EquipPosition::SHOES),
    ("garment", EquipPosition::GARMENT),
    ("left_accessory", EquipPosition::LEFT_ACCESSORY),
    ("right_accessory", EquipPosition::RIGTH_ACCESSORY),
    ("ammo", EquipPosition::AMMO),
    ("costume_head_top", EquipPosition::COSTUME_HEAD_TOP),
    ("costume_head_middle", EquipPosition::COSTUME_HEAD_MIDDLE),
    ("costume_head_lower", EquipPosition::COSTUME_HEAD_LOWER),
    ("costume_garment", EquipPosition::COSTUME_GARMENT),
    ("shadow_armor", EquipPosition::SHADOW_ARMOR),
    ("shadow_weapon", EquipPosition::SHADOW_WEAPON),
    ("shadow_shield", EquipPosition::SHADOW_SHIELD),
    ("shadow_shoes", EquipPosition::SHADOW_SHOES),
    ("shadow_right_accessory", EquipPosition::SHADOW_RIGHT_ACCESSORY),
    ("shadow_left_accessory", EquipPosition::SHADOW_LEFT_ACCESSORY),
];

/// Emotion names of the official client (`/` commands), indexed by emotion id.
const EMOTION_NAMES: &[&str] = &[
    "surprise",
    "question",
    "delight",
    "throb",
    "sweat",
    "aha",
    "fret",
    "anger",
    "money",
    "think",
    "scissor",
    "rock",
    "wrap",
    "flag",
    "bigthrob",
    "thanks",
    "kek",
    "sorry",
    "smile",
    "profusely_sweat",
    "scratch",
    "best",
    "stare_about",
    "huk",
    "o",
    "x",
    "help",
    "go",
    "cry",
    "kik",
    "chup",
    "chupchup",
    "hng",
    "ok",
    "chat_prohibit",
    "indonesia_flag",
    "stare",
    "hungry",
    "cool",
    "merong",
    "shy",
    "goodboy",
    "sptime",
    "sexy",
    "comeon",
    "sleepy",
    "congratulation",
    "hptime",
    "ph_flag",
    "my_flag",
    "si_flag",
    "br_flag",
    "spark",
    "confuse",
    "ohno",
    "hum",
    "blabla",
    "otl",
    "dice1",
    "dice2",
    "dice3",
    "dice4",
    "dice5",
    "dice6",
    "india_flag",
    "luv",
    "flag8",
    "flag9",
    "mobile",
    "mail",
    "antenna0",
    "antenna1",
    "antenna2",
    "antenna3",
    "hum2",
    "abs",
    "oops",
];

/// Name of an emotion id, if it is a known one.
pub fn emotion_name(emotion: u8) -> Option<&'static str> {
    EMOTION_NAMES.get(emotion as usize).copied()
}

/// Emotion id for a name of [`EMOTION_NAMES`].
pub fn emotion_by_name(name: &str) -> Option<u8> {
    let name = name.trim().trim_start_matches('/').to_ascii_lowercase();
    EMOTION_NAMES.iter().position(|candidate| *candidate == name).map(|index| index as u8)
}

fn slot_names(position: EquipPosition) -> Vec<&'static str> {
    SLOT_NAMES
        .iter()
        .filter(|(_, flag)| position.contains(*flag))
        .map(|(name, _)| *name)
        .collect()
}

fn parse_slot(name: &str) -> Result<EquipPosition, String> {
    let wanted = name.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    SLOT_NAMES
        .iter()
        .find(|(slot, _)| *slot == wanted)
        .map(|(_, flag)| *flag)
        .ok_or_else(|| {
            let names: Vec<&str> = SLOT_NAMES.iter().map(|(slot, _)| *slot).collect();
            format!("Unknown equipment slot '{name}'. Use one of: {}", names.join(", "))
        })
}

fn item_type_name(item_type: u8) -> &'static str {
    match item_type {
        0 => "healing",
        2 => "usable",
        3 => "etc",
        4 => "armor",
        5 => "weapon",
        6 => "card",
        7 => "pet_egg",
        8 => "pet_armor",
        10 => "ammo",
        11 => "delay_consume",
        12 => "shadow_gear",
        18 => "cash",
        _ => "other",
    }
}

fn skill_type_name(skill_type: SkillType) -> &'static str {
    match skill_type {
        SkillType::Passive => "passive",
        SkillType::Attack => "attack",
        SkillType::Ground => "ground",
        SkillType::SelfCast => "self",
        SkillType::Support => "support",
        SkillType::Trap => "trap",
    }
}

fn equipped_position(item: &InventoryItem<ResourceMetadata>) -> EquipPosition {
    match &item.details {
        InventoryItemDetails::Regular { equipped_position, .. } => *equipped_position,
        InventoryItemDetails::Equippable { equipped_position, .. } => *equipped_position,
    }
}

/// JSON description of an inventory item, shared by the state snapshot and
/// the equipment tools.
pub fn item_json(item: &InventoryItem<ResourceMetadata>) -> Value {
    let equipped = equipped_position(item);
    let mut value = json!({
        "index": item.index.0,
        "item_id": item.item_id.0,
        "name": item.metadata.name,
        "type": item_type_name(item.item_type),
        "equipped": !equipped.is_empty(),
        "equipped_slots": slot_names(equipped),
        "identified": item.is_identified(),
    });

    match &item.details {
        InventoryItemDetails::Regular { amount, .. } => {
            value["amount"] = json!(amount);
        }
        InventoryItemDetails::Equippable {
            equip_position,
            refinement_level,
            ..
        } => {
            value["amount"] = json!(1);
            value["equippable_slots"] = json!(slot_names(*equip_position));
            value["refine"] = json!(refinement_level);
        }
    }
    value
}

fn shop_item_quantity(quantity: ItemQuantity) -> Value {
    match quantity {
        ItemQuantity::Fixed(amount) => json!(amount),
        ItemQuantity::Infinite => Value::Null,
    }
}

impl Client {
    fn mcp_inventory_items(&self) -> &Vec<InventoryItem<ResourceMetadata>> {
        self.client_state.follow(client_state().inventory().items())
    }

    fn mcp_stat(&self, name: &str) -> Option<i64> {
        self.mcp.as_ref().and_then(|mcp| mcp.stats.get(name).copied())
    }

    pub(crate) fn mcp_own_entity_id(&self) -> Option<EntityId> {
        self.client_state.try_follow(this_entity()).map(Entity::get_entity_id)
    }

    /// Finds the inventory item an [`ItemSelector`] names. With `equipped`
    /// set, only items in that state are considered.
    pub(super) fn mcp_find_item(&self, selector: &ItemSelector, equipped: Option<bool>) -> Result<&InventoryItem<ResourceMetadata>, String> {
        let items = self.mcp_inventory_items();
        let state_matches = |item: &&InventoryItem<ResourceMetadata>| match equipped {
            Some(wanted) => (!equipped_position(item).is_empty()) == wanted,
            None => true,
        };

        if let Some(index) = selector.index {
            let item = items
                .iter()
                .find(|item| item.index.0 == index)
                .ok_or_else(|| format!("There is no inventory item with index {index}."))?;
            return match state_matches(&item) {
                true => Ok(item),
                false => Err(format!(
                    "Item {index} ({}) is {}.",
                    item.metadata.name,
                    if equipped == Some(true) { "not equipped" } else { "already equipped" }
                )),
            };
        }

        if let Some(item_id) = selector.item_id {
            return items
                .iter()
                .filter(state_matches)
                .find(|item| item.item_id.0 == item_id)
                .ok_or_else(|| {
                    format!(
                        "No {} inventory item with item_id {item_id}.",
                        if equipped == Some(true) { "equipped" } else { "matching" }
                    )
                });
        }

        if let Some(slot) = &selector.slot {
            let flag = parse_slot(slot)?;
            return items
                .iter()
                .find(|item| equipped_position(item).contains(flag))
                .ok_or_else(|| format!("Nothing is equipped in slot '{slot}'."));
        }

        if let Some(name) = &selector.name {
            let lower = name.to_ascii_lowercase();
            let candidates: Vec<&InventoryItem<ResourceMetadata>> = items.iter().filter(state_matches).collect();
            return candidates
                .iter()
                .find(|item| item.metadata.name.eq_ignore_ascii_case(name))
                .or_else(|| candidates.iter().find(|item| item.metadata.name.to_ascii_lowercase().contains(&lower)))
                .copied()
                .ok_or_else(|| format!("No matching inventory item named '{name}'."));
        }

        Err("Give one of index, item_id, name or slot.".to_owned())
    }

    /// Equipment by slot name: what is worn right now.
    pub(super) fn mcp_equipment_json(&self) -> Value {
        let mut slots = serde_json::Map::new();
        for item in self.mcp_inventory_items() {
            let equipped = equipped_position(item);
            if equipped.is_empty() {
                continue;
            }
            for name in slot_names(equipped) {
                slots.insert(
                    name.to_owned(),
                    json!({
                        "index": item.index.0,
                        "item_id": item.item_id.0,
                        "name": item.metadata.name,
                        "refine": match &item.details {
                            InventoryItemDetails::Equippable { refinement_level, .. } => json!(refinement_level),
                            InventoryItemDetails::Regular { .. } => Value::Null,
                        },
                    }),
                );
            }
        }
        Value::Object(slots)
    }

    /// Stats of the character: primary stats with bonus and raise cost, weight,
    /// zeny, experience and the derived combat values.
    pub(super) fn mcp_stats_json(&self) -> Value {
        let Some(player) = self.client_state.try_follow(this_player()) else {
            return Value::Null;
        };

        let primary = |base: i32, bonus: i32, cost: u8| json!({ "base": base, "bonus": bonus, "total": base + bonus, "cost": cost });
        let mut stats = json!({
            "str": primary(player.strength, player.bonus_strength, player.strength_stat_points_cost),
            "agi": primary(player.agility, player.bonus_agility, player.agility_stat_points_cost),
            "vit": primary(player.vitality, player.bonus_vitality, player.vitality_stat_points_cost),
            "int": primary(player.intelligence, player.bonus_intelligence, player.intelligence_stat_points_cost),
            "dex": primary(player.dexterity, player.bonus_dexterity, player.dexterity_stat_points_cost),
            "luk": primary(player.luck, player.bonus_luck, player.luck_stat_points_cost),
            "pow": primary(player.traits.base[0], player.traits.bonus[0], player.traits.cost[0]),
            "sta": primary(player.traits.base[1], player.traits.bonus[1], player.traits.cost[1]),
            "wis": primary(player.traits.base[2], player.traits.bonus[2], player.traits.cost[2]),
            "spl": primary(player.traits.base[3], player.traits.bonus[3], player.traits.cost[3]),
            "con": primary(player.traits.base[4], player.traits.bonus[4], player.traits.cost[4]),
            "crt": primary(player.traits.base[5], player.traits.bonus[5], player.traits.cost[5]),
            "trait_points": player.traits.points,
            "p_atk": player.traits.physical_attack,
            "s_matk": player.traits.spell_magic_attack,
            "res": player.traits.resistance,
            "mres": player.traits.magic_resistance,
            "h_plus": player.traits.healing_plus,
            "c_rate": player.traits.critical_damage_rate,
            "stat_points": player.stat_points,
            "skill_points": player.skill_points,
            "base_level": player.base_level,
            "job_level": player.job_level,
            "attack_speed_raw": player.attack_speed,
        });

        if let Some(mcp) = self.mcp.as_ref() {
            for (name, value) in &mcp.stats {
                stats[*name] = json!(value);
            }
        }
        stats
    }

    /// Active status effects of the character (icon id, name, time left).
    pub(super) fn mcp_status_effects_json(&self) -> Value {
        let (Some(mcp), Some(own)) = (self.mcp.as_ref(), self.mcp_own_entity_id()) else {
            return json!([]);
        };
        let effects: Vec<Value> = mcp
            .statuses
            .iter()
            .filter(|status| status.entity_id == own.0)
            .map(|status| {
                let remaining = match status.remaining_ms {
                    0 => None,
                    left => Some(u64::from(left).saturating_sub(status.since.elapsed().as_millis() as u64)),
                };
                json!({
                    "index": status.index,
                    "name": efst::efst_name(status.index),
                    "duration_ms": (status.duration_ms != 0).then_some(status.duration_ms),
                    "remaining_ms": remaining,
                })
            })
            .collect();
        json!(effects)
    }

    /// The open shop, with readable price lists.
    pub(super) fn mcp_shop_json(&self) -> Value {
        let is_open = |class| self.interface.is_window_with_class_open(class);
        let mode = if is_open(WindowClass::Buy) {
            Some("buy")
        } else if is_open(WindowClass::Sell) {
            Some("sell")
        } else if is_open(WindowClass::BuyOrSell) {
            Some("prompt")
        } else {
            None
        };

        let zeny = self.mcp_stat("zeny");
        let last_result = self
            .mcp
            .as_ref()
            .and_then(|mcp| mcp.shop_result.as_ref())
            .map(|(sequence, text)| json!({ "sequence": sequence, "result": text }));

        let Some(mode) = mode else {
            return json!({ "open": false, "zeny": zeny, "last_result": last_result });
        };

        let buy_items: Vec<Value> = match mode {
            "buy" => self
                .client_state
                .follow(client_state().shop_items())
                .iter()
                .map(|item| {
                    json!({
                        "item_id": item.item_id.0,
                        "name": item.metadata.name,
                        "type": item_type_name(item.item_type),
                        "price": item.price.0,
                        "weight": item.weight,
                        "quantity": shop_item_quantity(item.quantity),
                    })
                })
                .collect(),
            _ => Vec::new(),
        };

        let sell_items: Vec<Value> = match mode {
            "sell" => self
                .client_state
                .follow(client_state().sell_items())
                .iter()
                .map(|item| {
                    json!({
                        "index": item.inventory_index.0,
                        "name": item.metadata.0.name,
                        "amount": item.metadata.1,
                        "price": item.price.0,
                        "overcharge_price": item.overcharge_price.0,
                    })
                })
                .collect(),
            _ => Vec::new(),
        };

        json!({
            "open": true,
            "mode": mode,
            "shop_id": self.mcp.as_ref().and_then(|mcp| mcp.buy_or_sell_shop),
            "zeny": zeny,
            "buy_items": buy_items,
            "sell_items": sell_items,
            "last_result": last_result,
        })
    }

    pub(super) fn mcp_skills_json(&self) -> Value {
        let layout = self.client_state.follow(client_state().skill_tree().layout().tabs());
        let display_name = |skill_id: SkillId| -> Option<String> {
            layout
                .iter()
                .flat_map(|tab| tab.skills.values())
                .find(|skill| skill.skill_id == skill_id)
                .map(|skill| skill.skill_name.clone())
        };

        let points_available = self
            .client_state
            .try_follow(this_player())
            .is_some_and(|player| player.skill_points > 0);

        let skills: Vec<Value> = self
            .client_state
            .follow(client_state().skill_tree().skills())
            .iter()
            .map(|skill| {
                json!({
                    "skill_id": skill.skill_id.0,
                    "name": skill.skill_name,
                    "display_name": display_name(skill.skill_id),
                    "level": skill.skill_level.0,
                    "type": skill_type_name(skill.skill_type),
                    "sp_cost": skill.spell_point_cost,
                    "range": skill.attack_range.0,
                    "can_level_up": skill.upgradable && points_available,
                })
            })
            .collect();

        let skill_points = self.client_state.try_follow(this_player()).map(|player| player.skill_points);
        json!({ "skill_points": skill_points, "skills": skills })
    }

    pub(super) fn mcp_run_feature(&mut self, op: Op) -> Result<Value, String> {
        match op {
            Op::Equip { item, position } => {
                self.mcp_require_in_game()?;
                let item = self.mcp_find_item(&item, Some(false))?.clone();

                let position = match position {
                    Some(name) => parse_slot(&name)?,
                    None => match &item.details {
                        InventoryItemDetails::Equippable { equip_position, .. } => *equip_position,
                        InventoryItemDetails::Regular { .. } if item.item_type == 10 => EquipPosition::AMMO,
                        InventoryItemDetails::Regular { .. } => {
                            return Err(format!("'{}' is not equipment (type {}).", item.metadata.name, item_type_name(item.item_type)));
                        }
                    },
                };

                let described = item_json(&item);
                self.input_event_buffer.push(InputEvent::MoveItem {
                    source: ItemSource::Inventory,
                    destination: ItemSource::Equipment { position },
                    item,
                });
                Ok(json!({ "queued": "equip", "item": described, "position": slot_names(position) }))
            }
            Op::Unequip { item } => {
                self.mcp_require_in_game()?;
                let item = self.mcp_find_item(&item, Some(true))?.clone();
                let position = equipped_position(&item);

                let described = item_json(&item);
                self.input_event_buffer.push(InputEvent::MoveItem {
                    source: ItemSource::Equipment { position },
                    destination: ItemSource::Inventory,
                    item,
                });
                Ok(json!({ "queued": "unequip", "item": described }))
            }
            Op::SkillList => {
                self.mcp_require_in_game()?;
                Ok(self.mcp_skills_json())
            }
            Op::SkillLevelUp { skill_id, points } => {
                self.mcp_require_in_game()?;
                let skill_id = SkillId(skill_id);
                let skill = self
                    .client_state
                    .follow(client_state().skill_tree().skills())
                    .iter()
                    .find(|skill| skill.skill_id == skill_id)
                    .cloned()
                    .ok_or_else(|| format!("Skill {} is not in the skill tree of this character.", skill_id.0))?;

                let available = self
                    .client_state
                    .try_follow(this_player())
                    .map(|player| player.skill_points)
                    .unwrap_or_default();
                if available == 0 {
                    return Err("There are no skill points to spend.".to_owned());
                }
                if !skill.upgradable {
                    return Err(format!(
                        "{} ({}) cannot be leveled up (maximum level or requirements missing).",
                        skill.skill_name, skill_id.0
                    ));
                }

                let points = points.clamp(1, available.min(u32::from(u16::MAX)) as u16);
                self.input_event_buffer.push(InputEvent::LevelUpSkills {
                    skill_ids: vec![skill_id; points as usize],
                });
                Ok(json!({ "queued": "skill_level_up", "skill": skill.skill_name, "points": points, "level_before": skill.skill_level.0 }))
            }
            Op::CastSkill { skill_id, level, target } => {
                self.mcp_require_in_game()?;
                let skill_id = SkillId(skill_id);
                let skill = self
                    .client_state
                    .follow(client_state().skill_tree().skills())
                    .iter()
                    .find(|skill| skill.skill_id == skill_id)
                    .cloned()
                    .ok_or_else(|| format!("Skill {} is not in the skill tree of this character.", skill_id.0))?;

                if skill.skill_level.0 == 0 {
                    return Err(format!("{} ({}) is not learned yet.", skill.skill_name, skill_id.0));
                }
                if skill.skill_type == SkillType::Passive {
                    return Err(format!("{} is a passive skill.", skill.skill_name));
                }
                let level = match level {
                    Some(level) if level == 0 || level > skill.skill_level.0 => {
                        return Err(format!("{} is learned to level {}; level {level} is not available.", skill.skill_name, skill.skill_level.0));
                    }
                    Some(level) => SkillLevel(level),
                    None => skill.skill_level,
                };

                let own = self.mcp_own_entity_id().ok_or_else(|| "The player entity is not available.".to_owned())?;
                let in_sight = |entity_id: u32| {
                    EntityId(entity_id) == own
                        || self
                            .client_state
                            .follow(client_state().entities())
                            .iter()
                            .any(|entity| entity.get_entity_id().0 == entity_id)
                };

                let described_target;
                let sent = match target {
                    SkillTarget::Entity(entity_id) => {
                        if !in_sight(entity_id) {
                            return Err(format!("No entity with id {entity_id} is in sight."));
                        }
                        described_target = json!({ "entity_id": entity_id });
                        self.networking_system.cast_skill(skill_id, level, EntityId(entity_id))
                    }
                    SkillTarget::Ground { x, y } => {
                        described_target = json!({ "x": x, "y": y });
                        self.networking_system.cast_ground_skill(skill_id, level, TilePosition { x, y })
                    }
                    SkillTarget::ChannelStart(entity_id) => {
                        let entity_id = entity_id.map(EntityId).unwrap_or(own);
                        if !in_sight(entity_id.0) {
                            return Err(format!("No entity with id {} is in sight.", entity_id.0));
                        }
                        described_target = json!({ "entity_id": entity_id.0, "channel": "start" });
                        self.networking_system.cast_channeling_skill(skill_id, level, entity_id)
                    }
                    SkillTarget::ChannelStop => {
                        described_target = json!({ "channel": "stop" });
                        self.networking_system.stop_channeling_skill(skill_id)
                    }
                    SkillTarget::Auto => match skill.skill_type {
                        SkillType::SelfCast | SkillType::Support => {
                            described_target = json!({ "entity_id": own.0, "self": true });
                            self.networking_system.cast_skill(skill_id, level, own)
                        }
                        SkillType::Attack => {
                            return Err(format!("{} needs a target: pass entity_id.", skill.skill_name));
                        }
                        SkillType::Ground | SkillType::Trap => {
                            return Err(format!("{} is cast on the ground: pass x and y.", skill.skill_name));
                        }
                        SkillType::Passive => unreachable!("checked above"),
                    },
                };
                sent.map_err(|_| "Not connected to the map server.".to_owned())?;

                Ok(json!({
                    "queued": "cast_skill",
                    "skill": skill.skill_name,
                    "skill_id": skill_id.0,
                    "type": skill_type_name(skill.skill_type),
                    "level": level.0,
                    "sp_cost": skill.spell_point_cost,
                    "target": described_target,
                }))
            }
            Op::HotbarSet { slot, skill } => {
                self.mcp_require_in_game()?;
                if slot as usize >= crate::state::hotbar::HOTBAR_SLOTS {
                    return Err(format!("Slot {} does not exist (1-{}).", slot + 1, crate::state::hotbar::HOTBAR_SLOTS));
                }
                let hotbar_slot = HotbarSlot(slot);

                let Some(skill) = skill else {
                    let Some(current) = self.client_state.follow(client_state().hotbar()).get_skill_in_slot(hotbar_slot).clone() else {
                        return Ok(json!({ "queued": "hotbar_clear", "slot": slot + 1, "was_empty": true }));
                    };
                    self.input_event_buffer.push(InputEvent::MoveSkill {
                        source: SkillSource::Hotbar { slot: hotbar_slot },
                        destination: SkillSource::SkillTree,
                        skill: current,
                    });
                    return Ok(json!({ "queued": "hotbar_clear", "slot": slot + 1 }));
                };

                let wanted = skill.trim().to_ascii_lowercase();
                let learned = self
                    .client_state
                    .follow(client_state().skill_tree().skills())
                    .iter()
                    .find(|learned| {
                        wanted.parse::<u16>().ok() == Some(learned.skill_id.0)
                            || learned.skill_name.to_ascii_lowercase() == wanted
                            // "Bash" for SM_BASH: the name without the job prefix.
                            || learned.skill_name.to_ascii_lowercase().split_once('_').is_some_and(|(_, rest)| rest == wanted)
                            || learned.skill_name.to_ascii_lowercase().replace(['_', ' '], "") == wanted.replace(['_', ' '], "")
                    })
                    .cloned()
                    .ok_or_else(|| format!("Skill '{skill}' is not in the skill tree of this character."))?;
                if learned.skill_level.0 == 0 {
                    return Err(format!("{} ({}) is not learned yet.", learned.skill_name, learned.skill_id.0));
                }

                // Like a drag from the skill tree: the layout entry with the learned level.
                let mut learnable = self
                    .client_state
                    .follow(client_state().skill_tree().layout().tabs())
                    .iter()
                    .flat_map(|tab| tab.skills.values())
                    .find(|learnable| learnable.skill_id == learned.skill_id)
                    .cloned()
                    .ok_or_else(|| format!("{} is not in the skill tree layout.", learned.skill_name))?;
                learnable.maximum_level = learned.skill_level;

                self.input_event_buffer.push(InputEvent::MoveSkill {
                    source: SkillSource::SkillTree,
                    destination: SkillSource::Hotbar { slot: hotbar_slot },
                    skill: learnable,
                });
                Ok(json!({
                    "queued": "hotbar_set",
                    "slot": slot + 1,
                    "row": slot as usize / crate::state::hotbar::HOTBAR_COLUMNS,
                    "key": format!("F{}", slot as usize % crate::state::hotbar::HOTBAR_COLUMNS + 1),
                    "skill": learned.skill_name,
                    "skill_id": learned.skill_id.0,
                    "level": learned.skill_level.0,
                }))
            }
            Op::HotbarLocalRow { row } => {
                self.mcp_require_in_game()?;
                self.client_state.follow_mut(client_state().hotbar()).set_active_row(row);
                Ok(json!({ "local_active_row": self.client_state.follow(client_state().hotbar()).active_row_index() }))
            }
            Op::StatUp { stat, amount } => {
                self.mcp_require_in_game()?;
                let amount = amount.max(1);
                let player = self
                    .client_state
                    .try_follow(this_player())
                    .ok_or_else(|| "The player is not available.".to_owned())?;

                let traits = &player.traits;
                let (name, cost, make): (&str, u8, fn(u8) -> StatUpType) = match stat.trim().to_ascii_lowercase().as_str() {
                    // The trait stats (4th jobs) cost trait points (0x0B24).
                    "pow" | "power" => ("pow", traits.cost[0], |amount| StatUpType::Power { amount }),
                    "sta" | "stamina" => ("sta", traits.cost[1], |amount| StatUpType::Stamina { amount }),
                    "wis" | "wisdom" => ("wis", traits.cost[2], |amount| StatUpType::Wisdom { amount }),
                    "spl" | "spell" => ("spl", traits.cost[3], |amount| StatUpType::Spell { amount }),
                    "con" | "concentration" => ("con", traits.cost[4], |amount| StatUpType::Concentration { amount }),
                    "crt" | "creativity" => ("crt", traits.cost[5], |amount| StatUpType::Creativity { amount }),
                    "str" | "strength" => ("str", player.strength_stat_points_cost, |amount| StatUpType::Strength { amount }),
                    "agi" | "agility" => ("agi", player.agility_stat_points_cost, |amount| StatUpType::Agility { amount }),
                    "vit" | "vitality" => ("vit", player.vitality_stat_points_cost, |amount| StatUpType::Vitality { amount }),
                    "int" | "intelligence" => ("int", player.intelligence_stat_points_cost, |amount| StatUpType::Intelligence { amount }),
                    "dex" | "dexterity" => ("dex", player.dexterity_stat_points_cost, |amount| StatUpType::Dexterity { amount }),
                    "luk" | "luck" => ("luk", player.luck_stat_points_cost, |amount| StatUpType::Luck { amount }),
                    other => return Err(format!("Unknown stat '{other}'. Use str, agi, vit, int, dex, luk, pow, sta, wis, spl, con or crt.")),
                };

                let available = if matches!(name, "pow" | "sta" | "wis" | "spl" | "con" | "crt") { traits.points } else { player.stat_points };
                let needed = u32::from(cost.max(1)) * u32::from(amount);
                if available < needed {
                    return Err(format!(
                        "Raising {name} by {amount} costs {needed} stat points, but the character has {available}."
                    ));
                }

                // One request with the amount, like the chat command `/pow+ <n>` (the exe keeps one request in flight).
                self.input_event_buffer.push(InputEvent::StatUp { stat_type: make(amount) });
                let trait_stat = matches!(name, "pow" | "sta" | "wis" | "spl" | "con" | "crt");
                Ok(json!({ "queued": "stat_up", "stat": name, "amount": amount, "cost": needed, "points_kind": if trait_stat { "trait" } else { "status" }, "points_before": available }))
            }
            Op::Emote { emotion } => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::SendEmotion { emotion });
                Ok(json!({ "queued": "emote", "emotion": emotion, "name": emotion_name(emotion) }))
            }
            Op::ShopList => Ok(self.mcp_shop_json()),
            Op::ShopSelect { buy } => {
                self.mcp_require_in_game()?;
                if !self.interface.is_window_with_class_open(WindowClass::BuyOrSell) {
                    return Err("There is no buy/sell prompt open. Talk to a shop NPC first (kg_npc_talk).".to_owned());
                }
                let shop_id = self
                    .mcp
                    .as_ref()
                    .and_then(|mcp| mcp.buy_or_sell_shop)
                    .ok_or_else(|| "The shop id of the prompt is unknown.".to_owned())?;
                self.input_event_buffer.push(InputEvent::BuyOrSell {
                    shop_id: ShopId(shop_id),
                    buy_or_sell: if buy { BuyOrSellOption::Buy } else { BuyOrSellOption::Sell },
                });
                Ok(json!({ "queued": "shop_select", "choice": if buy { "buy" } else { "sell" } }))
            }
            Op::ShopBuy { items } => {
                self.mcp_require_in_game()?;
                if !self.interface.is_window_with_class_open(WindowClass::Buy) {
                    return Err("The buy list is not open. Talk to a shop NPC and choose buy (kg_shop_select).".to_owned());
                }
                if items.is_empty() {
                    return Err("No items to buy.".to_owned());
                }

                let offered = self.client_state.follow(client_state().shop_items());
                let mut purchase = Vec::new();
                let mut total: u64 = 0;
                let mut total_weight: u64 = 0;
                for (item_id, amount) in &items {
                    if *amount == 0 {
                        return Err(format!("Amount for item {item_id} must be at least 1."));
                    }
                    let offer = offered
                        .iter()
                        .find(|offer| offer.item_id.0 == *item_id)
                        .ok_or_else(|| format!("Item {item_id} is not in the shop's buy list."))?;
                    if let ItemQuantity::Fixed(stock) = offer.quantity
                        && *amount > stock
                    {
                        return Err(format!("The shop has only {stock} of '{}'.", offer.metadata.name));
                    }
                    total += u64::from(offer.price.0) * u64::from(*amount);
                    total_weight += u64::from(offer.weight) * u64::from(*amount);
                    purchase.push(ShopItem {
                        metadata: *amount,
                        item_id: offer.item_id,
                        item_type: offer.item_type,
                        price: offer.price,
                        quantity: offer.quantity,
                        weight: offer.weight,
                        location: offer.location,
                    });
                }

                if let Some(zeny) = self.mcp_stat("zeny")
                    && total > zeny as u64
                {
                    return Err(format!("The purchase costs {total} zeny, but the character has {zeny}."));
                }

                self.input_event_buffer.push(InputEvent::BuyItems { items: purchase });
                Ok(json!({ "queued": "shop_buy", "total_price": total, "total_weight": total_weight }))
            }
            Op::ShopSell { items } => {
                self.mcp_require_in_game()?;
                if !self.interface.is_window_with_class_open(WindowClass::Sell) {
                    return Err("The sell list is not open. Talk to a shop NPC and choose sell (kg_shop_select).".to_owned());
                }
                if items.is_empty() {
                    return Err("No items to sell.".to_owned());
                }

                let offered = self.client_state.follow(client_state().sell_items());
                let mut sold = Vec::new();
                let mut total: u64 = 0;
                for (index, amount) in &items {
                    if *amount == 0 {
                        return Err(format!("Amount for inventory index {index} must be at least 1."));
                    }
                    let offer = offered
                        .iter()
                        .find(|offer| offer.inventory_index.0 == *index)
                        .ok_or_else(|| format!("Inventory index {index} is not in the shop's sell list."))?;
                    if *amount > offer.metadata.1 {
                        return Err(format!("Only {} of '{}' can be sold.", offer.metadata.1, offer.metadata.0.name));
                    }
                    total += u64::from(offer.price.0) * u64::from(*amount);
                    sold.push(SoldItemInformation {
                        inventory_index: InventoryIndex(*index),
                        amount: *amount,
                    });
                }

                self.input_event_buffer.push(InputEvent::SellItems { items: sold });
                Ok(json!({ "queued": "shop_sell", "total_price": total }))
            }
            Op::ShopClose => {
                let is_open = |class| self.interface.is_window_with_class_open(class);
                if !(is_open(WindowClass::Buy) || is_open(WindowClass::Sell) || is_open(WindowClass::BuyOrSell)) {
                    return Err("No shop is open.".to_owned());
                }
                self.input_event_buffer.push(InputEvent::CloseShop);
                // The buy/sell prompt has no own close event; CloseShop closes the list windows.
                self.interface.close_window_with_class(WindowClass::BuyOrSell);
                Ok(json!({ "queued": "shop_close" }))
            }
            other => self.mcp_run_ui(other),
        }
    }
}
