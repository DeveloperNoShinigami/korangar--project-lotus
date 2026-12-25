//! Registry classes built from CEZ2STR sub-effects (kro_c1.exe 0x9C2D60 -> the plain STR loader 0x9828B0; facts in
//! `work\phase2\exe-facts\old-effects.md` section 15): CCaneOfEvilEyeEffect (2307) and CBlastForge (2341). Each part plays its
//! STRs one after the other (a finished one-shot moves to the next, a looped last one stays); `hold` parts start at init
//! and stay, `pulse` parts start at init and again every `pulse_ms`. All values are rows of `strs` in
//! `data\korangar\exe\registry_classes.ron`. The STRs draw like every CEZ2STR: fixed z, always on top (effect-render.md).

use std::sync::Arc;

use cgmath::{Point3, Vector2, Vector3};
use serde::Deserialize;

use crate::renderer::EffectRenderer;
use crate::world::{Camera, Effect, EffectBase, EffectCenter, FrameTimer, PointLightManager};

#[derive(Debug, Clone, Deserialize)]
pub struct Part {
    /// Offset from the effect centre in the client frame (y down).
    pub offset: (f32, f32, f32),
    /// STR paths below `data\texture\effect`, played in order.
    pub steps: Vec<String>,
    /// The last step loops (the part never ends).
    #[serde(default)]
    pub loop_last: bool,
    /// List 13 (+0x184), drawn before list 5 (+0x160).
    #[serde(default)]
    pub bottom: bool,
    /// The light turn of 0x9C6BE0: scale per screen pixel from the light to the centre (renderer `exe_str_aim`).
    #[serde(default)]
    pub aim: Option<f32>,
}

impl Part {
    fn offset(&self) -> Vector3<f32> {
        crate::world::client_to_world([self.offset.0, self.offset.1, self.offset.2]).into()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct StrClassDef {
    pub id: u32,
    pub hold: Vec<Part>,
    pub pulse: Vec<Part>,
    pub pulse_ms: u32,
    /// A new pulse frees the previous one (CBlastForge 0x9C5200); else pulses add up (Cane 0x9C60B0).
    #[serde(default)]
    pub pulse_replaces: bool,
    /// The pulse timer restarts at the current time (0x9C5500 `[E0] = now`); else it advances by `pulse_ms` (0x9C6990).
    #[serde(default)]
    pub pulse_restarts: bool,
    /// The pulse ends when its first part ends (0x9C5500 frees D0 and D4 together).
    #[serde(default)]
    pub pulse_ends_with_first: bool,
    /// The hold parts are not drawn while a pulse is (0x9C57D0 draws C8 / CC only when D0 == 0).
    #[serde(default)]
    pub hide_hold_during_pulse: bool,
}

impl StrClassDef {
    /// Every STR path of the class, in part order (hold, then pulse).
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.hold.iter().chain(&self.pulse).flat_map(|part| part.steps.iter().map(String::as_str))
    }
}

struct Slot {
    part: usize,
    step: usize,
    timer: FrameTimer,
}

pub struct StrClassEffect {
    def: StrClassDef,
    /// The loaded STRs per part (hold parts first), per step.
    effects: Vec<Vec<Arc<Effect>>>,
    center: EffectCenter,
    hold: Vec<Slot>,
    /// Running pulses; each pulse is one group of slots.
    pulses: Vec<Vec<Slot>>,
    since_pulse_ms: f32,
    deleted: bool,
}

impl StrClassEffect {
    /// `effects`: the STRs of `def.paths()` in that order.
    pub fn new(def: StrClassDef, effects: Vec<Arc<Effect>>, center: EffectCenter) -> Self {
        let mut effects = effects.into_iter();
        let effects = def.hold.iter().chain(&def.pulse).map(|part| effects.by_ref().take(part.steps.len()).collect()).collect();
        let mut this = Self { def, effects, center, hold: Vec::new(), pulses: Vec::new(), since_pulse_ms: 0.0, deleted: false };
        this.hold = (0..this.def.hold.len()).map(|part| this.slot(part)).collect();
        this.pulse();
        this
    }

    fn slot(&self, part: usize) -> Slot {
        Slot { part, step: 0, timer: self.effects[part][0].new_frame_timer() }
    }

    fn pulse(&mut self) {
        let base = self.def.hold.len();
        let group = (0..self.def.pulse.len()).map(|index| self.slot(base + index)).collect();
        if self.def.pulse_replaces {
            self.pulses.clear();
        }
        self.pulses.push(group);
    }

    fn part(&self, part: usize) -> &Part {
        self.def.hold.get(part).unwrap_or_else(|| &self.def.pulse[part - self.def.hold.len()])
    }

