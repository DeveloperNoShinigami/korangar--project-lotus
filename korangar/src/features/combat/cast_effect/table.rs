//! The exe-baked cast effect tables of kro_c1.exe (`data\korangar\exe\cast_effect.ron`, exe facts in
//! `work\phase2\exe-facts\cast-effect.md`). A missing or invalid file (a broken mod layer) falls back to the shipped original.

use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use mlua::Lua;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const FILE: &str = "data\\korangar\\exe\\cast_effect.ron";
const SKILL_ID: &str = "data\\luafiles514\\lua files\\skillinfoz\\skillid.lub";
const EFFECT_ID: &str = "data\\luafiles514\\lua files\\skilleffectinfo\\effectid.lub";
const ACTOR_STATE: &str = "data\\luafiles514\\lua files\\skilleffectinfo\\actorstate.lub";
const EFFECT_INFO_LIST: &str = "data\\luafiles514\\lua files\\skilleffectinfo\\skilleffectinfolist.lub";
/// The shipped original values.
const ORIGINAL: &str = include_str!("../../../../archive/data/korangar/exe/cast_effect.ron");

#[derive(Clone, Copy, Debug, Deserialize)]
pub enum SkillRing {
    /// The ring chosen by the skill element (0x8797A0 switch 0x87A39C).
    Element,
    /// Always this effect id.
    Fixed(u32),
}

#[derive(Debug, Deserialize)]
pub struct EffectDef {
    pub id: u32,
    pub kind: u32,
    #[serde(default)]
    pub mode_byte: u32,
    pub texture: String,
    pub mode: u32,
    pub size: i32,
    /// Animated textures (bubble rings 144 / 149): `texture` holds a `{}` that is replaced by 01..N, the frame is the group tick % N.
    #[serde(default)]
    pub frames: u32,
    /// A fixed particle life in ticks instead of the life of the cast.
    #[serde(default)]
    pub life: Option<i32>,
    /// Group amplitudes (type 144 / 149) when they differ from the pulse defaults.
    #[serde(default)]
    pub amplitudes: Option<Vec<f32>>,
    /// Group tilts (type 149) and the ring radius.
    #[serde(default)]
    pub tilts: Option<Vec<i32>>,
    #[serde(default)]
    pub radius: Option<f32>,
    /// Type 149 draws every segment twice: once plain (colour mode 0) and once in `mode` with the alpha times `alpha_scale`.
    #[serde(default)]
    pub base_pass: bool,
    #[serde(default = "one")]
    pub alpha_scale: i32,
    /// Type 139 (0x6C8E80): the [0x318] colour mode cycles through these by the group tick % 100 (4 steps of 25); empty = fixed `mode`.
    #[serde(default)]
    pub cycle: Vec<u32>,
}

fn one() -> i32 {
    1
}

impl EffectDef {
    /// The texture of a frame (0 for a single texture).
    pub fn texture_name(&self, frame: u32) -> String {
        self.texture.replace("{}", &format!("{:02}", frame + 1))
    }
}

#[derive(Debug, Deserialize)]
pub struct LockOnDef {
    pub texture: String,
    pub life: u32,
    pub half_size: f32,
    pub shrink_until_age: u32,
    pub small_half_size: f32,
    pub yaw: Vec<f32>,
    pub yaw_step: f32,
    pub roll: f32,
    pub height: f32,
    pub rgb: (i32, i32, i32),
    pub alpha: u8,
}

#[derive(Debug, Deserialize)]
pub struct ScopeDef {
    pub texture: String,
    pub extra: i32,
    pub alpha_base: f32,
    pub alpha_swing: f32,
    pub turn_total: f32,
    /// (skill, texture, alpha scale): the textures 0x8A00A0 picks for a few skills.
    #[serde(default)]
    pub textures: Vec<(u32, String, f32)>,
}

/// The disc of EF_BASH (particle type 4).
#[derive(Debug, Deserialize)]
pub struct DiscDef {
    pub texture: String,
    pub life: i32,
    pub fade_start: i32,
    pub max_alpha: f32,
    pub rate: f32,
    pub radius: f32,
    pub inner: f32,
    pub height: f32,
    pub segments: u32,
    pub step: f32,
    pub u_step: f32,
}

