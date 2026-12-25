//! Old CRagEffect host (w3-e3-1-old-effect-host): the old effect ids kro_c1.exe launches for skill packets (0x74BF80 /
//! 0x772740, ids that are not registered in the new system). Facts: work/phase2/exe-facts/old-effects.md.
//!
//! The launches come from the w3-f8 hook `Client::take_skill_effect_requests` (`new_system == false`). Per launch one host runs
//! the table row of `data\korangar\exe\old_effects.ron`: the Init STR (plain / `_min` pair / random `%d`, played by the STR player
//! of w3-e1 at STR_PLAY's window-pixel offset from the projected owner), owner.SetColor 0x75CF20 at its steps, chained launches at their steps and the life 0xE907A0[id].
//! The wavs of these ids are played by w3-f8 (skill_sounds.ron), not here. Prim sites are drawn by particle presets
//! (w3-e3-2, `particle.rs`): one emitter per site from its first gated step; types without a preset and sites without a decoded
//! step gate are reported pending.
//!
//! Ground skills (0x0117, `old_ground_skill`) launch their old id at the target cell with life + 10 (CDummyEffectLauncher 0x779BC0).
//! Skill units (0x09CA / 0x0B..., `old_unit_appeared`) run the exe's unit Process (`units.rs`): appear launches, a keep-alive
//! launch while the unit exists, the periodic counter gate and the area scatter. Tables: `skill_units.ron`.

mod host;
mod particle;
mod state;
mod table;
mod traps;
mod units;

use std::collections::HashMap;

use cgmath::{Point3, Vector2, Vector3};
use ragnarok_packets::{EntityId, TilePosition};
use rand_aes::tls::rand_f32;

pub use self::state::{OldEffectsState, OldEffectsStatePathExt, UnitState};
pub use self::traps::TrapModels;
use self::host::{Action, OldEffectHost};
use self::table::{Engine, Kind, OldEffectDef, PrimDef, table};
use self::units::{UnitAction, UnitEngine, UnitRun};
use super::skill_sounds::{Place, Trigger};
#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, print_debug};

use crate::Client;
use crate::graphics::{Color, EntityInstruction};
use crate::loaders::{GameFileLoader, ImageType};
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{EffectCenter, EmitterLabel, PARTICLES, ParticleEmitter};

/// Loads the old effect table and the particle presets (start-up).
pub fn load(game_file_loader: &GameFileLoader) {
    table::load(game_file_loader);
    particle::load(game_file_loader);
    units::load(game_file_loader);
}

/// Whether every prim site of the row is drawn: each has a decoded step gate (the host never runs `steps: None` sites) and a
/// particle preset. Only then are its Prim / Sprite kinds left out of the pending report.
fn prims_drawn(def: &OldEffectDef) -> bool {
    !def.prims.is_empty() && def.prims.iter().all(|prim| prim.steps.is_some() && particle::preset_for(prim).is_some())
}

/// How many steps the host's official visual lasts. A kept unit effect and a persistent prim site (Safety Wall) last as long as the
/// host; otherwise the visual is over when its STR has played out and its last closed prim step has run (Storm Gust, Meteor Storm
/// and Lord of Vermilion have a nominal life of 9999 steps but their images end with the STR). The enhanced layer ends there too.
fn visible_steps(host: &OldEffectHost) -> i64 {
    let persists = |prim: &PrimDef| prim.prim_type.and_then(|prim_type| particle::table().types.get(&prim_type)).is_some_and(|entry| entry.persist);
    if host.keep_alive || host.prims.iter().any(|prim| persists(prim) || matches!(prim.steps, Some((_, None)))) {
        return host.life;
    }
    let str_steps = host.str_end_seconds.map(|seconds| (seconds / UNIT_TICK_SECONDS).ceil() as i64);
    let prim_steps = host.prims.iter().filter_map(|prim| prim.steps.and_then(|(_, last)| last)).max().map(|last| last + 1);
    match str_steps.into_iter().chain(prim_steps).max() {
        Some(steps) => steps.clamp(1, host.life.max(1)),
        None => host.life,
    }
}

/// Whether a hidden host (w3-e3-8 `replace_official`) draws nothing right now: the flag and the LIVE setting, so switching Enhanced
/// effects off mid-effect brings the prims back (a STR that was never started cannot restart).
fn hides(hidden: bool, enabled: bool) -> bool {
    hidden && enabled
}

/// The prim a host step dispatches, `None` for a chained launch or when the host is hidden.
fn dispatch_prim(host: &OldEffectHost, action: &Action, enabled: bool) -> Option<PrimDef> {
    match action {
        Action::Prim { index, .. } => host.prims.get(*index).filter(|_| !hides(host.hidden, enabled)).cloned(),
        Action::Launch { .. } => None,
    }
}

/// The STR a launch plays: the table's, unless the launch is hidden.
fn str_to_play(def: &OldEffectDef, minimise: bool, hidden_now: bool, roll: impl Fn(u32) -> u32) -> Option<(String, u32)> {
    str_name(def, minimise, roll).filter(|_| !hidden_now)
}

/// The window-pixel offset the shared tail 0x6FF546 passes to STR_PLAY 0x7023E0 ([0xD2EE4C] = -80.0 up from the projected owner).
const STR_PLAY_OFFSET: Vector2<f32> = Vector2::new(0.0, -80.0);
/// Holder tags of the old STRs have the high bit set, registry tags (effect ids) never do.
const TAG_BIT: u32 = 0x8000_0000;
/// Running hosts at most (a modded chain loop A -> B -> A would otherwise grow without end); launches beyond it are dropped and
/// reported once.
const MAX_HOSTS: usize = 512;

/// Hard cap on all hosts (runaway guard; idle hosts count here only).
const HARD_HOSTS: usize = MAX_HOSTS * 8;

/// The host a full cap ends for a new launch, `None` while there is room. Hosts are in launch order.
/// - Active cap (`MAX_HOSTS` non-idle, non-kept hosts): the oldest active plain host. An idle host frees no active slot.
/// - Hard cap (`HARD_HOSTS` hosts of any kind): an idle host first, else the oldest active plain one.
/// - Kept unit effects never count toward the active cap and are never dropped (a unit launches its effect once, so a drop would be
///   permanent); with only kept hosts left at the hard cap nothing is dropped and the new host starts anyway.
fn host_to_drop(hosts: &[OldEffectHost]) -> Option<usize> {
    let active = |host: &OldEffectHost| !host.keep_alive && !host.idle();
    if hosts.iter().filter(|host| active(host)).count() >= MAX_HOSTS {
        return hosts.iter().position(active);
    }
    if hosts.len() >= HARD_HOSTS {
        return hosts.iter().position(|host| host.idle() && !host.keep_alive).or_else(|| hosts.iter().position(|host| !host.keep_alive));
    }
    None
}

