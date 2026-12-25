//! Enhanced particle layer (w3-e3-7-enhanced-particles, user direction 2026-10-15 / 2026-11-01): modern particles of the
//! enhanced renderer drawn WITH the official skill images, never instead of them. Rows of `data\korangar\enhanced_effects.ron`
//! name the official visual they augment (`table::On`); each row's emitters (`world::ParticleEmitter`, the w3-e3-2 emitter) start
//! with that visual's own start (no timing of their own: the hooks call in where the official visual starts) on the same owner /
//! cell, and end with it (the host's tag is removed with the host, a cast cancel ends a cast row, an option row ends with the bit).
//! The Graphics Settings switch "Enhanced effects" (on by default) off means the classic images only: nothing starts, and what runs
//! ends.

mod projectile;
mod state;
mod table;

use cgmath::Point3;
use ragnarok_packets::EntityId;

pub use self::state::{EnhancedEffectsState, EnhancedEffectsStatePathExt};
pub use self::table::{On, load, table};
use crate::Client;
use crate::features::skill_sounds::Place;
use crate::features::status::StatusStatePathExt;
use crate::loaders::ImageType;
use crate::settings::GraphicsSettingsPathExt;
use crate::state::{ClientStatePathExt, client_state};
use self::projectile::{ProjectileEffect, Spawn};
use crate::world::{ENHANCED_PARTICLES, EmitterLabel, ParticleEmitter};

/// Enhanced tags are the host tag with this bit set (host tags keep it clear), so a host's own `remove_tagged` never reaches them.
pub(crate) const ENHANCED_BIT: u32 = 0x4000_0000;
/// Cast and option rows have their own tag spaces, so a cast of skill 1 and option bit 1 on one actor never share a tag.
const CAST_TAG: u32 = ENHANCED_BIT | 0x2000_0000;
const OPTION_TAG: u32 = ENHANCED_BIT | 0x1000_0000;
/// Projectiles of a skill's damage packet.
const HIT_TAG: u32 = ENHANCED_BIT | 0x0800_0000;

/// The tag of the enhanced emitters of the old host with `host_tag`.
pub(crate) fn enhanced_tag(host_tag: u32) -> u32 {
    host_tag | ENHANCED_BIT
}

/// 16 ms steps of a cast of `cast_time` ms (actor msg 0x55: delay >> 4).
fn cast_steps(cast_time: u32) -> i64 {
    i64::from(cast_time >> 4)
}

impl Client {
    pub(crate) fn enhanced_enabled(&self) -> bool {
        *self.client_state.follow(client_state().graphics_settings().enhanced_effects())
    }

    /// An old host launched (called where the host is built): its rows start now on the host owner or cell and end with the host.
    pub(crate) fn enhanced_old_started(&mut self, id: u32, owner: Option<EntityId>, ground: Option<Point3<f32>>, life: i64, host_tag: u32) {
        let tag = enhanced_tag(host_tag);
        self.enhanced_start(On::Old(id), owner, ground, life, tag, None);
    }

    /// The official side of a host ended (done, owner gone, cap drop): its enhanced emitters end with it.
    pub(crate) fn enhanced_old_ended(&mut self, owner: Option<EntityId>, host_tag: u32) {
        self.effect_holder.remove_tagged(owner.unwrap_or(EntityId(0)), enhanced_tag(host_tag));
    }

    /// The begin effect of a cast started on `caster` (after the previous cast effects were cancelled).
    pub(crate) fn enhanced_cast_started(&mut self, skill: u32, caster: EntityId, cast_time: u32) {
        let tag = CAST_TAG | skill;
        self.enhanced_start(On::Cast(skill), Some(caster), None, cast_steps(cast_time), tag, Some(caster));
    }

