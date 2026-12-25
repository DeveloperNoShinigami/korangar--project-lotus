//! The exe-baked skill sound table (`data\korangar\exe\skill_sounds.ron`).
//!
//! kro_c1.exe plays the wav of a skill in three places: the packet handler of the skill (a sound played at once), the CEffect that the
//! packet handler launches (`CRagEffect::Process` plays a wav at an effect step; one step is one 16 ms tick) and the actor messages.
//! The table keeps exactly the values of the exe; the address of every entry is the exe address it was read from.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use korangar_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const FILE: &str = "data\\korangar\\exe\\skill_sounds.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/skill_sounds.ron");

/// Which packet handler of the exe the sound belongs to.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
pub enum Trigger {
    /// 0x8068E0: ZC_USE_SKILL (0x011A, 0x09CB), the skill was used on a target.
    Use,
    /// 0x884650: the skill hit launcher of ZC_NOTIFY_SKILL (0x01DE).
    Hit,
    /// 0x7FFB80: ZC_NOTIFY_GROUNDSKILL (0x0117).
    Ground,
}

/// The actor that hosts an effect (the sound is played at its position).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Actor {
    Caster,
    Target,
    /// The tile of a ground skill.
    Ground,
    /// The play call has the position 0,0,0 relative to the listener: not attenuated.
    Listener,
}

/// One wav of an effect (or of a packet handler when `step` is 0).
#[derive(Clone, Debug, Deserialize)]
pub struct Sound {
    /// First effect step the wav is played at (`[this+0x178]`).
    pub step: u32,
    /// The last step of a range (`None`: only `step`; the exe tests `step == first` unless it is a range).
    #[serde(default)]
    pub last: Option<u32>,
    /// Played again every this many steps (`step % every == 0`).
    #[serde(default)]
    pub every: Option<u32>,
    /// Played when a random number modulo this value is 0.
    #[serde(default)]
    pub chance: Option<u32>,
    /// The wav below `data\wav`.
    pub wav: String,
    /// The range argument of the play call 0x90E8A0.
    pub range: f32,
    /// Exe address of the play call (provenance for readers of the file).
    #[allow(dead_code)]
    pub addr: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EffectSounds {
    pub id: u32,
    /// Life of the effect in steps (the periodic sounds stop with it).
    #[serde(default)]
    pub life: Option<u32>,
    pub sounds: Vec<Sound>,
}

/// What a skill packet handler does for one skill: an effect it launches and the sounds it plays itself.
#[derive(Clone, Debug, Deserialize)]
pub struct SkillRule {
    pub skill: u32,
    pub trigger: Trigger,
    #[serde(default)]
    pub effects: Vec<(u32, Actor)>,
    /// Effects of the new effect system (CEffectMgr::Launch 0x96ACA0, effect lists of skilleffectinfolist.lub).
    #[serde(default)]
    pub new_effects: Vec<(u32, Actor)>,
    #[serde(default)]
    pub sounds: Vec<(Actor, Sound)>,
    /// Exe address of the launch / play call (provenance for readers of the file).
    #[allow(dead_code)]
    pub addr: u32,
}

/// What the skill-unit actor (0x8A18F0, message 0x2D) does for one unit id: a sound at once and the graphics id [actor+0x404].
#[derive(Clone, Debug, Deserialize)]
pub struct UnitRule {
    pub unit: u32,
    #[allow(dead_code)]
    #[serde(default)]
    pub gfx: Option<u32>,
    #[serde(default)]
    pub sounds: Vec<(Actor, Sound)>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkillSoundTable {
    /// Milliseconds of one effect step.
    pub step_ms: u64,
    pub effects: Vec<EffectSounds>,
    pub skills: Vec<SkillRule>,
    #[serde(default)]
    pub units: Vec<UnitRule>,
}

/// One sound to play: when, where and what.
#[derive(Clone, Debug, PartialEq)]
pub struct Scheduled {
    pub delay: Duration,
    pub actor: Actor,
    pub wav: String,
    pub range: f32,
    pub chance: Option<u32>,
}

/// An effect id that a skill packet launches (drawn by the effect registry / the prim engine, not by this module).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Launch {
    pub id: u32,
    pub actor: Actor,
    /// True: id of the new effect system (0x96ACA0); false: old CEffect id (0x74BF80 / 0x772740).
    pub new_system: bool,
}

/// A modded table cannot queue more repeats of one periodic sound than this (the shipped data needs 8).
const MAX_REPEATS: u32 = 1024;
/// A modded table cannot delay a sound longer than this (keeps `Instant + Duration` far from overflow).
const MAX_DELAY: Duration = Duration::from_secs(3600);

/// `steps` effect steps as a delay, without overflow.
fn delay(step_ms: u64, steps: u32) -> Duration {
    Duration::from_millis(step_ms.saturating_mul(u64::from(steps))).min(MAX_DELAY)
}

static TABLE: OnceLock<Indexed> = OnceLock::new();

pub struct Indexed {
    pub table: SkillSoundTable,
    effects: HashMap<u32, usize>,
}

/// Loads `data\korangar\exe\skill_sounds.ron` (once, at start-up). A missing or broken file falls back to the embedded original.
pub fn load(game_file_loader: &GameFileLoader) {
    let _ = TABLE.set(index(parse_or_original(game_file_loader.get(FILE).ok().as_deref())));
}

pub fn table() -> &'static Indexed {
    TABLE.get_or_init(|| index(parse_or_original(None)))
}

