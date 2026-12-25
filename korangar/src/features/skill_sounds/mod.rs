//! Skill sounds: the wavs of kro_c1.exe for a skill use (see `table.rs` and work/phase2/exe-facts/skill-sounds.md).
//!
//! A skill packet (0x09CB use, 0x01DE hit, 0x0117 ground) looks up its rules in the exe table, every sound is queued at its
//! effect step (16 ms per step) and played through the audio engine: at the position of the actor that hosts the effect, at a
//! ground tile, or not attenuated (the exe plays those with the position 0,0,0 relative to the listener).

use std::time::Instant;

use ragnarok_bytes::{ByteWriter, ToBytes};
use ragnarok_packets::{EntityId, TilePosition, UnitId};
use rand_aes::tls::rand_f32;

use crate::Client;
use crate::state::{ClientStatePathExt, client_state};

mod state;
mod table;
#[cfg(test)]
mod tests;

pub use self::state::{SkillSoundsState, SkillSoundsStatePathExt};
pub use table::{Actor, Trigger, load};

/// Where a queued sound is played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Entity(EntityId),
    Tile(TilePosition),
    Listener,
}

/// A sound that waits for its step.
pub struct Pending {
    due: Instant,
    place: Place,
    wav: String,
    range: f32,
    chance: Option<u32>,
}

/// A skill effect that the exe launches for a skill packet. This module only decides WHAT is launched WHERE (exe table); the effect
/// registry (CEZ2STREffect ids) and the prim engine (old CEffect ids) draw it. They take the requests with
/// `Client::take_skill_effect_requests` once per frame and call their own launch (`effect_registry_launch(entity, id)` ...).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectRequest {
    pub skill_id: u32,
    pub trigger: Trigger,
    pub effect_id: u32,
    /// True: id of the new effect system (CEffectMgr::Launch 0x96ACA0); false: old CEffect id (0x74BF80 / 0x772740).
    pub new_system: bool,
    pub place: Place,
    /// The caster of the packet (the start of a thrown effect, 0x772740).
    pub caster: EntityId,
    /// Hits of the damage packet (`Hit` trigger; 0 when the packet carries none): the count of the bolts of Fire / Cold Bolt.
    pub hits: u32,
}

#[derive(Default)]
pub struct SkillSoundQueue {
    pending: Vec<Pending>,
    requests: Vec<EffectRequest>,
}

/// The actors of a skill packet.
#[derive(Clone, Copy, Debug)]
pub struct Actors {
    pub caster: EntityId,
    pub target: EntityId,
    /// The tile of a ground skill.
    pub tile: Option<TilePosition>,
}

impl SkillSoundQueue {
    /// Queues every sound of `trigger` for `skill_id` (`now` is the time of the packet) and the effect launch requests.
    /// Returns the number of queued sounds and the requested effects.
    pub fn trigger(&mut self, trigger: Trigger, skill_id: u32, actors: Actors, now: Instant) -> (usize, Vec<EffectRequest>) {
        self.trigger_hits(trigger, skill_id, actors, now, 0)
    }

    /// [`Self::trigger`] for a damage packet of `hits` hits.
    pub fn trigger_hits(&mut self, trigger: Trigger, skill_id: u32, actors: Actors, now: Instant, hits: u32) -> (usize, Vec<EffectRequest>) {
        let place = |actor: Actor| match actor {
            Actor::Caster => Place::Entity(actors.caster),
            Actor::Target => Place::Entity(actors.target),
            Actor::Ground => actors.tile.map_or(Place::Entity(actors.target), Place::Tile),
            Actor::Listener => Place::Listener,
        };
        let table = table::table();
        let scheduled = table.schedule(trigger, skill_id);
        let count = scheduled.len();
        self.pending.extend(scheduled.into_iter().filter_map(|sound| {
            Some(Pending {
                due: now.checked_add(sound.delay)?,
                place: place(sound.actor),
                wav: sound.wav,
                range: sound.range,
                chance: sound.chance,
            })
        }));
        let requests: Vec<EffectRequest> = table
            .launches(trigger, skill_id)
            .into_iter()
            .map(|launch| EffectRequest {
                skill_id,
                trigger,
                effect_id: launch.id,
                new_system: launch.new_system,
                place: place(launch.actor),
                caster: actors.caster,
                hits,
            })
            .collect();
        self.requests.extend(requests.iter().copied());
        (count, requests)
    }