    /// Whether the Hit of `skill` that launches the old effect `effect` on `place` is replaced by projectiles: the setting is on, the row
    /// says so AND `enhanced_hit_started` really spawned them for this target (otherwise the official image stays). Consumes the record.
    pub(crate) fn enhanced_replaces(&mut self, skill: u32, effect: u32, place: Place) -> bool {
        let Place::Entity(target) = place else { return false };
        if !table().replaces(self.enhanced_enabled(), skill, effect) {
            return false;
        }
        let replaced = &mut self.client_state.follow_mut(client_state().enhanced_effects()).replaced;
        match replaced.iter().position(|record| *record == (target, skill)) {
            Some(index) => {
                replaced.remove(index);
                true
            }
            None => false,
        }
    }

    /// A map change (or log-out): no charge or replacement record outlives the map.
    pub(crate) fn enhanced_clear_projectiles(&mut self) {
        let state = self.client_state.follow_mut(client_state().enhanced_effects());
        state.charging.clear();
        state.replaced.clear();
    }

    /// The cast of `skill` began (`cast_time` ms) on `target`: the Hit row's orbs appear one by one over the cast, in their formation
    /// around the caster, and wait there for the damage packet (`enhanced_hit_started`).
    pub(crate) fn enhanced_charge_started(&mut self, skill: u32, caster: EntityId, target: EntityId, cast_time: u32) {
        if !self.enhanced_enabled() {
            return;
        }
        let table = table();
        let Some(def) = table.hit_row(skill).and_then(|row| row.projectile.as_ref()) else { return };
        let count = def.charged() as usize;
        let (Some(caster_position), Some(target_position)) = (self.entity_position(caster), self.entity_position(target)) else { return };
        if count == 0 {
            return;
        }
        let Some(textures) = self.projectile_textures(def) else { return };
        let tag = HIT_TAG | skill;
        let over = cast_steps(cast_time).max(0) as u32;
        let mut cells = Vec::new();
        for index in 0..count {
            let spawn = Spawn { caster: (caster, caster_position), target: (target, target_position), slot: (index, count), appear: def.appear_at(index, count, over), cast_steps: over, arrive: None };
            let (orb, cell) = ProjectileEffect::new(def.clone(), textures.clone(), spawn);
            self.effect_holder.add_tagged(Box::new(orb), caster, tag);
            cells.push(cell);
        }
        let state = self.client_state.follow_mut(client_state().enhanced_effects());
        state.charging.retain(|(owner, charged_skill, cells)| (*owner, *charged_skill) != (caster, skill) && cells.iter().any(|cell| std::sync::Arc::strong_count(cell) > 1));
        state.charging.push((caster, skill, cells));
        state.active.push((caster, tag));
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("enhanced_projectile", serde_json::json!({ "phase": "charge", "skill": skill, "caster": caster.0, "target": target.0, "orbs": count, "cast_steps": over }));
        }
    }

    fn entity_position(&self, id: EntityId) -> Option<Point3<f32>> {
        self.client_state.follow(client_state().entities()).iter().find(|entity| entity.get_entity_id() == id).map(|entity| entity.get_position())
    }

    /// The (orb, glow, trail) textures of a projectile row; `None` when it has no image at all.
    fn projectile_textures(&mut self, def: &table::ProjectileDef) -> Option<[Vec<std::sync::Arc<crate::graphics::Texture>>; 3]> {
        let load = |names: &[String]| -> Vec<_> { names.iter().filter_map(|name| self.texture_loader.get_or_load(name, ImageType::Color).ok()).collect() };
        let textures = [load(&def.orb_textures), load(&def.glow_textures), load(&def.trail_textures)];
        (!textures[0].is_empty() || !textures[1].is_empty()).then_some(textures)
    }

    /// The damage packet of `skill` (`hits` hits) from `caster` on `target`: the cast is over, the charged orbs fire (more or fewer
    /// orbs than charged are added or dropped) and orb k lands exactly when the damage number of hit k appears (k hit intervals after
    /// the packet). A row with no charge (a strike) makes its effects now. When nothing could be spawned the charged orbs end and the
    /// official image stays (no `replaced` record).
    pub(crate) fn enhanced_hit_started(&mut self, skill: u32, caster: EntityId, target: EntityId, hits: u32) {
        if !self.enhanced_enabled() {
            return;
        }
        let table = table();
        let Some(row) = table.hit_row(skill) else { return };
        let Some(def) = row.projectile.as_ref() else { return };
        // the orbs charged during this cast (the ones whose effect still lives): every way out below ends them
        let state = self.client_state.follow_mut(client_state().enhanced_effects());
        let cells = state
            .charging
            .iter()
            .position(|(owner, charged_skill, _)| (*owner, *charged_skill) == (caster, skill))
            .map(|index| state.charging.remove(index).2)
            .unwrap_or_default();
        let cells: Vec<_> = cells.into_iter().filter(|cell| std::sync::Arc::strong_count(cell) > 1).collect();
        let cancel_all = |cells: &[projectile::FireCell]| {
            for cell in cells {
                if let Ok(mut fire) = cell.lock() {
                    fire.cancel = true;
                }
            }
        };
        let (Some(caster_position), Some(target_position)) = (self.entity_position(caster), self.entity_position(target)) else {
            cancel_all(&cells);
            return;
        };
        let arrivals = def.arrivals(hits);
        let Some(textures) = self.projectile_textures(def) else {
            cancel_all(&cells);
            self.enhanced_event(&row.name, row.on, Some(caster), "missing", 0);
            return;
        };
        let impact = def.impact.as_ref().map(|impact| {
            let loaded: Vec<_> = impact.textures.iter().filter_map(|name| self.texture_loader.get_or_load(name, ImageType::Color).ok()).collect();
            (impact, loaded)
        });
        let tag = HIT_TAG | skill;
        for (index, arrive) in arrivals.iter().enumerate() {
            let arrive = (*arrive).max(1) as u32;
            match cells.get(index) {
                Some(cell) => {
                    if let Ok(mut fire) = cell.lock() {
                        fire.arrive_in = Some(arrive);
                    }
                }
                None => {
                    let spawn = Spawn {
                        caster: (caster, caster_position),
                        target: (target, target_position),
                        slot: (index, arrivals.len()),
                        appear: def.appear_at(index, arrivals.len(), 0).min(arrive.saturating_sub(1)),
                        cast_steps: 0,
                        arrive: Some(arrive),
                    };
                    let (orb, _) = ProjectileEffect::new(def.clone(), textures.clone(), spawn);
                    self.effect_holder.add_tagged(Box::new(orb), caster, tag);
                }
            }
            if let Some((impact, textures)) = impact.as_ref().filter(|(_, textures)| !textures.is_empty()) {
                let label = EmitterLabel { effect_id: skill, prim_type: 0, preset: format!("enhanced:{}:impact", row.name), site_step: i64::from(arrive), ..EmitterLabel::default() };
                let burst = ParticleEmitter::new(
                    impact.params.clone(),
                    textures.clone(),
                    Some(target),
                    target_position,
                    impact.steps.unwrap_or(2).max(1),
                    table.per_emitter_cap,
                    &ENHANCED_PARTICLES,
                    label,
                )
                .with_delay(arrive + impact.delay);
                self.effect_holder.add_tagged(Box::new(burst), caster, tag);
            }
        }
        // more orbs charged than hits: the surplus fades away
        cancel_all(cells.get(arrivals.len()..).unwrap_or_default());
        let state = self.client_state.follow_mut(client_state().enhanced_effects());
        state.active.push((caster, tag));
        // the official image of this Hit is hidden (old_effects asks `enhanced_replaces`); a few records at most
        state.replaced.push((target, skill));
        if state.replaced.len() > 16 {
            state.replaced.remove(0);
        }
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "enhanced_projectile",
                serde_json::json!({
                    "phase": "fire", "row": row.name, "skill": skill, "caster": caster.0, "target": target.0, "hits": hits,
                    "orbs": arrivals.len(), "charged": cells.len(), "arrivals": arrivals, "official": row.official,
                    "replaces": row.replace_official, "strike": def.strike,
                }),
            );
        }
    }

    /// Every frame: the switch ends what runs when it goes off, option-bit rows follow their bit.
    pub(crate) fn update_enhanced_effects(&mut self) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            for report in projectile::take_reports() {
                mcp.push_event("enhanced_projectile", report);
            }
        }
        let enabled = self.enhanced_enabled();
        let state = self.client_state.follow_mut(client_state().enhanced_effects());
        if !enabled {
            let active = std::mem::take(&mut state.active);
            let options = std::mem::take(&mut state.options);
            state.charging.clear();
            state.replaced.clear();
            for (owner, tag) in active {
                self.effect_holder.remove_tagged(owner, tag);
            }
            for (entity, bit) in options {
                self.effect_holder.remove_tagged(EntityId(entity), OPTION_TAG | bit);
            }
            return;
        }
        // one scan of the holder per frame: finished groups leave the list
        state.charging.retain(|(_, _, cells)| cells.iter().any(|cell| std::sync::Arc::strong_count(cell) > 1));
        let live = self.effect_holder.tagged_groups();
        let mut active = std::mem::take(&mut state.active);
        active.retain(|group| live.contains(group));
        self.client_state.follow_mut(client_state().enhanced_effects()).active = active;

        for bit in table().option_bits() {
            let holders: Vec<u32> = self
                .client_state
                .follow(client_state().status().entities())
                .iter()
                .filter(|(_, status)| status.options & bit != 0)
                .map(|(entity, _)| *entity)
                .collect();
            let running: Vec<(u32, u32)> = self
                .client_state
                .follow(client_state().enhanced_effects().options())
                .iter()
                .filter(|(_, running_bit)| *running_bit == bit)
                .copied()
                .collect();
            // a row stops running when the bit clears or its emitters are gone (life over): it is then started again while the bit is set
            for (entity, _) in running
                .iter()
                .filter(|(entity, _)| !holders.contains(entity) || !live.contains(&(EntityId(*entity), OPTION_TAG | bit)))
            {
                self.effect_holder.remove_tagged(EntityId(*entity), OPTION_TAG | bit);
                self.client_state.follow_mut(client_state().enhanced_effects().options()).remove(&(*entity, bit));
            }
            for entity in holders.into_iter().filter(|entity| !running.contains(&(*entity, bit))) {
                // marked running only once its emitters started (an actor that is not loaded yet is retried next frame)
                if self.enhanced_start(On::Option(bit), Some(EntityId(entity)), None, 10_000, OPTION_TAG | bit, None) {
                    self.client_state.follow_mut(client_state().enhanced_effects().options()).insert((entity, bit));
                }
            }
        }
    }

    /// Starts every emitter of the rows of `on`.
    fn enhanced_start(&mut self, on: On, owner: Option<EntityId>, ground: Option<Point3<f32>>, official_steps: i64, tag: u32, cast_caster: Option<EntityId>) -> bool {
        let table = table();
        let planned = table.plan(self.enhanced_enabled(), on, official_steps);
        let ground_rows: Vec<_> = if self.enhanced_enabled() {
            table.rows.iter().filter(|row| row.on == on && row.projectile.as_ref().is_some_and(|def| !def.at.is_empty())).collect()
        } else {
            Vec::new()
        };
        if planned.is_empty() && ground_rows.is_empty() {
            return false;
        }
        let base = match owner {
            Some(owner) => self
                .client_state
                .follow(client_state().entities())
                .iter()
                .find(|entity| entity.get_entity_id() == owner)
                .map(|entity| entity.get_position()),
            None => ground,
        };
        let Some(base) = base else { return false };
        let holder_owner = owner.unwrap_or(EntityId(0));
        let mut started = 0;
        for row in ground_rows {
            started += self.enhanced_ground_started(row, base, holder_owner, tag);
        }
        for plan in planned {
            let row = &table.rows[plan.row];
            let def = &row.emitters[plan.emitter];
            let textures: Vec<_> = def
                .textures
                .iter()
                .filter_map(|name| self.texture_loader.get_or_load(name, ImageType::Color).ok())
                .collect();
            if textures.is_empty() {
                self.enhanced_event(&row.name, on, owner, "missing", 0);
                continue;
            }
            let label = EmitterLabel {
                effect_id: row.skill.unwrap_or_default(),
                prim_type: 0,
                preset: format!("enhanced:{}", row.name),
                site_step: i64::from(def.delay),
                ..EmitterLabel::default()
            };
            let mut emitter = ParticleEmitter::new(def.params.clone(), textures, owner, base, plan.emit_steps, table.per_emitter_cap, &ENHANCED_PARTICLES, label);
            if def.delay > 0 {
                emitter = emitter.with_delay(def.delay);
            }
            if let Some(caster) = cast_caster {
                emitter = emitter.with_cast_caster(caster);
            }
            self.effect_holder.add_tagged(Box::new(emitter), holder_owner, tag);
            started += 1;
        }
        if started > 0 {
            if let Some(row) = table.rows.iter().find(|row| row.on == on) {
                self.enhanced_event(&row.name, on, owner, "started", started);
            }
            if !matches!(on, On::Option(_)) {
                self.client_state.follow_mut(client_state().enhanced_effects()).active.push((holder_owner, tag));
            }
        }
        started > 0
    }

    /// A host row with `at` steps: one projectile (falling orb or strike) per listed step and `per_at`, aimed at a random cell within
    /// `scatter_cells` of the host's cell `base`, landing at that step after the host's start. Returns how many were started.
    fn enhanced_ground_started(&mut self, row: &table::Row, base: Point3<f32>, owner: EntityId, tag: u32) -> usize {
        let Some(def) = row.projectile.as_ref() else { return 0 };
        let Some(textures) = self.projectile_textures(def) else { return 0 };
        let impact = def.impact.as_ref().map(|impact| {
            let loaded: Vec<_> = impact.textures.iter().filter_map(|name| self.texture_loader.get_or_load(name, ImageType::Color).ok()).collect();
            (impact, loaded)
        });
        let cell = crate::loaders::GAT_TILE_SIZE;
        let reach = def.scatter_cells as f32;
        let total = def.at.len() * def.per_at as usize;
        let mut count = 0;
        for &arrive in &def.at {
            for _ in 0..def.per_at {
                let jitter = |range: f32| if range > 0.0 { ((rand_aes::tls::rand_f32() * 2.0 - 1.0) * range).round() * cell } else { 0.0 };
                let aim = Point3::new(base.x + jitter(reach), base.y, base.z + jitter(reach));
                let spawn = Spawn { caster: (owner, base), target: (EntityId(0), aim), slot: (count, total), appear: 0, cast_steps: 0, arrive: Some(arrive) };
                let (orb, _) = ProjectileEffect::new(def.clone(), textures.clone(), spawn);
                self.effect_holder.add_tagged(Box::new(orb), owner, tag);
                if let Some((impact, textures)) = impact.as_ref().filter(|(_, textures)| !textures.is_empty()) {
                    let label = EmitterLabel { effect_id: row.skill.unwrap_or_default(), prim_type: 0, preset: format!("enhanced:{}:impact", row.name), site_step: i64::from(arrive), ..EmitterLabel::default() };
                    let burst = ParticleEmitter::new(impact.params.clone(), textures.clone(), None, aim, impact.steps.unwrap_or(2).max(1), table().per_emitter_cap, &ENHANCED_PARTICLES, label)
                        .with_delay(arrive + impact.delay);
                    self.effect_holder.add_tagged(Box::new(burst), owner, tag);
                }
                count += 1;
            }
        }
        count
    }

    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    fn enhanced_event(&self, name: &str, on: On, owner: Option<EntityId>, status: &str, emitters: usize) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "enhanced_effect",
                serde_json::json!({ "row": name, "on": format!("{on:?}"), "entity": owner.map(|owner| owner.0), "status": status, "emitters": emitters }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::table::{On, parse, parse_or_original};

    const MAGE_ROWS: [(&str, On); 16] = [
        ("Fire Bolt", On::Hit(19)),
        ("Cold Bolt", On::Hit(14)),
        ("Lightning Bolt", On::Hit(20)),
        ("Fire Ball", On::Old(24)),
        ("Soul Strike", On::Hit(13)),
        ("Napalm Beat", On::Hit(11)),
        ("Frost Diver", On::Old(27)),
        ("Thunderstorm", On::Old(30)),
        ("Fire Wall", On::Old(25)),
        ("Safety Wall", On::Old(315)),
        ("Storm Gust", On::Old(89)),
        ("Meteor Storm", On::Old(92)),
        ("Lord of Vermilion", On::Old(90)),
        ("Jupitel Thunder", On::Old(93)),
        ("Sight", On::Option(1)),
        ("Quagmire", On::Old(95)),
    ];

    #[test]
    fn shipped_table_has_the_mage_set_keyed_to_the_official_visuals() {
        let table = parse_or_original(None);
        let by_trigger = table.by_trigger();
        for (name, on) in MAGE_ROWS {
            assert_eq!(by_trigger.get(&on).copied(), Some(name), "{name}");
        }
        assert!(table.rows.iter().all(|row| (!row.emitters.is_empty() || row.projectile.is_some()) && row.emitters.iter().all(|emitter| !emitter.textures.is_empty())));
        assert_eq!(table.option_bits(), [1]);
    }

    #[test]
    fn the_shipped_bolts_charge_in_arcs_and_lightning_strikes() {
        use super::table::{Formation, Shape};
        let table = parse_or_original(None);
        let def = |skill| table.hit_row(skill).and_then(|row| row.projectile.as_ref()).expect("hit row");
        for skill in [19, 14, 13] {
            assert!(def(skill).charged() > 0 && def(skill).formation == Formation::Arc, "skill {skill} charges in an arc");
        }
        assert_eq!(def(14).shape, Shape::Shard);
        assert_eq!(def(19).shape, Shape::Orb);
        let lightning = def(20);
        assert!(lightning.strike && lightning.charged() == 0);
        assert!(lightning.strike_branches > 0, "the bolt has side arcs");
        assert_eq!(def(19).strike_branches, 0, "absent = no branches");
        // ghost orbs are white, not violet: blue is the largest channel and red is high
        for skill in [13, 11] {
            let c = def(skill).orb_color;
            assert!(c.0 >= 230 && c.1 >= 230 && c.2 >= 230, "skill {skill} orb is white {c:?}");
        }
        assert_eq!(def(11).orbs(5), 1, "Napalm Beat is one ball whatever the hits");
    }

    #[test]
    fn the_cast_rows_of_napalm_beat_and_soul_strike_stay_beside_their_hit_rows() {
        let table = parse_or_original(None);
        let by_trigger = table.by_trigger();
        assert_eq!(by_trigger.get(&On::Cast(13)).copied(), Some("Soul Strike"));
        assert_eq!(by_trigger.get(&On::Cast(11)).copied(), Some("Napalm Beat"));
    }

    #[test]
    fn bolt_rows_are_flying_orbs_that_replace_the_official_bolt_of_their_skill() {
        let table = parse_or_original(None);
        // (skill, official old effect, replaces it)
        for (skill, official) in [(19, Some(31)), (14, Some(26)), (20, Some(29)), (13, None), (11, None)] {
            let row = table.hit_row(skill).expect("hit row");
            let def = row.projectile.as_ref().unwrap();
            assert_eq!((row.official, row.replace_official), (official, true), "skill {skill}");
            assert!(!def.orb_textures.is_empty() && def.impact.is_some() && def.random_side && def.follow_target);
            // setting on: the official image of exactly that effect is hidden; setting off: never
            if let Some(effect) = official {
                assert!(table.replaces(true, skill, effect));
                assert!(!table.replaces(false, skill, effect), "off draws the classic image");
                assert!(!table.replaces(true, skill, effect + 1));
            }
            assert!(!table.replaces(true, skill + 1000, 31));
        }
        // a row without the flag replaces nothing
        let kept = br#"(per_emitter_cap: 9, rows: [(name: "K", on: Hit(19), official: 31, projectile: (orb_textures: ["a"]))])"#;
        assert!(!parse_or_original(Some(kept)).replaces(true, 19, 31));
    }

    #[test]
    fn the_orb_count_follows_the_hits_and_each_lands_with_its_damage_number() {
        let table = parse_or_original(None);
        // every bolt row: hit k lands at k hit intervals (0.2 s = 12.5 steps, rounded; at least one step after the packet)
        for skill in [19, 14, 20, 13, 11] {
            let def = table.hit_row(skill).unwrap().projectile.as_ref().unwrap();
            let steps = def.arrivals(3);
            if skill == 11 {
                assert_eq!(steps, [1], "Napalm Beat is one ball");
            } else {
                assert_eq!(steps, [1, 13, 25], "skill {skill}");
            }
        }
        let def = table.hit_row(19).unwrap().projectile.as_ref().unwrap();
        assert_eq!(def.arrivals(0).len(), 1);
        assert_eq!(def.arrivals(200).len(), def.max as usize);
        assert_eq!((def.hit_offset(0), def.hit_offset(2), def.hit_offset(4)), (0, 25, 50));
        let fixed = br#"(per_emitter_cap: 9, rows: [(name: "F", on: Hit(1), projectile: (count: Fixed(4), orb_textures: ["a"]))])"#;
        let fixed = parse_or_original(Some(fixed));
        assert_eq!(fixed.hit_row(1).unwrap().projectile.as_ref().unwrap().arrivals(9).len(), 4);
    }

    #[test]
    fn modded_projectile_values_are_bounded() {
        let wild = br#"(per_emitter_cap: 9, rows: [(name: "W", on: Hit(1), projectile: (count: Fixed(4000000000), max: 4000000000,
            flight: 0, ring_radius: 1e30, arc_side: -1e30, strike_branches: 4000000000, strike_branch_length: 1e30, orb_size: 1e30, trail_rate: 1e30, trail_life: 0, orb_textures: ["a"]))])"#;
        let table = parse_or_original(Some(wild));
        let def = table.hit_row(1).unwrap().projectile.as_ref().unwrap();
        assert!(def.max <= 16 && def.flight >= 1 && def.trail_life >= 1 && def.ring_radius <= 200.0 && def.arc_side >= -200.0 && def.strike_branches <= 12 && def.strike_branch_length <= 200.0);
        let arrivals = def.arrivals(u32::MAX);
        assert!(arrivals.len() <= 16 && arrivals.iter().all(|step| (1..=600).contains(step)));
    }

    #[test]
    fn broken_or_empty_files_fall_back_and_mod_files_win() {
        let original = parse_or_original(None);
        for bytes in [&b""[..], b"(", b"(per_emitter_cap: 1, rows: [])", b"\xff\xfe"] {
            assert_eq!(parse_or_original(Some(bytes)).rows.len(), original.rows.len());
        }
        let modded = br#"(per_emitter_cap: 99999, rows: [(name: "Mod", on: Old(31), emitters: [(textures: ["effect\\x.tga"], params: ())])])"#;
        let table = parse_or_original(Some(modded));
        assert_eq!((table.rows.len(), table.per_emitter_cap), (1, 512));
        assert_eq!(table.rows[0].name, "Mod");
        assert!(parse(modded).is_some());
    }

    #[test]
    fn a_row_starts_with_and_ends_with_the_official_effect() {
        let table = parse_or_original(None);
        // Fire Ball (old 24) lives 100 steps: every emitter starts after its delay and emits no longer than the official effect.
        let planned = table.plan(true, On::Old(24), 100);
        assert!(!planned.is_empty());
        for plan in &planned {
            let emitter = &table.rows[plan.row].emitters[plan.emitter];
            assert_eq!(table.rows[plan.row].on, On::Old(24));
            assert!(i64::from(emitter.delay) + i64::from(plan.emit_steps) <= 100, "{plan:?}");
        }
        // an official effect shorter than a delay still plans one step at most, never beyond the end
        let short = table.plan(true, On::Old(24), 5);
        assert!(short.iter().all(|plan| plan.emit_steps == 1));
        // a cast row follows the cast length
        let cast = table.plan(true, On::Cast(13), 40);
        assert!(!cast.is_empty() && cast.iter().all(|plan| plan.emit_steps <= 40));
        // other triggers do not start it
        assert!(table.plan(true, On::Old(9_999_999), 160).is_empty());
    }

    #[test]
    fn setting_off_starts_no_enhanced_emitters() {
        let table = parse_or_original(None);
        for (name, on) in MAGE_ROWS {
            // projectile rows start through the damage packet (hit_row), emitter rows through plan
            let on_count = table.plan(true, on, 200).len() + usize::from(matches!(on, On::Hit(skill) if table.hit_row(skill).is_some()));
            assert!(on_count > 0, "{name} on");
            assert!(table.plan(false, on, 200).is_empty(), "{name} off");
        }
    }

    #[test]
    fn modded_values_never_panic() {
        let modded = br#"(per_emitter_cap: 0, rows: [(name: "X", on: Old(1), emitters: [
            (textures: ["a"], delay: 4000000000, steps: Some(4000000000), params: (count: 4000000000, rate: 1e30, life: 0))])])"#;
        let table = parse_or_original(Some(modded));
        let planned = table.plan(true, On::Old(1), i64::MAX);
        assert_eq!(planned.len(), 1);
        assert!(planned[0].emit_steps >= 1);
        assert_eq!(table.plan(true, On::Old(1), i64::MIN)[0].emit_steps, 1);
    }
    #[test]
    fn new_ground_fields_parse_default_off_and_are_bounded() {
        let plain = parse_or_original(Some(br#"(per_emitter_cap: 9, rows: [(name: "P", on: Old(1), projectile: (orb_textures: ["a"]))])"#));
        let def = plain.rows[0].projectile.as_ref().unwrap();
        assert!(def.at.is_empty() && def.per_at == 1 && def.scatter_cells == 0 && def.fall_height == 0.0 && def.fall_side == 0.0 && def.charge_appear == 0 && def.pop_in == 0.0 && !def.orb_solid);
        let set = parse_or_original(Some(br#"(per_emitter_cap: 9, rows: [(name: "S", on: Old(1), projectile: (at: [0, 5, 4000000000], per_at: 99, scatter_cells: 4000000000, fall_height: 1e30, pop_in: -3.0, charge_appear: 4000000000, orb_textures: ["a"]))])"#));
        let def = set.rows[0].projectile.as_ref().unwrap();
        assert!(def.at.iter().all(|step| (1..=600).contains(step)) && def.at.len() == 3 && def.per_at == 8 && def.scatter_cells == 20 && def.fall_height <= 400.0 && def.pop_in == 0.0 && def.charge_appear <= 600);
        let flat = parse_or_original(Some(br#"(per_emitter_cap: 9, rows: [(name: "F", on: Old(1), emitters: [(textures: ["a"], params: (flat: true))])])"#));
        assert!(!flat.rows[0].emitters[0].params.flat_depth);
    }

    #[test]
    fn the_shipped_meteors_fall_and_lord_of_vermilion_strikes_random_cells() {
        let table = parse_or_original(None);
        let row = |id| table.rows.iter().find(|row| row.on == On::Old(id)).and_then(|row| row.projectile.as_ref()).expect("projectile");
        let meteor = row(92);
        assert!(!meteor.strike && meteor.fall_height > 0.0 && !meteor.at.is_empty() && meteor.orb_solid);
        let lord = row(90);
        assert!(lord.strike && lord.strike_branches > 0 && lord.scatter_cells > 0 && lord.at.len() > 1);
        let soul = table.hit_row(13).unwrap().projectile.as_ref().unwrap();
        assert!(soul.charge_appear > 0 && soul.pop_in > 0.0 && soul.charged() == 5);
        let mud = table.rows.iter().find(|row| row.on == On::Old(95)).unwrap();
        assert!(mud.emitters.iter().any(|emitter| emitter.params.flat && emitter.params.flat_depth), "Quagmire mud lies flat as a ground layer under the sprites");
    }
}