pub(super) fn parse(bytes: &[u8]) -> Option<SkillSoundTable> {
    let table: SkillSoundTable = ron::de::from_bytes(bytes).ok()?;
    (table.step_ms > 0).then_some(table)
}

pub(super) fn parse_or_original(bytes: Option<&[u8]>) -> SkillSoundTable {
    bytes
        .and_then(parse)
        .unwrap_or_else(|| parse(ORIGINAL.as_bytes()).expect("the shipped skill_sounds.ron is valid"))
}

pub(super) fn index(table: SkillSoundTable) -> Indexed {
    let effects = table.effects.iter().enumerate().map(|(index, effect)| (effect.id, index)).collect();
    Indexed { table, effects }
}

impl Indexed {
    /// The sounds a skill unit plays when it appears (Actor::Ground = at the unit tile).
    pub fn unit_sounds(&self, unit_id: u32) -> Vec<Scheduled> {
        let step_ms = self.table.step_ms;
        let mut out = Vec::new();
        for rule in self.table.units.iter().filter(|rule| rule.unit == unit_id) {
            out.extend(rule.sounds.iter().map(|(actor, sound)| Scheduled {
                delay: delay(step_ms, sound.step),
                actor: *actor,
                wav: sound.wav.clone(),
                range: sound.range,
                chance: sound.chance,
            }));
        }
        out
    }

    /// Every effect that the trigger of skill_id launches, in exe order.
    pub fn launches(&self, trigger: Trigger, skill_id: u32) -> Vec<Launch> {
        let mut out = Vec::new();
        for rule in self.table.skills.iter().filter(|rule| rule.skill == skill_id && rule.trigger == trigger) {
            out.extend(rule.effects.iter().map(|&(id, actor)| Launch { id, actor, new_system: false }));
            out.extend(rule.new_effects.iter().map(|&(id, actor)| Launch { id, actor, new_system: true }));
        }
        out
    }

    /// Every sound that `trigger` of `skill_id` plays, with the delay after the packet.
    pub fn schedule(&self, trigger: Trigger, skill_id: u32) -> Vec<Scheduled> {
        let step_ms = self.table.step_ms;
        let mut out = Vec::new();
        for rule in self.table.skills.iter().filter(|rule| rule.skill == skill_id && rule.trigger == trigger) {
            for (actor, sound) in &rule.sounds {
                out.push(Scheduled {
                    delay: delay(step_ms, sound.step),
                    actor: *actor,
                    wav: sound.wav.clone(),
                    range: sound.range,
                    chance: sound.chance,
                });
            }
            for (effect, actor) in &rule.effects {
                let Some(effect) = self.effects.get(effect).map(|index| &self.table.effects[*index]) else {
                    continue;
                };
                for sound in &effect.sounds {
                    // A range plays once at its first step; a periodic sound repeats until the effect ends.
                    let last = match (sound.every, effect.life) {
                        (Some(_), Some(life)) => life,
                        _ => sound.last.map_or(sound.step, |_| sound.step),
                    };
                    let every = sound.every.unwrap_or(u32::MAX).max(1);
                    let mut at = sound.step;
                    let mut repeats = 0;
                    while at <= last && repeats < MAX_REPEATS {
                        repeats += 1;
                        out.push(Scheduled {
                            delay: delay(step_ms, at),
                            actor: *actor,
                            wav: sound.wav.clone(),
                            range: sound.range,
                            chance: sound.chance,
                        });
                        match at.checked_add(every) {
                            Some(next) => at = next,
                            None => break,
                        }
                    }
                }
            }
        }
        out.sort_by_key(|scheduled| scheduled.delay);
        out
    }
}