    /// Queues the sounds of a skill unit that appeared at `tile` (0x8A18F0, message 0x2D). Returns the number of queued sounds.
    pub fn unit(&mut self, unit_id: u32, tile: TilePosition, now: Instant) -> usize {
        let scheduled = table::table().unit_sounds(unit_id);
        let count = scheduled.len();
        self.pending.extend(scheduled.into_iter().filter_map(|sound| {
            Some(Pending {
                due: now.checked_add(sound.delay)?,
                place: Place::Tile(tile),
                wav: sound.wav,
                range: sound.range,
                chance: sound.chance,
            })
        }));
        count
    }

    /// Removes and returns the effect launch requests that no effect engine has taken yet.
    pub fn take_effect_requests(&mut self) -> Vec<EffectRequest> {
        std::mem::take(&mut self.requests)
    }

    /// Removes and returns the sounds that are due at `now`.
    pub fn take_due(&mut self, now: Instant) -> Vec<Pending> {
        let (due, waiting): (Vec<_>, Vec<_>) = self.pending.drain(..).partition(|sound| sound.due <= now);
        self.pending = waiting;
        due
    }

    #[cfg(test)]
    pub fn requests_len(&self) -> usize {
        self.requests.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Drops the pending effect requests when no effect engine takes them (nothing to draw them yet): keeps the queue bounded.
    pub fn trim_requests(&mut self, keep: usize) {
        let extra = self.requests.len().saturating_sub(keep);
        self.requests.drain(..extra);
    }

    /// Drops every queued sound (a map change leaves no stale sound).
    pub fn clear(&mut self) {
        self.pending.clear();
        self.requests.clear();
    }
}

impl Client {
    /// A skill packet arrived: queue its sounds.
    pub(crate) fn skill_sound_trigger(&mut self, trigger: Trigger, skill_id: u32, actors: Actors) {
        self.skill_sound_trigger_hits(trigger, skill_id, actors, 0);
    }

    /// [`Self::skill_sound_trigger`] for a damage packet of `hits` hits.
    pub(crate) fn skill_sound_trigger_hits(&mut self, trigger: Trigger, skill_id: u32, actors: Actors, hits: u32) {
        let (queued, requests) = self.client_state.follow_mut(client_state().skill_sounds().queue()).trigger_hits(trigger, skill_id, actors, Instant::now(), hits);
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            if queued > 0 {
                mcp.push_event(
                    "skill_sound_queued",
                    serde_json::json!({ "trigger": format!("{trigger:?}"), "skill_id": skill_id, "sounds": queued }),
                );
            }
            for request in &requests {
                mcp.push_event(
                    "skill_effect",
                    serde_json::json!({
                        "trigger": format!("{trigger:?}"), "skill_id": skill_id, "effect_id": request.effect_id,
                        "new_system": request.new_system, "place": format!("{:?}", request.place),
                    }),
                );
            }
        }
        #[cfg(not(feature = "mcp"))]
        let _ = (queued, requests);
    }

