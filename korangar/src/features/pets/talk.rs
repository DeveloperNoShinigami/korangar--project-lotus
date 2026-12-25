//! Pet talk: `data\pettalktable.xml` (lines per pet, hunger level and occasion, exe lookup 0x878480) and the pet food of
//! `Lua Files\DataInfo\PetInfo.lub` (`PetNameTable` / `PetFoodTable`, the pre-check of the feed command 0x791FE4).

/// The pet class and the tag of `pettalktable.xml`: the 98 entries of the exe's 0x8777A0 (emulated from its jump tables;
/// every other class falls back to `"poring"`).
const CLASSES: &[(u32, &str)] = &[
    (1005, "FARMILIAR"),
    (1010, "wilow"),
    (1011, "chonchon"),
    (1014, "spore"),
    (1019, "pecopeco"),
    (1023, "ork_warrior"),
    (1026, "munak"),
    (1029, "isis"),
    (1031, "poporing"),
    (1035, "hunter_fly"),
    (1040, "GOLEM"),
    (1041, "mummy"),
    (1042, "steel_chonchon"),
    (1049, "picky"),
    (1052, "rocker"),
    (1056, "smokie"),
    (1057, "yoyo"),
    (1058, "metaller"),
    (1063, "lunatic"),
    (1077, "poison_spore"),
    (1090, "mastering"),
    (1096, "angeling"),
    (1101, "baphomet_j"),
    (1106, "DESERT_WOLF"),
    (1107, "desert_wolf_babe"),
    (1109, "deviruchi"),
    (1110, "dokebi"),
    (1113, "drops"),
    (1122, "goblin_1"),
    (1123, "goblin_2"),
    (1125, "goblin_4"),
    (1143, "MARIONETTE"),
    (1148, "MEDUSA"),
    (1150, "moonlight"),
    (1155, "petit"),
    (1159, "phreeoni"),
    (1166, "savage"),
    (1167, "savage_babe"),
    (1170, "sohee"),
    (1179, "WHISPER"),
    (1180, "nine_tail"),
    (1188, "bon_gun"),
    (1198, "DARK_PRIEST"),
    (1200, "zherlthsh"),
    (1208, "wander_man"),
    (1213, "high_orc"),
    (1214, "choco"),
    (1242, "MARIN"),
    (1245, "gobline_xmas"),
    (1275, "alice"),
    (1297, "ancient_mummy"),
    (1299, "GOBLIN_LEADER"),
    (1301, "am_mut"),
    (1307, "cat_o_nine_tail"),
    (1369, "grand_peco"),
    (1370, "SUCCUBUS"),
    (1374, "INCUBUS"),
    (1379, "NIGHTMARE_TERROR"),
    (1382, "diabolic"),
    (1385, "deleter_"),
    (1401, "SHINOBI"),
    (1404, "MIYABI_NINGYO"),
    (1416, "WICKED_NYMPH"),
    (1495, "STONE_SHOOTER"),
    (1504, "DULLAHAN"),
    (1505, "LOLI_RURI"),
    (1512, "hyegun"),
    (1513, "CIVIL_SERVANT"),
    (1519, "CHUNG_E"),
    (1586, "LEAF_CAT"),
    (1622, "teddy_bear"),
    (1630, "BACSOJIN_"),
    (1631, "CHUNG_E"),
    (1632, "gremlin"),
    (1735, "ALICEL"),
    (1736, "ALIOT"),
    (1737, "ALIZA"),
    (1773, "hodremlin"),
    (1782, "roween"),
    (1815, "event_ricecake"),
    (1837, "IMP"),
    (1879, "ECLIPSE_P"),
    (2200, "J_TAINI"),
    (2210, "XMAS_LUNATIC"),
    (2313, "TIKBALANG"),
    (2995, "xm_teddy_bear"),
    (3023, "FIRE_GOLEM"),
    (3257, "male_poring"),
    (3258, "female_poring"),
    (3261, "BLUE_UNICORN"),
    (3495, "dr_eggring"),
    (3496, "dr_lunatic"),
    (3636, "LITTLE_ISIS"),
    (3669, "diabolic2"),
    (3670, "deleter_2"),
    (3731, "scatleton"),
    (3790, "sweets_drops"),
    (3971, "skelion"),
];

