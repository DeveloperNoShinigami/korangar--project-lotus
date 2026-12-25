//! Network events of the combat feature.

use std::time::{Duration, Instant};

use cgmath::Point3;
use korangar_networking::{CombatEvent, MessageColor};
use ragnarok_packets::{ClientTick, EntityId, ExperienceType};

use super::state::{CastBar, CombatStatePathExt, Cooldown};
use crate::Client;
use crate::loaders::GAT_TILE_SIZE;
use crate::state::skills::{SkillTreeLayoutPathExt, SkillTreePathExt};
use crate::state::{ChatMessage, ClientStatePathExt, client_state, this_entity};
use crate::world::{DamageNumber, LuckyDodge, Miss, Particle};
use crate::graphics::ScreenSize;
use crate::renderer::GameInterfaceRenderer;
use crate::world::Camera;
use crate::world::{ItemName, ItemNameKey};

/// Seconds between the numbers of a multi-hit skill (0x01DE / 0x0115 `div`).
pub(crate) const HIT_INTERVAL: f32 = 0.2;

/// A particle that starts `delay` seconds later (multi-hit numbers appear one after the other).
struct Delayed {
    delay: f32,
    inner: Box<dyn Particle + Send + Sync>,
}

impl Particle for Delayed {
    fn update(&mut self, delta_time: f32) -> bool {
        if self.delay > 0.0 {
            self.delay -= delta_time;
            return true;
        }
        self.inner.update(delta_time)
    }

    fn render(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize) {
        if self.delay <= 0.0 {
            self.inner.render(renderer, camera, window_size);
        }
    }
}

/// A name a `ZC_ACK_TOUSESKILL` line needs: a skill name (exe 0xA11480), an item
/// name (exe item object 0x92C970 / 0x92D720, identified flag at +0x5C) or the
/// msgstringtable line with that id (exe 0x477530).
pub(crate) enum FailureName {
    Skill(u16),
    Item { item_id: u32, identified: bool },
    Message(i32),
}

