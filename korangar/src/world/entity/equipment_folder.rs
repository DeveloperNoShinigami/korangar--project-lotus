//! The folder of a player's weapon sprites in kro_c1.exe (w3-f7-mount-weapon, exe facts in
//! `work\phase2\exe-facts\mount-weapon.md`). The exe bakes one table of `folder\file` per job (0x88F440): a Peco Lord Knight
//! (job 4014) draws its weapon from `페코페코_기사\페코페코_기사_<sex><weapon>`, not from a folder named after the job. The
//! table is read from `data\korangar\exe\equipment_folders.ron` through the game file loader, so any archive layer can
//! replace it (coordinator ruling 2026-10-14); the shipped original values are built in.

use std::collections::HashMap;
use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const PATH: &str = "data\\korangar\\exe\\equipment_folders.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/equipment_folders.ron");

/// Job ids above this are table indices after subtracting it (0xF6E, 0x838A99 / 0xB1CE58).
const JOB_BASE: u32 = 3950;

#[derive(Default, Deserialize)]
struct EquipmentFolderFile {
    weapon_folders: Vec<(u32, String)>,
    no_weapon_jobs: Vec<u32>,
    mounted_jobs: Vec<(u32, u32, u32)>,
}

#[derive(Default)]
struct EquipmentFolders {
    /// Table index -> (folder, file).
    weapon: HashMap<u32, (String, String)>,
    no_weapon: Vec<u32>,
    /// (job, option mask, weapon job) in the exe's order.
    mounted: Vec<(u32, u32, u32)>,
}

static TABLE: OnceLock<EquipmentFolders> = OnceLock::new();

fn parse(text: &str) -> Option<EquipmentFolders> {
    let file: EquipmentFolderFile = ron::from_str(text).ok()?;
    let weapon = file
        .weapon_folders
        .into_iter()
        .filter_map(|(index, entry)| {
            let (folder, name) = entry.split_once('\\')?;
            Some((index, (folder.to_string(), name.to_string())))
        })
        .collect();
    Some(EquipmentFolders {
        weapon,
        no_weapon: file.no_weapon_jobs,
        mounted: file.mounted_jobs,
    })
}

/// Loads the table once (startup): the file when it parses, else the original values.
pub fn load(loader: &GameFileLoader) {
    TABLE.get_or_init(|| {
        loader
            .get(PATH)
            .ok()
            .and_then(|bytes| parse(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_else(original)
    });
}

fn original() -> EquipmentFolders {
    parse(ORIGINAL).unwrap_or_default()
}

fn table() -> &'static EquipmentFolders {
    TABLE.get_or_init(original)
}

/// `(folder, file)` of the weapon sprites of a job (`data\sprite\<race>\<folder>\<file>_<sex><weapon>`), `None` when the
/// table has no entry for it.
pub fn weapon_folder(job: u32) -> Option<(String, String)> {
    let index = if job > JOB_BASE { job - JOB_BASE } else { job };
    table().weapon.get(&index).cloned()
}

/// The job whose weapon files a character draws (CPc 0x74AEA0): the mounted job when an option bit of the mount is set (a Peco
/// Lord Knight, a Rune Knight on a dragon, a Ranger on a warg ...), else the job itself.
pub fn weapon_job(job: u32, options: u32) -> u32 {
    table()
        .mounted
        .iter()
        .find(|(from, mask, _)| *from == job && options & mask != 0)
        .map_or(job, |(_, _, to)| *to)
}

/// Whether the exe's SetWeapon (0x838A50) gives the job a weapon layer at all: the Taekwon family, the Ranger on a
/// warg and the mado gear jobs take other cases there.
pub fn weapon_layer(job: u32) -> bool {
    !table().no_weapon.contains(&job)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounted_jobs_use_the_peco_knight_folder() {
        let pair = |job| weapon_folder(job).map(|(folder, file)| format!("{folder}/{file}"));
        // 0x88F440: index 64 (job 4014, Peco Lord Knight) and 13 (Peco Knight) are the Peco Knight folder.
        assert_eq!(pair(4014).as_deref(), Some("페코페코_기사/페코페코_기사"));
        assert_eq!(pair(13).as_deref(), Some("페코페코_기사/페코페코_기사"));
        // Paladin on a peco (4022 -> 72), Rune Knight on a dragon (4080 -> 130 is the peco rune knight folder).
        assert_eq!(pair(4022).as_deref(), Some("신페코크루세이더/신페코크루세이더"));
        assert_eq!(pair(4080).as_deref(), Some("페코페코_룬나이트/페코페코_룬나이트"));
        // Foot jobs keep their own folder; 4th jobs are upper case in the exe.
        assert_eq!(pair(4008).as_deref(), Some("기사/기사"));
        assert_eq!(pair(4252).as_deref(), Some("DRAGON_KNIGHT/DRAGON_KNIGHT"));
        assert_eq!(pair(65535), None);
    }

    #[test]
    fn mount_options_give_the_weapon_job_of_the_exe() {
        assert_eq!(weapon_job(4008, 0x20), 4014);
        assert_eq!(weapon_job(4008, 0), 4008);
        assert_eq!(weapon_job(4015, 0x20), 4022);
        assert_eq!(weapon_job(4054, 0x80000), 4080);
        assert_eq!(weapon_job(4054, 0x4000000), 4094);
        assert_eq!(weapon_job(4066, 0x20), 4082);
        assert_eq!(weapon_job(4056, 0x200000), 4084);
        assert_eq!(weapon_job(4058, 0x400000), 4086);
        assert_eq!(weapon_job(4056, 0x20), 4056);
        assert!(!weapon_layer(weapon_job(4056, 0x200000)) && !weapon_layer(weapon_job(4058, 0x400000)));
        assert!(weapon_layer(weapon_job(4054, 0x80000)));
    }

    #[test]
    fn jobs_with_another_set_weapon_case_have_no_weapon_layer() {
        assert!(weapon_layer(4014) && weapon_layer(4008) && weapon_layer(1));
        assert!(!weapon_layer(4084) && !weapon_layer(4086) && !weapon_layer(4112) && !weapon_layer(4046));
    }

    #[test]
    fn invalid_file_falls_back_to_the_original() {
        assert!(parse("(weapon_folders: oops").is_none());
        let original = original();
        assert_eq!(original.weapon.len(), 320);
        assert_eq!(original.no_weapon.len(), 20);
        assert_eq!(original.mounted.len(), 35);
    }
}