    /// Advances one slot; false when it ended.
    fn advance(&self, slot: &mut Slot, delta_time: f32) -> bool {
        if slot.timer.update(delta_time) {
            return true;
        }
        let steps = &self.effects[slot.part];
        if slot.step + 1 < steps.len() {
            slot.step += 1;
            slot.timer = steps[slot.step].new_frame_timer();
            return true;
        }
        self.part(slot.part).loop_last
    }

    fn center(&self) -> Point3<f32> {
        match self.center {
            EffectCenter::Entity(_, position) | EffectCenter::Position(position) => position,
        }
    }

    fn render_slot(&self, slot: &Slot, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        let part = self.part(slot.part);
        let center = self.center();
        let aim = part.aim.map(|per_pixel| (center, per_pixel));
        self.effects[slot.part][slot.step].render(renderer, camera, &slot.timer, center + part.offset(), Some(Vector2::new(0.0, 0.0)), aim);
    }

    fn slots(&self) -> impl Iterator<Item = &Slot> {
        let hold_hidden = self.def.hide_hold_during_pulse && !self.pulses.is_empty();
        self.hold.iter().filter(move |_| !hold_hidden).chain(self.pulses.iter().flatten())
    }

    #[cfg(test)]
    fn state(&self) -> (Vec<(usize, usize)>, Vec<Vec<(usize, usize)>>) {
        let pairs = |slots: &[Slot]| slots.iter().map(|slot| (slot.part, slot.step)).collect::<Vec<_>>();
        (pairs(&self.hold), self.pulses.iter().map(|group| pairs(group)).collect())
    }
}

impl EffectBase for StrClassEffect {
    fn update(&mut self, entities: &[crate::world::Entity], delta_time: f32) -> bool {
        if self.deleted {
            return false;
        }
        if let EffectCenter::Entity(entity_id, position) = &mut self.center
            && let Some(entity) = entities.iter().find(|entity| entity.get_entity_id() == *entity_id)
        {
            *position = entity.get_position();
        }

        let mut hold = std::mem::take(&mut self.hold);
        hold.retain_mut(|slot| self.advance(slot, delta_time));
        self.hold = hold;

        let mut pulses = std::mem::take(&mut self.pulses);
        let first_part = self.def.hold.len();
        pulses.retain_mut(|group| {
            group.retain_mut(|slot| self.advance(slot, delta_time));
            !group.is_empty() && (!self.def.pulse_ends_with_first || group[0].part == first_part)
        });
        self.pulses = pulses;

        self.since_pulse_ms += delta_time * 1000.0;
        let period = self.def.pulse_ms as f32;
        if self.since_pulse_ms >= period {
            self.since_pulse_ms = if self.def.pulse_restarts { 0.0 } else { self.since_pulse_ms - period };
            self.pulse();
        }

        // is-alive: Cane 0x9C67B0 (owner and a part left), CBlastForge 0x9C54F0 (owner only; its hold parts loop)
        !self.hold.is_empty() || !self.pulses.is_empty()
    }

    fn mark_for_deletion(&mut self) {
        self.deleted = true;
    }

    fn register_point_lights(&self, _point_light_manager: &mut PointLightManager, _camera: &dyn Camera) {}