/// Where an old effect is launched: on an actor, or at a ground position (CDummyEffectLauncher 0x779BC0).
#[derive(Clone, Copy, Debug)]
enum Target {
    Entity(EntityId),
    Ground(Point3<f32>),
}

/// Launch extras: the life CDummyEffectLauncher passes, the skill unit that owns the effect and whether the unit keeps it alive.
#[derive(Clone, Copy, Debug, Default)]
struct Launch {
    life: Option<i64>,
    unit: Option<EntityId>,
    keep_alive: bool,
    /// The official image is not drawn (w3-e3-8 `replace_official`); sounds, timing and the host life stay.
    hidden: bool,
    /// Hits of the damage packet that launched it (0 = unknown): the bolts of Fire / Cold Bolt are one per hit.
    hits: u32,
}

/// One Process step is 16 ms (assumed as in w3-e2); the skill unit Process runs on the same tick.
const UNIT_TICK_SECONDS: f64 = 0.016;

/// `Ok` when every part of the old id is drawn; otherwise the part that is pending (the drawn / pending report).
#[cfg(any(feature = "mcp", test))]
fn effect_drawn(id: u32) -> Result<(), String> {
    let Some(def) = table().effect(id) else { return Err("unknown".to_owned()) };
    let drawn = prims_drawn(def);
    let mut pending: Vec<String> = def
        .undrawn()
        .into_iter()
        .filter(|kind| !(drawn && matches!(kind, Kind::Prim | Kind::Sprite)))
        .map(|kind| format!("{kind:?}"))
        .collect();
    if def.launches.iter().any(|launch| launch.steps.is_none()) {
        pending.push("ChainGate".to_owned());
    }
    if pending.is_empty() { Ok(()) } else { Err(pending.join("+")) }
}

/// The wire value of a unit id (`as u32` would give the declaration index of the enum, not the 0x7F of Fire Wall).
fn unit_wire_id(unit_id: &ragnarok_packets::UnitId) -> Option<u32> {
    use ragnarok_bytes::{ByteWriter, ToBytes};
    let mut writer = ByteWriter::new();
    unit_id.to_bytes(&mut writer).ok()?;
    writer.into_inner().get(..4).and_then(|bytes| <[u8; 4]>::try_from(bytes).ok()).map(u32::from_le_bytes)
}

/// The STR name Init sprintfs: the `_min` name when /mineffect is on, `%d` replaced by `rand() % random + 1`.
fn str_name(def: &OldEffectDef, minimise: bool, roll: impl Fn(u32) -> u32) -> Option<(String, u32)> {
    let name = def.str.first()?;
    let file = match (&name.min, minimise) {
        (Some(min), true) => min.clone(),
        _ => name.file.clone(),
    };
    let file = match name.random {
        Some(count) if count > 0 => file.replacen("%d", &roll(count).to_string(), 1),
        _ => file,
    };
    Some((file, name.repeat))
}

/// STR_PLAY's (x, y) offset in window pixels from the projected owner (renderer `exe_str_corners`).
fn str_screen_offset(def: &OldEffectDef) -> Vector2<f32> {
    match def.str_offset.first() {
        Some(&(x, y, _)) if x.is_finite() && y.is_finite() => Vector2::new(x, y),
        _ => STR_PLAY_OFFSET,
    }
}

/// Multiplies the actor colours set by old effects into this frame's entity instructions.
pub(crate) fn apply_owner_colors(colors: &HashMap<u32, [u8; 4]>, instructions: &mut [EntityInstruction]) {
    if colors.is_empty() {
        return;
    }
    for instruction in instructions {
        if let Some(argb) = colors.get(&instruction.entity_id.0) {
            instruction.color = tinted(instruction.color, *argb);
        }
    }
}

/// A sprite colour with the actor colour bytes [a, r, g, b] multiplied in (0xFF = unchanged).
fn tinted(color: Color, [alpha, red, green, blue]: [u8; 4]) -> Color {
    let tint = Color::rgba_u8(red, green, blue, alpha);
    Color::rgba(color.red * tint.red, color.green * tint.green, color.blue * tint.blue, color.alpha * tint.alpha)
}

impl Client {
    /// Every frame: takes the old launches of the skill packets and runs the hosts.
    pub(crate) fn update_old_effects(&mut self, delta_time: f32) {
        self.update_old_units(delta_time);
        let requests = self.take_skill_effect_requests();
        let enabled = self.enhanced_enabled();
        // New-system ids are dropped here: the effect registry launches them from the skill packets itself.
        for request in requests.into_iter().filter(|request| !request.new_system) {
            // w3-e3-8: with Enhanced effects on, a bolt skill's projectiles replace the official image (everything else of it stays)
            let hidden = request.trigger == Trigger::Hit && self.enhanced_replaces(request.skill_id, request.effect_id, request.place);
            self.old_effect_launch_hidden(request.effect_id, request.place, hidden, request.hits);
        }

        let state = self.client_state.follow_mut(client_state().old_effects());
        if state.hosts.is_empty() {
            return;
        }
        let mut hosts = std::mem::take(&mut state.hosts);
        let mut colors = std::mem::take(&mut state.colors);
        let alive: Vec<EntityId> = self.client_state.follow(client_state().entities()).iter().map(|entity| entity.get_entity_id()).collect();
        let mut actions = Vec::new();
        let mut ended = Vec::new();
        for host in &mut hosts {
            let owner_gone = host.owner.is_some_and(|owner| !alive.contains(&owner));
            if !owner_gone {
                for action in host.advance(f64::from(delta_time), &mut colors) {
                    let prim = dispatch_prim(host, &action, enabled);
                    actions.push((host.owner, host.ground, (host.life, host.keep_alive, host.hits), host.id, host.tag, action, prim));
                }
            }
            if let (Some(tag), Some(left)) = (host.str_tag, host.str_seconds_left)
                && left <= 0.0
            {
                self.effect_holder.remove_tagged(host.owner.unwrap_or(EntityId(0)), tag);
                host.str_seconds_left = None;
            }
            if owner_gone || host.is_done() {
                // the STR and the persistent emitters of the host carry its tag
                self.effect_holder.remove_tagged(host.owner.unwrap_or(EntityId(0)), host.tag);
                self.enhanced_old_ended(host.owner, host.tag);
                ended.push(host.id);
            }
        }
        hosts.retain(|host| !(host.is_done() || host.owner.is_some_and(|owner| !alive.contains(&owner))));
        let state = self.client_state.follow_mut(client_state().old_effects());
        hosts.append(&mut state.hosts);
        state.hosts = hosts;
        state.colors = colors;

        for (owner, ground, (life, keep, hits), host_id, tag, action, prim) in actions {
            match action {
                Action::Launch { engine, id, step } => {
                    self.old_effect_event(id, owner, "chain", step, None, Some(engine));
                    match (engine, owner) {
                        (Engine::Old, Some(owner)) => self.old_effect_launch(id, Place::Entity(owner)),
                        (Engine::New, Some(owner)) => self.effect_registry_launch(owner, id),
                        _ => {}
                    }
                }
                // Prim dispatch: type -> particle preset -> ONE emitter per site, started at the site's first gated step and
                // emitting over its step range. No preset: reported pending once per effect id.
                Action::Prim { step, .. } => {
                    let Some(prim) = prim else { continue };
                    // the cap dropped this host earlier in the tick: its queued prims do not start
                    if self.client_state.follow(client_state().old_effects()).dropped.contains(&tag) {
                        continue;
                    }
                    // one emitter per run of launch steps: a range starts once, a STEP-gated site (`step % 29 == 0`) at every launch
                    let first_step = prim.starts_at(step);
                    if particle::preset_for(&prim).is_none() {
                        self.old_effect_report(host_id, "pending", vec![Kind::Prim]);
                        if first_step {
                            self.old_prim_event(host_id, owner, "pending", step, &prim, None, 0);
                        }
                    } else if first_step {
                        self.old_effect_prim(host_id, owner, ground, life, keep, hits, tag, &prim, step);
                    }
                }
            }
        }
        self.client_state.follow_mut(client_state().old_effects()).dropped.clear();
        #[cfg(feature = "mcp")]
        for id in ended {
            self.old_effect_event(id, None, "ended", 0, None, None);
        }
        #[cfg(not(feature = "mcp"))]
        let _ = ended;
    }