/// Chat lines of a `ZC_ACK_TOUSESKILL` failure as the original client prints them
/// (exe 0x7B3612: switch on the cause, table 0x7B4244; msgstringtable ids in
/// comments). Empty = the original prints nothing for this cause (0x7B4224). The
/// causes that the original gates on its option flag [0x1138C8C] are printed (flag
/// assumed on). `name` resolves the skill / item / message names some lines format in.
pub(crate) fn skill_failure_lines(skill_id: u16, btype: i32, item_id: u32, cause: u8, name: impl Fn(FailureName) -> String) -> Vec<String> {
    let text = match cause {
        // NV_BASIC: which basic skill is missing (exe table 0x7B4404).
        0 if skill_id == 1 => match btype {
            0 => "You haven't learned enough Basic Skills to Trade.", // 159
            1 => "You haven't learned enough Basic Skills to use Emotion icons.", // 160
            2 => "You haven't learned enough Basic Skills to Sit.", // 161
            3 => "You haven't learned enough Basic Skills to create a chat room.", // 162
            4 => "You haven't learned enough Basic Skills to Party.", // 163
            5 => "You haven't learned enough skills to Shout.",   // 164
            6 => "You haven't learned enough skills for Pking.",  // 165
            // 0x7B388F: 383, then 1304.
            7 => {
                return vec![
                    "You haven't learned enough skills for aligning.".to_owned(), // 383
                    "Insufficient Skill Level for joining a Party".to_owned(),    // 1304
                ];
            }
            8 => "Insufficient Skill Level for joining a Party", // 1304
            _ => return Vec::new(),
        },
        0 => match skill_id {
            27 => "Skill Level is not high enough", // 214 (AL_WARP)
            50 => "Steal has failed.",              // 205
            52 => "Envenom skill has failed.",      // 207
            _ => "Skill has failed.",               // 204
        },
        1 => "Insufficient SP",                                                // 202
        2 => "Insufficient HP",                                                // 203
        3 => "You do not have enough ingredients.",                            // 808
        4 => return vec![format!("Cannot use [{}] due to cooldown delay.", name(FailureName::Skill(skill_id)))], // 1460
        5 => "Skill has failed because you do not have enough zeny.",          // 233
        6 => "The skill cannot be used with this weapon.",                     // 239
        7 => "Red Gemstone required.",                                         // 246
        8 => "Blue Gemstone required.",                                        // 247
        9 => "You can't use this Skill because you are over your Weight Limit.", // 580
        10 => "Skill has failed.",                                             // 285
        11 => "This skill can't be used on that target.",                      // 1396
        12 => "You can't use skill because you have exceeded the number Ancilla possession limit", // 1397
        13 => "[Holy Water] is required.",                                     // 1398
        14 => "[Ancilla] is required.",                                        // 1399
        15 => "Cannot be duplicated within a certain distance.",               // 1400
        16 => "This skill requires other skills to be used.",                  // 1401
        17 => "This skill can't be used alone",                                // 1411
        18 => "This skill can be used to certain direction only",              // 1412
        19 => "Cannot summon spheres anymore.",                                // 1413
        20 => "There is no summoned sphere or you do not have enough sphere.", // 1414
        21 => "There is no imitation skills available.",                       // 1415
        22 => "You can't reuse this skill",                                    // 1416
        23 => "Skill can't be used in this state",                             // 1417
        24 => "[Paint Brush] is required.",                                    // 1425
        25 => "Available only on the dragon.",                                 // 1864
        26 => "Use the skills that are not at the specified location.",        // 1427
        27 => "Insufficient SP.",                                              // 1428
        28 => "Objects can be used only near the wall.",                       // 1929
        29 => "This skill requires 1%% experience.",                           // 1932 (printed raw)
        30 => "Amount of party members to cast the skill Chorus SP is low.",   // 1937
        31 => "Can only be used for linked to Weapon Blocking.",               // 1433
        32 => "A weapon coated with Guillotine Cross's Poison is required.",   // 1434
        33 => "Item can only be used when Mado Gear is mounted.",              // 1435
        34 => "Kunai must be equipped to use this skill..",                    // 1948
        35 => "This skill is available only to the player.",                  // 1952
        36 => "This skill is only available during WoE.",                      // 1951
        37 => "Please load a [Cannon Ball].",                                  // 1439
        40 => "Can only be used in Hovering state.",                           // 1450
        43 => "Guillotine Cross Poison is required.",                          // 1453
        50 => "Can't be used while on Mado Gear.",                             // 1462
        51 => "[Magic Book] is required.",                                     // 1474
        52 => "Feel sleepy since Magic Book is too difficult to understand.",  // 1475
        53 => "Not enough saved point.",                                       // 1476
        54 => "Can't read a Magic Book anymore.",                              // 1477
        57 => "Only available when cart is mounted.",                          // 1519
        60 => "Cannot be used anymore.",                                       // 1522
        // 0x7B3BC2: unidentified item name (flag +0x5C = 0) and btype into 1536.
        71 => {
            let item = name(FailureName::Item { item_id, identified: false });
            return vec![format!("[{item}] required '{btype}' amount.")];
        }
        // 0x7B3C78: identified item name into 1538.
        72 => return vec![format!("Please equip [{}].", name(FailureName::Item { item_id, identified: true }))],
        // 0x7B3D32: btype = the needed skill (1559), 0 = 1560.
        73 if btype != 0 => return vec![format!("The skill need [{}].", name(FailureName::Skill(btype as u16)))],
        73 => "The skill need a particular skill.", // 1560
        // 0x7B3D5C: btype = sphere count (1561), 0 = 1562.
        74 if btype != 0 => return vec![format!("Requires {btype} Spirit Sphere.")],
        74 => "Spirit Sphere is required.", // 1562
        // 0x7B3D7D: btype = weapon class.
        78 => match btype {
            0x15 => "[Grenade Launcher] weapon class must be equipped.", // 2561
            0x11 => "[Revolver] weapon class must be equipped.",         // 2557
            0x12 => "[Rifle] weapon class must be equipped.",            // 2556
            0x14 => "[Shotgun] weapon class must be equipped.",          // 2555
            0x13 => "[Gatling Gun] weapon class must be equipped.",      // 2554
            0x0B => "[Bow] must be equipped.",                           // 1691
            0x0D | 0x0E => "[Musical Instrument/Whip] must be equipped.", // 1692
            0x04 => "Must be equipped with [Spear].",                    // 1863
            0x16 => "[Shuriken] must be equipped.",                      // 1994
            _ => return Vec::new(),
        },
        79 => "You have not registered to sell the item.Please Register to sell item.", // 1748
        80 => "You lack of familiarity.",                                      // 1823
        81 => "This is only available on style change for fighting classes.", // 1824
        82 => "This is only available on style change for novice.",           // 1825
        83 => "Current location of the shop and chat room creation is disabled.", // 1954
        84 => "Insufficient bullet",                                           // 2466
        // 0x7B3F6B: btype > 0 = coin count (2553), else 2552.
        85 if btype > 0 => return vec![format!("{btype} Coins are required.")],
        85 => "Requires a Coin.", // 2552
        // 0x7B3630: the msgstringtable line whose id is btype.
        86 => return vec![name(FailureName::Message(btype))],
        87 => "Cannot use skill in this map.",                                 // 2563
        88 => "The SP's summoned enough.",                                     // 2626
        89 => "The same vend shop NPC has been set up",                        // 2982
        90 => return vec![format!("You need {btype} bullet(s) to use the skill.")], // 2997
        91 => return vec![format!("You need {btype} arrow(s) to use the skill.")],  // 3006
        92 => "This skill can only be used when in party.",                    // 3458
        93 => "This skill can only be used when in party.",                    // 3482
        94 => "Partner's SP is insufficient or skill is disabled.",            // 3483
        95 => "No equipped weapon.",                                           // 3529
        96 => "Insufficient energy sphere.",                                   // 3530
        97 => "After Weapon Blocking is triggered, possible skills are available for use for limited duration.", // 3533
        98 => return vec![format!("If it exceeds {btype} it can no longer be installed.")], // 3584
        99 => "There is no Magic Spellbook available.",                        // 3604
        100 => "You don't have enough AP.",                                    // 3643
        101 => return vec![format!("Requires {btype} Servant Weapons")],       // 3773
        102 => "It can be used in the range of the Twinkling Galaxy skill.",   // 3957
        103 => "Requires Soul Energy.",                                        // 3958
        104 => "Not enough Amulets.",                                          // 3959
        105 => "You must be equipped with a Gatling Gun or Shotgun.",          // 3960
        106 => "You must be equipped with a Rifle or Revolver.",               // 3961
        107 => "You must be equipped with a Grenade Launcher or Rifle.",       // 3962
        108 => "You must be equipped with a Gatling Gun or Revolver.",         // 3963
        109 => "You must be equipped with a Shotgun or Grenade Launcher.",     // 3964
        110 => "You must be equipped with a Shield.",                          // 3965
        111 => "The target's Shadow has no space to move to.",                 // 3968
        // 38, 39, 41, 42, 44-49, 55, 56, 58, 59, 61-70, 75-77 and > 111 have no handler (0x7B4224).
        _ => return Vec::new(),
    };
    vec![text.to_owned()]
}

