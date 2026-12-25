//! The exe-baked tables that decide what an actor is (kro_c1.exe), read from `data\korangar\exe\entity_type.ron`
//! through the game file loader so that any archive layer can override them (coordinator ruling 2026-10-14). The file
//! next to the sources holds the original values and their exe addresses; without a loaded file the same values are
//! built in.

use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use ragnarok_packets::JobId;
use serde::Deserialize;

use super::EntityType;
use crate::graphics::Color;
use crate::loaders::GameFileLoader;

const PATH: &str = "data\\korangar\\exe\\entity_type.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/entity_type.ron");

#[derive(Debug, Deserialize)]
pub struct EntityTypeExe {
    pub warp_job: u16,
    pub npc_object_types: Vec<u8>,
    pub pc_jobs: Vec<(u16, u16)>,
    pub npc_jobs: Vec<(u16, u16)>,
    pub monster_jobs: Vec<(u16, u16)>,
    pub pet_object_type: u8,
    pub summon_jobs: Vec<(u16, u16)>,
    pub summon_object_types: Vec<u8>,
    pub homunculus_jobs: Vec<(u16, u16)>,
    pub no_body_jobs: Vec<u16>,
    pub box_only_jobs: Vec<u16>,
    /// Pixels at 640 pixels window width.
    pub pick_box_minimum: u32,
    /// (first job, last job, folder below `data\sprite`), first match wins.
    pub sprite_folders: Vec<(u16, u16, String)>,
    pub sprite_folder_default: String,
    /// COLORREF 0x00BBGGRR.
    pub name_color_npc: u32,
    pub name_color_monster: u32,
    pub name_color_default: u32,
}

/// What the mouse does with an actor: the pick class of the registration 0x75F780 and, in class 0, the order of the
/// mouse handler 0x77BE70 (job 45, IsNpc, monster job, player job).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Pick {
    /// Class 0, job 45: warp cursor 7; a click walks to the ground cell under the mouse.
    Warp,
    /// Class 0, IsNpc: talk cursor 1; a click sends CZ_CONTACTNPC 0x0090 (0x77C5EA).
    Talk,
    /// Class 0, monster job: attack cursor; a click attacks (0x77C62B).
    Attack,
    /// Class 0, player job: the player path 0x77CB47 (no click action in this client).
    Player,
    /// Class 3 (object type 7): cursor 0 (0x77C428), a click sends nothing (0x77CF12).
    Pet,
    /// Class 4 (summon jobs or object types): attack only under [`Pick::summon_click_attacks`].
    Summon { homunculus: bool },
    /// Class 0 matching nothing: cursor 0, no action.
    None,
}

/// What the class-4 decisions read besides the actor.
#[derive(Copy, Clone, Default, Debug)]
pub struct SummonContext {
    /// World +0x48 (0x01D6 map types 5, 6, 0x13).
    pub pvp: bool,
    /// World +0x4C (0x099B flag bit 2, 0x01D6 map types 8, 0x12).
    pub gvg: bool,
    /// [0x1138CC4]: map property 0x10 = 0x099B flag bit 4 (0x7AF393 / 0x7AF3E1).
    pub property_16: bool,
    /// Shift held (GetAsyncKeyState(VK_SHIFT) of the class-4 click).
    pub shift: bool,
}

impl SummonContext {
    /// World +0x48 is the guild state's `unknown_name_map`, world +0x4C its `emblem_map`.
    pub fn new(guild: &crate::features::guild::GuildState, shift: bool) -> Self {
        Self {
            pvp: guild.unknown_name_map,
            gvg: guild.emblem_map,
            property_16: guild.map_property_16,
            shift,
        }
    }
}

impl Pick {
    /// Class-4 hover (0x77C43A..0x77C510): cursor 5 (attack) on a PvP or property-16 map. On a GvG map the owner's
    /// guild decides (owner actor+0x2F0, 0x883E80, 0x66C5F0); the owner is not known here (unproven source), which the
    /// exe treats like an owner not found: cursor 0. The own-summon cursor 0xB needs the armed skill 0xE7.
    pub fn summon_attack_cursor(context: SummonContext) -> bool {
        !context.gvg && (context.pvp || context.property_16)
    }