/// The hunger tags in the order of the level (a level above 4 is "hungry", 0x878480).
const HUNGER: [&str; 5] = ["hungry", "bit_hungry", "noting", "full", "so_full"];
/// The occasion tags of the act (0x8771D0; every other act is "normal").
fn act_tag(act: u32) -> &'static str {
    match act {
        0 => "feeding",
        1 => "hunting",
        2 => "danger",
        3 => "dead",
        4 => "stand",
        5 => "perfor_s",
        6 => "levelup",
        7 => "perfor_1",
        8 => "perfor_2",
        9 => "perfor_3",
        10 => "connect",
        _ => "normal",
    }
}

/// The male words of 0x878810 and their female words in the table order of 0xE95FA0 (13 pairs; duplicates dropped).
const FEMALE: [(&str, &str); 8] = [
    ("아빠", "엄마"),
    ("형님", "누님"),
    ("오빠", "언니"),
    ("도련님", "아가씨"),
    ("형씨", "아가씨"),
    ("도련님은", "아가씨는"),
    ("도련님을", "아가씨를"),
    ("도련님과", "아가씨와"),
];

/// The line for a female owner (the exe asks 0x878810 with `1 - sex`): table order, first hit replaced, then the scan
/// restarts, so "도련님은" becomes "아가씨은" as in the exe.
pub fn female(text: &str) -> String {
    let mut text = text.to_owned();
    'scan: loop {
        for (male, female) in FEMALE {
            if text.contains(male) {
                text = text.replacen(male, female, 1);
                continue 'scan;
            }
        }
        return text;
    }
}
/// A loose `data\pettalktable.xml` is plain; the table of the GRF is stored as the exe mirrors it (0x4773C0, applied to the
/// query tags and the picked line): a..z, A..Z and the bytes 0xB0 ..= 0xBF (b -> 0x16F - b).
pub fn decode_table(bytes: &[u8]) -> String {
    let plain = bytes.starts_with(b"<?xml");
    let bytes: Vec<u8> = bytes
        .iter()
        .map(|&byte| match (plain, byte) {
            (true, _) => byte,
            (false, b'a'..=b'z') => b'a' + b'z' - byte,
            (false, b'A'..=b'Z') => b'A' + b'Z' - byte,
            (false, 0xB0..=0xBF) => (0x16F - u16::from(byte)) as u8,
            _ => byte,
        })
        .collect();
    encoding_rs::EUC_KR.decode(&bytes).0.into_owned()
}

fn class_name(class: u32) -> Option<&'static str> {
    CLASSES.iter().find(|(id, _)| *id == class).map(|(_, name)| *name)
}

/// The text between `<tag>` and `</tag>`.
fn section<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let lower = text.to_ascii_lowercase();
    let tag = tag.to_ascii_lowercase();
    let start = lower.find(&format!("<{tag}>"))? + tag.len() + 2;
    let end = start + lower[start..].find(&format!("</{tag}>"))?;
    Some(&text[start..end])
}

/// The lines of the table for the pet `class`, hunger level and occasion (empty when the pet or the entry is unknown).
pub fn talk_lines(table: &str, class: u32, hunger: u32, act: u32) -> Vec<String> {
    // A class the table does not know falls back to the poring (0x8777A0).
    let name = class_name(class).unwrap_or("poring");
    let hunger = HUNGER[if hunger > 4 { 0 } else { hunger as usize }];
    let act = act_tag(act);
    let Some(mut rest) = section(table, name).and_then(|pet| section(pet, hunger)) else {
        return Vec::new();
    };
    let (open, close) = (format!("<{act}>"), format!("</{act}>"));
    let mut lines = Vec::new();
    while let Some(start) = rest.find(&open) {
        let from = start + open.len();
        let Some(length) = rest[from..].find(&close) else { break };
        lines.push(rest[from..from + length].trim().to_owned());
        rest = &rest[from + length + close.len()..];
    }
    lines
}

/// The item id of the food of the pet `class`: the Lua `GetPetFood(class)` of the exe (0x8772C0) on petinfo.lub with
/// jobidentity.lub (`jobtbl`) and jobname_f.lub (the function itself). `load` reads a file below `data\luafiles514\lua files\datainfo`.
pub fn food_item(load: &dyn Fn(&str) -> Option<Vec<u8>>, class: u32) -> Option<u32> {
    food_item_result(load, class).ok().flatten()
}

