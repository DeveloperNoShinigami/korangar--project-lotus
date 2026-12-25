//! Cast effects of kro_c1.exe (w3-f4-cast-effect; facts in `work\phase2\exe-facts\cast-effect.md`).
//!
//! A skill packet (0x013E / 0x07FB / 0x0B1A) starts a begin effect on the caster (the id of 0x8797A0, from the skill and its element:
//! a ring of type 23 / 25 / 30 / 139 / 144 / 149, an STR file, the begin sound alone, or the EF_BASH burst, default 16), a lock-on on the
//! entity target and, for a skill cast on the ground, the ground scope (textures per skill). The cancel packet 0x01B9 ends the ring
//! and the lock-on. A cast delay of 0 shows nothing (0x7EF530), except for `instant_cast` skills; `skip_begin` skills (57, 62) get no
//! begin effect and no cast bar but keep the lock-on. The tables are in `data\korangar\exe\cast_effect.ron`.
//!
//! Not drawn (pinned as `engine_pending` in the .ron, reasons in exe-facts): the begin effects with bespoke particle code, the type
//! 161 circle of 831 and the extras of the special skills in 0x7EF530 / 0x7EF710 (Lua EffectTool engine, old CEffect particle types).
//! The registry effects of the special skills are launched from `registry_launches`; the old CEffects of Kyrie Eleison (73) and skill 490 (539) are drawn by the prim engine (`world::PrimEffect`,
//! `data\korangar\exe\prim_effects.ron`).

mod effect;
mod model;
mod table;

use cgmath::{Point3, Vector2, Vector3};
use ragnarok_packets::{EntityId, SkillId, TilePosition};

pub use self::table::load;
use rand_aes::tls::rand_f32;

use self::effect::{CastBurst, CastLockOn, CastRing, CastScope, CastStr, Clock, RingParticle};
use self::model::{Disc, LockOn, Ray, Ring};
use self::table::{BASH, CastEffectTable, LaunchStage, table};
use crate::Client;
use crate::graphics::Color;
use crate::world::{EffectCenter, EffectWithLight, PointLightId, PrimEffect, prim_table};
use crate::loaders::ImageType;
use crate::state::{ClientStatePathExt, client_state};

/// 0x7EB756: the skills without a begin effect get no cast bar either.
pub(crate) fn shows_cast_bar(skill_id: u32) -> bool {
    !table().skips_begin(skill_id)
}