/// (modulus, add, divisor): the value is (rand % modulus + add) / divisor.
pub type Roll = (u32, u32, f32);

/// The rays of EF_BASH (particle type 3).
#[derive(Debug, Deserialize)]
pub struct RayDef {
    pub texture: String,
    pub count: u32,
    pub life: i32,
    pub fade_start: i32,
    pub max_alpha: f32,
    pub rate: f32,
    pub height: f32,
    pub angle: Roll,
    pub half_width: Roll,
    pub spin: Roll,
    pub spin_decay: f32,
    pub length: Roll,
    pub growth: Roll,
}

#[derive(Debug, Deserialize)]
pub struct BashDef {
    pub sound: String,
    pub disc: DiscDef,
    pub ray: RayDef,
}

/// The begin effect id of a skill without a table entry (the default of 0x8797A0).
pub const BASH: u32 = 16;

/// The deliberately undrawn effects, pinned as data (exe-facts cast-effect.md has the reasons).
// Data only: the unit test pins it, nothing reads it at run time.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct EnginePending {
    /// Begin effect ids with bespoke particle code.
    pub begin_effects: Vec<u32>,
    /// Begin effect ids whose circle part (particle type 161) is not drawn.
    pub circles: Vec<u32>,
    /// Skills with extras in 0x7EF530 / 0x7EF710 (Lua EffectTool engine or old CEffect particle types).
    pub extras: Vec<u32>,
    /// Begin effect ids no cast can reach or whose handler draws nothing.
    pub unreachable: Vec<u32>,
}

/// Where a skill packet launches a registry effect (exe-facts cast-effect.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum LaunchStage {
    /// 0x7EF530, on the caster.
    Caster,
    /// 0x7EF530, on the target.
    Target,
    /// 0x7EF710 after the lock-on, on the target.
    AfterLockOn,
}

#[derive(Debug, Deserialize)]
pub struct CastEffectTable {
    pub element_rings: Vec<(u32, u32)>,
    pub element_default: u32,
    pub effects: Vec<EffectDef>,
    pub min_life: Vec<(u32, i32)>,
    pub ring_groups: Vec<(i32, i32, f32, f32, i32, i32)>,
    pub ring_group3: Vec<(u32, i32, i32)>,
    pub pulse_phases: Vec<i32>,
    pub pulse_alpha_add: Vec<i32>,
    pub pulse_amplitudes: Vec<(u32, Vec<f32>)>,
    pub pulse_default_amplitudes: Vec<f32>,
    pub pulse_radius: f32,
    pub pulse_tilt: i32,
    pub sound: String,
    pub sound_range: f32,
    pub colors: Vec<(u32, u8, u8, u8, i32, bool)>,
    pub lock_on: LockOnDef,
    pub scope: ScopeDef,
    pub scope_sizes: Vec<(u32, i32)>,
    pub scope_default_size: i32,
    pub skills: Vec<(u32, SkillRing, u32)>,
    pub lua_begin: Vec<(u32, u32)>,
    /// Skills 0x7EF530 still shows with a cast delay of 0 (Asura Strike 0x10F, 0x1453).
    pub instant_cast: Vec<u32>,
    pub other_effects: Vec<(u32, u32, u32)>,
    /// Begin effects that are an STR file.
    #[serde(default)]
    pub str_effects: Vec<(u32, String)>,
    /// Begin effects that only play the begin sound.
    #[serde(default)]
    pub sound_only: Vec<u32>,
    /// Skills 0x7EBD40 returns early for (0x3E, 0x39): no begin effect, and 0x7EB756 sends them no cast bar (msg 0x52). The caster turn and
    /// the target lock-on of 0x7EF710 still run.
    #[serde(default)]
    pub skip_begin: Vec<u32>,
    /// Registry effect ids a skill packet launches: (skill, stage, ids).
    #[serde(default)]
    pub registry_launches: Vec<(u32, LaunchStage, Vec<u32>)>,
    /// What is deliberately not drawn (engine packages, unreachable ids).
    #[serde(default)]
    #[cfg_attr(not(test), allow(dead_code))]
    pub engine_pending: EnginePending,
    pub no_effect: Vec<u32>,
    pub bash: BashDef,
}

