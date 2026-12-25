//! One running old CRagEffect (0x74BF80 allocates it, Init 0x6E8C70, Process vt1 0x6F85C0): counts its steps (one 16 ms tick
//! each, assumed as in w3-e2), runs the owner colour and chained launches of the table at their steps and ends at its life.

use std::collections::HashMap;

use cgmath::Point3;
use ragnarok_packets::EntityId;

use super::table::{Engine, LaunchDef, OldEffectDef, OwnerColorDef, PrimDef, Steps};

const TICK_SECONDS: f64 = 0.016;
/// Launches per step at most (a modded loop count never floods the host).
const MAX_LOOP: u32 = 16;
/// Opaque white: the actor colour bytes when nothing has set them.
pub const UNTOUCHED: [u8; 4] = [255; 4];

/// What a step asks the client to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A chained launch (old 0x74BF80 / new 0x96ACA0) at this step.
    Launch { engine: Engine, id: u32, step: i64 },
    /// LaunchEffectPrim 0x6EA870 at this step: entry `index` of the row's `prims` (dispatched to a particle preset).
    Prim { index: usize, step: i64 },
}

pub struct OldEffectHost {
    pub id: u32,
    pub owner: Option<EntityId>,
    /// The cell position of a ground launch (no owner).
    pub ground: Option<Point3<f32>>,
    pub life: i64,
    pub step: i64,
    /// The holder tag of this host's STR and persistent emitters (high bit set).
    pub tag: u32,
    /// The skill unit (entity id) that launched this effect: the effect ends when the unit disappears (unit finish 0x89BA20 sends
    /// message 0x18 to the kept effect [+0x400]).
    pub unit: Option<EntityId>,
    /// A kept unit effect: its life is raised by 0x15 on every Process (vt+0x44 GetLife, vt+0x48 SetLife at 0x89DA00..0x89DA0C).
    pub keep_alive: bool,
    /// The official image is not drawn (the enhanced layer replaces it, w3-e3-8): no STR, no prim emitters; the rest runs as usual.
    pub hidden: bool,
    /// Hits of the damage packet that launched this effect (0 = unknown).
    pub hits: u32,
    elapsed: f64,
    ticks: u64,
    owner_color: Vec<OwnerColorDef>,
    launches: Vec<LaunchDef>,
    pub prims: Vec<PrimDef>,
    /// The holder tag of the STR this effect plays.
    pub str_tag: Option<u32>,
    /// A repeated STR is stopped after its plays ([+0x11C80] + 1 times its length).
    pub str_seconds_left: Option<f64>,
    /// Seconds into the host at which its STR has played out (all repeats); `None` = no STR.
    pub str_end_seconds: Option<f64>,
}

impl OldEffectHost {
    pub fn new(def: &OldEffectDef, owner: Option<EntityId>) -> Self {
        Self {
            id: def.id,
            owner,
            ground: None,
            life: def.life,
            step: 0,
            tag: 0,
            unit: None,
            keep_alive: false,
            hidden: false,
            hits: 0,
            elapsed: 0.0,
            ticks: 0,
            owner_color: def.owner_color.clone(),
            launches: def.launches.clone(),
            prims: def.prims.clone(),
            str_tag: None,
            str_seconds_left: None,
            str_end_seconds: None,
        }
    }

    pub fn is_done(&self) -> bool {
        self.step >= self.life
    }

    /// Nothing is left to run or draw: the STR has played out, no gated colour / launch / prim step is ahead and the host is not
    /// a kept unit effect. Its only remaining state is the life counter, so it does not count toward the host cap.
    pub fn idle(&self) -> bool {
        let ahead = |steps: Steps, none_runs: bool| match steps {
            None => none_runs,
            Some((_, None)) => true,
            Some((_, Some(last))) => self.step <= last,
        };
        !self.keep_alive
            && self.str_end_seconds.is_none_or(|end| self.elapsed >= end)
            && !self.owner_color.iter().any(|call| call.open == 0 && ahead(call.steps, true))
            && !self.launches.iter().any(|launch| ahead(launch.steps, false))
            && !self.prims.iter().any(|prim| ahead(prim.steps, false))
    }

    /// Folds the run-time bounds of the prim sites (host life, hits of the skill packet) into their steps. Call after `life` and
    /// `hits` are set (a launch does this once; the table's own sites stay untouched).
    pub fn resolve(&mut self) {
        self.prims = self.prims.iter().map(|prim| prim.resolved(self.life, self.hits)).collect();
    }

    /// A ground launch or scatter cell with its own life (CDummyEffectLauncher 0x779BC0 `life` argument).
    pub fn with_life(mut self, life: i64) -> Self {
        self.life = life;
        self
    }