    /// 0x0B0D: the old-engine hosts of `id` on the actor end now (their STR and emitters leave with the host).
    pub(crate) fn old_effect_remove(&mut self, owner: EntityId, id: u32) {
        let state = self.client_state.follow_mut(client_state().old_effects());
        for host in state.hosts.iter_mut().filter(|host| host.owner == Some(owner) && host.id == id) {
            host.end_now();
        }
    }

    /// 0x74BF80 for an old id on an actor (or a ground tile): Init (STR) and a host for its steps.
    pub(crate) fn old_effect_launch(&mut self, id: u32, place: Place) {
        self.old_effect_launch_hidden(id, place, false, 0);
    }

    /// The warp NPC's own effect (CNpc init of job 45): EF_WARPZONE2 (321) launched once on the actor, kept alive while it exists
    /// (the host ends with its owner).
    pub(crate) fn old_effect_launch_warp(&mut self, entity_id: EntityId) {
        const EF_WARPZONE2: u32 = 321;
        // `enablenpc` sends the appear packet twice (rAthena npc.cpp clif_spawn x2): one host per warp, the earlier one ends
        self.old_effect_remove(entity_id, EF_WARPZONE2);
        self.old_effect_launch_core(EF_WARPZONE2, Target::Entity(entity_id), Launch { keep_alive: true, ..Launch::default() });
    }

    /// `old_effect_launch`; `hidden` runs the host without drawing its STR and prims (the enhanced layer replaces the image).
    fn old_effect_launch_hidden(&mut self, id: u32, place: Place, hidden: bool, hits: u32) {
        let target = match place {
            Place::Entity(entity_id) => Target::Entity(entity_id),
            Place::Tile(tile) => match self.map.as_ref().and_then(|map| map.get_world_position(tile)) {
                Some(position) => Target::Ground(position),
                None => return,
            },
            Place::Listener => return,
        };
        self.old_effect_launch_core(id, target, Launch { hidden, hits, ..Launch::default() });
    }

    /// The launch of `old_effect_launch` with a life of its own (ground launcher), the skill unit that owns it and the keep-alive.
    fn old_effect_launch_core(&mut self, id: u32, target: Target, launch: Launch) {
        let Some(def) = table().effect(id) else {
            self.old_effect_report(id, "unknown", Vec::new());
            return;
        };
        let (owner, center) = match target {
            Target::Entity(entity_id) => {
                let found = self
                    .client_state
                    .follow(client_state().entities())
                    .iter()
                    .any(|entity| entity.get_entity_id() == entity_id);
                if !found {
                    self.old_effect_event(id, Some(entity_id), "no_owner", 0, None, None);
                    return;
                }
                (Some(entity_id), EffectCenter::Entity(entity_id, Point3::new(0.0, 0.0, 0.0)))
            }
            Target::Ground(position) => (None, EffectCenter::Position(position)),
        };
        // hosts with nothing left to run (an STR played out, no site ahead) do not count; a hard cap bounds them anyway. A full cap
        // never hides the new effect: the oldest host ends (STR and emitters removed as a finished host's are) and the new one starts.
        let running = &self.client_state.follow(client_state().old_effects()).hosts;
        if let Some(oldest) = host_to_drop(running) {
            let state = self.client_state.follow_mut(client_state().old_effects());
            let host = state.hosts.remove(oldest);
            state.dropped.push(host.tag);
            self.effect_holder.remove_tagged(host.owner.unwrap_or(EntityId(0)), host.tag);
            self.enhanced_old_ended(host.owner, host.tag);
            self.old_effect_event(host.id, None, "ended", 0, None, None);
            self.old_effect_report(id, "host_cap_dropped_oldest", Vec::new());
        } else if running.len() >= HARD_HOSTS {
            // only kept unit effects are left: nothing may be dropped, the new effect starts anyway
            static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                self.old_effect_report(id, "hard_cap_kept_only", Vec::new());
                #[cfg(feature = "debug")]
                print_debug!("[{}] old effect hosts at the hard cap ({}) are all kept unit effects; starting effect {} anyway", "warning".yellow(), HARD_HOSTS, id);
            }
        }

        let mut host = OldEffectHost::new(def, owner);
        if let Some(life) = launch.life {
            host = host.with_life(life);
        }
        host.unit = launch.unit;
        host.hidden = launch.hidden;
        host.hits = launch.hits;
        if launch.keep_alive {
            // the keep-alive stub 0x89D9B9 raises the life right after the launch (0x89DA06 add eax, 0x15)
            host.keep_alive = true;
            host.life = host.life.saturating_add(OldEffectHost::KEEP_ALIVE_LIFE);
        }
        if let EffectCenter::Position(position) = &center {
            host.ground = Some(*position);
        }
        host.resolve();
        let state = self.client_state.follow_mut(client_state().old_effects());
        let tag = TAG_BIT | (state.next_tag & !TAG_BIT);
        state.next_tag = state.next_tag.wrapping_add(1);
        host.tag = tag;

