//! Prim dispatch of the old effect host (user direction 2026-10-15): old CEffectPrim types are not decoded one by one. Each prim
//! type maps to a preset of ONE generic, data-driven particle emitter (`world::ParticleEmitter`, on the w3-e2 prim renderer).
//! The presets and the type -> preset map live in `data\korangar\exe\particle_presets.ron`, read through the GameFileLoader (any
//! archive layer overrides it; a missing or broken file falls back to the shipped one, nothing panics). The site's own decoded
//! fields of `old_effects.ron` (files, life, colour, alpha, height, size, frame period) override the preset; trigger, step,
//! host and target come from the host, which runs them 1:1. The w3-e2 path (types 12 / 13 / 53 of `prim_effects.ron`, cast-time
//! ids 73 / 539) stays as it is.

use std::collections::HashMap;
use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use serde::Deserialize;

use super::table::PrimDef;
use crate::loaders::GameFileLoader;
use crate::world::{EmitterParams, PARTICLES};

const FILE: &str = "data\\korangar\\exe\\particle_presets.ron";
/// The shipped presets.
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/particle_presets.ron");
/// Bounds over any modded cap.
const MAX_PER_EMITTER: usize = 1024;
const MAX_GLOBAL: usize = 100_000;
/// Rounds of a `period` preset (the hits of one skill packet) at most.
const MAX_REPEAT: u32 = 20;

/// The emitter presets.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
pub enum ParticlePreset {
    Burst,
    Spray,
    Ring,
    RisingPillar,
    /// A one-cell column of light standing on the host (Safety Wall, portals, heal columns): stacked glow quads rising on the spot.
    LightColumn,
    Beam,
    /// A bolt that falls at an angle from the sky onto the host, drawn as a quad along its flight (Fire Bolt / Cold Bolt, one per hit).
    BoltArrow,
    Orbit,
    SpriteParticle,
    GroundCircle,
    /// A flat disc under the host that is renewed while the host lives (the ground circles of Sanctuary / Magnus).
    Disc,
    /// Sprites falling slowly onto the host from above (Snow 162).
    Fall,
    /// A flat textured square under the host that stays for the host's life (prim type 39: Land Protector, Spider Web, Manhole, Maelstrom);
    /// its size, spin and pulse follow the call's kind (`TypeEntry::kinds`, exe 0x70FE00 / 0x6927A0).
    GroundSpin,
    /// The warp's ground glow (EF_WARPZONE2 321 / 1185, type 12 with alpha_down.tga): a flat disc that fades in and holds for the
    /// host's life.
    WarpGround,
    /// The warp's curtains of light (type 65): four layered 3D walls at each of two sites (0x734593 and 0x734C3F), eight in all.
    WarpCurtain,
    WarpCurtainInner,
    /// The warp's sparkle (type 7, 0x73542B): one per launch, starting on the ground and rising.
    GroundSparkle,
}

/// How one old prim type is drawn.
#[derive(Clone, Debug, Deserialize)]
pub struct TypeEntry {
    pub preset: ParticlePreset,
    /// Textures (`effect\..` under `data\texture\`) for sites that load none themselves.
    #[serde(default)]
    pub textures: Vec<String>,
    /// Tint for sites that write no colour.
    #[serde(default)]
    pub color: Option<(u8, u8, u8)>,
    /// The site lives as long as its host (a kept unit effect or a long ground effect): it emits until the host's life ends
    /// and its emitter is removed with the host. The exe's prim has a life of its own (`Expr`, not decoded).
    #[serde(default)]
    pub persist: bool,
    /// Multiplies the site's `draw_size` (0x318) before it scales the preset's size. The exe value is a per-type unit, not a plain
    /// factor (type 60: 4..16, one cell = 10); the default 1.0 keeps `draw_size` as the factor of the preset's size.
    #[serde(default = "one")]
    pub draw_size_scale: f32,
    /// The type's render passes the site's 0x1C4 (`flags2`, ctor default 1 at 0x68DA61) as the RP flags to 0x4E6440: its depth
    /// test then follows that list ([`rp_depth_tested`]) instead of the preset's `depth_test`.
    #[serde(default)]
    pub rp_flags: bool,
    /// Per-kind rows of a launcher that takes a kind argument (type 39, 0x70FE00: the row's `0x40C` holds the call's kind). The kind
    /// sets the disc's size and motion; a kind without a row uses `kind_default`.
    #[serde(default)]
    pub kinds: HashMap<u32, KindEntry>,
    #[serde(default = "one_u32")]
    pub kind_default: u32,
    /// Tint by the site's own texture file (`effect\ring_blue.tga`, lower case): the exe picks the colour per effect, and two effects
    /// that share their sites differ in the texture (the warp 321 blue, 1185 red). Overrides `color`, not a colour the site writes.
    #[serde(default)]
    pub texture_colors: HashMap<String, (u8, u8, u8)>,
}

/// One kind of a prim type 39 disc (exe values, read from the init 0x70FE00 and the update 0x6927A0).
#[derive(Clone, Debug, Deserialize)]
pub struct KindEntry {
    /// 0x468, in exe units (one cell = 10): the render draws the four corners at 0.8..1.0 of it from the centre.
    pub radius: f32,
    /// Degrees the angle 0x3F8 turns per step.
    #[serde(default)]
    pub spin: f32,
    /// Degrees per step of the pulse angle 0x466 (0.8..1.0 of the radius); 0 keeps the angle where it starts (0.9).
    #[serde(default)]
    pub pulse: f32,
    /// Fraction of the radius that 0x468 loses over the 60 falling steps of its 120 step wave (kind 10: 0.3 per step of 30).
    #[serde(default)]
    pub swing: f32,
}

/// World units of one exe unit (an exe cell is 10 units, a Korangar cell 5) and corner radius to half side of the square.
const EXE_UNIT_WORLD: f32 = 0.5;
const CORNER_TO_HALF_SIDE: f32 = std::f32::consts::FRAC_1_SQRT_2;