/// msgstringtable line `id` of the client data (exe 0x477530: ids >= 0xF91 give "NO MSG : id").
fn message_string(game_file_loader: &crate::loaders::GameFileLoader, id: i32) -> String {
    use korangar_loaders::FileLoader;

    let fallback = || format!("NO MSG : {id}");
    if !(0..0xF91).contains(&id) {
        return fallback();
    }
    let Ok(bytes) = game_file_loader.get("data\\msgstringtable.txt") else {
        return fallback();
    };
    let (text, ..) = encoding_rs::EUC_KR.decode(&bytes);
    text.lines()
        .nth(id as usize)
        .map(|line| line.trim_end_matches('\r').trim_end_matches('#').to_owned())
        .unwrap_or_else(fallback)
}

/// `ZC_SKILLMSG` 0x0215 (rAthena clif_gospel_info types) as msgstringtable 889..898.
pub(crate) fn skill_message_text(message_id: u32) -> Option<&'static str> {
    Some(match message_id {
        0x15 => "All abnormal status effects have been removed.",                     // 889
        0x16 => "You will be immune to abnormal status effects for the next minute.", // 890
        0x17 => "Your Max HP will stay increased for the next minute.",               // 891
        0x18 => "Your Max SP will stay increased for the next minute.",               // 892
        0x19 => "All of your Stats will stay increased for the next minute.",         // 893
        0x1C => "Your weapon will remain blessed with Holy power for the next minute.", // 894
        0x1D => "Your armor will remain blessed with Holy power for the next minute.",  // 895
        0x1E => "Your Defense will stay increased for the next 10 seconds.",          // 896
        0x1F => "Your Attack strength will be increased for the next minute.",        // 897
        0x20 => "Your Accuracy and Flee Rate will be increased for the next minute.", // 898
        _ => return None,
    })
}

/// `ZC_EQUIPITEM_DAMAGED` 0x02BB line by equip slot (msgstringtable 652 weapon, 650 armor, 699 other).
fn equip_damaged_text(equip_position: u16) -> &'static str {
    match equip_position {
        2 => " Weapon damaged.",
        16 => " Armor damaged.",
        _ => "This item has been damaged.",
    }
}

/// Machine name of a failure cause for `kg_events` (`skill_fail.cause_name`).
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub(crate) fn skill_failure_name(cause: u8) -> &'static str {
    match cause {
        0 => "level",
        1 => "insufficient_sp",
        2 => "insufficient_hp",
        3 => "missing_item",
        4 => "delay",
        5 => "insufficient_zeny",
        6 => "wrong_weapon",
        7 => "red_gemstone",
        8 => "blue_gemstone",
        9 => "overweight",
        _ => "failed",
    }
}

impl Client {
    fn own_entity_id(&self) -> Option<EntityId> {
        self.client_state.try_follow(this_entity()).map(|player| player.get_entity_id())
    }

    fn chat(&mut self, text: String, color: MessageColor) {
        self.client_state
            .follow_mut(client_state().chat_messages())
            .push(ChatMessage::new(text, color));
    }

