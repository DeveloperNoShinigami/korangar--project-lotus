//! Actor rotation and 8-way sprite direction of kro_c1.exe (w3-f2-attack-look, exe facts in
//! `work\phase2\exe-facts\attack-look.md`). The constants come from `data\korangar\exe\facing.ron`.
//!
//! An actor keeps a rotation in degrees (`[actor+0x4C]`: 0 south, 90 east, 180 north, 270 west). The sprite
//! direction (ACT direction 0 S, 1 SW, 2 W, 3 NW, 4 N, 5 NE, 6 E, 7 SE) is derived from it and the camera longitude
//! every frame (0x74A760).

use std::sync::OnceLock;

use cgmath::Point3;
use korangar_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const FACING_FILE: &str = "data\\korangar\\exe\\facing.ron";
/// The shipped original values, used when the loaded file is missing or does not parse.
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/facing.ron");

#[derive(Deserialize)]
struct CentredRule {
    jobs: Vec<(u32, u32)>,
    actions: Vec<usize>,
}

#[derive(Deserialize)]
struct Attack3Rule {
    weapons: Vec<u32>,
    #[serde(default)]
    sex: Option<u8>,
    jobs: Vec<u32>,
}

#[derive(Deserialize)]
struct FacingTable {
    pi: f32,
    half_turn: f32,
    full_turn: f32,
    bucket: f32,
    centre_low: f32,
    centre_high: f32,
    centre_offset: f64,
    centre_bucket: f64,
    centred: Vec<CentredRule>,
    weapon_acts: Vec<(usize, usize)>,
    shield_hidden_jobs: Vec<u32>,
    attack3: Vec<Attack3Rule>,
    attack3_random_jobs: Vec<u32>,
    attack3_random_chance: (u32, u32),
}

static TABLE: OnceLock<FacingTable> = OnceLock::new();

/// Loads `data\korangar\exe\facing.ron` (once, at start-up). A missing or invalid file (a broken mod layer) falls back
/// to the shipped original values.
pub fn load(game_file_loader: &GameFileLoader) {
    let _ = TABLE.set(parse_or_original(game_file_loader.get(FACING_FILE).ok().as_deref()));
}

fn parse_or_original(bytes: Option<&[u8]>) -> FacingTable {
    bytes
        .and_then(|bytes| ron::de::from_bytes(bytes).ok())
        .unwrap_or_else(|| ron::from_str(ORIGINAL).expect("the shipped facing.ron is valid"))
}

fn table() -> &'static FacingTable {
    TABLE.get_or_init(|| parse_or_original(None))
}

/// 0x748960: the rotation of an actor at `from` turned toward `to`, `None` on the same point (the exe keeps the
/// rotation then). atan2 in double precision, the result rounded to float, divided by the exe's pi and multiplied by
/// 180 in float, then wrapped once into [0, 360).
pub fn turn(from: Point3<f32>, to: Point3<f32>) -> Option<f32> {
    let table = table();
    let dx = to.x - from.x;
    let dz = to.z - from.z;
    if dx == 0.0 && dz == 0.0 {
        return None;
    }
    let mut rotation = (f64::from(dx).atan2(f64::from(-dz)) as f32) / table.pi * table.half_turn;
    if rotation >= table.full_turn {
        rotation -= table.full_turn;
    }
    if 0.0 > rotation {
        rotation += table.full_turn;
    }
    Some(rotation)
}

/// 0x7A1841 (0x009C) and the actor placement 0x753D04: the rotation of a server direction (0 north, 1 north-west,
/// ..., 4 south, 6 east), `(direction + 4) * 45` (not wrapped).
pub fn server_rotation(direction: u8) -> f32 {
    ((u32::from(direction) + 4) * 45) as f32
}

/// The server direction nearest to a rotation (for the dev interface and the packets the client sends).
pub fn server_direction(rotation: f32) -> u8 {
    ((rotation / 45.0).round() as i32 - 4).rem_euclid(8) as u8
}

/// Whether the actor uses the centred buckets (0x74A7C5-0x74A831): by job and action base (`action * 8`).
pub fn centred(job: u32, action_base: usize) -> bool {
    table().centred.iter().any(|rule| {
        rule.actions.contains(&action_base) && rule.jobs.iter().any(|(low, high)| (*low..=*high).contains(&job))
    })
}

/// 0x90FC0C: whether a player's weapon, weapon slash and shield layers are drawn in this act index.
pub fn weapon_drawn(act_index: usize) -> bool {
    table().weapon_acts.iter().any(|(low, high)| (*low..=*high).contains(&act_index))
}

/// 0x90FC27: jobs that never draw the shield layer.
pub fn shield_hidden(job: u32) -> bool {
    table().shield_hidden_jobs.contains(&job)
}