fn one_u32() -> u32 {
    1
}

/// True when AddRP 0x4E60C0 routes an RP with these flags to a list the flush 0x4E9B80 draws with ZENABLE 1 (ZFUNC LESSEQUAL
/// 0x4D552A). The ZENABLE 0 lists are +0x190 (0x4EA2B3), +0x130 (0x4EACA6) and +0xDC / +0x1B4 drawn after it.
pub fn rp_depth_tested(flags: u32) -> bool {
    let (alpha, z_off) = (flags & 1 != 0, flags & 0x200 != 0);
    if !alpha {
        return true; // opaque lists +0xA0 / +0xAC / +0xB8 / +0xF4
    }
    if flags & 4 != 0 {
        return flags & 8 != 0 || !z_off; // +0x184 / +0x160, 0x200 -> +0x1B4
    }
    if flags & 2 != 0 {
        return flags & 0x100 != 0 || !z_off; // +0x118 / +0x124, 0x200 -> +0x130
    }
    flags & 0x110 != 0 || !z_off // +0x19C / +0xC4 / +0xD0 / +0x100 / +0xE8, 0x200 -> +0x190 (8) or +0xDC
}

fn one() -> f32 {
    1.0
}

#[derive(Debug, Deserialize)]
pub struct PresetTable {
    pub per_emitter_cap: usize,
    pub global_cap: usize,
    pub presets: HashMap<ParticlePreset, EmitterParams>,
    pub types: HashMap<u32, TypeEntry>,
    /// Per exe site (`PrimDef::site`) overrides of `types`, for a prim type that draws differently at some sites (type 16: the bolt
    /// arrows of 26 / 31 and the Inc AGI glow).
    #[serde(default)]
    pub sites: HashMap<u32, TypeEntry>,
}

static TABLE: OnceLock<PresetTable> = OnceLock::new();

/// Loads `data\korangar\exe\particle_presets.ron` (once, at start-up) and sets the client's particle cap.
pub fn load(game_file_loader: &GameFileLoader) {
    let bytes = game_file_loader.get(FILE).ok();
    if bytes.as_deref().is_some_and(|bytes| parse(bytes).is_none()) {
        eprintln!("[particle presets] {FILE} could not be parsed (or has no presets); using the shipped presets");
    }
    let _ = TABLE.set(parse_or_original(bytes.as_deref()));
    PARTICLES.set_cap(table().global_cap);
}

fn parse(bytes: &[u8]) -> Option<PresetTable> {
    let options = ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
    let mut table: PresetTable = options.from_bytes(bytes).ok()?;
    if table.presets.is_empty() {
        return None;
    }
    table.per_emitter_cap = table.per_emitter_cap.clamp(1, MAX_PER_EMITTER);
    table.global_cap = table.global_cap.clamp(1, MAX_GLOBAL);
    Some(table)
}

fn parse_or_original(bytes: Option<&[u8]>) -> PresetTable {
    bytes
        .and_then(parse)
        .unwrap_or_else(|| parse(ORIGINAL.as_bytes()).expect("the shipped particle_presets.ron is valid"))
}

pub fn table() -> &'static PresetTable {
    TABLE.get_or_init(|| parse_or_original(None))
}

/// The preset an old prim type is drawn with (`None`: no row, reported pending).
pub fn preset_for(prim: &PrimDef) -> Option<ParticlePreset> {
    table().preset_for(prim)
}

/// Step budget of a persistent emitter (about 4 h of 16 ms steps): it runs until its host's tag is removed.
const PERSIST_STEPS: i64 = 1_000_000;

/// Everything the client needs to start one emitter for a prim site.
#[derive(Clone, Debug, PartialEq)]
pub struct EmitterSpec {
    pub preset: ParticlePreset,
    pub params: EmitterParams,
    /// Texture names (`effect\..`) and sprite paths (`이팩트\..spr`, under `data\sprite\`).
    pub textures: Vec<String>,
    pub sprites: Vec<String>,
    /// The emitter is removed when its host ends.
    pub persist: bool,
    /// Steps the emitter keeps spawning: the site's step range (to the host's end when open).
    pub emit_steps: u32,
}

impl PresetTable {
    /// The row of the site (a per-site override first), else of its prim type.
    fn entry(&self, prim: &PrimDef) -> Option<&TypeEntry> {
        self.sites.get(&prim.site).or_else(|| self.types.get(&prim.prim_type?))
    }

    pub fn preset_for(&self, prim: &PrimDef) -> Option<ParticlePreset> {
        let entry = self.entry(prim)?;
        self.presets.contains_key(&entry.preset).then_some(entry.preset)
    }

    /// [`Self::spec`] for the launch at `step`: a STEP-gated site (w3-e3-5, e.g. Storm Gust 89 `step % 29 == 0`) or one with
    /// excluded steps launches once per run of consecutive launch steps; the host starts one emitter at each run start, emitting
    /// for that run's length (1 for a period gate). A preset with a `period` (the bolts) emits one particle per `period` steps for
    /// `repeat` rounds, `repeat` being the hits of the skill packet (exe 0x6E7903 / 0x6E02C0: `(step - 12) % 10 == 0` and
    /// `(step - 12) < 10 * count`); without a count one round.
    pub fn spec_at(&self, prim: &PrimDef, host_life: i64, kept: bool, step: i64, repeat: u32) -> Option<EmitterSpec> {
        let mut spec = self.spec(prim, host_life, kept)?;
        if spec.params.period > 0 && !spec.persist {
            spec.emit_steps = repeat.clamp(1, MAX_REPEAT).saturating_mul(spec.params.period);
        } else if !spec.persist && (!prim.gates.is_empty() || !prim.skip.is_empty()) {
            spec.emit_steps = prim.run_len(step, 10_000).clamp(1, 10_000) as u32;
        }
        Some(spec)
    }