static TABLE: OnceLock<CastEffectTable> = OnceLock::new();

/// Loads `data\korangar\exe\cast_effect.ron` (once, at start-up).
pub fn load(game_file_loader: &GameFileLoader) {
    let mut table = parse_or_original(game_file_loader.get(FILE).ok().as_deref());
    // 0x875350 HaveSkillEffectInfo / GetBeginEffectID: the begin effect ids come from the client's Lua at run time (mods can change
    // them); the table of the .ron is the fallback when the files cannot be read.
    if let Ok(begin) = lua_begin(&|file| game_file_loader.get(file).ok()) {
        table.lua_begin = begin;
    }
    let _ = TABLE.set(table);
}

fn lua_begin(loader: &dyn Fn(&str) -> Option<Vec<u8>>) -> mlua::Result<Vec<(u32, u32)>> {
    let read = |state: &Lua, file: &str| -> mlua::Result<()> {
        let data = loader(file).ok_or_else(|| mlua::Error::runtime(format!("missing {file}")))?;
        state.load(&data).exec()
    };
    let state = Lua::new();
    // A name the Lua files do not define reads as 0 instead of failing the whole file.
    state.load("ACTOR_STATE = setmetatable({}, { __index = function() return 0 end })").exec()?;
    let _ = read(&state, ACTOR_STATE);
    read(&state, SKILL_ID)?;
    read(&state, EFFECT_ID)?;
    read(&state, EFFECT_INFO_LIST)?;
    let list: mlua::Table = state.globals().get("SKILL_EFFECT_INFO_LIST")?;
    let mut begin = Vec::new();
    for pair in list.pairs::<u32, mlua::Table>() {
        let Ok((skill, info)) = pair else { continue };
        if let Ok(Some(effect)) = info.get::<Option<u32>>("beginEffectID") {
            begin.push((skill, effect));
        }
    }
    begin.sort_unstable();
    Ok(begin)
}

pub(super) fn parse(bytes: &[u8]) -> Option<CastEffectTable> {
    let table: CastEffectTable = ron::de::from_bytes(bytes).ok()?;
    // A table the models cannot run on is as good as a broken one.
    (table.ring_groups.len() == 4
        && table.pulse_phases.len() == 4
        && table.pulse_alpha_add.len() == 4
        && table.pulse_default_amplitudes.len() == 4
        && table.pulse_amplitudes.iter().all(|(_, amplitudes)| amplitudes.len() == 4)
        && table.lock_on.yaw.len() == 2)
        .then_some(table)
}

fn parse_or_original(bytes: Option<&[u8]>) -> CastEffectTable {
    bytes
        .and_then(parse)
        .unwrap_or_else(|| parse(ORIGINAL.as_bytes()).expect("the shipped cast_effect.ron is valid"))
}

pub fn table() -> &'static CastEffectTable {
    TABLE.get_or_init(|| parse_or_original(None))
}