    /// Class-4 click (0x77CF6A..0x77D0B5), sending 0x779CF0(gid, 1) = the attack request of a monster click.
    /// Homunculus jobs: only on a PvP, GvG or property-16 map (the own homunculus, session+0x519C, is not modelled).
    /// Others: Shift, the actor's PK mode ([pick+0x24] = actor+0x2CC) or any of those map flags.
    pub fn summon_click_attacks(homunculus: bool, pk_mode: bool, context: SummonContext) -> bool {
        let map = context.pvp || context.gvg || context.property_16;
        match homunculus {
            true => map,
            false => map || pk_mode || context.shift,
        }
    }
}

impl Pick {
    /// The mouse handler returns 0 or 2 for this click, so 0x77A380 walks to the ground cell under the mouse (walk
    /// check 0x77AA7B..0x77AA85): warp 2 (0x77AF54), pet 0 (0x77CF12..0x77CF1D), class 4 without an attack 0 (0x77D0C8)
    /// or the pass-through value (0x77D0C5).
    pub fn click_walks(self, pk_mode: bool, context: SummonContext) -> bool {
        match self {
            Pick::Warp | Pick::Pet => true,
            Pick::Summon { homunculus } => !Pick::summon_click_attacks(homunculus, pk_mode, context),
            _ => false,
        }
    }
}

fn in_ranges(ranges: &[(u16, u16)], job: u16) -> bool {
    ranges.iter().any(|&(first, last)| (first..=last).contains(&job))
}

fn colorref(value: u32) -> Color {
    Color::rgb_u8(value as u8, (value >> 8) as u8, (value >> 16) as u8)
}

impl EntityTypeExe {
    /// IsNpc 0x890430: object type 1, 6 or 12, else the NPC job ranges.
    pub fn is_npc(&self, job_id: JobId, object_type: u8) -> bool {
        self.npc_object_types.contains(&object_type) || in_ranges(&self.npc_jobs, job_id.0)
    }

    /// The body the exe builds: the factory 0x777890 makes a player body from a player job alone (also with an NPC
    /// object type); CNpc draws no body for the no-body and box-only jobs (0x82B4E0).
    pub fn entity_type(&self, job_id: JobId, object_type: u8) -> EntityType {
        let job = job_id.0;
        if job == self.warp_job {
            EntityType::Warp
        } else if self.no_body_jobs.contains(&job) || self.box_only_jobs.contains(&job) {
            EntityType::Hidden
        } else if in_ranges(&self.pc_jobs, job) {
            EntityType::Player
        } else if self.is_npc(job_id, object_type) {
            EntityType::Npc
        } else if in_ranges(&self.monster_jobs, job) {
            EntityType::Monster
        } else {
            EntityType::Other
        }
    }

    /// What the mouse does with the actor: pick class 3 and 4 first (0x75F780), then the class-0 order of 0x77BE70
    /// with IsNpc before the player jobs.
    pub fn pick(&self, job_id: JobId, object_type: u8) -> Pick {
        let job = job_id.0;
        if object_type == self.pet_object_type {
            Pick::Pet
        } else if in_ranges(&self.summon_jobs, job) || self.summon_object_types.contains(&object_type) {
            Pick::Summon {
                homunculus: in_ranges(&self.homunculus_jobs, job),
            }
        } else if job == self.warp_job {
            Pick::Warp
        } else if self.is_npc(job_id, object_type) {
            Pick::Talk
        } else if in_ranges(&self.monster_jobs, job) {
            Pick::Attack
        } else if in_ranges(&self.pc_jobs, job) {
            Pick::Player
        } else {
            Pick::None
        }
    }

    /// Jobs CNpc neither draws nor picks (0x82B8D2).
    pub fn no_body(&self, job_id: JobId) -> bool {
        self.no_body_jobs.contains(&job_id.0)
    }