        let minimise = self.client_state.follow(client_state().game_settings()).command(super::effect_registry::min_command());
        let hidden_now = hides(launch.hidden, self.enhanced_enabled());
        if let Some((file, repeat)) = str_to_play(def, minimise, hidden_now, |count| (1 + (rand_f32() * count as f32) as u32).min(count)) {
            match self.play_str(vec![file.clone()], center, str_screen_offset(def), repeat > 0, owner.unwrap_or(EntityId(0)), tag) {
                Some((path, seconds)) => {
                    host.str_tag = Some(tag);
                    host.str_end_seconds = Some(f64::from(seconds) * (f64::from(repeat) + 1.0));
                    if repeat > 0 {
                        host.str_seconds_left = Some(f64::from(seconds) * (f64::from(repeat) + 1.0));
                    }
                    self.old_effect_event(id, owner, "drawn", 0, Some(&path), None);
                }
                None => self.old_effect_event(id, owner, "missing", 0, Some(&file), None),
            }
        }
        let drawn = prims_drawn(def);
        let undrawn: Vec<Kind> = def
            .undrawn()
            .into_iter()
            .filter(|kind| !(drawn && matches!(kind, Kind::Prim | Kind::Sprite)))
            .collect();
        let ungated: Vec<u32> = host.ungated_launches().filter_map(|launch| launch.id).collect();
        if !undrawn.is_empty() || !ungated.is_empty() {
            self.old_effect_report(id, "pending", undrawn);
        } else if def.kind.iter().all(|kind| matches!(kind, Kind::Nothing | Kind::WavOnly)) {
            self.old_effect_report(id, "nothing", def.kind.clone());
        }
        // w3-e3-7: the enhanced particle layer starts with the host (same owner / cell) and ends with it.
        if !host.hidden {
            self.enhanced_old_started(id, owner, host.ground, visible_steps(&host), host.tag);
        }
        self.client_state.follow_mut(client_state().old_effects()).hosts.push(host);
    }

    /// ZC_NOTIFY_GROUNDSKILL 0x0117 -> actor message 0x26 -> 0x765B90: the old effect of the skill at the target cell with
    /// life = 0xE907A0[id] + 10 (CDummyEffectLauncher 0x779BC0), or on the caster for the plain old launches of the switch.
    pub(crate) fn old_ground_skill(&mut self, skill_id: u32, caster: EntityId, tile: TilePosition, skill_level: u16) {
        let Some(def) = units::table().ground(skill_id) else { return };
        let position = self.map.as_ref().and_then(|map| map.get_world_position(tile));
        for launch in def.launches.clone() {
            match (launch.engine, position) {
                (UnitEngine::OldGround, Some(position)) => {
                    let life = launch.life();
                    self.old_ground_event(skill_id, launch.id, "launched", Some(tile), life);
                    self.old_effect_launch_core(launch.id, Target::Ground(position), Launch { life, ..Launch::default() });
                }
                (UnitEngine::OldGround, None) => self.old_ground_event(skill_id, launch.id, "no_cell", Some(tile), None),
                (UnitEngine::Old, _) => {
                    self.old_ground_event(skill_id, launch.id, "launched_on_caster", None, None);
                    self.old_effect_launch_core(launch.id, Target::Entity(caster), Launch::default());
                }
                // 0x96ACA0 with owner 0 at the cell ground position (0x76EC30 + altitude 0x9F2780), -1 or the packet level
                (UnitEngine::New, Some(position)) => {
                    let minimise = self.client_state.follow(client_state().game_settings()).command(super::effect_registry::min_command());
                    let id = launch.min_id.filter(|_| minimise).unwrap_or(launch.id);
                    let item = if launch.level_arg { i32::from(skill_level) } else { -1 };
                    self.old_ground_event(skill_id, id, "launched_new", Some(tile), None);
                    // the client frame has y down: `+ lift` there is lower here
                    let cell = position - Vector3::new(0.0, launch.lift.unwrap_or(0.0), 0.0);
                    self.old_launch_new(caster, id, EntityId(0), cell, item);
                }
                (UnitEngine::New, None) => self.old_ground_event(skill_id, launch.id, "no_cell", Some(tile), None),
            }
        }
    }

    /// CSkill message 0x2D (0x8A18F0): the unit appears. Its appear launches run now, its Process launches every tick from here on.
    pub(crate) fn old_unit_appeared(&mut self, entity_id: EntityId, unit_id: &ragnarok_packets::UnitId, tile: TilePosition, range: u8, skill_level: u8) {
        self.old_unit_end(entity_id);
        let Some(wire) = unit_wire_id(unit_id) else { return };
        // the server unit's appear and its range (the cells it damages: the stand-in tests compare zones with it)
        #[cfg(feature = "mcp")]
        self.old_unit_event(entity_id, wire, 0, &format!("appeared_range_{range}"));
        let Some(def) = units::table().unit(wire).cloned() else { return };
        let Some(position) = self.map.as_ref().and_then(|map| map.get_world_position(tile)) else { return };
        self.trap_unit_appeared(entity_id, &def, position);
        let unit = Some(entity_id);
        for launch in def.launches.iter().filter(|launch| launch.on == units::On::Appear && launch.applies(skill_level)) {
            match launch.engine {
                // 0x96ACA0 with the unit as owner, the unit cell ([ebx+0x10]) or (0,0,0) as the vector: either way the effect stands at
                // the unit, since 0x980290 -> 0x992570 moves every effect onto its found owner (0x9818D0 -> 0x65C6A0) each frame. The
                // third argument is the packet skill level or -1 (per row). An owner-bound effect ends with the unit, the others play out.
                UnitEngine::New => {
                    let item = if launch.level_arg { i32::from(skill_level) } else { -1 };
                    let owner = if launch.owner_bound { entity_id } else { EntityId(0) };
                    match &launch.grid {
                        None => {
                            self.old_unit_event(entity_id, wire, launch.id, if launch.zero_vector { "appear_new_zero_vector" } else { "appear_new" });
                            self.old_launch_new(entity_id, launch.id, owner, position, item);
                        }
                        // CNyanggrassEffect 0x94C560: n x n looped STR sub-effects around the cell
                        Some(grid) => match grid.offsets(skill_level) {
                            Some(offsets) => {
                                let count = offsets.len();
                                let drawn = offsets
                                    .into_iter()
                                    .filter(|&(x, z)| {
                                        let center = EffectCenter::Position(position + Vector3::new(x, 0.0, z));
                                        self.play_str(vec![grid.str.clone()], center, Vector2::new(0.0, 0.0), true, owner, launch.id).is_some()
                                    })
                                    .count();
                                let status = if drawn == count { format!("appear_grid_{count}") } else { "grid_no_str".to_owned() };
                                self.old_unit_event(entity_id, wire, launch.id, &status);
                            }
                            None => self.old_unit_event(entity_id, wire, launch.id, "pending_grid_level"),
                        },
                    }
                }
                _ => {
                    self.old_unit_event(entity_id, wire, launch.id, "appear");
                    self.old_effect_launch_core(launch.id, Target::Ground(position), Launch { unit, ..Launch::default() });
                }
            }
        }
        if def.launches.iter().any(|launch| launch.on == units::On::Process) {
            let state = self.client_state.follow_mut(client_state().old_effects());
            state.units.insert(entity_id.0, UnitState { run: UnitRun::new(wire, i64::from(range)), position });
        }
    }

    /// The unit disappears: the effects it launched end (unit finish 0x89BA20 sends message 0x18 to the kept effect).
    pub(crate) fn old_unit_removed(&mut self, entity_id: EntityId) {
        self.old_unit_end(entity_id);
        self.old_unit_event(entity_id, 0, 0, "removed");
    }

    fn old_unit_end(&mut self, entity_id: EntityId) {
        if self.trap_models.registry.remove(entity_id) {
            self.old_trap_event(entity_id, 0, "removed", None, None);
        }
        let state = self.client_state.follow_mut(client_state().old_effects());
        state.units.remove(&entity_id.0);
        // a registry launch still waiting for its start delay dies with the unit
        self.client_state.follow_mut(client_state().effect_registry()).pending.retain(|pending| !(pending.ground.is_some() && pending.entity_id == entity_id));
        let state = self.client_state.follow_mut(client_state().old_effects());
        for host in state.hosts.iter_mut().filter(|host| host.unit == Some(entity_id)) {
            host.end_now();
        }
    }

    /// Message 0x2D, trap cases: the model 0x8A39A0 loads at the unit cell (0x89B890) and the trigger effect [+0x404].
    fn trap_unit_appeared(&mut self, entity_id: EntityId, def: &units::UnitDef, position: Point3<f32>) {
        let model = def.model.as_deref().and_then(|path| self.trap_models.load(path));
        if let Some(path) = def.model.as_deref() {
            self.old_trap_event(entity_id, def.id, if model.is_some() { "model" } else { "model_missing" }, Some(path), def.trigger_effect);
        }
        self.trap_models.registry.appear(entity_id, def, position, model);
    }

    /// Message 0x2F (the unit job changes: `clif_changetraplook`, base look 0x01D7): a fired trap (look 0x8C) launches its
    /// stored effect [+0x404] at 0x8A1CDD. The exe asks the new system first (0x96ACA0); the stored ids are old-engine ids.
    pub(crate) fn old_unit_look(&mut self, entity_id: EntityId, job: u32) {
        let Some((effect, position)) = self.trap_models.registry.look_changed(entity_id, job) else { return };
        let unit_id = self.trap_models.registry.get(entity_id).map_or(0, |unit| unit.unit_id);
        // 0x8A1CC2: 0x96ACA0(owner 0, [+0x404], unit position [ebx+0x10], 0, -1) first; only when it returns 0 the old launch.
        if super::effect_registry::is_registered(effect) {
            self.old_trap_event(entity_id, unit_id, "trigger_new", None, Some(effect));
            self.old_launch_new(entity_id, effect, EntityId(0), position, -1);
            return;
        }
        if table().effect(effect).is_none() {
            self.old_trap_event(entity_id, unit_id, "trigger_pending_unknown_id", None, Some(effect));
            return;
        }
        self.old_trap_event(entity_id, unit_id, "trigger", None, Some(effect));
        self.old_effect_launch_core(effect, Target::Ground(position), traps::trigger_launch());
    }

    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    fn old_trap_event(&self, entity: EntityId, unit_id: u32, status: &str, model: Option<&str>, effect_id: Option<u32>) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "old_trap",
                serde_json::json!({ "entity": entity.0, "unit_id": unit_id, "status": status, "model": model, "effect_id": effect_id }),
            );
        }
    }

    /// The Process of every skill unit (OnProcess 0x89D980): the periodic gate, the keep-alive launch and the area scatter.
    fn update_old_units(&mut self, delta_time: f32) {
        let state = self.client_state.follow_mut(client_state().old_effects());
        if state.units.is_empty() {
            return;
        }
        let mut units = std::mem::take(&mut state.units);
        let mut work = Vec::new();
        for (entity, unit) in &mut units {
            let Some(def) = units::table().unit(unit.run.unit_id) else { continue };
            for _ in 0..unit.run.due_ticks(f64::from(delta_time), UNIT_TICK_SECONDS) {
                let roll = |count: u32| ((rand_f32() * count as f32) as u32).min(count.saturating_sub(1));
                for action in unit.run.process(def, |id| table().effect(id).map(|effect| effect.life), roll) {
                    work.push((EntityId(*entity), unit.run.unit_id, unit.position, action));
                }
            }
        }
        let state = self.client_state.follow_mut(client_state().old_effects());
        state.units = units;
        for (entity, wire, position, action) in work {
            let unit = Some(entity);
            match action {
                UnitAction::Launch { id, keep_alive } => {
                    self.old_unit_event(entity, wire, id, if keep_alive { "kept" } else { "periodic" });
                    self.old_effect_launch_core(id, Target::Ground(position), Launch { unit, keep_alive, ..Launch::default() });
                }
                UnitAction::Scatter { id, offsets } => {
                    self.old_unit_event(entity, wire, id, "scatter");
                    // each cell launches with the effect's own life (0x89BC69 `add eax, 0x14` undoes the gate's `sub 0x14`)
                    let life = table().effect(id).map(|effect| effect.life);
                    for (x, z) in offsets {
                        let cell = position + Vector3::new(x, 0.0, z);
                        self.old_effect_launch_core(id, Target::Ground(cell), Launch { life, unit, ..Launch::default() });
                    }
                }
                // 0x96ACA0 at the unit (the vector is the unit position or (0,0,0), which re-placement puts on the unit as well)
                UnitAction::LaunchNew { id, owner_bound, item } => {
                    self.old_unit_event(entity, wire, id, "process_new");
                    self.old_launch_new(entity, id, if owner_bound { entity } else { EntityId(0) }, position, item);
                    // the launch's wav at (0, 0, 0): a listener sound (Severe Rainstorm 0x89E4CB)
                    let wav = units::table().unit(wire).and_then(|def| def.launches.iter().find(|launch| launch.on == units::On::Process && launch.id == id));
                    if let Some(wav) = wav.and_then(|launch| launch.wav.as_deref()) {
                        let key = self.audio_engine.load(wav);
                        self.audio_engine.play_sound_effect(key);
                        self.old_unit_event(entity, wire, id, "process_wav");
                    }
                }
                UnitAction::Pending { id, reason } => self.old_unit_event(entity, wire, id, &format!("pending_{reason}")),
            }
        }
    }

    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    fn old_ground_event(&self, skill_id: u32, effect_id: u32, status: &str, tile: Option<TilePosition>, life: Option<i64>) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "old_ground",
                serde_json::json!({
                    "skill_id": skill_id, "effect_id": effect_id, "status": status, "life": life,
                    "tile": tile.map(|tile| serde_json::json!({ "x": tile.x, "y": tile.y })),
                }),
            );
        }
    }

    /// 0x96ACA0 from a unit, ground skill or trap: the registry launch at `position` with `owner` (0 = plays out), reported with
    /// the place (`old_new_launch`, `entity` = the unit or caster that asked).
    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    fn old_launch_new(&mut self, entity: EntityId, effect_id: u32, owner: EntityId, position: Point3<f32>, item: i32) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "old_new_launch",
                serde_json::json!({
                    "entity": entity.0, "effect_id": effect_id, "owner": owner.0, "item": item,
                    "x": position.x, "y": position.y, "z": position.z,
                }),
            );
        }
        self.effect_registry_launch_unit(owner, effect_id, position, item, entity);
    }

    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    fn old_unit_event(&self, entity: EntityId, unit_id: u32, effect_id: u32, status: &str) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "old_unit",
                serde_json::json!({ "entity": entity.0, "unit_id": unit_id, "effect_id": effect_id, "status": status }),
            );
        }
    }

    /// An actor comes into sight (again): actor init resets its colour to opaque white.
    pub(crate) fn old_effects_entity_appeared(&mut self, entity_id: EntityId) {
        self.client_state.follow_mut(client_state().old_effects()).colors.remove(&entity_id.0);
    }

    /// A map change (or log-out) ends every old effect and every actor is built anew (untouched colour).
    pub(crate) fn clear_old_effects(&mut self) {
        let state = self.client_state.follow_mut(client_state().old_effects());
        state.hosts.clear();
        state.colors.clear();
        state.units.clear();
        self.trap_models.registry.clear();
        self.enhanced_clear_projectiles();
    }

    /// Starts the emitter of one prim site (its preset with the site's fields) on the host's owner or ground tile.
    #[allow(clippy::too_many_arguments)]
    fn old_effect_prim(&mut self, id: u32, owner: Option<EntityId>, ground: Option<Point3<f32>>, life: i64, keep: bool, hits: u32, tag: u32, prim: &PrimDef, step: i64) {
        let table = particle::table();
        let Some(spec) = table.spec_at(prim, life, keep, step, hits) else { return };
        let base = match owner {
            Some(owner) => self
                .client_state
                .follow(client_state().entities())
                .iter()
                .find(|entity| entity.get_entity_id() == owner)
                .map(|entity| entity.get_position()),
            None => ground,
        };
        let Some(base) = base else { return };

        let mut textures: Vec<_> = spec
            .textures
            .iter()
            .filter_map(|name| self.texture_loader.get_or_load(name, ImageType::Color).ok())
            .collect();
        let sprite_frames = textures.is_empty() && !spec.sprites.is_empty();
        if sprite_frames {
            textures = spec
                .sprites
                .iter()
                .filter_map(|name| self.sprite_loader.get_or_load(name).ok())
                .flat_map(|sprite| sprite.textures.clone())
                .collect();
        }
        if textures.is_empty() {
            self.old_prim_event(id, owner, "missing", step, prim, Some(spec.preset), 0);
            return;
        }
        let count = textures.len();
        let label = EmitterLabel {
            effect_id: id,
            prim_type: prim.prim_type.unwrap_or_default(),
            preset: format!("{:?}", spec.preset),
            site_step: step,
            sprites: spec.sprites.clone(),
            texture_files: spec.textures.clone(),
        };
        let emitter = ParticleEmitter::new(spec.params, textures, owner, base, spec.emit_steps, table.per_emitter_cap, &PARTICLES, label);
        let emitter = if sprite_frames { emitter.with_sprite_frames() } else { emitter };
        if spec.persist {
            // lives as long as its host (a unit's kept effect): removed with the host's tag
            self.effect_holder.add_tagged(Box::new(emitter), owner.unwrap_or(EntityId(0)), tag);
        } else {
            self.effect_holder.add_effect(Box::new(emitter));
        }
        self.old_prim_event(id, owner, "drawn", step, prim, Some(spec.preset), count);
    }

    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    #[allow(clippy::too_many_arguments)]
    fn old_prim_event(
        &self,
        id: u32,
        owner: Option<EntityId>,
        status: &str,
        step: i64,
        prim: &PrimDef,
        preset: Option<particle::ParticlePreset>,
        textures: usize,
    ) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "old_prim",
                serde_json::json!({
                    "id": id, "entity": owner.map(|owner| owner.0), "status": status, "step": step,
                    "prim_type": prim.prim_type, "preset": preset.map(|preset| format!("{preset:?}")), "textures": textures,
                    "files": prim.files,
                }),
            );
        }
    }

    /// One report per id for what is not drawn.
    fn old_effect_report(&mut self, id: u32, status: &str, kinds: Vec<Kind>) {
        if !self.client_state.follow_mut(client_state().old_effects()).reported.insert(id) {
            return;
        }
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            let kinds: Vec<String> = kinds.iter().map(|kind| format!("{kind:?}")).collect();
            mcp.push_event("old_effect", serde_json::json!({ "id": id, "status": status, "kinds": kinds }));
        }
        #[cfg(not(feature = "mcp"))]
        let _ = (status, kinds);
    }

    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    fn old_effect_event(&self, id: u32, owner: Option<EntityId>, status: &str, step: i64, path: Option<&str>, engine: Option<Engine>) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "old_effect",
                serde_json::json!({
                    "id": id, "entity": owner.map(|owner| owner.0), "status": status, "step": step, "path": path,
                    "engine": engine.map(|engine| format!("{engine:?}")),
                }),
            );
        }
    }

    /// The drawn / pending report of the ground skills and skill units (static, from the tables and the presets).
    #[cfg(feature = "mcp")]
    pub(crate) fn old_effect_coverage(&self) -> serde_json::Value {
        let rows = units::coverage(effect_drawn);
        let drawn = rows.iter().filter(|row| row.drawn).count();
        serde_json::json!({
            "drawn": drawn, "pending": rows.len() - drawn,
            "rows": rows.iter().map(|row| serde_json::json!({
                "kind": if row.ground { "ground" } else { "unit" }, "key": row.key, "name": row.name, "drawn": row.drawn, "pending": row.pending,
            })).collect::<Vec<_>>(),
        })
    }

    /// The running old effects (`kg_effect` op info / MCP).
    #[cfg(feature = "mcp")]
    pub(crate) fn old_effect_hosts(&self) -> serde_json::Value {
        let state = self.client_state.follow(client_state().old_effects());
        let window = self.graphics_engine.get_window_size();
        let window = Vector2::new(window.x as f32, window.y as f32);
        // Where the STR of a host is placed this frame (window pixels): the projected owner, the STR_PLAY offset and the size
        // of one STR pixel (renderer `exe_str_corners`).
        let placement = |host: &host::OldEffectHost| {
            let position = match host.owner {
                Some(owner) => self.client_state.follow(client_state().entities()).iter().find(|entity| entity.get_entity_id() == owner)?.get_position(),
                None => host.ground?,
            };
            let offset = table().effect(host.id).map_or(STR_PLAY_OFFSET, str_screen_offset);
            let origin = Vector2::new(320.0, 240.0);
            let at = |layer: Vector2<f32>, offset: Vector2<f32>| {
                crate::renderer::exe_str_corners(&self.player_camera, position, window, [Vector2::new(0.0, 0.0); 4], cgmath::Matrix2::from_angle(cgmath::Rad(0.0)), layer, offset)[0]
            };
            let anchor = at(origin, Vector2::new(0.0, 0.0));
            let scale = at(origin + Vector2::new(1.0, 0.0), Vector2::new(0.0, 0.0)).x - anchor.x;
            Some(serde_json::json!({ "anchor": [anchor.x, anchor.y], "offset": [offset.x, offset.y], "scale": scale, "window": [window.x, window.y] }))
        };
        serde_json::json!({
            "hosts": state.hosts.iter().map(|host| serde_json::json!({
                "id": host.id, "entity": host.owner.map(|owner| owner.0), "step": host.step, "life": host.life, "visible_steps": visible_steps(host),
                "str": host.str_tag.is_some(), "placement": placement(host),
                "unit": host.unit.map(|unit| unit.0), "ground": host.ground.map(|at| [at.x, at.y, at.z]), "keep_alive": host.keep_alive,
            })).collect::<Vec<_>>(),
            "colors": state.colors.iter().map(|(entity, color)| serde_json::json!({ "entity": entity, "argb": color })).collect::<Vec<_>>(),
            "units": state.units.iter().map(|(entity, unit)| serde_json::json!({ "entity": entity, "unit_id": unit.run.unit_id, "counter": unit.run.counter })).collect::<Vec<_>>(),
            "traps": self.trap_models.registry.iter().map(|(entity, unit)| serde_json::json!({
                "entity": entity.0, "unit_id": unit.unit_id, "model": unit.model_path, "loaded": unit.model.is_some(),
                "trigger_effect": unit.trigger_effect, "job": unit.job, "position": [unit.position.x, unit.position.y, unit.position.z],
                "frames_drawn": unit.frames_drawn.load(std::sync::atomic::Ordering::Relaxed),
            })).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::old_effects::host::UNTOUCHED;
    use crate::features::old_effects::table::parse_or_original;

    #[test]
    fn a_hidden_host_draws_nothing_but_keeps_its_life_and_sounds() {
        use crate::features::skill_sounds::{Actors, SkillSoundQueue};
        use std::time::{Duration, Instant};
        let table = parse_or_original(None);
        // Fire Bolt 31 (prim Beam site): hidden + setting on dispatches no prim; the setting off brings every prim back
        let def = table.effect(31).unwrap();
        let run = |hidden: bool, enabled: bool| {
            let mut host = OldEffectHost::new(def, Some(EntityId(1)));
            host.hidden = hidden;
            let life = host.life;
            let mut prims = 0;
            for _ in 0..def.life + 2 {
                for action in host.advance(0.016, &mut HashMap::new()) {
                    prims += usize::from(dispatch_prim(&host, &action, enabled).is_some());
                }
            }
            (life, host.is_done(), prims)
        };
        let (visible_life, visible_done, visible_prims) = run(false, true);
        assert!(visible_prims > 0, "the classic host dispatches its prims");
        assert_eq!(run(true, true), (visible_life, visible_done, 0), "hidden: same life, same end, no prim");
        assert_eq!(run(true, false).2, visible_prims, "the live setting off: the prims are back");
        // the STR of Lightning Bolt 29 is not played by a hidden launch, and is by a visible one
        let lightning = table.effect(29).unwrap();
        assert!(str_to_play(lightning, false, true, |_| 1).is_none());
        assert!(str_to_play(lightning, false, hides(true, false), |_| 1).is_some());
        assert!(str_to_play(lightning, false, hides(false, true), |_| 1).is_some());
        // the Hit sounds and the launch request of the skill are queued whatever the setting (the hide only touches the image)
        let mut queue = SkillSoundQueue::default();
        let now = Instant::now();
        let (_, requests) = queue.trigger(Trigger::Hit, 19, Actors { caster: EntityId(1), target: EntityId(2), tile: None }, now);
        assert!(requests.iter().any(|request| request.effect_id == 31 && !request.new_system), "the old launch is requested");
        // a Hit with sounds (skill 271) queues them the same way: nothing in the queue depends on the hidden image
        let (sounds, _) = queue.trigger(Trigger::Hit, 271, Actors { caster: EntityId(1), target: EntityId(2), tile: None }, now);
        assert!(sounds > 0, "Hit sound");
        assert_eq!(queue.take_due(now + Duration::from_secs(5)).len(), sounds, "the sounds come due");
    }

    #[test]
    fn str_names_follow_init() {
        let table = parse_or_original(None);
        let kyrie = table.effect(112).unwrap();
        assert_eq!(str_name(kyrie, false, |_| 1), Some(("Kyrie.str".to_owned(), 0)));
        assert_eq!(str_name(kyrie, true, |_| 1), Some(("kyrie_min.str".to_owned(), 0)));
        let provoke = table.effect(67).unwrap();
        assert_eq!(str_name(provoke, true, |_| 1), Some(("Provoke.str".to_owned(), 0)));
        let random = table.effects.iter().find(|effect| effect.str.first().is_some_and(|name| name.random.is_some())).unwrap();
        let (name, _) = str_name(random, false, |count| count).unwrap();
        assert!(!name.contains("%d") && name.contains(&random.str[0].random.unwrap().to_string()));
        assert_eq!(str_screen_offset(kyrie), Vector2::new(0.0, -80.0));
        let mut odd = kyrie.clone();
        odd.str_offset = vec![(f32::NAN, 5.0, 0.0)];
        assert_eq!(str_screen_offset(&odd), STR_PLAY_OFFSET);
    }

    #[test]
    fn ground_skills_launch_their_old_id_with_life_plus_ten() {
        let ground = units::table();
        let effects = table();
        // Thunderstorm, Benedictio, Sanctuary, Magnus, Meteor Storm, LoV, Ice Wall, Storm Gust, Heaven's Drive, Quagmire, Hammerfall,
        // Venom Dust: CDummyEffectLauncher(cell, id, 0xE907A0[id] + 10) (old-effects.md section 5).
        for (skill, id) in [(21, 30), (69, 91), (70, 83), (79, 113), (83, 92), (85, 90), (87, 74), (89, 89), (91, 142), (92, 95), (110, 102), (140, 124)] {
            let launch = &ground.ground(skill).unwrap().launches[0];
            assert_eq!((launch.engine, launch.id), (UnitEngine::OldGround, id), "skill {skill}");
            assert_eq!(launch.life(), Some(effects.effect(id).unwrap().life + 10), "skill {skill}");
        }
        // Sanctuary: Str 83 with life 999 -> 1009 steps; Storm Gust 9999 -> 10009.
        assert_eq!(ground.ground(70).unwrap().launches[0].life(), Some(1009));
        assert_eq!(ground.ground(89).unwrap().launches[0].life(), Some(10009));
    }

    #[test]
    fn target_skills_report_drawn_or_pending() {
        let rows = units::coverage(effect_drawn);
        let find = |ground: bool, key: u32| rows.iter().find(|row| row.ground == ground && row.key == key).unwrap();
        // Drawn: the STR / the mapped prim sites run at their gated steps.
        for (ground, key) in [(true, 21), (true, 69), (true, 70), (true, 79), (false, 0x7E), (false, 0x7F), (false, 0x82), (false, 0x83), (false, 0x84), (false, 0x8E)] {
            let row = find(ground, key);
            assert!(row.drawn, "{row:?}");
        }
        let drawn = rows.iter().filter(|row| row.drawn).count();
        println!("COVERAGE ground+unit rows {} drawn {} pending {}", rows.len(), drawn, rows.len() - drawn);
        for row in rows.iter().filter(|row| !row.drawn && !row.pending.iter().any(|why| why == "no_visual")) {
            println!("PENDING {} {} {} {:?}", if row.ground { "ground" } else { "unit" }, row.key, row.name, row.pending);
        }
        // Storm Gust 89: its type 9 site is gated (w3-e3-5: 0x707F4D step % 29 == 0, 0x707F57 steps 31..150): drawn.
        let storm = find(true, 89);
        assert!(storm.drawn, "{storm:?}");
        // The periodic gates behind the shared launch tails 0x89EC9B / 0x89E615 (w3-e3-5): Fire Expansion 0xE8 / 0xE9, Magma Eruption 0x101,
        // King's Grace 0x102 (`mov eax, [0xE907A0 + 4 * id]; dec eax; cmp [esi+0x3F4], eax; jb` at each case) are no longer pending.
        for key in [0xE8, 0xE9, 0x101, 0x102] {
            assert!(!find(false, key).pending.iter().any(|why| why.contains("periodic_gate")), "{:?}", find(false, key));
        }
        assert!(drawn > 0);
    }

    #[test]
    fn trap_rows_report_their_model_and_trigger_effect() {
        let rows = units::coverage(effect_drawn);
        let find = |key: u32| rows.iter().find(|row| !row.ground && row.key == key).unwrap();
        // Model + (old STR) trigger effect: drawn. Model only: drawn (no longer "no_visual").
        for key in [0x8F, 0x90, 0x91, 0x93, 0x95, 0x97, 0x98, 0x99] {
            assert!(find(key).drawn, "{:?}", find(key));
        }
        // The Wugushi traps' model is drawn, their appear launch goes to the effect registry (what it draws depends on the id class).
        assert_eq!(find(0x5174).pending, vec!["new_registry:1874".to_owned()]);
        for row in rows.iter().filter(|row| !row.ground && units::table().unit(row.key).is_some_and(|unit| unit.model.is_some())) {
            println!("TRAP {:#x} {} drawn {} {:?}", row.key, row.name, row.drawn, row.pending);
        }
    }

    #[test]
    fn a_full_cap_drops_the_oldest_active_host_and_keeps_the_new_one() {
        let table = parse_or_original(None);
        let def = table.effect(11).unwrap();
        let host = |tag: u32, keep: bool, idle: bool| {
            let mut host = OldEffectHost::new(def, None);
            host.tag = tag;
            host.keep_alive = keep;
            if idle {
                host.step = 10_000;
                assert!(host.idle());
            }
            host
        };
        let mut hosts: Vec<OldEffectHost> = (0..MAX_HOSTS as u32).map(|tag| host(tag, false, false)).collect();
        assert_eq!(host_to_drop(&hosts[1..]), None, "one below the cap has room");
        // active cap: the first (oldest) one goes
        assert_eq!(host_to_drop(&hosts), Some(0));
        // an idle host in front frees no active slot: the oldest ACTIVE one goes
        hosts.insert(0, host(1000, false, true));
        assert_eq!(host_to_drop(&hosts), Some(1));
        // kept hosts do not count toward the cap and are never dropped by it
        hosts[1].keep_alive = true;
        assert_eq!(host_to_drop(&hosts), None, "511 active + 1 kept + 1 idle: room");
        hosts.push(host(1001, false, false));
        assert_eq!(host_to_drop(&hosts), Some(2), "512 active again: the oldest non-kept active one");
        // launching after the drop leaves the new host last and the dropped one gone
        let dropped = hosts.remove(host_to_drop(&hosts).unwrap());
        assert_eq!(dropped.tag, 1);
        hosts.push(host(9999, false, false));
        assert!(hosts.iter().all(|host| host.tag != 1) && hosts.last().unwrap().tag == 9999);
        // hard cap: idle hosts go first, then the oldest active plain one
        let mut many: Vec<OldEffectHost> = (0..HARD_HOSTS as u32).map(|tag| host(tag, false, true)).collect();
        assert_eq!(host_to_drop(&many), Some(0));
        many[0] = host(0, false, false);
        assert_eq!(host_to_drop(&many), Some(1), "an idle host is dropped before an active one");
        // hard cap with only kept hosts: nothing is dropped
        let kept: Vec<OldEffectHost> = (0..HARD_HOSTS as u32).map(|tag| host(tag, true, false)).collect();
        assert_eq!(host_to_drop(&kept), None);
    }

    #[test]
    fn ungated_prim_sites_keep_the_row_pending() {
        let table = parse_or_original(None);
        // Endure: every site gated and mapped (type 0) -> drawn.
        assert!(prims_drawn(table.effect(11).unwrap()));
        // Frost Diver: its type 9 site fires when the bolt reaches the target ([+0x170] set at 0x6E2CE3 from a distance compare,
        // run time): `steps: None`, the host never runs it -> still pending.
        let frost = table.effect(27).unwrap();
        assert!(frost.prims.iter().any(|prim| prim.steps.is_none()));
        assert!(!prims_drawn(frost));
        // Blessing: its type 5 site is gated by step % 4 (0x6D98C8, w3-e3-5) -> drawn.
        assert!(prims_drawn(table.effect(42).unwrap()));
    }

    #[test]
    fn owner_color_tints_and_fades_the_sprite() {
        let sprite = Color::rgba(1.0, 0.5, 1.0, 1.0);
        let rgba = |color: Color| [color.red_as_u8(), color.green_as_u8(), color.blue_as_u8(), color.alpha_as_u8()];
        // Untouched actor bytes leave the sprite as it is.
        assert_eq!(rgba(tinted(sprite, UNTOUCHED)), rgba(sprite));
        // SetColor(-1, 255, 0, 255): green removed, alpha kept.
        assert_eq!(rgba(tinted(sprite, [255, 255, 0, 255])), [255, 0, 255, 255]);
        // SetColor(50, -1, -1, -1) (Cloaking 120): faded to alpha 50.
        assert_eq!(rgba(tinted(sprite, [50, 255, 255, 255]))[3], 50);
    }
}