impl CastEffectTable {
    /// The registry effect ids `skill_id` launches at `stage` (0x7EF530 / 0x7EF710).
    pub fn registry_launches(&self, skill_id: u32, stage: LaunchStage) -> impl Iterator<Item = u32> + '_ {
        self.registry_launches
            .iter()
            .filter(move |(skill, at, _)| *skill == skill_id && *at == stage)
            .flat_map(|(_, _, ids)| ids.iter().copied())
    }

    /// 0x7EBD40 returns early for these skills: no begin effect (and no cast bar, 0x7EB756).
    pub fn skips_begin(&self, skill_id: u32) -> bool {
        self.skip_begin.contains(&skill_id)
    }

    /// 0x8797A0: the begin effect id of a skill and element (`None` when the function returns -1). A Lua entry wins, then the
    /// per-skill tables, and every other skill starts EF_BASH.
    pub fn begin_effect(&self, skill_id: u32, element: u32) -> Option<u32> {
        if let Some((_, id)) = self.lua_begin.iter().find(|(skill, _)| *skill == skill_id) {
            return Some(*id);
        }
        if let Some((_, ring, _)) = self.skills.iter().find(|(skill, ..)| *skill == skill_id) {
            return Some(match ring {
                SkillRing::Fixed(id) => *id,
                SkillRing::Element => self
                    .element_rings
                    .iter()
                    .find(|(property, _)| *property == element)
                    .map_or(self.element_default, |(_, id)| *id),
            });
        }
        if self.no_effect.contains(&skill_id) {
            return None;
        }
        if let Some((_, id, _)) = self.other_effects.iter().find(|(skill, ..)| *skill == skill_id) {
            return Some(*id);
        }
        Some(BASH)
    }

    /// The begin effect when it is one of the rings.
    #[cfg(test)]
    pub fn ring_effect(&self, skill_id: u32, element: u32) -> Option<u32> {
        self.begin_effect(skill_id, element).filter(|id| self.is_ring(*id))
    }

    /// 0x7EF530 returns 1 for a cast delay of 0 (0x7EB5F0 then skips the whole cast effect), except for these skills.
    pub fn shows_cast_effect(&self, skill_id: u32, cast_time: u32) -> bool {
        cast_time != 0 || self.instant_cast.contains(&skill_id)
    }

    pub fn is_ring(&self, id: u32) -> bool {
        self.effects.iter().any(|effect| effect.id == id)
    }

    pub fn min_life(&self, kind: u32) -> i32 {
        self.min_life.iter().find(|(k, _)| *k == kind).map_or(0, |(_, life)| *life)
    }

    /// 0x89B2B0 plus the (size + 2) square of 0x8A00A0.
    pub fn scope_cells(&self, skill_id: u32) -> i32 {
        let size = self
            .scope_sizes
            .iter()
            .find(|(skill, _)| *skill == skill_id)
            .map_or(self.scope_default_size, |(_, size)| *size);
        // A size of -2 (skills 736, 2447, 2449) cancels the extra: no cells.
        (size + self.scope.extra).max(0)
    }

    /// The ground scope texture and alpha scale of a skill (0x8A02CA).
    pub fn scope_texture(&self, skill_id: u32) -> (&str, f32) {
        self.scope
            .textures
            .iter()
            .find(|(skill, ..)| *skill == skill_id)
            .map_or((self.scope.texture.as_str(), 1.0), |(_, texture, scale)| (texture.as_str(), *scale))
    }

    pub fn str_effect(&self, id: u32) -> Option<&str> {
        self.str_effects.iter().find(|(effect, _)| *effect == id).map(|(_, file)| file.as_str())
    }

    /// 0x6C4430: colour and blend for a mode (white, alpha blended when the mode is not listed).
    pub fn color(&self, mode: u32) -> ([u8; 3], Option<u8>, bool) {
        self.colors
            .iter()
            .find(|(m, ..)| *m == mode)
            .map_or(([255; 3], None, false), |(_, r, g, b, alpha, additive)| {
                ([*r, *g, *b], (*alpha >= 0).then_some(*alpha as u8), *additive)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_table_parses_and_selects_by_element() {
        let table = parse(ORIGINAL.as_bytes()).expect("shipped table");
        // Fire Bolt (19): the ring follows the element (fire 3 -> 55, wind 4 -> 57, neutral -> 12).
        assert_eq!(table.ring_effect(19, 3), Some(55));
        assert_eq!(table.ring_effect(19, 4), Some(57));
        assert_eq!(table.ring_effect(19, 0), Some(12));
        assert_eq!(table.ring_effect(19, 9), Some(12));
        // Bash (5) resolves to another effect (16): no ring.
        assert_eq!(table.ring_effect(5, 0), None);
        // Fire Wall (18) is a 3 + 2 cell scope? the default size is used when the skill is not listed.
        assert_eq!(table.scope_cells(0x7FFF), table.scope_default_size + table.scope.extra);
        assert_eq!(table.scope_cells(0x11), 5 + table.scope.extra);
        // Brandish Spear (57) and Bowling Bash (62) skip the begin effect only.
        assert!(table.skips_begin(57) && table.skips_begin(62) && !table.skips_begin(19));
        // Instant casts show nothing except Asura Strike.
        assert!(!table.shows_cast_effect(28, 0));
        assert!(table.shows_cast_effect(28, 1000));
        assert!(table.shows_cast_effect(271, 0));
        // Size -2 draws no cells.
        assert_eq!(table.scope_cells(736), 0);
    }

    #[test]
    fn begin_effects_come_from_the_lua_files() {
        let files = |file: &str| -> Option<Vec<u8>> {
            Some(match file {
                SKILL_ID => b"SKID = { A = 5, B = 19 }".to_vec(),
                EFFECT_ID => b"EFID = { EF_X = 441, EF_Y = 55 }".to_vec(),
                EFFECT_INFO_LIST => b"SKILL_EFFECT_INFO_LIST = { [SKID.A] = { beginMotionType = ACTOR_STATE.ST_X, beginEffectID = EFID.EF_X }, [SKID.B] = { waveFileName = \"w\" } }".to_vec(),
                _ => return None,
            })
        };
        assert_eq!(lua_begin(&files).unwrap(), vec![(5, 441)]);
        // A missing file keeps the shipped table.
        assert!(lua_begin(&|_| None).is_err());
    }

    #[test]
    fn round_two_begin_effects_are_drawn_or_listed() {
        let table = parse(ORIGINAL.as_bytes()).expect("shipped table");
        assert_eq!(table.ring_effect(2213, 0), Some(1418));
        assert_eq!(table.begin_effect(57, 0).and_then(|id| table.str_effect(id)), Some("Brandish2.str"));
        assert!(table.sound_only.contains(&table.begin_effect(397, 0).unwrap()));
        assert_eq!(table.scope_texture(5278).1, 0.6);
        assert_eq!(table.scope_texture(5).1, 1.0);
        assert_eq!(table.color(48).0, [80, 20, 20]);
        // Type 139 cycles its mode.
        let cycle = table.effects.iter().find(|effect| effect.id == 805).unwrap();
        assert_eq!(cycle.cycle, vec![4, 6, 7, 8]);
        // The begin effects that still draw nothing (bespoke particle code or no handler, see exe-facts cast-effect.md).
        let pending = &table.engine_pending;
        assert_eq!(pending.begin_effects, vec![328, 343, 573, 574, 575, 882, 1286, 1656]);
        assert_eq!(pending.circles, vec![831]);
        assert_eq!(pending.extras, vec![2204, 2259, 5203]);
        // The registry effects the exe launches for the special skills (0x7EF530 / 0x7EF710).
        assert_eq!(table.registry_launches(5203, LaunchStage::Target).collect::<Vec<_>>(), vec![1711, 1712]);
        assert_eq!(table.registry_launches(2202, LaunchStage::AfterLockOn).collect::<Vec<_>>(), vec![1589, 1590]);
        assert_eq!(table.registry_launches(5241, LaunchStage::Caster).collect::<Vec<_>>(), vec![1988]);
        assert_eq!(table.registry_launches(1714, LaunchStage::AfterLockOn).count(), 0);
        assert_eq!(table.registry_launches(5203, LaunchStage::Caster).count(), 0);
        assert_eq!(pending.unreachable, vec![43, 826, 2184]);
        let mut undrawn: Vec<u32> = table
            .other_effects
            .iter()
            .map(|(_, id, _)| *id)
            .filter(|id| !table.is_ring(*id) && table.str_effect(*id).is_none() && !table.sound_only.contains(id))
            .collect();
        undrawn.sort_unstable();
        undrawn.dedup();
        let mut pinned: Vec<u32> = pending.begin_effects.iter().chain(&pending.unreachable).copied().collect();
        pinned.sort_unstable();
        // every begin id that draws nothing is pinned, and every pinned id really draws nothing
        assert_eq!(undrawn, pinned);
    }

    #[test]
    fn broken_data_falls_back_to_the_original() {
        let table = parse_or_original(Some(b"(not ron"));
        assert!(table.effects.len() >= 9);
        let table = parse_or_original(Some(b"()"));
        assert!(table.effects.len() >= 9);
    }
}