    /// The unit's keep-alive stub 0x89D9B9: `SetLife(GetLife() + 0x15)` on every unit Process (here once per tick of the host).
    pub const KEEP_ALIVE_LIFE: i64 = 0x15;

    /// The unit disappeared: the effect ends now.
    pub fn end_now(&mut self) {
        self.keep_alive = false;
        self.life = self.step;
    }

    /// Runs the steps that are due after `delta_time` seconds. Colours are written into `colors` (actor id -> [a, r, g, b]);
    /// the chained launches are returned.
    pub fn advance(&mut self, delta_time: f64, colors: &mut HashMap<u32, [u8; 4]>) -> Vec<Action> {
        let mut actions = Vec::new();
        if delta_time.is_finite() && delta_time > 0.0 {
            self.elapsed += delta_time;
        }
        if let Some(left) = &mut self.str_seconds_left {
            *left -= delta_time.max(0.0);
        }
        let due = (self.elapsed / TICK_SECONDS) as u64;
        while self.ticks < due && !self.is_done() {
            self.ticks = self.ticks.saturating_add(1);
            self.tick(colors, &mut actions);
        }
        actions
    }

    fn tick(&mut self, colors: &mut HashMap<u32, [u8; 4]>, actions: &mut Vec<Action>) {
        let step = self.step;
        if self.keep_alive {
            self.life = self.life.saturating_add(Self::KEEP_ALIVE_LIFE);
        }
        if let Some(owner) = self.owner {
            // The colour stays when the effect ends (dtor 0x6D8090 only unlinks); actor (re)appearance resets it.
            for call in self.owner_color.iter().filter(|call| call.runs_at(step)) {
                let channels = call.channels();
                if channels.iter().all(Option::is_none) {
                    continue;
                }
                let color = colors.entry(owner.0).or_insert(UNTOUCHED);
                for (byte, value) in color.iter_mut().zip(channels) {
                    if let Some(value) = value {
                        *byte = value;
                    }
                }
            }
        }
        // A launch without a decoded step gate (`steps: None`) is not run: the walk did not find when it fires.
        for launch in self.launches.iter().filter(|launch| launch.runs_at(step)) {
            if let Some(id) = launch.id {
                for _ in 0..launch.count.clamp(1, MAX_LOOP) {
                    actions.push(Action::Launch { engine: launch.engine, id, step });
                }
            }
        }
        for (index, _) in self.prims.iter().enumerate().filter(|(_, prim)| prim.runs_at(step)) {
            actions.push(Action::Prim { index, step });
        }
        // 0x6F8A6D: step++, the effect ends when the step reaches its life.
        self.step = self.step.saturating_add(1);
    }