    #[cfg(feature = "mcp")]
    fn combat_mcp_event(&self, kind: &str, data: serde_json::Value) {
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(kind, data);
        }
    }

    /// Handles one `NetworkEvent::Combat`.
    pub(crate) fn handle_combat_event(&mut self, event: CombatEvent, client_tick: ClientTick) {
        let now = Instant::now();
        self.client_state.follow_mut(client_state().combat()).prune(now);
        let own_id = self.own_entity_id();

        match event {
            CombatEvent::SkillDamage {
                skill_id,
                source_entity_id,
                destination_entity_id,
                damage,
                level,
                hits,
                source_delay,
                damage_type,
            } => {
                self.skill_sound_trigger_hits(
                    crate::features::skill_sounds::Trigger::Hit,
                    skill_id.0 as u32,
                    crate::features::skill_sounds::Actors {
                        caster: source_entity_id,
                        target: destination_entity_id,
                        tile: None,
                    },
                    u32::from(hits),
                );
                self.enhanced_hit_started(skill_id.0 as u32, source_entity_id, destination_entity_id, u32::from(hits));
                // rAthena e_damage_type: 10 critical, 11 lucky dodge, 13 critical multi-hit.
                let critical = matches!(damage_type, 10 | 13);
                let lucky = damage_type == 11;
                // The cast ends with the damage.
                self.client_state
                    .follow_mut(client_state().combat().casts())
                    .retain(|cast| cast.entity_id != source_entity_id);

                let entities = self.client_state.follow_mut(client_state().entities());
                let target_position = entities
                    .iter()
                    .find(|entity| entity.get_entity_id() == destination_entity_id)
                    .map(|entity| entity.get_position());

                if let Some(source) = entities.iter_mut().find(|entity| entity.get_entity_id() == source_entity_id) {
                    if let Some(position) = target_position {
                        source.turn_toward(position);
                    }
                    source.set_attack(&self.library, source_delay.max(1), client_tick);
                }

                // One number per hit, one after the other like the original client shows multi-hit bolts
                // (the damage is split evenly over the hits).
                let hits = hits.max(1);
                if let Some(position) = target_position {
                    let shown_hits = if damage > 0 { hits } else { 1 };
                    for hit in 0..shown_hits {
                        let particle: Box<dyn Particle + Send + Sync> = match damage > 0 {
                            true => Box::new(
                                DamageNumber::new(position, (damage / i32::from(hits)).to_string(), critical)
                                    .on_player(Some(destination_entity_id) == own_id),
                            ),
                            false if lucky => Box::new(LuckyDodge::new(position)),
                            false => Box::new(Miss::new(position)),
                        };
                        self.particle_holder.spawn_particle(Box::new(Delayed {
                            delay: f32::from(hit) * HIT_INTERVAL,
                            inner: particle,
                        }));
                    }
                    // The original shows the multi-hit total after the last hit.
                    if damage > 0 && hits > 1 {
                        self.particle_holder.spawn_particle(Box::new(Delayed {
                            delay: f32::from(hits) * HIT_INTERVAL,
                            inner: Box::new(DamageNumber::new(position, damage.to_string(), critical).combo(true)),
                        }));
                    }
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "damage",
                    serde_json::json!({
                        "source": { "id": source_entity_id.0 },
                        "target": { "id": destination_entity_id.0 },
                        "amount": (damage > 0).then_some(damage),
                        "miss": damage <= 0,
                        "lucky": lucky,
                        "critical": critical,
                        "damage_type": damage_type,
                        "skill_id": skill_id.0,
                        "skill_level": level.0,
                        "hits": hits,
                        "per_hit": damage / i32::from(hits),
                        "hit_interval_ms": (HIT_INTERVAL * 1000.0) as u32,
                        "packet": "0x01DE",
                        "by_player": Some(source_entity_id) == own_id,
                        "on_player": Some(destination_entity_id) == own_id,
                    }),
                );
                let _ = (skill_id, level);
            }
            CombatEvent::Casting {
                source_entity_id,
                destination_entity_id,
                position,
                skill_id,
                cast_time,
                element,
            } => {
                let casts = self.client_state.follow_mut(client_state().combat().casts());
                casts.retain(|cast| cast.entity_id != source_entity_id);
                if cast_time > 0 && super::cast_effect::shows_cast_bar(skill_id.0 as u32) {
                    casts.push(CastBar {
                        entity_id: source_entity_id,
                        target_id: destination_entity_id,
                        position,
                        skill_id,
                        started: now,
                        duration: Duration::from_millis(u64::from(cast_time)),
                    });
                }

                // 0x0B1A carries position 0,0 for an entity target: face the target entity, else the ground cell.
                let entities = self.client_state.follow_mut(client_state().entities());
                let target = entities
                    .iter()
                    .find(|entity| entity.get_entity_id() == destination_entity_id && destination_entity_id != source_entity_id)
                    .map(|entity| (entity.get_tile_position(), entity.get_position()));
                let facing = target
                    .map(|(tile, _)| tile)
                    .or((position.x != 0 || position.y != 0).then_some(position));
                // The caster turns toward the target's current position, or the centre of the target cell.
                let facing_point = target.map(|(_, point)| point).or(facing.map(|cell| {
                    Point3::new(
                        cell.x as f32 * GAT_TILE_SIZE + GAT_TILE_SIZE / 2.0,
                        0.0,
                        cell.y as f32 * GAT_TILE_SIZE + GAT_TILE_SIZE / 2.0,
                    )
                }));
                if let Some(source) = entities.iter_mut().find(|entity| entity.get_entity_id() == source_entity_id) {
                    if let Some(point) = facing_point {
                        source.turn_toward(point);
                    }
                    source.set_casting(cast_time, client_tick);
                }

                self.spawn_cast_effects(source_entity_id, destination_entity_id, position, skill_id, cast_time, element);
                self.enhanced_charge_started(skill_id.0 as u32, source_entity_id, destination_entity_id, cast_time);

                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "skill_cast",
                    serde_json::json!({
                        "source": { "id": source_entity_id.0 },
                        "target": { "id": destination_entity_id.0 },
                        "position": { "x": position.x, "y": position.y },
                        "faced_cell": facing.map(|cell| serde_json::json!({ "x": cell.x, "y": cell.y })),
                        "source_direction": self
                            .client_state
                            .follow(client_state().entities())
                            .iter()
                            .find(|entity| entity.get_entity_id() == source_entity_id)
                            .map(|entity| entity.get_facing().0),
                        "skill_id": skill_id.0,
                        "cast_ms": cast_time,
                        "by_player": Some(source_entity_id) == own_id,
                    }),
                );
            }
            CombatEvent::GroundSkill {
                skill_id,
                entity_id,
                level,
                position,
            } => {
                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "skill_cast",
                    serde_json::json!({
                        "source": { "id": entity_id.0 },
                        "ground": true,
                        "position": { "x": position.x, "y": position.y },
                        "skill_id": skill_id.0,
                        "skill_level": level.0,
                        "cast_ms": 0,
                        "by_player": Some(entity_id) == own_id,
                    }),
                );
                self.old_ground_skill(skill_id.0 as u32, entity_id, position, level.0);
                self.skill_sound_trigger(
                    crate::features::skill_sounds::Trigger::Ground,
                    skill_id.0 as u32,
                    crate::features::skill_sounds::Actors {
                        caster: entity_id,
                        target: entity_id,
                        tile: Some(position),
                    },
                );
            }
            CombatEvent::SkillUse {
                skill_id,
                source_entity_id,
                destination_entity_id,
            } => self.skill_sound_trigger(
                crate::features::skill_sounds::Trigger::Use,
                skill_id.0 as u32,
                crate::features::skill_sounds::Actors {
                    caster: source_entity_id,
                    target: destination_entity_id,
                    tile: None,
                },
            ),
            CombatEvent::Cooldown { skill_id, delay } => {
                let cooldowns = self.client_state.follow_mut(client_state().combat().cooldowns());
                cooldowns.retain(|cooldown| cooldown.skill_id != skill_id);
                if delay > 0 {
                    cooldowns.push(Cooldown {
                        skill_id,
                        started: now,
                        duration: Duration::from_millis(u64::from(delay)),
                    });
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event("cooldown", serde_json::json!({ "skill_id": skill_id.0, "delay_ms": delay }));
            }
            CombatEvent::StopMove { entity_id, position } => {
                let map = self.map.clone();
                if let Some(entity) = self
                    .client_state
                    .follow_mut(client_state().entities())
                    .iter_mut()
                    .find(|entity| entity.get_entity_id() == entity_id)
                {
                    entity.stop_movement();
                    if let Some(map) = map {
                        entity.set_position(&map, position, client_tick);
                    }
                    entity.set_idle(client_tick);
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "stop_move",
                    serde_json::json!({ "entity": { "id": entity_id.0 }, "position": { "x": position.x, "y": position.y }, "is_player": Some(entity_id) == own_id }),
                );
            }
            CombatEvent::ChangeDirection {
                entity_id,
                head_direction,
                direction,
            } => {
                if let Some(entity) = self
                    .client_state
                    .follow_mut(client_state().entities())
                    .iter_mut()
                    .find(|entity| entity.get_entity_id() == entity_id)
                {
                    // 0x7A1841: rotation = (direction + 4) * 45 (server numbering, 0 north, 2 west).
                    entity.set_server_direction(direction, usize::from(head_direction));
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "direction",
                    serde_json::json!({ "entity": { "id": entity_id.0 }, "direction": direction, "head_direction": head_direction }),
                );
            }
            CombatEvent::SitDown { entity_id } => {
                if Some(entity_id) == own_id {
                    *self.client_state.follow_mut(client_state().combat().sitting()) = true;
                }
                if let Some(entity) = self
                    .client_state
                    .follow_mut(client_state().entities())
                    .iter_mut()
                    .find(|entity| entity.get_entity_id() == entity_id)
                {
                    entity.set_sitting(client_tick);
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event("sit", serde_json::json!({ "entity": { "id": entity_id.0 }, "sitting": true, "is_player": Some(entity_id) == own_id }));
            }
            CombatEvent::LuckyDodge {
                source_entity_id,
                destination_entity_id,
                attack_duration,
            } => {
                let entities = self.client_state.follow_mut(client_state().entities());
                let target_position = entities
                    .iter()
                    .find(|entity| entity.get_entity_id() == destination_entity_id)
                    .map(|entity| entity.get_position());
                if let Some(position) = target_position {
                    self.particle_holder.spawn_particle(Box::new(LuckyDodge::new(position)));
                }
                // Act type 11 takes the attack case of 0x7654A0 like a hit: the attacker turns and swings.
                if let Some(source) = entities.iter_mut().find(|entity| entity.get_entity_id() == source_entity_id) {
                    if let Some(position) = target_position {
                        source.turn_toward(position);
                    }
                    source.set_attack(&self.library, attack_duration, client_tick);
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "damage",
                    serde_json::json!({
                        "source": { "id": source_entity_id.0 },
                        "target": { "id": destination_entity_id.0 },
                        "amount": null,
                        "miss": true,
                        "lucky": true,
                        "critical": false,
                        "by_player": Some(source_entity_id) == own_id,
                        "on_player": Some(destination_entity_id) == own_id,
                    }),
                );
                let _ = source_entity_id;
            }
            CombatEvent::Experience {
                account_id,
                amount,
                experience_type,
                experience_source,
            } => {
                let (text, kind) = match experience_type {
                    ExperienceType::BaseExperience => (format!("You got {amount} Base EXP."), "base"), // msgstringtable 487
                    ExperienceType::JobExperience => (format!("You got {amount} Job EXP."), "job"),    // msgstringtable 488
                };
                {
                    let totals = self.client_state.follow_mut(client_state().combat().exp_gained());
                    match kind {
                        "base" => totals.0 += amount,
                        _ => totals.1 += amount,
                    }
                }
                self.chat(text.clone(), MessageColor::Information);

                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "exp_gain",
                    serde_json::json!({
                        "kind": kind,
                        "gained": amount,
                        "packet": "0x0ACC",
                        "account_id": account_id.0,
                        "quest": matches!(experience_source, ragnarok_packets::ExperienceSource::Quest),
                        "chat": text,
                    }),
                );
                let _ = (account_id, experience_source);
            }
            CombatEvent::Mvp { account_id } => {
                #[cfg(feature = "mcp")]
                self.combat_mcp_event("mvp", serde_json::json!({ "account_id": account_id.0 }));
                let _ = account_id;
            }
            CombatEvent::MvpItem { item_id } => {
                let text = match item_id {
                    // msgstringtable 143
                    Some(item_id) => format!("Congratulations! You are the MVP! Your reward item is {}", self.combat_item_name(item_id)),
                    None => "Congratulations! You are the MVP! Your reward item is on the ground.".to_owned(),
                };
                self.chat(text, MessageColor::Information);
            }
            CombatEvent::Spirits { entity_id, count } => {
                let spirits = self.client_state.follow_mut(client_state().combat().spirits());
                spirits.retain(|(id, _)| *id != entity_id);
                if count > 0 {
                    spirits.push((entity_id, count));
                }
            }
            CombatEvent::ComboDelay { entity_id, delay } => {
                if Some(entity_id) == own_id {
                    *self.client_state.follow_mut(client_state().combat().combo_until()) =
                        Some(now + Duration::from_millis(u64::from(delay)));
                }
            }
            CombatEvent::SkillMessage { message_id } => {
                let text = skill_message_text(message_id).map(str::to_owned).unwrap_or_else(|| format!("Skill message {message_id}"));
                self.chat(text, MessageColor::Information);
            }
            CombatEvent::Knockback { entity_id, position } => {
                let map = self.map.clone();
                if let Some(map) = map
                    && let Some(entity) = self
                        .client_state
                        .follow_mut(client_state().entities())
                        .iter_mut()
                        .find(|entity| entity.get_entity_id() == entity_id)
                {
                    // ponytail: the entity is placed on the knockback cell at once; the original slides it there in ~150 ms.
                    entity.stop_movement();
                    entity.set_position(&map, position, client_tick);
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "knockback",
                    serde_json::json!({
                        "entity": { "id": entity_id.0 },
                        "position": { "x": position.x, "y": position.y },
                        "client_position": self
                            .client_state
                            .follow(client_state().entities())
                            .iter()
                            .find(|entity| entity.get_entity_id() == entity_id)
                            .map(|entity| { let tile = entity.get_tile_position(); serde_json::json!({ "x": tile.x, "y": tile.y }) }),
                        "is_player": Some(entity_id) == own_id,
                    }),
                );
            }
            CombatEvent::AutorunSkill { skill_id, level, skill_type } => {
                // inf 4 = self skill (Magnifier = MC_IDENTIFY): the original client uses it at once on the own character.
                if skill_type & 4 != 0
                    && let Some(own_id) = own_id
                {
                    let _ = self.networking_system.cast_skill(skill_id, level, own_id);
                } else {
                    *self.client_state.follow_mut(client_state().combat().autorun_skill()) = Some((skill_id, level));
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "autorun_skill",
                    serde_json::json!({ "skill_id": skill_id.0, "level": level.0, "inf": skill_type, "used_on_self": skill_type & 4 != 0 }),
                );
            }
            CombatEvent::Devotion { source_entity_id, targets } => {
                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "devotion",
                    serde_json::json!({ "source": { "id": source_entity_id.0 }, "targets": targets.iter().map(|id| id.0).collect::<Vec<_>>() }),
                );
                let _ = (source_entity_id, targets);
            }
            CombatEvent::BladeStop {
                source_entity_id,
                destination_entity_id,
                active,
            } => {
                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "blade_stop",
                    serde_json::json!({ "source": { "id": source_entity_id.0 }, "target": { "id": destination_entity_id.0 }, "active": active }),
                );
                let _ = (source_entity_id, destination_entity_id, active);
            }
            CombatEvent::StarSkill { name, monster_id, kind, result } => {
                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "star_skill",
                    serde_json::json!({ "name": name, "monster_id": monster_id, "kind": kind, "result": result }),
                );
                let _ = (name, monster_id, kind, result);
            }
            CombatEvent::EquipDamaged { equip_position, account_id } => {
                if Some(account_id.0) == own_id.map(|id| id.0) {
                    self.chat(equip_damaged_text(equip_position).to_owned(), MessageColor::Error);
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event("equip_damaged", serde_json::json!({ "equip_position": equip_position, "account_id": account_id.0 }));
            }
            CombatEvent::Counter { entity_id, kind, count } => {
                let counters = self.client_state.follow_mut(client_state().combat().counters());
                counters.retain(|(id, counter_kind, _)| !(*id == entity_id && *counter_kind == kind));
                if count > 0 {
                    counters.push((entity_id, kind, count));
                }

                #[cfg(feature = "mcp")]
                self.combat_mcp_event("counter", serde_json::json!({ "entity": { "id": entity_id.0 }, "kind": kind, "count": count }));
            }
            CombatEvent::SkillSelect { why, skills } => {
                *self.client_state.follow_mut(client_state().combat().skill_select()) = Some((why, skills.clone()));

                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "skill_select",
                    serde_json::json!({ "why": why, "skills": skills.iter().map(|id| id.0).collect::<Vec<_>>() }),
                );
                let _ = skills;
            }
            CombatEvent::AutospellList { skills } => {
                *self.client_state.follow_mut(client_state().combat().skill_select()) = Some((u32::MAX, skills.clone()));

                #[cfg(feature = "mcp")]
                self.combat_mcp_event("autospell_list", serde_json::json!({ "skills": skills.iter().map(|id| id.0).collect::<Vec<_>>() }));
                let _ = skills;
            }
            CombatEvent::SummonHitPoints {
                summon_id,
                hit_points,
                maximum,
            } => {
                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "summon_hp",
                    serde_json::json!({ "summon_id": summon_id, "hp": hit_points, "max_hp": maximum }),
                );
                let _ = (summon_id, hit_points, maximum);
            }
            CombatEvent::ActionFailure { kind } => {
                use ragnarok_packets::AmmunitionActionType;
                let text = match kind {
                    AmmunitionActionType::EquipProperAmmunitionFirst => "Please equip the proper ammunition first.", // 242
                    AmmunitionActionType::WeightLimitExceeded1 => {
                        "You can't attack or use skills because you've exceeded the Weight Limit." // 243
                    }
                    AmmunitionActionType::WeightLimitExceeded2 => "You can't use skills because you've exceeded the Weight Limit.", // 244
                    AmmunitionActionType::Equipped => "Ammunition has been equipped.",                                     // 245
                };
                self.chat(text.to_owned(), MessageColor::Error);

                #[cfg(feature = "mcp")]
                self.combat_mcp_event("action_failure", serde_json::json!({ "packet": "0x013B", "chat": text }));
            }
            CombatEvent::Recovery { kind, amount } => {
                #[cfg(feature = "mcp")]
                self.combat_mcp_event(
                    "recovery",
                    serde_json::json!({ "packet": "0x0A27", "kind": format!("{kind:?}"), "amount": amount }),
                );
                let _ = (kind, amount);
            }
        }
    }

    /// Chat line and failure name for 0x0110 (called from the `SkillUseResult` arm in lib.rs).
    pub(crate) fn combat_skill_failed(&mut self, skill_id: ragnarok_packets::SkillId, btype: i32, item_id: ragnarok_packets::ItemId, cause: u8) {
        let lines = skill_failure_lines(skill_id.0, btype, item_id.0, cause, |name| match name {
            FailureName::Skill(id) => self
                .client_state
                .follow(client_state().skill_tree().layout().tabs())
                .iter()
                .flat_map(|tab| tab.skills.values())
                .find(|skill| skill.skill_id.0 == id)
                .map_or_else(|| id.to_string(), |skill| skill.skill_name.clone()),
            FailureName::Item { item_id, identified } => self
                .library
                .get::<ItemName>(ItemNameKey {
                    item_id: ragnarok_packets::ItemId(item_id),
                    is_identified: identified,
                })
                .to_string(),
            FailureName::Message(id) => message_string(&self.game_file_loader, id),
        });

        #[cfg(feature = "mcp")]
        self.combat_mcp_event(
            "skill_fail",
            serde_json::json!({
                "skill_id": skill_id.0,
                "cause": skill_failure_name(cause),
                "cause_code": cause,
                "btype": btype,
                "item_id": item_id.0,
                "message": (!lines.is_empty()).then(|| lines.join("\n")),
                "lines": lines,
            }),
        );

        for line in lines {
            self.chat(line, MessageColor::Error);
        }
    }

    fn combat_item_name(&self, item_id: ragnarok_packets::ItemId) -> String {
        self.library
            .get::<ItemName>(ItemNameKey {
                item_id,
                is_identified: true,
            })
            .to_string()
    }

    /// EFST_SIT (622) from 0x0983 / 0x0196: the server's sit / stand confirmation (the original client stands up on 0x0196).
    pub(crate) fn combat_status_change(&mut self, entity_id: EntityId, index: u16, active: bool, client_tick: ClientTick) {
        const EFST_SIT: u16 = 622;
        if index != EFST_SIT {
            return;
        }
        let own = Some(entity_id) == self.own_entity_id();
        if own {
            *self.client_state.follow_mut(client_state().combat().sitting()) = active;
        }
        if let Some(entity) = self
            .client_state
            .follow_mut(client_state().entities())
            .iter_mut()
            .find(|entity| entity.get_entity_id() == entity_id)
        {
            match active {
                true => entity.set_sitting(client_tick),
                false => entity.set_idle(client_tick),
            }
        }

        #[cfg(feature = "mcp")]
        self.combat_mcp_event("sit", serde_json::json!({ "entity": { "id": entity_id.0 }, "sitting": active, "is_player": own }));
    }

    /// The own character stood up (`PlayerStandUp`); called from lib.rs.
    pub(crate) fn combat_stood_up(&mut self, entity_id: EntityId) {
        if Some(entity_id) == self.own_entity_id() {
            *self.client_state.follow_mut(client_state().combat().sitting()) = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FailureName, skill_failure_lines};

    fn lines(skill_id: u16, btype: i32, item_id: u32, cause: u8) -> Vec<String> {
        skill_failure_lines(skill_id, btype, item_id, cause, |name| match name {
            FailureName::Skill(id) => format!("skill{id}"),
            FailureName::Item { item_id, identified } => format!("item{item_id}/{identified}"),
            FailureName::Message(id) => format!("msg{id}"),
        })
    }

    #[test]
    fn skill_failure_lines_follow_the_exe_table() {
        assert_eq!(lines(14, 0, 0, 1), ["Insufficient SP"]);
        assert_eq!(lines(1, 2, 0, 0), ["You haven't learned enough Basic Skills to Sit."]);
        // 0x7B388F: btype 7 prints 383 and then 1304.
        assert_eq!(lines(1, 7, 0, 0), [
            "You haven't learned enough skills for aligning.",
            "Insufficient Skill Level for joining a Party"
        ]);
        assert_eq!(lines(1, 8, 0, 0), ["Insufficient Skill Level for joining a Party"]);
        assert_eq!(lines(50, 0, 0, 0), ["Steal has failed."]);
        assert_eq!(lines(8, 0, 0, 4), ["Cannot use [skill8] due to cooldown delay."]);
        assert_eq!(lines(14, 0, 0, 3), ["You do not have enough ingredients."]);
        // Causes 71-111 (handlers 0x7B3BC2..0x7B4201).
        assert_eq!(lines(115, 1, 1065, 71), ["[item1065/false] required '1' amount."]);
        assert_eq!(lines(1, 0, 2000, 72), ["Please equip [item2000/true]."]);
        assert_eq!(lines(1, 410, 0, 73), ["The skill need [skill410]."]);
        assert_eq!(lines(1, 0, 0, 73), ["The skill need a particular skill."]);
        assert_eq!(lines(266, 1, 0, 74), ["Requires 1 Spirit Sphere."]);
        assert_eq!(lines(266, 0, 0, 74), ["Spirit Sphere is required."]);
        assert_eq!(lines(1, 0x0B, 0, 78), ["[Bow] must be equipped."]);
        assert_eq!(lines(1, 0x0E, 0, 78), ["[Musical Instrument/Whip] must be equipped."]);
        assert_eq!(lines(1, 0x16, 0, 78), ["[Shuriken] must be equipped."]);
        assert_eq!(lines(1, 1, 0, 78), Vec::<String>::new());
        assert_eq!(lines(1, 0, 0, 83), ["Current location of the shop and chat room creation is disabled."]);
        assert_eq!(lines(1, 0, 0, 84), ["Insufficient bullet"]);
        assert_eq!(lines(1, 3, 0, 85), ["3 Coins are required."]);
        assert_eq!(lines(1, 0, 0, 85), ["Requires a Coin."]);
        assert_eq!(lines(1, 202, 0, 86), ["msg202"]);
        assert_eq!(lines(1, 5, 0, 90), ["You need 5 bullet(s) to use the skill."]);
        assert_eq!(lines(1, 9, 0, 91), ["You need 9 arrow(s) to use the skill."]);
        assert_eq!(lines(1, 0, 0, 97), [
            "After Weapon Blocking is triggered, possible skills are available for use for limited duration."
        ]);
        assert_eq!(lines(1, 4, 0, 98), ["If it exceeds 4 it can no longer be installed."]);
        assert_eq!(lines(1, 2, 0, 101), ["Requires 2 Servant Weapons"]);
        assert_eq!(lines(1, 0, 0, 111), ["The target's Shadow has no space to move to."]);
        // Causes without a handler print nothing in the original (0x7B4224).
        for cause in [38, 39, 41, 42, 44, 49, 55, 56, 58, 59, 61, 70, 75, 76, 77, 112, 255] {
            assert_eq!(lines(14, 0, 0, cause), Vec::<String>::new(), "cause {cause}");
        }
        // Every cause the exe table 0x7B4244 handles prints at least one line here.
        for cause in (0..=111u8).filter(|c| ![38, 39, 41, 42, 44, 45, 46, 47, 48, 49, 55, 56, 58, 59, 75, 76, 77].contains(c) && !(61..=70).contains(c)) {
            let btype = if cause == 78 { 0x0B } else { 1 };
            assert!(!lines(14, btype, 0, cause).is_empty(), "cause {cause}");
        }
    }
}