fn food_item_result(load: &dyn Fn(&str) -> Option<Vec<u8>>, class: u32) -> mlua::Result<Option<u32>> {
    let lua = mlua::Lua::new();
    for file in ["jobidentity.lub", "npcidentity.lub", "petinfo.lub", "jobname_f.lub"] {
        let data = load(file).ok_or_else(|| mlua::Error::runtime(format!("missing {file}")))?;
        lua.load(data).set_name(file).exec()?;
    }
    let function: mlua::Function = lua.globals().get("GetPetFood")?;
    // GetPetFood answers -1 for a class without food.
    Ok(u32::try_from(function.call::<i64>(class)?).ok().filter(|food| *food != 0))
}
#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<t><poring><hungry><feeding>\tA\t</feeding><feeding>B</feeding><stand>C</stand></hungry></poring></t>";

    #[test]
    fn lines_by_pet_hunger_and_act() {
        assert_eq!(talk_lines(XML, 1002, 0, 0), ["A", "B"]);
        assert_eq!(talk_lines(XML, 1002, 0, 4), ["C"]);
        assert!(talk_lines(XML, 1002, 1, 0).is_empty());
        // An unknown class talks like the poring; a hunger above 4 is "hungry".
        assert_eq!(talk_lines(XML, 9999, 9, 0), ["A", "B"]);
        assert_eq!(female("아빠, 도련님은"), "엄마, 아가씨은");
    }

    #[test]
    fn mirrored_letters_decode() {
        assert_eq!(decode_table(b"<?cno>"), "<?xml>");
        // Real bytes of data.grf\data\pettalktable.xml: poring / hungry / feeding.
        let raw = [
            0x3C, 0x75, 0x76, 0x76, 0x77, 0x72, 0x6D, 0x74, 0x3E, 0x09, 0xBC, 0xC8, 0xBC, 0xC8, 0x2E, 0x2E, 0x20, 0xB6, 0xE8, 0xBF, 0xED, 0xC6,
            0xC4, 0xC2, 0xC7, 0xB0, 0xA9, 0x2E, 0x2E, 0x09, 0x3C, 0x2F, 0x75, 0x76, 0x76, 0x77, 0x72, 0x6D, 0x74, 0x3E,
        ];
        let text = decode_table(&raw);
        assert!(text.starts_with("<feeding>\t냠냠.. 배고파"), "{text}");
        assert!(text.ends_with("</feeding>"));
        assert_eq!(decode_table(b"<?xml>"), "<?xml>");
    }

    #[test]
    fn tag_table_is_the_exe_table() {
        assert_eq!(CLASSES.len(), 98);
        assert_eq!(class_name(1101), Some("baphomet_j"));
        // 1963 is not in the exe table: it talks like the poring.
        assert_eq!(class_name(1963), None);
    }

    /// GetPetFood resolves food for every pet of rathena's db/re/pet_db.yml (the client's plain-text Lua files; needs the client
    /// folder and `KORANGAR_RATHENA_DB`, the `db/re` folder of a rathena checkout).
    #[test]
    fn pet_food_for_every_pet_db_class() {
        let Some(client) = crate::loaders::test_client_dir() else { return };
        let lub = client.join("data").join("luafiles514").join("lua files").join("datainfo");
        let Ok(db) = std::env::var("KORANGAR_RATHENA_DB") else {
            eprintln!("SKIPPED: set KORANGAR_RATHENA_DB to the db/re folder of a rathena checkout to run this test");
            return;
        };
        let (Ok(pets), Ok(mobs)) = (std::fs::read_to_string(format!(r"{db}\pet_db.yml")), std::fs::read_to_string(format!(r"{db}\mob_db.yml"))) else {
            return;
        };
        let load = |file: &str| std::fs::read(lub.join(file)).ok();
        let mut ids = std::collections::HashMap::new();
        let mut id = 0u32;
        for line in mobs.lines() {
            if let Some(value) = line.trim().strip_prefix("- Id:") {
                id = value.trim().parse().unwrap_or(0);
            } else if let Some(value) = line.trim().strip_prefix("AegisName:") {
                ids.insert(value.trim().to_owned(), id);
            }
        }
        let (mut checked, mut missing) = (0, Vec::new());
        for line in pets.lines() {
            if let Some(mob) = line.trim().strip_prefix("- Mob:") {
                let class = ids[mob.trim()];
                if !matches!(food_item_result(&load, class), Ok(Some(_))) {
                    missing.push((mob.trim().to_owned(), class));
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 107);
        // The client's own PetFoodTable (petinfo.lub) has no entry for these 9 pets, so the exe answers -1 for them too.
        assert_eq!(missing.len(), 9, "no food for {missing:?}");        assert_eq!(food_item(&load, 1002), Some(531));
    }
}