    /// Launches whose step gate was not decoded (reported, not run).
    pub fn ungated_launches(&self) -> impl Iterator<Item = &LaunchDef> {
        self.launches.iter().filter(|launch| launch.steps.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::old_effects::table::{Arg, HitsBound, Kind};

    fn def(life: i64, owner_color: Vec<OwnerColorDef>, launches: Vec<LaunchDef>) -> OldEffectDef {
        OldEffectDef {
            id: 7,
            life,
            kind: vec![Kind::OwnerColor],
            str: Vec::new(),
            str_offset: Vec::new(),
            owner_color,
            launches,
            prims: vec![PrimDef { prim_type: Some(5), steps: Some((1, Some(1))), gates: Vec::new(), skip: Vec::new(), files: Vec::new(), fields: Vec::new(), site: 0, count: 1, shift: 0, life_margin: None, hits_bound: None }],
        }
    }

    fn color(steps: Option<(i64, Option<i64>)>, args: [i64; 4]) -> OwnerColorDef {
        OwnerColorDef {
            steps,
            args: args.map(Arg::Value).to_vec(),
            gates: Vec::new(),
            open: 0,
        }
    }

    #[test]
    fn owner_color_tints_at_its_steps_keeps_minus_one_and_stays() {
        // A table pattern (18 calls): SetColor(-1, 255, 0, 255), here from step 5 to 9, on a caster that already has alpha 50.
        let def = def(20, vec![color(Some((5, Some(9))), [-1, 255, 0, 255])], Vec::new());
        let owner = EntityId(42);
        let mut colors = HashMap::from([(42, [50, 255, 255, 255])]);
        let mut host = OldEffectHost::new(&def, Some(owner));
        host.advance(0.016 * 5.0 + 0.001, &mut colors);
        assert_eq!(host.step, 5);
        assert_eq!(colors[&42], [50, 255, 255, 255]);
        host.advance(0.016, &mut colors);
        assert_eq!(colors[&42], [50, 255, 0, 255]);
        host.advance(1.0, &mut colors);
        assert!(host.is_done() && host.step == 20);
        // dtor 0x6D8090 only unlinks: the last colour stays.
        assert_eq!(colors[&42], [50, 255, 0, 255]);
    }

    #[test]
    fn blink_follows_the_parity_gate_and_undecided_calls_wait() {
        // 500: (-1, 0, 0, 255) on even steps, (-1, 255, 255, 255) on odd ones, steps 0..30.
        let mut blue = color(Some((0, Some(30))), [-1, 0, 0, 255]);
        blue.gates = vec![(2, true)];
        let mut white = color(Some((0, Some(30))), [-1, 255, 255, 255]);
        white.gates = vec![(2, false)];
        let mut undecided = color(None, [10, -1, -1, -1]);
        undecided.open = 1;
        let def = def(120, vec![blue, white, undecided], Vec::new());
        let mut colors = HashMap::new();
        let mut host = OldEffectHost::new(&def, Some(EntityId(9)));
        host.advance(0.02, &mut colors);
        assert_eq!(colors[&9], [255, 0, 0, 255]);
        host.advance(0.016, &mut colors);
        assert_eq!(colors[&9], [255, 255, 255, 255]);
        host.advance(0.016, &mut colors);
        assert_eq!(colors[&9], [255, 0, 0, 255]);
    }

    #[test]
    fn expr_channels_keep_and_tile_effects_tint_nobody() {
        let mut call = color(Some((0, Some(0))), [-1, 0, 0, 0]);
        call.args[1] = Arg::Expr;
        let def = def(5, vec![call], Vec::new());
        let mut colors = HashMap::new();
        OldEffectHost::new(&def, Some(EntityId(1))).advance(0.02, &mut colors);
        assert_eq!(colors[&1], [255, 255, 0, 0]);
        let mut colors = HashMap::new();
        OldEffectHost::new(&def, None).advance(0.02, &mut colors);
        assert!(colors.is_empty());
    }

    #[test]
    fn chained_launches_fire_at_their_steps_and_ungated_ones_wait() {
        let launches = vec![
            LaunchDef { engine: Engine::Old, id: Some(66), steps: Some((2, Some(2))), gates: Vec::new(), skip: Vec::new(), count: 1 },
            LaunchDef { engine: Engine::New, id: Some(1285), steps: None, gates: Vec::new(), skip: Vec::new(), count: 1 },
        ];
        let def = def(10, Vec::new(), launches);
        let mut host = OldEffectHost::new(&def, Some(EntityId(1)));
        let actions = host.advance(1.0, &mut HashMap::new());
        assert_eq!(actions, [Action::Prim { index: 0, step: 1 }, Action::Launch { engine: Engine::Old, id: 66, step: 2 }]);
        assert_eq!(host.ungated_launches().count(), 1);
    }

    #[test]
    fn step_gated_prims_and_launches_fire_only_on_their_gated_steps() {
        // Storm Gust 89 0x707FB9 (steps 31..150, step % 29 == 0) and a chained launch every 30th step (1286 0x6F4AE2).
        let mut def = def(200, Vec::new(), vec![LaunchDef { engine: Engine::New, id: Some(1285), steps: Some((0, None)), gates: vec![(30, true)], skip: Vec::new(), count: 1 }]);
        def.prims = vec![PrimDef { prim_type: Some(9), steps: Some((31, Some(150))), gates: vec![(29, true)], skip: Vec::new(), files: Vec::new(), fields: Vec::new(), site: 0, count: 1, shift: 0, life_margin: None, hits_bound: None }];
        let mut host = OldEffectHost::new(&def, Some(EntityId(1)));
        let actions = host.advance(10.0, &mut HashMap::new());
        let prims: Vec<i64> = actions.iter().filter_map(|action| if let Action::Prim { step, .. } = action { Some(*step) } else { None }).collect();
        let launches: Vec<i64> = actions.iter().filter_map(|action| if let Action::Launch { step, .. } = action { Some(*step) } else { None }).collect();
        assert_eq!(prims, [58, 87, 116, 145]);
        assert_eq!(launches, [0, 30, 60, 90, 120, 150, 180]);
    }

    #[test]
    fn a_host_with_nothing_left_to_run_is_idle_and_does_not_count_toward_the_cap() {
        // def(): one prim at step 1, no STR. Storm Gust-like 9999-life ground launches end up like this after their last site.
        let def = def(9999, Vec::new(), Vec::new());
        let mut host = OldEffectHost::new(&def, None);
        assert!(!host.idle(), "the step-1 prim is still ahead");
        host.advance(0.016 * 3.0 + 0.001, &mut HashMap::new());
        assert!(host.idle() && !host.is_done(), "site passed, STR none: idle while the long life runs");
        host.str_end_seconds = Some(5.0);
        assert!(!host.idle(), "STR still playing");
        host.advance(6.0, &mut HashMap::new());
        assert!(host.idle());
        host.keep_alive = true;
        assert!(!host.idle(), "a kept unit effect is never idle");
    }

    #[test]
    fn a_kept_unit_effect_lives_while_the_unit_does_and_ends_when_it_goes() {
        // Sanctuary 319 (life 9999) is kept by its unit: 0x89DA06 raises the life by 0x15 on every Process, so it outlives its life
        // table; unit disappearance ends it at once.
        let def = def(30, Vec::new(), Vec::new());
        let mut host = OldEffectHost::new(&def, None);
        host.keep_alive = true;
        host.life += OldEffectHost::KEEP_ALIVE_LIFE;
        host.advance(0.016 * 200.0 + 0.001, &mut HashMap::new());
        assert!(!host.is_done() && host.step == 200, "kept effect ran past its table life of 30");
        host.end_now();
        assert!(host.is_done());
        assert!(host.advance(1.0, &mut HashMap::new()).is_empty());
        // without the keep-alive the effect ends at its life
        let mut plain = OldEffectHost::new(&def, None);
        plain.advance(10.0, &mut HashMap::new());
        assert!(plain.is_done() && plain.step == 30);
        // a ground launch has its own life (CDummyEffectLauncher life = table life + 10)
        assert_eq!(OldEffectHost::new(&def, None).with_life(40).life, 40);
    }

    #[test]
    fn a_launch_loop_repeats_the_launch_on_its_step_and_bounds_hold() {
        // 1448 0x6F4F66: `inc esi; cmp esi, 4; jl`: three launches on every 40th step.
        let launch = LaunchDef { engine: Engine::New, id: Some(1447), steps: Some((0, None)), gates: vec![(40, true)], skip: Vec::new(), count: 3 };
        let mut host = OldEffectHost::new(&def(100, Vec::new(), vec![launch]), Some(EntityId(1)));
        let launches: Vec<i64> = host.advance(10.0, &mut HashMap::new()).iter().filter_map(|action| if let Action::Launch { step, .. } = action { Some(*step) } else { None }).collect();
        assert_eq!(launches, [0, 0, 0, 40, 40, 40, 80, 80, 80]);
        // a modded loop count is bounded
        let flood = LaunchDef { engine: Engine::New, id: Some(1), steps: Some((0, Some(0))), gates: Vec::new(), skip: Vec::new(), count: u32::MAX };
        let actions = OldEffectHost::new(&def(5, Vec::new(), vec![flood]), None).advance(1.0, &mut HashMap::new());
        assert_eq!(actions.iter().filter(|action| matches!(action, Action::Launch { .. })).count(), MAX_LOOP as usize);
    }

    #[test]
    fn resolve_folds_life_and_hits_into_the_prim_steps() {
        let mut def = def(300, Vec::new(), Vec::new());
        def.prims = vec![
            PrimDef { prim_type: Some(21), steps: Some((0, None)), life_margin: Some(0xA0), ..def.prims[0].clone() },
            PrimDef { prim_type: Some(8), steps: Some((6, None)), gates: vec![(11, true)], shift: 5, hits_bound: Some(HitsBound { mul: 11, add: -5, min: 1, max: 7 }), ..def.prims[0].clone() },
        ];
        let mut host = OldEffectHost::new(&def, Some(EntityId(1)));
        host.hits = 2;
        host.resolve();
        assert_eq!(host.prims[0].steps, Some((0, Some(139))));
        assert_eq!(host.prims[1].steps, Some((6, Some(17))));
        let mut nine = OldEffectHost::new(&def, Some(EntityId(1)));
        nine.hits = 9;
        nine.resolve();
        assert!(!nine.prims[1].runs_at(6), "9 hits: the site never runs");
    }

    #[test]
    fn extreme_modded_values_never_panic() {
        let def = def(i64::MAX, vec![color(Some((i64::MAX, None)), [i64::MIN, i64::MAX, -2, 0])], Vec::new());
        let mut host = OldEffectHost::new(&def, Some(EntityId(u32::MAX)));
        for delta in [f64::NAN, f64::INFINITY, -1.0, 0.5] {
            host.advance(delta, &mut HashMap::new());
        }
        let mut negative = OldEffectHost::new(&self::def(-5, Vec::new(), Vec::new()), None);
        assert!(negative.is_done());
        assert!(negative.advance(1.0, &mut HashMap::new()).is_empty());
    }
}