impl Client {
    /// 0x7EB5F0 -> 0x7EBD40 -> 0x7EF710: the cast effects of a skill packet.
    pub(crate) fn spawn_cast_effects(
        &mut self,
        source_entity_id: EntityId,
        destination_entity_id: EntityId,
        position: TilePosition,
        skill_id: SkillId,
        cast_time: u32,
        element: u32,
    ) {
        let table = table();
        let skill = u32::from(skill_id.0);
        // 0x7EF530 starts the old effect of a few skills (Kyrie Eleison: CEffect 73) on the caster before its delay-0 check.
        if let Some(effect_id) = prim_table().cast_start_effect(skill) {
            self.spawn_prim_effect(effect_id, source_entity_id, source_entity_id);
        }
        // 0x7EF530: the registry effects of 0x1453 / 0x1479 on the caster and the target.
        for id in table.registry_launches(skill, LaunchStage::Caster) {
            self.effect_registry_launch(source_entity_id, id);
        }
        if destination_entity_id.0 != 0 {
            for id in table.registry_launches(skill, LaunchStage::Target) {
                self.effect_registry_launch(destination_entity_id, id);
            }
        }
        // 0x7EF530 / 0x7EB5F0: a cast delay of 0 shows nothing (no ring, lock-on, scope or cast bar).
        if !table.shows_cast_effect(skill, cast_time) {
            return;
        }
        // A new cast replaces the old effects of the caster (the ring and lock-on slots of the actor).
        self.effect_holder.cancel_cast(source_entity_id);

        let entities = self.client_state.follow(client_state().entities());
        let Some(caster) = entities.iter().find(|entity| entity.get_entity_id() == source_entity_id) else {
            return;
        };
        let caster_position = caster.get_position();
        let target_position = (destination_entity_id != source_entity_id && destination_entity_id.0 != 0)
            .then(|| entities.iter().find(|entity| entity.get_entity_id() == destination_entity_id).map(|entity| entity.get_position()))
            .flatten();

        // Actor msg 0x55: the life is delay >> 4 ticks of 16 ms.
        let life = (cast_time >> 4) as i32;

        // 0x7EBD40 returns early for a few skills: no begin effect, but 0x7EF710 still turns the caster and locks on the target.
        let begin = if table.skips_begin(skill) { None } else { table.begin_effect(skill, element) };
        match begin {
            Some(effect_id) if table.is_ring(effect_id) => self.spawn_ring(table, source_entity_id, skill, effect_id, element, caster_position, life),
            Some(BASH) => self.spawn_burst(table, source_entity_id, skill, caster_position),
            Some(id) if table.str_effect(id).is_some() => self.spawn_str(table, source_entity_id, skill, id),
            Some(id) if table.sound_only.contains(&id) => self.play_begin_sound(table, caster_position),
            // Begin effects without a drawn model (listed in exe-facts) draw nothing.
            _ => {}
        }
        // w3-e3-7: the enhanced particle layer of this skill's cast starts with its begin effect and ends with the cast.
        self.enhanced_cast_started(skill, source_entity_id, cast_time);

        if destination_entity_id.0 == 0 {
            // 0x7EF710: a skill without a target lays the ground scope on the cast cell until the cast is over.
            self.spawn_scope(table, source_entity_id, skill, position, cast_time);
        } else if let Some(position) = target_position {
            self.spawn_lock_on(table, source_entity_id, destination_entity_id, skill, position, life);
            // 0x7EF710 after the lock-on: the registry effects on the target (0x96ACA0).
            for id in table.registry_launches(skill, LaunchStage::AfterLockOn) {
                self.effect_registry_launch(destination_entity_id, id);
            }
            // 0x7EF710 after the lock-on: old effects from the caster to the target (0x1EA -> 0x772740(539)).
            if let Some(effect_id) = prim_table().cast_target_effect(skill) {
                self.spawn_prim_effect(effect_id, source_entity_id, destination_entity_id);
            }
        }
    }