/// 0x83A5AC / 0x869250: whether a player's basic attack plays attack3 (action 11) instead of attack2 (action 10).
/// `sex` 0 female, 1 male; `random` stands in for the exe's rand() of the jobs that pick at random (0x83A63E).
pub fn attack3(job: u32, sex: u8, weapon_type: u32, random: u32) -> bool {
    let table = table();
    if table.attack3_random_jobs.contains(&job) {
        let (below, of) = table.attack3_random_chance;
        return random % of < below;
    }
    table
        .attack3
        .iter()
        .any(|rule| rule.jobs.contains(&job) && rule.weapons.contains(&weapon_type) && rule.sex.is_none_or(|only| only == sex))
}

/// 0x74A760: the sprite direction of a rotation seen from a camera at `longitude` degrees.
pub fn sprite_direction(longitude: f32, rotation: f32, centred: bool) -> usize {
    let table = table();
    let mut angle = -longitude - rotation;
    while 0.0 > angle {
        angle += table.full_turn;
    }
    while angle >= table.full_turn {
        angle -= table.full_turn;
    }
    let direction = match centred {
        true if table.centre_low > angle || angle > table.centre_high => 0,
        true => ((f64::from(angle) + table.centre_offset) / table.centre_bucket) as usize,
        false => (angle / table.bucket) as usize,
    };
    // ponytail: the exe would index the next action for 8; it cannot happen for angles below 360.
    direction & 7
}

#[cfg(test)]
mod exe_facing {
    use cgmath::Point3;

    use super::*;

    fn load_table() {
        let _ = TABLE.set(parse_or_original(None));
    }

    fn tile(x: f32, y: f32) -> Point3<f32> {
        Point3::new(x * 5.0 + 2.5, 0.0, y * 5.0 + 2.5)
    }

    #[test]
    fn missing_or_invalid_file_falls_back_to_the_original() {
        let original = parse_or_original(None);
        for bytes in [None, Some(&b"(pi: oops"[..]), Some(&b""[..])] {
            let table = parse_or_original(bytes);
            assert_eq!(table.pi, original.pi);
            assert_eq!(table.attack3.len(), original.attack3.len());
        }
        assert_eq!(original.pi, 3.141592);
        assert!(!original.attack3.is_empty() && !original.weapon_acts.is_empty());
    }

    #[test]
    fn neighbours_follow_the_exe_float_math() {
        load_table();
        let at = tile(10.0, 10.0);
        // (dx, dy) -> (attack bucket, stand bucket) at the default camera, computed with the exe's float steps.
        let cases = [
            ((0.0, -1.0), 0, 0),
            ((-1.0, -1.0), 1, 1),
            ((-1.0, 0.0), 2, 2),
            ((-1.0, 1.0), 3, 3),
            ((0.0, 1.0), 3, 4),
            ((1.0, 1.0), 4, 5),
            ((1.0, 0.0), 5, 6),
            ((1.0, -1.0), 7, 7),
        ];
        for ((dx, dy), attack, stand) in cases {
            let rotation = turn(at, tile(10.0 + dx, 10.0 + dy)).unwrap();
            assert_eq!(sprite_direction(0.0, rotation, false), attack, "attack {dx},{dy} rotation {rotation}");
            assert_eq!(sprite_direction(0.0, rotation, true), stand, "stand {dx},{dy} rotation {rotation}");
        }
        assert_eq!(turn(at, at), None);
        assert_eq!(turn(at, tile(11.0, 10.0)), Some(90.00002));
    }

    #[test]
    fn server_directions_round_trip() {
        load_table();
        for direction in 0..8u8 {
            assert_eq!(server_direction(server_rotation(direction)), direction);
        }
        assert_eq!(sprite_direction(0.0, server_rotation(4), true), 0);
        assert_eq!(sprite_direction(0.0, server_rotation(6), false), 6);
        assert!(centred(0, 8) && !centred(0, 40) && centred(500, 0) && !centred(500, 8) && !centred(1002, 0));
        // 0x831F80: 0x20..0x27 and 0x50..0x5F only.
        assert!(!weapon_drawn(0x1F) && weapon_drawn(0x20) && weapon_drawn(0x27) && !weapon_drawn(0x28) && !weapon_drawn(0x4F));
        assert!(weapon_drawn(0x50) && weapon_drawn(0x5F) && !weapon_drawn(0x60) && shield_hidden(4086) && !shield_hidden(1));
        // 0x8694A0: Swordman attack3 only with spears, Wizard staff only female, Archer everything but the bow.
        assert!(!attack3(1, 1, 2, 0) && attack3(1, 1, 4, 0) && attack3(9, 0, 10, 0) && !attack3(9, 1, 10, 0));
        assert!(attack3(3, 1, 0, 0) && !attack3(3, 1, 11, 0) && attack3(4046, 1, 0, 6) && !attack3(4046, 1, 0, 7));
    }
}