    /// The preset of the site's type with the site's decoded fields applied.
    pub fn spec(&self, prim: &PrimDef, host_life: i64, kept: bool) -> Option<EmitterSpec> {
        let entry = self.entry(prim)?;
        let mut params = self.presets.get(&entry.preset)?.clone();
        let positive = |name: &str| prim.field(name).filter(|value| value.is_finite() && *value > 0.0);

        // prims launched per gated step (loop count around the call)
        if prim.count > 1 {
            let factor = prim.count.min(16);
            params.rate *= factor as f32;
            params.count = params.count.saturating_mul(factor);
        }
        // 0x1E4 life (steps).
        if let Some(life) = positive("life") {
            params.life = life.min(10_000.0) as u32;
        }
        // 0x23C / 0x240 / 0x244 colour (the exe keeps a byte each), else the type's tint.
        match (prim.field("red"), prim.field("green"), prim.field("blue")) {
            (Some(red), Some(green), Some(blue)) => params.color = (byte(red), byte(green), byte(blue)),
            _ => {
                if let Some(color) = entry.color {
                    params.color = color;
                }
                let named = prim.files.iter().filter_map(|file| file.strip_prefix("tex:")).map(str::to_lowercase);
                if let Some(color) = named.into_iter().find_map(|name| entry.texture_colors.get(&name).copied()) {
                    params.color = color;
                }
            }
        }
        // 0x324 alpha (a start value of 0 is the fade-in of the prim's envelope: the preset keeps its own curve).
        if let Some(alpha) = positive("alpha") {
            params.alpha.0 = alpha.min(255.0) as f32;
        }
        // 0x398 offset y (client frame, y down): a negative value starts the particles that high above the base.
        if let Some(offset_y) = prim.field("offset_y").filter(|value| value.is_finite() && *value < 0.0) {
            params.height = (-offset_y).min(1000.0) as f32;
        }
        // 0x318 draw size scales the preset's size.
        // A preset row with draw_size_scale 0 marks a type whose 0x318 is not a size (batch 2: 62, 88, 21, 154 ..): nothing is scaled.
        if let Some(scale) = positive("draw_size").filter(|_| entry.draw_size_scale > 0.0) {
            let scale = (scale as f32 * entry.draw_size_scale.max(0.0)).min(100.0);
            params.size = (params.size.0 * scale, params.size.1 * scale);
            params.sprite_scale *= scale;
        }
        // A launcher with a kind (type 39): the kind sets the radius, the spin and the pulse of the disc.
        if !entry.kinds.is_empty() {
            let kind = prim.field("0x40C").filter(|value| value.is_finite() && *value >= 0.0).map_or(entry.kind_default, |value| value as u32);
            if let Some(row) = entry.kinds.get(&kind).or_else(|| entry.kinds.get(&entry.kind_default)) {
                let half = row.radius * EXE_UNIT_WORLD * CORNER_TO_HALF_SIDE;
                params.size = (half, half);
                params.spin = row.spin;
                params.pulse = Some(row.pulse);
                params.swing = row.swing;
            }
        }
        // 0x354 of an aligned quad (type 16 at the bolt sites: Cold 11.5, Fire 14.0) is its length along the flight; the thickness
        // follows the texture's aspect (icearrow 1:1 with a 3.6 thick body, 불화살 2:1: matches 0x360 3.8 / 3.5).
        if params.align
            && let Some(length) = positive("0x354")
        {
            params.length = length.min(1000.0) as f32;
        }
        // 0x1E8 frame period.
        if let Some(period) = positive("frame_period") {
            params.frame_period = period.min(1000.0) as u32;
        }
        // 0x1C4 render flags -> depth test of the list the RP goes to (no store: the ctor's 1; a run-time value keeps the preset).
        if entry.rp_flags {
            match (prim.field("flags2"), prim.fields.iter().any(|(name, _)| name == "flags2")) {
                (Some(flags), _) if flags.is_finite() && flags >= 0.0 => params.depth_test = rp_depth_tested(flags as u32),
                (_, false) => params.depth_test = rp_depth_tested(1),
                _ => {}
            }
        }

        let mut textures = Vec::new();
        let mut sprites = Vec::new();
        for file in &prim.files {
            if let Some(name) = file.strip_prefix("tex:") {
                textures.push(name.to_owned());
            } else if let Some(name) = file.strip_prefix("spr:") {
                sprites.push(name.to_owned());
            }
        }
        if textures.is_empty() && sprites.is_empty() {
            textures = entry.textures.clone();
        }

        let first = prim.steps.map_or(0, |(first, _)| first);
        // A kept unit effect (keep-alive host) draws for as long as its unit lives: its emitters persist with the host and are removed
        // by its tag (Ice Wall's wall 74), like the types flagged `persist`. A STEP-gated or skip-listed site of a kept host launches
        // again at every gate step, so it emits per launch like a plain host (a persistent emitter per launch would never end and
        // would fill the particle pool).
        let launches_again = !prim.gates.is_empty() || !prim.skip.is_empty();
        let persist = entry.persist || (kept && !launches_again);
        let emit_steps = match prim.steps {
            _ if persist => PERSIST_STEPS,
            Some((first, Some(last))) => last.saturating_sub(first).saturating_add(1),
            _ => host_life.saturating_sub(first),
        };
        Some(EmitterSpec {
            preset: entry.preset,
            params,
            textures,
            sprites,
            persist,
            emit_steps: emit_steps.clamp(1, if persist { PERSIST_STEPS } else { 10_000 }) as u32,
        })
    }
}