    /// An old CEffect (prim engine) on `owner`, aimed at the position of `target` (the owner itself for a self effect).
    fn spawn_prim_effect(&mut self, effect_id: u32, owner: EntityId, target: EntityId) {
        let Some(def) = prim_table().effect(effect_id) else { return };
        let entities = self.client_state.follow(client_state().entities());
        let Some(owner_entity) = entities.iter().find(|entity| entity.get_entity_id() == owner) else {
            return;
        };
        let Some(target_position) = entities
            .iter()
            .find(|entity| entity.get_entity_id() == target)
            .map(|entity| entity.get_position())
        else {
            return;
        };
        // A texture that does not load leaves its prims out.
        let textures = def
            .spawns
            .iter()
            .map(|spawn| self.texture_loader.get_or_load(&spawn.texture, ImageType::Color).ok())
            .collect();
        let effect = PrimEffect::new(def, owner_entity, target_position, textures);
        self.effect_holder.add_effect(Box::new(effect));
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_ring(
        &mut self,
        table: &'static CastEffectTable,
        caster: EntityId,
        skill: u32,
        effect_id: u32,
        element: u32,
        position: Point3<f32>,
        life: i32,
    ) {
        let mut particles = Vec::new();
        for def in table.effects.iter().filter(|def| def.id == effect_id) {
            let textures: Vec<_> = (0..def.frames.max(1))
                .filter_map(|frame| self.texture_loader.get_or_load(&def.texture_name(frame), ImageType::Color).ok())
                .collect();
            // A frame that does not load leaves the ring out instead of a hole in the animation.
            if textures.len() != def.frames.max(1) as usize {
                continue;
            }
            let life = def.life.unwrap_or(life).max(table.min_life(def.kind));
            particles.push(RingParticle {
                ring: Ring::new(table, def, life),
                textures,
                mode: def.mode,
                base_pass: def.base_pass,
                alpha_scale: def.alpha_scale,
                cycle: def.cycle.clone(),
            });
        }
        if particles.is_empty() {
            return;
        }
        let key = self.audio_engine.load(&table.sound);
        self.audio_engine.play_spatial_sound_effect(key, position, table.sound_range);
        self.effect_holder.add_unit(
            Box::new(CastRing::new(caster, skill, effect_id, element, position, particles)),
            caster,
        );
    }

    fn play_begin_sound(&mut self, table: &'static CastEffectTable, position: Point3<f32>) {
        let key = self.audio_engine.load(&table.sound);
        self.audio_engine.play_spatial_sound_effect(key, position, table.sound_range);
    }

    /// An STR begin effect (CEffect id 144 = Brandish2.str, 0x6E8C70) on the caster; a file that does not load draws nothing.
    fn spawn_str(&mut self, table: &'static CastEffectTable, caster: EntityId, skill: u32, id: u32) {
        let Some(file) = table.str_effect(id) else { return };
        let Ok(effect) = self.effect_loader.get_or_load(file, &self.texture_loader) else {
            return;
        };
        let frame_timer = effect.new_frame_timer();
        let inner = EffectWithLight::new(
            effect,
            frame_timer,
            EffectCenter::Entity(caster, Point3::new(0.0, 0.0, 0.0)),
            Vector3::new(0.0, 0.0, 0.0),
            PointLightId::new(caster.0),
            Vector3::new(0.0, 12.0, 0.0),
            Color::WHITE,
            0.0,
            false,
        )
        // STR_PLAY 0x7023E0 offset of id 144 (old_effects.ron str_offset): window pixels above the projected caster
        .with_screen_offset(Vector2::new(0.0, -80.0));
        self.effect_holder.add_effect(Box::new(CastStr {
            caster,
            skill_id: skill,
            effect_id: id,
            inner,
        }));
    }

    /// EF_BASH (0x6D8A20): the sound, the disc and the 20 rays.
    fn spawn_burst(&mut self, table: &'static CastEffectTable, caster: EntityId, skill: u32, position: Point3<f32>) {
        let bash = &table.bash;
        let (Ok(disc_texture), Ok(ray_texture)) = (
            self.texture_loader.get_or_load(&bash.disc.texture, ImageType::Color),
            self.texture_loader.get_or_load(&bash.ray.texture, ImageType::Color),
        ) else {
            return;
        };
        let key = self.audio_engine.load(&bash.sound);
        self.audio_engine.play_spatial_sound_effect(key, position, table.sound_range);
        let random = || (rand_f32() * 1_000_000.0) as u32;
        let rays = (0..bash.ray.count).map(|_| Ray::new(&bash.ray, std::array::from_fn(|_| random()))).collect();
        self.effect_holder.add_unit(
            Box::new(CastBurst {
                caster,
                skill_id: skill,
                position,
                disc_texture,
                ray_texture,
                disc: Some(Disc::new(&bash.disc)),
                rays,
                clock: Clock::default(),
                deleted: false,
            }),
            caster,
        );
    }

    fn spawn_lock_on(&mut self, table: &'static CastEffectTable, caster: EntityId, target: EntityId, skill: u32, position: Point3<f32>, life: i32) {
        let Ok(texture) = self.texture_loader.get_or_load(&table.lock_on.texture, ImageType::Color) else {
            return;
        };
        let def = &table.lock_on;
        self.effect_holder.add_unit(
            Box::new(CastLockOn {
                caster,
                target,
                skill_id: skill,
                position,
                texture,
                particles: [LockOn::new(def, def.yaw[0]), LockOn::new(def, def.yaw[1])],
                life: (life.max(0) as u32).min(def.life),
                clock: Clock::default(),
                deleted: false,
            }),
            target,
        );
    }

    fn spawn_scope(&mut self, table: &'static CastEffectTable, caster: EntityId, skill: u32, tile: TilePosition, cast_time: u32) {
        let Some(map) = self.map.clone() else { return };
        let (texture_name, alpha_scale) = table.scope_texture(skill);
        // A texture that does not load falls back to the plain magic_target.tga.
        let Ok(texture) = self
            .texture_loader
            .get_or_load(texture_name, ImageType::Color)
            .or_else(|_| self.texture_loader.get_or_load(&table.scope.texture, ImageType::Color))
        else {
            return;
        };
        self.effect_holder.add_effect(Box::new(CastScope {
            caster,
            skill_id: skill,
            tile,
            cells: table.scope_cells(skill),
            angle: 0.0,
            remaining: cast_time as f32 / 1000.0,
            map,
            texture,
            alpha_scale,
            clock: Clock::default(),
        }));
    }
}