    fn render(&self, renderer: &mut EffectRenderer, camera: &dyn Camera) {
        if self.deleted {
            return;
        }
        // list +0x184 (bottom) is drawn before +0x160 (0x4EA117 order)
        for bottom in [true, false] {
            for slot in self.slots().filter(|slot| self.part(slot.part).bottom == bottom) {
                self.render_slot(slot, renderer, camera);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: u32) -> StrClassDef {
        super::super::ribbon::original().strs.into_iter().find(|row| row.id == id).expect("row")
    }

    /// One-frame STRs of `frames` frames at 60 fps.
    fn strs(def: &StrClassDef, frames: usize) -> Vec<Arc<Effect>> {
        def.paths().map(|_| Arc::new(Effect::new(60, frames, Vec::new()))).collect()
    }

    fn run(effect: &mut StrClassEffect, seconds: f32) -> bool {
        let mut alive = true;
        for _ in 0..(seconds * 60.0).round() as usize {
            alive = effect.update(&[], 1.0 / 60.0);
        }
        alive
    }

    #[test]
    fn cane_eyes_start_then_loop_and_lights_pulse_every_second() {
        let def = def(2307);
        // 8 eyes around the cell (0x9C6598..0x9C665D), lights 3.5 lower in the client frame (0xD297C0)
        assert_eq!(def.hold.len(), 8);
        assert_eq!(def.pulse.len(), 8);
        for (eye, light) in def.hold.iter().zip(&def.pulse) {
            assert_eq!(eye.offset.1, -12.0);
            assert_eq!((light.offset.0, light.offset.1, light.offset.2), (eye.offset.0, eye.offset.1 + 3.5, eye.offset.2));
            assert!(eye.loop_last && !light.loop_last && light.aim == Some(0.0044));
        }
        let mut effect = StrClassEffect::new(def.clone(), strs(&def, 30), EffectCenter::Position(Point3::new(0.0, 0.0, 0.0)));
        assert_eq!(effect.state().1.len(), 1, "init lights (0x9C6530 -> 0x9C60B0)");
        run(&mut effect, 0.6);
        // start (0.5 s) done: eyes on the loop, lights on their end STR
        assert!(effect.state().0.iter().all(|&(_, step)| step == 1));
        assert!(effect.state().1[0].iter().all(|&(_, step)| step == 1));
        run(&mut effect, 0.5);
        // the first lights ended, the second pulse runs; eyes stay
        assert_eq!(effect.state().1.len(), 1);
        assert_eq!(effect.state().0.len(), 8);
        assert!(run(&mut effect, 10.0));
        effect.mark_for_deletion();
        assert!(!effect.update(&[], 0.016), "ends with the unit (0x9C67B0 owner check)");
    }

    #[test]
    fn blast_forge_pulse_replaces_and_hides_the_loops() {
        let def = def(2341);
        assert!(def.pulse_replaces && def.pulse_restarts && def.pulse_ends_with_first && def.hide_hold_during_pulse);
        // a 0.5 s pulse: the loops show between pulses
        let mut effect = StrClassEffect::new(def.clone(), strs(&def, 30), EffectCenter::Position(Point3::new(0.0, 0.0, 0.0)));
        assert_eq!(effect.slots().count(), 2, "pulse only while it plays");
        run(&mut effect, 0.6);
        assert_eq!(effect.state().1.len(), 0);
        assert_eq!(effect.slots().count(), 2, "the two loops");
        run(&mut effect, 0.45);
        assert_eq!(effect.state().1.len(), 1, "next pulse after 1000 ms");
        // a 2 s pulse: replaced every second, the loops never show
        let mut effect = StrClassEffect::new(def.clone(), strs(&def, 120), EffectCenter::Position(Point3::new(0.0, 0.0, 0.0)));
        for _ in 0..5 {
            run(&mut effect, 1.0);
            assert_eq!(effect.state().1.len(), 1);
        }
    }

    #[test]
    fn blast_forge_a_finished_d0_frees_d4_but_a_finished_d4_keeps_d0() {
        let def = def(2341);
        // paths: hold C8, CC, then pulse D0, D4; frames at 60 fps
        let with = |d0: usize, d4: usize| {
            [30, 30, d0, d4].into_iter().map(|frames| Arc::new(Effect::new(60, frames, Vec::new()))).collect::<Vec<_>>()
        };
        let center = || EffectCenter::Position(Point3::new(0.0, 0.0, 0.0));
        // D4 longer (1.5 s) than D0 (0.5 s): D0 ends, both are freed (0x9C5565..0x9C5583)
        let mut effect = StrClassEffect::new(def.clone(), with(30, 90), center());
        run(&mut effect, 0.6);
        assert_eq!(effect.state().1.len(), 0, "D4 freed with D0");
        assert_eq!(effect.slots().count(), 2, "the loops show again");
        // D4 shorter (0.2 s) than D0 (0.9 s): D4 ends, D0 stays (0x9C5521..0x9C5532 test only D0)
        let mut effect = StrClassEffect::new(def, with(54, 12), center());
        run(&mut effect, 0.3);
        assert_eq!(effect.state().1, vec![vec![(2, 0)]], "D0 alone plays on");
        assert_eq!(effect.slots().count(), 1, "the loops stay hidden while D0 plays");
    }

    #[test]
    fn aim_follows_the_exe_formula() {
        use crate::renderer::exe_str_aim;
        // centre to the right: dx > 0, angle 0
        assert_eq!(exe_str_aim(Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), 0.0044), (0.0, 100.0 * 0.0044));
        // light above the centre (smaller y): acos(0) = 90
        let (angle, _) = exe_str_aim(Vector2::new(0.0, 0.0), Vector2::new(0.0, 50.0), 0.0044);
        assert!((angle - 90.0).abs() < 1e-4);
        // light below the centre: 360 - 90
        let (angle, _) = exe_str_aim(Vector2::new(0.0, 50.0), Vector2::new(0.0, 0.0), 0.0044);
        assert!((angle - 270.0).abs() < 1e-4);
        // zero length: no turn, scale 0
        assert_eq!(exe_str_aim(Vector2::new(1.0, 1.0), Vector2::new(1.0, 1.0), 0.0044), (0.0, 0.0));
    }
}