    /// Minimum pick box side in window pixels: trunc(width / 640 * 40) (0x75FC40).
    pub fn pick_box_side(&self, window_width: f32) -> f32 {
        (window_width / 640.0 * self.pick_box_minimum as f32).trunc()
    }

    /// Folder below `data\sprite` of a non-player actor (CNpc 0x82C8A0).
    pub fn sprite_folder(&self, job_id: JobId) -> &str {
        self.sprite_folders
            .iter()
            .find(|(first, last, _)| (*first..=*last).contains(&job_id.0))
            .map_or(&self.sprite_folder_default, |(.., folder)| folder)
    }

    /// Hover name colour (0x76EA70): IsNpc, then the monster job ranges, whatever the pick class.
    pub fn name_color(&self, job_id: JobId, object_type: u8) -> Color {
        colorref(if self.is_npc(job_id, object_type) {
            self.name_color_npc
        } else if in_ranges(&self.monster_jobs, job_id.0) {
            self.name_color_monster
        } else {
            self.name_color_default
        })
    }
}

static TABLE: OnceLock<EntityTypeExe> = OnceLock::new();

/// Loads the table once (startup): the file when it parses, else the original values.
pub fn load(loader: &GameFileLoader) {
    TABLE.get_or_init(|| {
        loader
            .get(PATH)
            .ok()
            .and_then(|bytes| ron::from_str(&String::from_utf8_lossy(&bytes)).ok())
            .unwrap_or_else(original)
    });
}

/// The loaded table, the original values before [`load`].
pub fn table() -> &'static EntityTypeExe {
    TABLE.get_or_init(original)
}

