//! 0x01F3: CEffectMgr::Launch (kro_c1.exe 0x96ACA0) for an entity. The registry decides what the id is (table.rs); this file
//! draws it with the STR loader and the effect holder.

use cgmath::{Point3, Vector2, Vector3};
use korangar_networking::EffectRegistryEvent;
use ragnarok_packets::{ClientTick, EntityId};
use rand_aes::tls::rand_f32;

use super::is_registered;
use super::state::PendingLaunch;
use super::table::{Launch, Skip, table};
use crate::Client;
use crate::graphics::Color;
use crate::features::skill_sounds::Place;
use crate::loaders::ImageType;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{EffectCenter, EffectWithLight, PointLightId};

/// Hearing range of a launched effect's sound (the range the cast effects use).
const SOUND_RANGE: f32 = 250.0;
/// Screen offset (window pixels) of an STR with no bson position: the new-system launches pass (0, 0, 0) to the
/// placement 0x982AD0 (call sites 0x949E7B, 0x94C785, ...), which adds it to the projected owner.
const DEFAULT_SCREEN_OFFSET: [f32; 2] = [0.0, 0.0];

impl Client {
    /// Handles one `NetworkEvent::EffectRegistry`.
    pub(crate) fn handle_effect_registry_event(&mut self, event: EffectRegistryEvent, _client_tick: ClientTick) {
        match event {
            // 0x01F3 handler 0x7A85F3 -> 0x7FF460: the new launcher 0x96ACA0 first (0x7FF6B8), and when it returns 0 (the id is not
            // registered) the old one, 0x74BF80 on the same actor and id (0x7FF6E1). 0x0284 (0x7FF730 -> 0x7F0210) does the same;
            // packet_gaps_effect_value is the shared old-host path.
            EffectRegistryEvent::Launch { entity_id, effect_id } => match is_registered(effect_id) {
                true => self.effect_registry_launch(entity_id, effect_id),
                false => self.old_effect_launch(effect_id, Place::Entity(entity_id)),
            },
            EffectRegistryEvent::HatEffects { entity_id, enabled, entries } => {
                for entry in entries {
                    let id = table().hat_id(entry);
                    match enabled {
                        true => self.effect_registry_launch(entity_id, id),
                        false => self.effect_holder.remove_tagged(entity_id, id),
                    }
                }
            }
        }
    }