fn byte(value: f64) -> u8 {
    if value.is_finite() { (value as i64 & 0xFF) as u8 } else { 255 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::old_effects::table::{FieldValue, parse_or_original as old_table};

    fn site(prim_type: u32) -> PrimDef {
        PrimDef { prim_type: Some(prim_type), steps: Some((0, Some(0))), gates: Vec::new(), skip: Vec::new(), files: Vec::new(), fields: Vec::new(), site: 0, count: 1, shift: 0, life_margin: None, hits_bound: None }
    }

    #[test]
    fn original_maps_the_top_types() {
        let table = parse(ORIGINAL.as_bytes()).expect("original parses");
        for prim_type in [5, 31, 16, 68, 30, 109, 149, 0, 4, 9, 14, 15, 12, 60, 64] {
            assert!(table.preset_for(&site(prim_type)).is_some(), "type {prim_type}");
        }
        assert_eq!(table.preset_for(&site(5)), Some(ParticlePreset::SpriteParticle));
        assert_eq!(table.preset_for(&site(12)), Some(ParticlePreset::GroundCircle));
        assert_eq!(table.preset_for(&PrimDef { prim_type: None, ..site(5) }), None);
        assert_eq!(table.preset_for(&site(4_000_000)), None);
        assert!(table.per_emitter_cap >= 1 && table.global_cap >= table.per_emitter_cap);
    }

    #[test]
    fn types_60_and_64_persist_with_their_host() {
        // Safety Wall 315 (type 60) and Sanctuary 319 / Magnus 318 (type 64) have one prim at step 0 and a life of 9999: the
        // emitter keeps emitting until the host ends (it is removed with the host's tag).
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        for (id, prim_type, preset) in [(315, 60, ParticlePreset::LightColumn), (319, 64, ParticlePreset::Disc), (318, 64, ParticlePreset::Disc)] {
            let site = &old.effect(id).unwrap().prims[0];
            assert_eq!((site.prim_type, site.steps), (Some(prim_type), Some((0, Some(0)))));
            let spec = table.spec(site, 9999, false).unwrap();
            assert_eq!((spec.preset, spec.persist, spec.emit_steps), (preset, true, PERSIST_STEPS as u32), "effect {id}");
            assert!(!spec.textures.is_empty());
        }
        // a type that does not persist keeps its one-step range
        assert_eq!(table.spec(&site(12), 9999, false).unwrap().emit_steps, 1);
        // a kept unit effect (keep-alive host) persists whatever the type: Ice Wall 74, one Spray at step 0 (life 250)
        let wall = &old.effect(74).unwrap().prims[0];
        assert_eq!(wall.prim_type, Some(9));
        let kept = table.spec(wall, 250, true).unwrap();
        assert_eq!((kept.persist, kept.emit_steps), (true, PERSIST_STEPS as u32));
        assert!(!table.spec(wall, 250, false).unwrap().persist);
    }

    #[test]
    fn batch_two_types_keep_the_preset_size_and_the_launch_count_scales_the_rate() {
        // w3-e3-9 audit: every type-88 site carries 0x318 = 101.0, which the exe compares with 113.0 (0x690556) to pick the frame step:
        // it is no quad size. Scaling the Ring by min(101, 100) drew a full-screen white quad (Trample 905).
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        for (id, prim_type) in [(905, 88), (799, 88), (389, 62), (409, 92), (606, 46)] {
            let prim = &old.effect(id).unwrap().prims[0];
            assert_eq!(prim.prim_type, Some(prim_type), "effect {id}");
            assert_eq!(table.types[&prim_type].draw_size_scale, 0.0, "type {prim_type}");
            let spec = table.spec(prim, 200, false).expect("preset");
            let preset = &table.presets[&table.types[&prim_type].preset];
            assert_eq!(spec.params.size, preset.size, "effect {id}: draw_size must not scale type {prim_type}");
            assert!(spec.params.size.0 <= 8.0, "effect {id}: {:?}", spec.params.size);
        }
        // the loop count of a site multiplies the emitter's rate and count, clamped to 16 (a modded count cannot flood)
        let base = table.spec(&site(5), 100, false).unwrap().params;
        for (count, factor) in [(1u32, 1u32), (2, 2), (16, 16), (1000, 16), (u32::MAX, 16)] {
            let params = table.spec(&PrimDef { count, ..site(5) }, 100, false).unwrap().params;
            assert_eq!(params.count, base.count.saturating_mul(factor), "count {count}");
            assert!((params.rate - base.rate * factor as f32).abs() < 1e-3, "count {count}");
        }
    }

    #[test]
    fn site_render_flags_pick_the_depth_test_of_the_exe_list() {
        // AddRP 0x4E60C0 routing x flush 0x4E9B80 ZENABLE (w5-fix-3)
        for (flags, tested) in [(0x101, true), (1, true), (5, true), (3, true), (0x201, false), (0x209, false), (0x205, false), (0x20D, true), (0x203, false), (0x303, true), (0x211, true), (0x301, true), (0x200, true)] {
            assert_eq!(rp_depth_tested(flags), tested, "flags {flags:#X}");
        }
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        // Sanctuary / Magnus disc (0x710400: mov 0, or 1, or 5) and Safety Wall column (0x71D066: 5): list +0x160, tested
        for id in [319, 318, 315] {
            assert!(table.spec(&old.effect(id).unwrap().prims[0], 9999, false).unwrap().params.depth_test, "effect {id}");
        }
        // a type 12 ring with `or 0x200` (0x709C0E) goes to +0xDC (ZENABLE 0); one without a store keeps the ctor's 1 (+0xD0)
        let flagged = PrimDef { fields: vec![("flags2".into(), FieldValue::Int(0x201))], ..site(12) };
        assert!(!table.spec(&flagged, 100, false).unwrap().params.depth_test);
        assert!(table.spec(&site(12), 100, false).unwrap().params.depth_test);
        // a run-time value keeps the preset's choice
        let expr = PrimDef { fields: vec![("flags2".into(), FieldValue::Expr)], ..site(12) };
        assert_eq!(table.spec(&expr, 100, false).unwrap().params.depth_test, table.presets[&ParticlePreset::GroundCircle].depth_test);
    }

    #[test]
    fn every_type_whose_render_passes_the_site_flags_has_rp_flags() {
        // w5-fix-3 audit 1 B1: the renders (dispatch [prim+0x1D0] -> 0x6AF620 / 0x6AF458) that push [prim+0x1C4] to the RP, directly or
        // via 0x6C3A10 / 0x6C4430 / 0x751160 (effect-render.md section 4). The rest push a constant (4, 9, 13, 14, 16, 153) or make no
        // RP call (3).
        let passes = [
            0, 5, 6, 7, 8, 12, 15, 21, 23, 24, 30, 31, 35, 38, 42, 43, 44, 45, 46, 54, 56, 58, 59, 60, 61, 62, 64, 68, 69, 82, 86, 88, 89, 92, 99,
            100, 108, 109, 132, 146, 149, 154, 159, 167, 172, 25, 39,
        ];
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        for (prim_type, entry) in &table.types {
            assert_eq!(entry.rp_flags, passes.contains(prim_type), "type {prim_type}");
        }
        // 0x7170B1 (type 5) ORs 200h into [prim+0x1C4] before the switch on [ebp+8] (0x7170DE: 0x201 -> +0xDC, ZENABLE 0, over the body),
        // then a case may store its own flags (w5-fix-5): Castling 570 (case 0) stores none and stays untested; Kaensin 634 (case 19,
        // 0x71772D) and Magenta Trap 739 (case 53, 0x717E20) store 1 and Wall of Thorn 912 (case 61, 0x717F30) stores 5: tested.
        let old = old_table(None);
        for (id, tested) in [(912, true), (739, true), (634, true), (570, false)] {
            let prim = &old.effect(id).unwrap().prims[0];
            assert_eq!((prim.site, prim.prim_type), (0x7170B1, Some(5)));
            assert_eq!(table.spec(prim, 1000, false).unwrap().params.depth_test, tested, "effect {id}");
        }
    }

    #[test]
    fn safety_wall_column_is_one_cell_wide() {
        // w3-f13: Safety Wall 315 (type 60, draw size 10) drew a 40-unit half-size quad (8 cells wide, hiding the characters in it).
        // Type 60's draw size is a column width unit: 10 = one cell (5 world units, half size 2.5), the preset size is scaled by
        // draw_size * draw_size_scale. Types without the field keep the plain factor.
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        let wall = &old.effect(315).unwrap().prims[0];
        assert_eq!(wall.field("draw_size"), Some(10.0));
        let spec = table.spec(wall, 9999, false).unwrap();
        assert_eq!(spec.preset, ParticlePreset::LightColumn);
        assert!((spec.params.size.0 - 2.5).abs() < 1e-4 && (spec.params.size.1 - 2.5).abs() < 1e-4, "{:?}", spec.params.size);
        assert!(spec.params.alpha.0 <= 150.0, "the characters inside stay visible");
        // a type without draw_size_scale: Fire Ball 24 type 5 draw size 1.3 multiplies the preset size as before
        assert_eq!(table.types[&5].draw_size_scale, 1.0);
        let fireball = old.effect(24).unwrap().prims.iter().find(|prim| prim.steps == Some((32, Some(32)))).unwrap();
        let plain = table.presets[&table.types[&5].preset].size.0;
        assert!((table.spec(fireball, 100, false).unwrap().params.size.0 - plain * 1.3).abs() < 1e-3);
    }

    #[test]
    fn warp_zone_sites_have_their_own_rows() {
        // fix-warp-portal rev 2: the four sites of EF_WARPZONE2 321 and its red twin 1185 (used by no other effect) are drawn by per-site rows
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        for (id, kept) in [(321, true), (1185, false)] {
            for prim in &old.effect(id).unwrap().prims {
                let preset = match prim.site {
                    0x7352E7 => ParticlePreset::WarpGround,
                    0x734593 => ParticlePreset::WarpCurtain,
                    0x734C3F => ParticlePreset::WarpCurtainInner,
                    0x73542B => ParticlePreset::GroundSparkle,
                    site => panic!("effect {id}: unexpected site {site:#X}"),
                };
                assert_eq!(table.preset_for(prim), Some(preset), "effect {id} site {:#X}", prim.site);
                let spec = table.spec_at(prim, 99_999_999, kept, prim.steps.map_or(0, |(first, _)| first), 0).unwrap();
                // the ground glow and the curtains stand for the host's life; the gated sparkle emits once per launch (kept host or not)
                assert_eq!(spec.persist, prim.site != 0x73542B, "effect {id} site {:#X}", prim.site);
                match prim.site {
                    // decoded: alpha_down.tga on the ground, radius 15 exe units (alpha = the exe 128 x the preset\'s shared gain 1.75)
                    0x7352E7 => assert_eq!((spec.textures, spec.params.alpha.0), (vec!["effect\\alpha_down.tga".to_owned()], 224.0)),
                    0x73542B => {
                        assert_eq!(spec.emit_steps, 1);
                        assert_eq!(spec.sprites, ["이팩트\\particle1.spr"]);
                    }
                    // decoded: 4 layers at each site (radius 2.5 .. 10 and 2.7 .. 10.2 exe units, 8 walls in all); 321 tints (170,170,255) / (100,100,255), 1185 red
                    site => {
                        let curtain = spec.params.curtain.as_ref().expect("a curtain");
                        assert_eq!(curtain.layers.len(), 4);
                        assert_eq!(spec.params.count as usize, curtain.layers.len());
                        let expected = match (id, site) {
                            (321, 0x734593) => (170, 170, 255),
                            (321, _) => (100, 100, 255),
                            _ => (255, 0, 0),
                        };
                        assert_eq!(spec.params.color, expected, "effect {id} site {site:#X}");
                    }
                }
            }
        }
    }

    #[test]
    fn only_the_warp_uses_the_curtain_shape() {
        // the curtain is a reusable shape, but no other preset or site draws it yet (custom skill effects come later)
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        for (preset, params) in &table.presets {
            let warp = matches!(preset, ParticlePreset::WarpCurtain | ParticlePreset::WarpCurtainInner);
            assert_eq!(params.curtain.is_some(), warp, "{preset:?}");
        }
    }

    #[test]
    fn kept_hosts_emit_per_launch_at_gated_sites() {
        // B1: a gated or skip-listed site of a kept host launches again at every gate step; it must not become a persistent emitter each time
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        for id in [171, 772] {
            let prim = &old.effect(id).unwrap().prims[0];
            assert!(!prim.gates.is_empty());
            let spec = table.spec_at(prim, 9999, true, 5, 0).unwrap();
            assert!(!spec.persist && spec.emit_steps == 1, "effect {id}");
        }
        // an ungated site of a kept host still persists (Ice Wall 74)
        assert!(table.spec(&old.effect(74).unwrap().prims[0], 250, true).unwrap().persist);
    }

    #[test]
    fn a_warp_stays_bounded_and_is_still_drawn_after_10000_steps() {
        // B1 + B2: run the kept host of 321 for 12000 steps (192 s) and count what is alive
        use cgmath::Point3;
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        let prims = &old.effect(321).unwrap().prims;
        let mut emitters: Vec<crate::world::ParticleEmitter> = Vec::new();
        let (mut most_emitters, mut most_particles) = (0, 0);
        for step in 0..12_000i64 {
            for prim in prims.iter().filter(|prim| prim.starts_at(step)) {
                let spec = table.spec_at(prim, 99_999_999, true, step, 0).unwrap();
                emitters.push(crate::world::ParticleEmitter::new(
                    spec.params,
                    Vec::new(),
                    None,
                    Point3::new(0.0, 0.0, 0.0),
                    spec.emit_steps,
                    table.per_emitter_cap,
                    &PARTICLES,
                    crate::world::EmitterLabel::default(),
                ));
            }
            emitters.iter_mut().for_each(crate::world::ParticleEmitter::tick);
            emitters.retain(|emitter| !emitter.is_done());
            most_emitters = most_emitters.max(emitters.len());
            most_particles = most_particles.max(emitters.iter().map(crate::world::ParticleEmitter::live).sum::<usize>());
        }
        assert!(most_emitters <= 12 && most_particles <= 60, "emitters {most_emitters}, particles {most_particles}");
        // the ground glow and the two curtain sites are still emitting, and their 1 + 4 + 4 particles are still there
        assert_eq!(emitters.iter().filter(|emitter| emitter.emitting()).count(), 3);
        assert!(emitters.iter().map(crate::world::ParticleEmitter::live).sum::<usize>() >= 1 + 4 + 4);
    }

    #[test]
    fn site_fields_of_old_effects_override_the_preset() {
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        // Fire Ball 24, type 5 at step 32: life 20, colour (246, 199, 76), alpha 180, offset y -15, draw size 1.3, fireball.spr.
        let fireball = old.effect(24).unwrap().prims.iter().find(|prim| prim.steps == Some((32, Some(32)))).unwrap();
        let spec = table.spec(fireball, 100, false).unwrap();
        let base = &table.presets[&ParticlePreset::SpriteParticle];
        assert_eq!(spec.preset, ParticlePreset::SpriteParticle);
        assert_eq!((spec.params.life, spec.params.color, spec.params.alpha.0, spec.params.height), (20, (246, 199, 76), 180.0, 15.0));
        assert!((spec.params.size.0 - base.size.0 * 1.3).abs() < 1e-4);
        assert!((spec.params.sprite_scale - base.sprite_scale * 1.3).abs() < 1e-4);
        assert_eq!(spec.sprites, ["이팩트\\fireball.spr"]);
        assert_eq!(spec.emit_steps, 1);
        // Fire Bolt 31, type 16 from step 12 on: the six 불화살 textures, emitting until the host's life 160 ends.
        let bolt = old.effect(31).unwrap().prims.iter().find(|prim| prim.prim_type == Some(16) && prim.steps == Some((12, None))).unwrap();
        let spec = table.spec(bolt, 160, false).unwrap();
        assert_eq!((spec.textures.len(), spec.emit_steps, spec.params.life, spec.params.height), (6, 148, 70, 60.0));
        // Sonic Blow 121, type 4 loads no file: the type's textures.
        let sonic = &old.effect(121).unwrap().prims[0];
        assert_eq!(table.spec(sonic, 40, false).unwrap().textures, table.types[&4].textures);
    }

    #[test]
    fn tuning_batch_types_resolve_with_the_sites_fields() {
        // w3-e3-4: (type, preset) of the 19 types added for the skills they complete.
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        let batch = [
            (59, ParticlePreset::RisingPillar), (43, ParticlePreset::Burst), (89, ParticlePreset::Ring), (23, ParticlePreset::GroundCircle),
            (153, ParticlePreset::RisingPillar), (8, ParticlePreset::SpriteParticle), (56, ParticlePreset::Burst), (42, ParticlePreset::Orbit),
            (54, ParticlePreset::Ring), (61, ParticlePreset::GroundCircle), (69, ParticlePreset::Burst), (24, ParticlePreset::Orbit),
            (167, ParticlePreset::SpriteParticle), (100, ParticlePreset::Burst), (3, ParticlePreset::Burst), (7, ParticlePreset::Orbit),
            (35, ParticlePreset::RisingPillar), (38, ParticlePreset::Beam), (44, ParticlePreset::Burst),
        ];
        for (prim_type, preset) in batch {
            assert_eq!(table.preset_for(&site(prim_type)), Some(preset), "type {prim_type}");
            let spec = table.spec(&site(prim_type), 100, false).unwrap();
            assert!(!spec.textures.is_empty(), "type {prim_type} has a fallback texture");
        }
        // every site of these types in the table resolves, and a site's own files replace the type's texture
        let signum = old.effect(40).unwrap();
        assert!(signum.prims.iter().all(|prim| matches!(prim.prim_type, Some(3 | 4)) && table.preset_for(prim) == Some(ParticlePreset::Burst)));
        let rows: Vec<_> = old.effects.iter().filter(|effect| effect.prims.iter().any(|prim| prim.prim_type == Some(56))).collect();
        assert!(!rows.is_empty());
        let chemical = rows.iter().flat_map(|effect| effect.prims.iter()).find(|prim| prim.prim_type == Some(56)).unwrap();
        let spec = table.spec(chemical, 100, false).unwrap();
        assert!(spec.textures.iter().all(|name| name.contains("line3")), "{:?}", spec.textures);
        // Steel Body 203 (type 35, 5 super textures in the site); Guard 336 (type 61, draw size 11 scales the preset's size)
        assert_eq!(table.spec(&old.effect(203).unwrap().prims[0], 100, false).unwrap().textures.len(), 5);
        let guard = table.spec(&old.effect(336).unwrap().prims[0], 100, false).unwrap();
        assert!((guard.params.size.1 - table.presets[&ParticlePreset::GroundCircle].size.1 * 11.0).abs() < 1e-3);
    }

    #[test]
    fn prim_types_25_and_39_have_a_preset_and_draw() {
        // D30 (w5-fix-7): the begin-spell circles of type 25 (render 0x6AE7F5 = 23 / 30 / 31) and the turning ground discs of type 39
        // (0x6AE541 -> 0x6A6EE0, update 0x6927A0: +6 degrees per tick) had no row and drew nothing.
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        for (id, texture) in [(56, "Magic_Green"), (59, "Magic_Violet"), (1664, "ring_yellow"), (1709, "ring_brown")] {
            let prim = old.effect(id).unwrap().prims.iter().find(|prim| prim.prim_type == Some(25)).unwrap();
            let spec = table.spec(prim, 40, false).unwrap();
            assert_eq!(spec.preset, ParticlePreset::GroundCircle, "effect {id}");
            assert!(spec.textures.iter().all(|name| name.contains(texture)) && !spec.textures.is_empty(), "effect {id}: {:?}", spec.textures);
            assert!(spec.params.depth_test, "effect {id}: flags 5 is the tested list +0x160");
        }
        // type 39 per kind (init 0x70FE00 / update 0x6927A0): (effect, kind, radius 0x468 in exe units, spin, pulse, swing)
        let kinds = [
            (242, 1, 7.0, 0.0, 3.0, 0.0),
            (404, 2, 12.0, 0.0, 1.0, 0.0),
            (671, 3, 10.0, 0.0, 3.0, 0.0),
            (672, 3, 10.0, 0.0, 3.0, 0.0),
            (822, 4, 12.0, 6.0, 3.0, 0.0),
            (825, 4, 12.0, 6.0, 3.0, 0.0),
            (828, 10, 30.0, 3.0, 0.0, 0.6),
            (828, 11, 28.0, 3.0, 0.0, 0.0),
            (828, 12, 20.0, 3.0, 0.0, 0.0),
        ];
        for (id, kind, radius, spin, pulse, swing) in kinds {
            let prim = old
                .effect(id)
                .unwrap()
                .prims
                .iter()
                .find(|prim| prim.prim_type == Some(39) && prim.field("0x40C") == Some(kind as f64))
                .unwrap_or_else(|| panic!("effect {id} kind {kind}"));
            let spec = table.spec(prim, 29999, false).unwrap();
            assert_eq!(spec.preset, ParticlePreset::GroundSpin, "effect {id}");
            assert!(spec.params.flat && spec.params.ring_segments == 0 && spec.persist && spec.params.depth_test, "effect {id}");
            let half = radius * 0.5 * std::f32::consts::FRAC_1_SQRT_2;
            assert!((spec.params.size.0 - half).abs() < 1e-4 && spec.params.size.0 == spec.params.size.1, "effect {id} kind {kind}: {:?}", spec.params.size);
            assert_eq!((spec.params.spin, spec.params.pulse, spec.params.swing), (spin, Some(pulse), swing), "effect {id} kind {kind}");
            assert_eq!(spec.textures.len(), 1, "effect {id}");
        }
        // the kinds are the caller's literals: nothing else is a type 39 row
        assert_eq!(old.effects.iter().flat_map(|effect| &effect.prims).filter(|prim| prim.prim_type == Some(39)).count(), kinds.len());
    }

    #[test]
    fn a_step_gated_site_starts_one_emitter_per_launch() {
        // Storm Gust 89 0x707FB9 (step % 29 == 0): each launch is one step long; a plain range keeps one emitter for its range.
        let old = old_table(None);
        let storm = &old.effect(89).unwrap().prims[0];
        let spec = table().spec_at(storm, 10_009, false, 58, 0).unwrap();
        assert_eq!(spec.emit_steps, 1);
        let bolt = old.effect(31).unwrap().prims.iter().find(|prim| prim.prim_type == Some(16) && prim.steps == Some((12, None))).unwrap();
        // the bolt site runs one round per hit (period 10) and one round without a count; Storm Gust stays a 1-step gate
        assert_eq!(table().spec_at(bolt, 160, false, 12, 3).unwrap().emit_steps, 30);
        assert_eq!(table().spec_at(bolt, 160, false, 12, 0).unwrap().emit_steps, 10);
    }

    #[test]
    fn fire_and_cold_bolt_sites_draw_one_aimed_arrow_per_hit() {
        // w3-f14: the sites 0x6E0300 (Fire Bolt 31) and 0x6E79EF (Cold Bolt 26) of prim type 16 use the BoltArrow preset; the same type
        // at other sites (Inc AGI 37 0x6E89FC) keeps the type's preset.
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        for (id, site, length, textures) in [(31, 0x6E0300, 14.0, 6), (26, 0x6E79EF, 11.5, 1)] {
            let bolt = old.effect(id).unwrap().prims.iter().find(|prim| prim.site == site).unwrap();
            assert_eq!(bolt.prim_type, Some(16));
            for hits in [1, 3, 10] {
                let spec = table.spec_at(bolt, 160, false, 12, hits).unwrap();
                assert_eq!(spec.preset, ParticlePreset::BoltArrow);
                assert_eq!(spec.emit_steps, hits * 10, "one bolt per hit, 10 steps apart");
                assert_eq!((spec.params.life, spec.params.height, spec.textures.len()), (70, 60.0, textures));
                assert!(spec.params.align && (spec.params.length - length).abs() < 1e-4, "length from 0x354: {}", spec.params.length);
            }
            // a damage packet that carries a huge count stays bounded
            assert_eq!(table.spec_at(bolt, 160, false, 12, u32::MAX).unwrap().emit_steps, MAX_REPEAT * 10);
        }
        let agi = old.effect(37).unwrap().prims.iter().find(|prim| prim.prim_type == Some(16)).unwrap();
        assert_eq!(table.preset_for(agi), Some(ParticlePreset::Beam));
        assert!(!table.spec_at(agi, 100, false, 0, 3).unwrap().params.align);
    }

    #[test]
    fn tuning_batch_coverage_counts() {
        // rows whose every prim site is gated and has a preset, without and with this batch's types (generated tables)
        let table = parse(ORIGINAL.as_bytes()).unwrap();
        let old = old_table(None);
        let batch = [59, 43, 89, 23, 153, 8, 56, 42, 54, 61, 69, 24, 167, 100, 3, 7, 35, 38, 44];
        let drawn = |skip: &[u32]| {
            old.effects
                .iter()
                .filter(|effect| {
                    !effect.prims.is_empty()
                        && effect.prims.iter().all(|prim| prim.steps.is_some() && table.preset_for(prim).is_some() && !prim.prim_type.is_some_and(|t| skip.contains(&t)))
                })
                .count()
        };
        let (before, after) = (drawn(&batch), drawn(&[]));
        println!("COVERAGE e3-4 rows drawn {before} -> {after}");
        // w3-e3-9 (decoded run-time gates + batch-2 presets): 500 rows drawn with the e3-4 batch types, 367 without them; w5-fix-7 (D30: rows for the prim types 25 and 39) adds 9 to both; fix-warp-portal (rows for the warp's sites: EF_WARPZONE2 321 and 1185) adds 2 to the second
        assert_eq!((before, after), (376, 511));
        // Aspersio, Triple Attack, Intimidate, Steel Body, Reflect Shield and Shield Boomerang are drawn
        for id in [86, 329, 227, 203, 252, 249] {
            assert!(crate::features::old_effects::prims_drawn(old.effect(id).unwrap()), "effect {id}");
        }
        assert!(!crate::features::old_effects::prims_drawn(old.effect(27).unwrap()), "Frost Diver keeps an ungated site");
    }

    #[test]
    fn modded_values_never_panic() {
        let mut prim = site(5);
        prim.steps = Some((i64::MAX, Some(i64::MIN)));
        prim.fields = vec![
            ("life".into(), FieldValue::Float(f64::INFINITY)),
            ("red".into(), FieldValue::Int(300)),
            ("green".into(), FieldValue::Float(f64::NAN)),
            ("blue".into(), FieldValue::Int(-1)),
            ("alpha".into(), FieldValue::Float(1e300)),
            ("offset_y".into(), FieldValue::Float(-1e300)),
            ("draw_size".into(), FieldValue::Int(i64::MAX)),
            ("frame_period".into(), FieldValue::Expr),
        ];
        let spec = table().spec(&prim, i64::MIN, false).unwrap();
        assert_eq!(spec.params.color, (44, 255, 255));
        assert_eq!(spec.emit_steps, 1);
        prim.steps = None;
        assert_eq!(table().spec(&prim, i64::MAX, false).unwrap().emit_steps, 10_000);
    }

    #[test]
    fn malformed_files_fall_back_and_mods_override() {
        let original = parse_or_original(None);
        for bytes in [&b""[..], b"(", b"(per_emitter_cap: 1, global_cap: 1, presets: {}, types: {})", b"\xff\xfe"] {
            let table = parse_or_original(Some(bytes));
            assert_eq!(table.types.len(), original.types.len());
        }
        let modded = br#"(per_emitter_cap: 999999, global_cap: 0, presets: {Burst: (count: 3, size: (9.0, 1.0))},
            types: {5: (preset: Burst), 77: (preset: Orbit), 78: (preset: Banana)})"#;
        // An unknown preset name makes the file invalid: the original is used.
        assert_eq!(parse_or_original(Some(modded)).types.len(), original.types.len());
        let modded = br#"(per_emitter_cap: 999999, global_cap: 0, presets: {Burst: (count: 3, size: (9.0, 1.0))},
            types: {5: (preset: Burst), 77: (preset: Orbit)})"#;
        let table = parse_or_original(Some(modded));
        assert_eq!((table.per_emitter_cap, table.global_cap), (MAX_PER_EMITTER, 1));
        assert_eq!(table.preset_for(&site(5)), Some(ParticlePreset::Burst));
        // Missing preset parameters take the emitter defaults; a type whose preset has no row is pending.
        assert_eq!(table.presets[&ParticlePreset::Burst].life, EmitterParams::default().life);
        assert_eq!(table.preset_for(&site(77)), None);
        assert_eq!(table.preset_for(&site(31)), None);
    }
}