fn original() -> EntityTypeExe {
    ron::from_str(ORIGINAL).expect("data/korangar/exe/entity_type.ron parses")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The body the exe builds, with the NPC placements of the npc sweep that Korangar made monsters.
    #[test]
    fn entity_type_decision() {
        let table = original();
        let kind = |job: u16, object_type: u8| table.entity_type(JobId(job), object_type);

        // NPCs (object type 6, or 12 for a monster look) with monster-range looks: Mandragora#yuno (1020), Roda
        // Frog#Frog_Cap (1012), Angeling Side Poring (1096), and AMISTR (6002) of Jonathan#homun_s.
        for job in [1020, 1012, 1096, 6002, 20021, 31999] {
            assert_eq!(kind(job, 6), EntityType::Npc, "job {job}");
            assert_eq!(kind(job, 12), EntityType::Npc, "job {job}");
        }
        // A disguised player with a non-player look (object type 1) is an NPC to the exe.
        assert_eq!(kind(1002, 1), EntityType::Npc);
        // Monsters (5) and pets (7) with monster jobs have monster bodies, and the edges of the monster ranges.
        for job in [1001, 1002, 3998, 20021, 31999] {
            assert_eq!(kind(job, 5), EntityType::Monster, "job {job}");
        }
        assert_eq!(kind(1002, 7), EntityType::Monster);
        for job in [1000, 3999, 20020, 32000] {
            assert_eq!(kind(job, 5), EntityType::Other, "job {job}");
        }
        // NPC job ranges whatever the object type.
        for job in [46, 999, 10001, 19998] {
            assert_eq!(kind(job, 5), EntityType::Npc, "job {job}");
        }
        assert_eq!(kind(10000, 6), EntityType::Npc);
        assert_eq!(kind(10000, 5), EntityType::Other);
        assert_eq!(kind(45, 6), EntityType::Warp);
        // CNpc 0x82B4E0: no body for 104, 139 (0x82B8D2) and 111 (box only, 0x82B517); other NPC jobs draw.
        for job in [104, 111, 139] {
            assert_eq!(kind(job, 6), EntityType::Hidden, "job {job}");
        }
        for job in [103, 105, 110, 112, 138, 140] {
            assert_eq!(kind(job, 6), EntityType::Npc, "job {job}");
        }
        assert!(table.no_body(JobId(104)) && table.no_body(JobId(139)) && !table.no_body(JobId(111)));
        // Player bodies, also with an NPC object type (the factory builds a player look from the job).
        for job in [0, 30, 4001, 5999] {
            assert_eq!(kind(job, 0), EntityType::Player, "job {job}");
            assert_eq!(kind(job, 6), EntityType::Player, "job {job}");
        }
        assert_eq!((kind(31, 0), kind(4000, 0), kind(6000, 0)), (EntityType::Other, EntityType::Other, EntityType::Other));
        assert_eq!((kind(6001, 8), kind(6017, 9), kind(6052, 8)), (EntityType::Other, EntityType::Other, EntityType::Other));
    }

    /// The pick class (0x75F780) and the class-0 order of the mouse handler 0x77BE70.
    #[test]
    fn pick_decision() {
        let table = original();
        let pick = |job: u16, object_type: u8| table.pick(JobId(job), object_type);
        let summon = Pick::Summon { homunculus: false };
        let homunculus = Pick::Summon { homunculus: true };

        // D1: IsNpc comes before the player jobs: a player-job NPC talks (its body stays a player body).
        for job in [0, 30, 4001, 5999] {
            assert_eq!(pick(job, 6), Pick::Talk, "job {job}");
            assert_eq!(pick(job, 1), Pick::Talk, "job {job}");
            assert_eq!(pick(job, 0), Pick::Player, "job {job}");
        }
        // D2: object type 7 is class 3, whatever the job.
        for job in [1002, 1001, 6002, 45, 0] {
            assert_eq!(pick(job, 7), Pick::Pet, "job {job}");
        }
        // D3: class 4 by job 6001..6052 (also with an NPC object type), then object types 9, 10, 13, 14.
        for job in [6017, 6030, 6046, 6047] {
            assert_eq!(pick(job, 6), summon, "job {job}");
            assert_eq!(pick(job, 9), summon, "job {job}");
        }
        for job in [6001, 6002, 6016, 6048, 6052] {
            assert_eq!(pick(job, 6), homunculus, "job {job}");
            assert_eq!(pick(job, 8), homunculus, "job {job}");
        }
        for object_type in [9, 10, 13, 14] {
            assert_eq!(pick(1002, object_type), summon, "object type {object_type}");
            assert_eq!(pick(45, object_type), summon, "object type {object_type}");
        }
        assert_eq!((pick(6000, 6), pick(6053, 6)), (Pick::Talk, Pick::Talk));
        assert_eq!((pick(6000, 5), pick(6053, 5)), (Pick::None, Pick::None));
        assert_eq!((pick(1002, 8), pick(1002, 11), pick(1002, 12)), (Pick::Attack, Pick::Attack, Pick::Talk));
        // Class 0: job 45, IsNpc, monster jobs.
        assert_eq!((pick(45, 6), pick(45, 5)), (Pick::Warp, Pick::Warp));
        for job in [1020, 1012, 1078, 20021] {
            assert_eq!(pick(job, 6), Pick::Talk, "job {job}");
            assert_eq!(pick(job, 12), Pick::Talk, "job {job}");
            assert_eq!(pick(job, 5), Pick::Attack, "job {job}");
        }
        // D7: the box-only job 111 is an NPC job and talks.
        assert_eq!(pick(111, 6), Pick::Talk);
        assert_eq!((pick(31, 0), pick(10000, 5)), (Pick::None, Pick::None));
    }

    /// The class-4 hover and click branches (0x77C43A..0x77C510, 0x77CF6A..0x77D0B5).
    #[test]
    fn summon_decisions() {
        let none = SummonContext::default();
        let pvp = SummonContext { pvp: true, ..none };
        let gvg = SummonContext { gvg: true, ..none };
        let property_16 = SummonContext { property_16: true, ..none };
        let shift = SummonContext { shift: true, ..none };

        // Hover: attack cursor on a PvP or property-16 map; GvG (owner unknown) and no flag: cursor 0; Shift no effect.
        assert!(Pick::summon_attack_cursor(pvp) && Pick::summon_attack_cursor(property_16));
        assert!(!Pick::summon_attack_cursor(none) && !Pick::summon_attack_cursor(gvg) && !Pick::summon_attack_cursor(shift));
        assert!(!Pick::summon_attack_cursor(SummonContext { pvp: true, gvg: true, ..none }));

        // Homunculus jobs: only a map flag attacks; Shift and PK mode do not.
        for context in [pvp, gvg, property_16] {
            assert!(Pick::summon_click_attacks(true, false, context));
        }
        assert!(!Pick::summon_click_attacks(true, false, none));
        assert!(!Pick::summon_click_attacks(true, true, shift));

        // Other class 4: Shift, PK mode or a map flag attacks; a plain click on a plain map sends nothing.
        assert!(!Pick::summon_click_attacks(false, false, none));
        assert!(Pick::summon_click_attacks(false, false, shift));
        assert!(Pick::summon_click_attacks(false, true, none));
        for context in [pvp, gvg, property_16] {
            assert!(Pick::summon_click_attacks(false, false, context));
        }

        // Clicks the handler answers with 0 or 2 walk to the ground cell (D8); the rest do not.
        assert!(Pick::Warp.click_walks(false, none) && Pick::Pet.click_walks(true, shift));
        assert!(Pick::Summon { homunculus: false }.click_walks(false, none));
        assert!(!Pick::Summon { homunculus: false }.click_walks(false, shift));
        assert!(Pick::Summon { homunculus: true }.click_walks(true, shift));
        assert!(!Pick::Summon { homunculus: true }.click_walks(false, pvp));
        for pick in [Pick::Talk, Pick::Attack, Pick::Player, Pick::None] {
            assert!(!pick.click_walks(false, none));
        }
    }

    #[test]
    fn sprite_folder() {
        let table = original();
        let folder = |job: u16| table.sprite_folder(JobId(job)).to_owned();
        assert_eq!([folder(45), folder(999), folder(10001), folder(19998)], ["npc"; 4].map(str::to_owned));
        assert_eq!([folder(6017), folder(6046)], ["인간족\\몸통"; 2].map(str::to_owned));
        assert_eq!([folder(6001), folder(6002), folder(6016), folder(6047), folder(6052)], ["homun"; 5].map(str::to_owned));
        for job in [44, 1000, 1020, 6000, 6053, 10000, 19999, 20021] {
            assert_eq!(folder(job), "몬스터", "job {job}");
        }
    }

    #[test]
    fn name_color() {
        let table = original();
        let color = |job: u16, object_type: u8| table.name_color(JobId(job), object_type);
        let (blue, pink, white) = (Color::rgb_u8(0x95, 0xB8, 0xF7), Color::rgb_u8(0xFF, 0xC3, 0xC3), Color::rgb_u8(0xFF, 0xFF, 0xFF));
        // IsNpc: NPCs of any look, warps, a player-job NPC (D1), Jonathan#homun_s (6002, object type 6: D4).
        assert_eq!([color(1020, 6), color(45, 6), color(0, 6), color(6002, 6), color(88, 0)], [blue; 5]);
        // Monster jobs that are not NPCs: monsters and pets (D2).
        assert_eq!([color(1002, 5), color(1002, 7), color(20021, 5)], [pink; 3]);
        // Players, homunculi and mercenaries.
        assert_eq!([color(0, 0), color(4001, 0), color(6001, 8), color(6017, 9)], [white; 4]);
    }

    #[test]
    fn pick_box_side() {
        let table = original();
        assert_eq!([table.pick_box_side(640.0), table.pick_box_side(1024.0), table.pick_box_side(1280.0)], [40.0, 64.0, 80.0]);
        assert_eq!(table.pick_box_side(800.0), 50.0);
        assert_eq!(table.pick_box_side(1366.0), 85.0);
    }
}