    /// Runs the start delays (called every frame).
    pub(crate) fn effect_registry_update(&mut self, delta_time: f32) {
        let state = self.client_state.follow_mut(client_state().effect_registry());
        if state.pending.is_empty() {
            return;
        }
        for pending in &mut state.pending {
            pending.remaining_ms -= delta_time * 1000.0;
        }
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut state.pending).into_iter().partition(|pending| pending.remaining_ms <= 0.0);
        state.pending = waiting;
        for PendingLaunch { entity_id, id, launch, source, item, ground, unit, .. } in due {
            self.effect_registry_play(source, entity_id, id, launch, item, ground, unit);
        }
    }

    pub(crate) fn effect_registry_launch(&mut self, entity_id: EntityId, id: u32) {
        self.effect_registry_launch_from(None, entity_id, id, -1);
    }

    /// 0x772740 -> 0x96ACA0: `source` is the caster of a thrown effect (its position is the start), `entity_id` the target (or the
    /// owner of a one-place effect), `item` the extra argument ([effect+0x30], -1 = none).
    pub(crate) fn effect_registry_launch_from(&mut self, source: Option<EntityId>, entity_id: EntityId, id: u32, item: i32) {
        self.effect_registry_launch_at(source, entity_id, id, item, None, None);
    }

    /// 0x96ACA0 for a skill unit (CSkill, not an entity): `owner` is the unit or 0 (tag / removal) and `ground` its cell.
    /// `item` is the third argument (`[effect+0xB0]` when not -1): the packet skill level, or -1. `unit` is the server unit
    /// that launched it, whose removal ends a stand-in even when the owner is 0.
    pub(crate) fn effect_registry_launch_unit(&mut self, owner: EntityId, id: u32, ground: Point3<f32>, item: i32, unit: EntityId) {
        self.effect_registry_launch_at(None, owner, id, item, Some(ground), Some(unit));
    }

    fn effect_registry_launch_at(
        &mut self,
        source: Option<EntityId>,
        entity_id: EntityId,
        id: u32,
        item: i32,
        ground: Option<Point3<f32>>,
        unit: Option<EntityId>,
    ) {
        let pick = |count: u32| (1 + (rand_f32() * count as f32) as u32).min(count);
        match table().launch(id, pick) {
            Ok(launch) if launch.delay_ms > 0 => {
                let remaining_ms = launch.delay_ms as f32;
                let state = self.client_state.follow_mut(client_state().effect_registry());
                state.pending.push(PendingLaunch { remaining_ms, entity_id, id, launch, source, item, ground, unit });
            }
            Ok(launch) => self.effect_registry_play(source, entity_id, id, launch, item, ground, unit),
            Err(skip) => {
                let status = match &skip {
                    Skip::OldEngine => "old_engine".to_owned(),
                    Skip::Pending(class) => format!("pending:{class}"),
                    Skip::NoPath => "no_path".to_owned(),
                };
                if self.client_state.follow_mut(client_state().effect_registry()).reported.insert(id) {
                    self.effect_registry_event(id, entity_id, &status, None);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn effect_registry_play(
        &mut self,
        source: Option<EntityId>,
        entity_id: EntityId,
        id: u32,
        launch: Launch,
        item: i32,
        ground: Option<Point3<f32>>,
        unit: Option<EntityId>,
    ) {
        // An owner that is gone draws nothing (a skill unit is gone when its removal already cleared its effects).
        let Some(position) = ground.or_else(|| {
            self.client_state
                .follow(client_state().entities())
                .iter()
                .find(|entity| entity.get_entity_id() == entity_id)
                .map(|entity| entity.get_position())
        }) else {
            return;
        };

        // Unique ids (flag +0xC0, 0x96ADB2): the owner's existing effect is returned and no new one starts.
        if launch.unique && self.effect_holder.has_tagged(entity_id, id) {
            self.effect_registry_event(id, entity_id, "kept", None);
            return;
        }

        if let Some(sound) = &launch.sound {
            let key = self.audio_engine.load(sound);
            self.audio_engine.play_spatial_sound_effect(key, position, SOUND_RANGE);
        }

        if launch.rows
            && let Some(def) = super::ribbon::spec().standin(id)
        {
            return self.effect_registry_play_standin(def.clone(), position, entity_id, id, item, unit.unwrap_or(entity_id));
        }

        if launch.rows
            && let Some(def) = super::ribbon::spec().str_class(id)
        {
            let center = match ground {
                Some(cell) => EffectCenter::Position(cell),
                None => EffectCenter::Entity(entity_id, position),
            };
            return self.effect_registry_play_str_class(def.clone(), center, entity_id, id);
        }

        if launch.rows {
            // the throw / ribbon classes follow an entity; a unit launch of them is reported, not drawn
            match ground {
                None => self.effect_registry_play_rows(source, entity_id, id, item),
                Some(_) => self.effect_registry_event(id, entity_id, "pending:ground_rows", None),
            }
            return;
        }

        let minimise = self.client_state.follow(client_state().game_settings()).command(table().min_command());
        let loader = &self.game_file_loader;
        let candidates = launch.candidates(minimise, |path| loader.file_exists(&format!("data\\texture\\effect\\{path}")));
        // ponytail: bson (PosX, PosY) taken as window pixels like the call offsets; how 0x96ACA0 feeds them is not traced
        let [offset_x, offset_y] = launch.offset.unwrap_or(DEFAULT_SCREEN_OFFSET);
        let center = match ground {
            Some(cell) => EffectCenter::Position(cell),
            None => EffectCenter::Entity(entity_id, Point3::new(0.0, 0.0, 0.0)),
        };
        let played = self.play_str(candidates, center, Vector2::new(offset_x, offset_y), launch.looped, entity_id, id);

        match played {
            Some((path, _)) => self.effect_registry_event(id, entity_id, "drawn", Some(&path)),
            None => {
                let status = if launch.path.is_some() { "missing" } else { "sound" };
                self.effect_registry_event(id, entity_id, status, launch.path.as_deref());
            }
        }
    }

    /// A class built from CEZ2STR sub-effects (composite.rs), tagged with (owner, id): every STR must load.
    fn effect_registry_play_str_class(&mut self, def: super::composite::StrClassDef, center: EffectCenter, owner: EntityId, id: u32) {
        let effects: Option<Vec<_>> = def.paths().map(|path| self.effect_loader.get_or_load(path, &self.texture_loader).ok()).collect();
        match effects {
            Some(effects) => {
                let effect = super::composite::StrClassEffect::new(def, effects, center);
                self.effect_holder.add_tagged(Box::new(effect), owner, id);
                self.effect_registry_event(id, owner, "drawn", Some("str_class"));
            }
            None => self.effect_registry_event(id, owner, "missing", Some("str_class")),
        }
    }

    /// An ENHANCED STAND-IN (standin.rs, not exe parity) at `position`, tagged with (unit, id) so the server unit's removal ends
    /// it (the registry events keep the launch owner, 0 for an owner-0 launch). `item` sizes an item-sized zone.
    /// The zone textures must load; an emitter whose images do not load is left out.
    fn effect_registry_play_standin(&mut self, def: super::standin::StandInDef, position: Point3<f32>, owner: EntityId, id: u32, item: i32, unit: EntityId) {
        let load = |this: &Self, name: &String| this.texture_loader.get_or_load(name, ImageType::Color).ok();
        let zone = match &def.zone {
            Some(zone) => match load(self, &zone.texture) {
                Some(fill) => Some((fill, zone.rim.as_ref().and_then(|rim| load(self, &rim.texture)))),
                None => return self.effect_registry_event(id, owner, "missing", Some("standin")),
            },
            None => None,
        };
        let textures = def
            .emitters
            .iter()
            .map(|row| {
                let textures: Vec<_> = row.textures.iter().filter_map(|name| load(self, name)).collect();
                if !textures.is_empty() {
                    return super::standin::EmitterTextures { textures, sprite_frames: false };
                }
                let frames = row.sprites.iter().filter_map(|name| self.sprite_loader.get_or_load(name).ok()).flat_map(|sprite| sprite.textures.clone()).collect();
                super::standin::EmitterTextures { textures: frames, sprite_frames: true }
            })
            .collect();
        let effect = super::standin::StandInEffect::new(def, position, item, zone, textures);
        self.effect_holder.add_tagged(Box::new(effect), unit, id);
        self.effect_registry_event(id, owner, "drawn", Some("standin"));
    }

    /// Registry class row (registry_classes.ron) on the owner / target, tagged with the id: a throw arc (throw.rs) or the ribbon engine.
    fn effect_registry_play_rows(&mut self, source: Option<EntityId>, entity_id: EntityId, id: u32, item: i32) {
        let spec = super::ribbon::spec();
        let mut textures = std::collections::HashMap::new();
        for path in spec.textures(id) {
            if let Ok(texture) = self.texture_loader.get_or_load(&path, ImageType::Color) {
                textures.insert(path, texture);
            }
        }
        let position_of = |this: &Self, wanted: EntityId| {
            this.client_state
                .follow(client_state().entities())
                .iter()
                .find(|entity| entity.get_entity_id() == wanted)
                .map(|entity| entity.get_position())
        };
        if spec.throw(id).is_some() {
            // No caster given: the arc starts at the target itself (nothing to fly over).
            let target = position_of(self, entity_id);
            let origin = source.and_then(|source| position_of(self, source)).or(target);
            let effect = target.zip(origin).and_then(|(target, origin)| super::throw::ThrowEffect::new(id, origin, target, item, &textures));
            return match effect {
                Some(effect) => {
                    self.effect_holder.add_tagged(Box::new(effect), entity_id, id);
                    self.effect_registry_event(id, entity_id, "drawn", Some("throw_rows"));
                }
                None => self.effect_registry_event(id, entity_id, "missing", Some("throw_rows")),
            };
        }
        let Some(entity) = self.client_state.follow(client_state().entities()).iter().find(|entity| entity.get_entity_id() == entity_id) else {
            return;
        };
        match super::ribbon::RibbonEffect::new(id, entity, textures) {
            Some(effect) => {
                self.effect_holder.add_tagged(Box::new(effect), entity_id, id);
                self.effect_registry_event(id, entity_id, "drawn", Some("ribbon_rows"));
            }
            None => self.effect_registry_event(id, entity_id, "missing", Some("ribbon_rows")),
        }
    }

    /// The STR player: plays the first of `candidates` (paths below `data\texture\effect\`) that loads, on the projected
    /// `center` + `screen_offset` window pixels (the exe STR placement, renderer `exe_str_corners`),
    /// tagged with (`owner`, `tag`). Returns the path and the length of one play in seconds. Also used by the old CRagEffect host.
    pub(crate) fn play_str(
        &mut self,
        candidates: Vec<String>,
        center: EffectCenter,
        screen_offset: Vector2<f32>,
        looped: bool,
        owner: EntityId,
        tag: u32,
    ) -> Option<(String, f32)> {
        let (path, effect) = candidates
            .into_iter()
            .find_map(|path| self.effect_loader.get_or_load(&path, &self.texture_loader).ok().map(|effect| (path, effect)))?;
        let seconds = effect.seconds();
        let frame_timer = effect.new_frame_timer();
        self.effect_holder.add_tagged(
            Box::new(EffectWithLight::new(
                effect,
                frame_timer,
                center,
                Vector3::new(0.0, 0.0, 0.0),
                PointLightId::new(owner.0),
                Vector3::new(0.0, 12.0, 0.0),
                Color::WHITE,
                0.0,
                looped,
            )
            .with_screen_offset(screen_offset)),
            owner,
            tag,
        );
        Some((path, seconds))
    }

    /// What an id is and which file the current option loads (`kg_effect` op info).
    #[cfg(feature = "mcp")]
    pub(crate) fn effect_registry_info(&self, id: u32) -> serde_json::Value {
        let table = table();
        let minimise = self.client_state.follow(client_state().game_settings()).command(table.min_command());
        let exists = |path: &str| self.game_file_loader.file_exists(&format!("data\\texture\\effect\\{path}"));
        let mut info = serde_json::json!({
            "id": id,
            "class": table.class_of(id),
            "minimise": minimise,
            "effects": self.effect_holder.len(),
            "tagged": self.effect_holder.tagged_groups().into_iter().map(|(owner, tag)| serde_json::json!({ "owner": owner.0, "tag": tag })).collect::<Vec<_>>(),
            "delayed": self.client_state.follow(client_state().effect_registry()).pending.len(),
        });
        match table.launch(id, |_| 1) {
            Ok(launch) => {
                let candidates = launch.candidates(minimise, exists);
                info["status"] = "ok".into();
                info["path"] = launch.path.clone().into();
                info["min_path"] = launch.min_path.clone().into();
                info["min_loader"] = launch.min_loader.into();
                info["looped"] = launch.looped.into();
                info["unique"] = launch.unique.into();
                info["delay_ms"] = launch.delay_ms.into();
                info["sound"] = launch.sound.clone().into();
                info["offset"] = launch.offset.map(|offset| offset.to_vec()).into();
                info["loads"] = candidates.iter().map(|path| serde_json::json!({ "path": path, "exists": exists(path) })).collect::<Vec<_>>().into();
                if let Some(path) = launch.path.as_deref().filter(|_| launch.min_loader) {
                    let split = path.rfind('\\').map_or(0, |at| at + 1);
                    info["min_file_exists"] = exists(&format!("{}min_{}", &path[..split], &path[split..])).into();
                }
            }
            Err(skip) => info["status"] = format!("{skip:?}").into(),
        }
        info["old_effects"] = self.old_effect_hosts();
        info
    }

    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    fn effect_registry_event(&self, id: u32, entity_id: EntityId, status: &str, path: Option<&str>) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "effect_registry",
                serde_json::json!({ "id": id, "entity": entity_id.0, "status": status, "path": path }),
            );
        }
    }
}