    /// A skill unit (0x011F / 0x09CA) appeared: queue its sounds.
    pub(crate) fn skill_unit_sound(&mut self, unit_id: &UnitId, tile: TilePosition) {
        // The wire value of the unit (`as u32` would give the declaration index of the enum, not the 0x7F of Fire Wall).
        let mut writer = ByteWriter::new();
        if unit_id.to_bytes(&mut writer).is_err() {
            return;
        }
        let Some(unit_id) = writer.into_inner().get(..4).and_then(|bytes| <[u8; 4]>::try_from(bytes).ok()).map(u32::from_le_bytes) else {
            return;
        };
        let queued = self.client_state.follow_mut(client_state().skill_sounds().queue()).unit(unit_id, tile, Instant::now());
        #[cfg(feature = "mcp")]
        if queued > 0
            && let Some(mcp) = self.mcp.as_ref()
        {
            mcp.push_event("skill_sound_queued", serde_json::json!({ "trigger": "Unit", "skill_id": unit_id, "sounds": queued }));
        }
        #[cfg(not(feature = "mcp"))]
        let _ = queued;
    }

    /// A map change leaves no stale sound or effect request.
    pub(crate) fn clear_skill_sounds(&mut self) {
        self.client_state.follow_mut(client_state().skill_sounds().queue()).clear();
    }

    /// The effect launches of the skill packets since the last call: the effect engines (registry, prim engine) take them every frame.
    ///
    /// Ids on an entity that the effect manager registers (CEffectMgr::Launch 0x96ACA0, new-system ids and old-list ids such as Heal
    /// 325) are launched here in the effect registry, once (w3-e1b: nothing else launched them); the rest goes to the old effect host.
    pub(crate) fn take_skill_effect_requests(&mut self) -> Vec<EffectRequest> {
        let requests = self.client_state.follow_mut(client_state().skill_sounds().queue()).take_effect_requests();
        let (registry, rest) = split_registry(requests, super::effect_registry::is_registered);
        for (caster, owner, id) in registry {
            self.effect_registry_launch_from(Some(caster), owner, id, -1);
        }
        rest
    }

    /// Plays the sounds whose step has come (every frame).
    pub(crate) fn update_skill_sounds(&mut self) {
        let queue = self.client_state.follow_mut(client_state().skill_sounds().queue());
        queue.trim_requests(256);
        if queue.is_empty() {
            return;
        }
        for sound in queue.take_due(Instant::now()) {
            if let Some(chance) = sound.chance
                && rand_f32() >= 1.0 / chance.max(1) as f32
            {
                continue;
            }
            let key = self.audio_engine.load(&sound.wav);
            let position = match sound.place {
                Place::Listener => None,
                Place::Entity(entity_id) => {
                    let position = self
                        .client_state
                        .follow(client_state().entities())
                        .iter()
                        .find(|entity| entity.get_entity_id() == entity_id)
                        .map(|entity| entity.get_position());
                    let Some(position) = position else { continue };
                    Some(position)
                }
                Place::Tile(tile) => {
                    let Some(position) = self.map.as_ref().and_then(|map| map.get_world_position(tile)) else {
                        continue;
                    };
                    Some(position)
                }
            };
            match position {
                Some(position) => self.audio_engine.play_spatial_sound_effect(key, position, sound.range),
                None => self.audio_engine.play_sound_effect(key),
            }
            #[cfg(feature = "mcp")]
            if let Some(mcp) = self.mcp.as_ref() {
                mcp.push_event(
                    "skill_sound",
                    serde_json::json!({ "wav": sound.wav, "place": format!("{:?}", sound.place), "range": sound.range }),
                );
            }
        }
    }
}

/// Splits the requests of the skill packets: the ids on an entity that the effect manager registers (new-system ids and old-list ids
/// with a registered class: 0x96ACA0 runs the class first) launch once in the effect registry; the rest goes to the old host.
pub(crate) fn split_registry(requests: Vec<EffectRequest>, registered: impl Fn(u32) -> bool) -> (Vec<(EntityId, EntityId, u32)>, Vec<EffectRequest>) {
    let mut registry = Vec::new();
    let mut rest = Vec::new();
    for request in requests {
        match request.place {
            Place::Entity(owner) if request.new_system || registered(request.effect_id) => registry.push((request.caster, owner, request.effect_id)),
            _ => rest.push(request),
        }
    }
    (registry, rest)
}
