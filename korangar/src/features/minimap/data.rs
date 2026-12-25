//! Client tables of the minimap: ExceptionMinimapNameTable.txt (0x859DA7, checked by 0x868580),
//! System\Towninfo_EN.lub (CTownInfoMgr, AddTownInfo) and system\mapInfo_true_EN.lub (AddMapDisplayName,
//! AddMapSignName, AddMapBackgroundBmp: the map-name banner). The two lub files ship with the client's loose System
//! folder, so the archive carries them as `data\system\*.lub.gz`.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use korangar_loaders::FileLoader;

use crate::loaders::GameFileLoader;

/// One CTownInfoMgr entry: name (tooltip), cell and type (0x925670 icon table; 8 = warp, 9 = quest).
#[derive(Clone, Debug, PartialEq)]
pub struct TownEntry {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub kind: u32,
}

/// One mapInfo entry (0x929660 lookup: +0x18 notifyEnter, +0x1C displayName, +0x34 sign titles, +0x4C backgroundBmp).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapInfo {
    pub display_name: String,
    pub notify_enter: bool,
    pub sub_title: String,
    pub main_title: String,
    pub background: String,
}

/// Lower case map names without extension of ExceptionMinimapNameTable.txt ("name#" rows).
pub fn exception_maps(loader: &GameFileLoader) -> &'static HashSet<String> {
    static MAPS: OnceLock<HashSet<String>> = OnceLock::new();
    MAPS.get_or_init(|| {
        let Ok(bytes) = loader.get("data\\exceptionminimapnametable.txt") else {
            return HashSet::new();
        };
        parse_exception_maps(&encoding_rs::EUC_KR.decode(&bytes).0)
    })
}

pub fn parse_exception_maps(text: &str) -> HashSet<String> {
    text.lines()
        .filter_map(|line| line.trim().split('#').next())
        .map(|name| name.trim().trim_end_matches(".rsw").trim_end_matches(".gat").to_ascii_lowercase())
        .filter(|name| !name.is_empty() && !name.starts_with("//"))
        .collect()
}

fn lua_text(value: Option<mlua::String>) -> String {
    value.map(|text| encoding_rs::EUC_KR.decode(&text.as_bytes()).0.into_owned()).unwrap_or_default()
}

/// mapNPCInfoTable of Towninfo_EN.lub by lower case map name.
pub fn town_info(loader: &GameFileLoader) -> &'static HashMap<String, Vec<TownEntry>> {
    static TOWNS: OnceLock<HashMap<String, Vec<TownEntry>>> = OnceLock::new();
    TOWNS.get_or_init(|| {
        loader
            .get("data\\system\\towninfo_en.lub")
            .ok()
            .and_then(|bytes| parse_town_info(&bytes).ok())
            .unwrap_or_default()
    })
}

pub fn parse_town_info(bytes: &[u8]) -> mlua::Result<HashMap<String, Vec<TownEntry>>> {
    let lua = mlua::Lua::new();
    lua.load(bytes).exec()?;
    let table: mlua::Table = lua.globals().get("mapNPCInfoTable")?;
    let mut towns = HashMap::new();
    for (map, entries) in table.pairs::<String, mlua::Table>().flatten() {
        let mut list = Vec::new();
        for entry in entries.sequence_values::<mlua::Table>().flatten() {
            list.push(TownEntry {
                name: lua_text(entry.get("name").ok()),
                x: entry.get("X").unwrap_or(0),
                y: entry.get("Y").unwrap_or(0),
                kind: entry.get("TYPE").unwrap_or(0),
            });
        }
        towns.insert(map.to_ascii_lowercase(), list);
    }
    Ok(towns)
}

/// mapTbl of mapInfo_true_EN.lub by lower case map name without extension.
pub fn map_info(loader: &GameFileLoader) -> &'static HashMap<String, MapInfo> {
    static INFO: OnceLock<HashMap<String, MapInfo>> = OnceLock::new();
    INFO.get_or_init(|| {
        loader
            .get("data\\system\\mapinfo_true_en.lub")
            .ok()
            .and_then(|bytes| parse_map_info(&bytes).ok())
            .unwrap_or_default()
    })
}

pub fn parse_map_info(bytes: &[u8]) -> mlua::Result<HashMap<String, MapInfo>> {
    let lua = mlua::Lua::new();
    lua.load(bytes).exec()?;
    let table: mlua::Table = lua.globals().get("mapTbl")?;
    let mut maps = HashMap::new();
    for (name, info) in table.pairs::<String, mlua::Table>().flatten() {
        let sign: Option<mlua::Table> = info.get("signName").ok();
        let stem = name.to_ascii_lowercase();
        let stem = stem.strip_suffix(".rsw").unwrap_or(&stem).to_owned();
        maps.insert(stem, MapInfo {
            display_name: info.get::<Option<mlua::String>>("displayName").ok().flatten().map_or_else(|| "Unknown Place".to_owned(), |text| lua_text(Some(text))),
            notify_enter: info.get::<Option<bool>>("notifyEnter").ok().flatten().unwrap_or(false),
            sub_title: sign.as_ref().map(|sign| lua_text(sign.get("subTitle").ok())).unwrap_or_default(),
            main_title: sign.as_ref().map(|sign| lua_text(sign.get("mainTitle").ok())).unwrap_or_default(),
            background: lua_text(info.get("backgroundBmp").ok()),
        });
    }
    Ok(maps)
}

/// The display name of a map (0x8540D0): the mapInfo displayName (0x929830 overwrites mapNameTable.txt), else the
/// mapNameTable name.
pub fn display_name(loader: &GameFileLoader, map: &str) -> String {
    let stem = map.to_ascii_lowercase();
    let stem = stem.trim_end_matches(".gat").trim_end_matches(".rsw");
    map_info(loader)
        .get(stem)
        .map(|info| info.display_name.clone())
        .unwrap_or_else(|| crate::interface::skin::strings::map_name(stem))
}

/// One Navi_Map row {name, display, type, w, h} (Navi_Map_krpri, 0x86D5FE).
#[derive(Clone, Debug, PartialEq)]
pub struct NaviMap {
    pub display: String,
    pub kind: u32,
    pub width: u16,
    pub height: u16,
}

/// One Navi_Npc row {map, id, 101, sprite, name, uname, x, y}.
#[derive(Clone, Debug, PartialEq)]
pub struct NaviNpc {
    pub map: String,
    pub id: u32,
    /// Column 4: the job id of the preview sprite (CNavi_Object +0xC, vt+0xC).
    pub job: u32,
    pub name: String,
    pub x: u16,
    pub y: u16,
}

/// One Navi_Mob row {map, id, 300, packed class, name, aegis, level, packed}.
#[derive(Clone, Debug, PartialEq)]
pub struct NaviMob {
    pub map: String,
    pub id: u32,
    /// The lookup key of 0x67C710 (mob vt+0xC, 0x67CB40): the low word of column 4 (the class id) when column 3 is
    /// 300 / 301, else the whole column 4.
    pub class: u32,
    /// Column 3 (+0x8): 300, 301 for a boss (0x68BBE0 MSI 2230).
    pub kind: u32,
    /// Column 4 (+0xC): the count of the map in the high word (0x50FAE0 density).
    pub packed: u32,
    pub name: String,
    /// Column 6 (+0x28): the "$$DB" name (0x67DCF0).
    pub sprite: String,
    /// Column 7 (+0x44).
    pub level: u32,
    /// Column 8 (+0x48): race (low byte), size (0x100 medium, 0x200 large), element (byte 2).
    pub info: u32,
}

/// 0x67CB40: the class id of a Navi_Mob row from columns 3 and 4.
pub fn mob_key(kind: u32, packed: u32) -> u32 {
    match kind {
        300 | 301 => packed & 0xFFFF,
        _ => packed,
    }
}

/// One Navi_Link row {map, id, type, sprite, name, uname, x, y, destination map, dx, dy}: type 200 warp, 201 NPC,
/// 204 paid NPC / ship, 205 airship (0x678000).
#[derive(Clone, Debug, PartialEq)]
pub struct NaviLink {
    pub map: String,
    pub id: u32,
    pub kind: u32,
    pub name: String,
    pub x: u16,
    pub y: u16,
    pub destination: String,
    pub dx: u16,
    pub dy: u16,
}

/// The navigation tables (luafiles514\lua files\navigation\navi_{map,npc,mob,link,linkdistance,npcdistance}_krpri.lub).
#[derive(Default)]
pub struct NaviTables {
    pub maps: HashMap<String, NaviMap>,
    /// The Navi_Map names in row order (the map objects CNavigation [+0] .. [+4] searched by 0x6776C0).
    pub map_rows: Vec<String>,
    pub npcs: Vec<NaviNpc>,
    pub mobs: Vec<NaviMob>,
    pub links: Vec<NaviLink>,
    /// Link id -> index in `links`.
    pub link_index: HashMap<u32, usize>,
    /// Navi_Distance "E" edges: link id -> {link reachable from its arrival cell, walk distance} (link +0x8C).
    pub link_edges: HashMap<u32, Vec<(u32, u32)>>,
    /// Navi_NpcDistance: NPC id -> {link arriving on the NPC's map, walk distance to the NPC} (0x68C480 type 2).
    pub npc_edges: HashMap<u32, Vec<(u32, u32)>>,
}

pub fn navi_tables(loader: &GameFileLoader) -> &'static NaviTables {
    static TABLES: OnceLock<NaviTables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let folder = "data\\luafiles514\\lua files\\navigation\\";
        let files: Vec<Vec<u8>> = [
            "navi_map_krpri.lub",
            "navi_npc_krpri.lub",
            "navi_mob_krpri.lub",
            "navi_link_krpri.lub",
            "navi_linkdistance_krpri.lub",
            "navi_npcdistance_krpri.lub",
        ]
        .iter()
            .filter_map(|file| loader.get(&format!("{folder}{file}")).ok())
            .collect();
        parse_navi(&files).unwrap_or_default()
    })
}

/// The map name after `resnametable.txt` (0x501100: the name + ".gat" through the table, the ".gat" cut off again; a
/// name without a row stays).
pub fn map_alias(loader: &GameFileLoader, map: &str) -> String {
    let resolved = loader.resolve_path(&format!("data\\{map}.gat"));
    let name = resolved.strip_prefix("data\\").and_then(|name| name.strip_suffix(".gat"));
    name.unwrap_or(map).to_owned()
}

/// The Navi_Map name of the current map: the CNavigation lookups (0x684180, 0x68C120, 0x682B90, 0x684B60) try
/// [0x1134388], the server's map name, and on a miss its `resnametable.txt` name (`iz_int01` -> `iz_int`).
pub fn navi_map_name(loader: &GameFileLoader, current: &str) -> String {
    navi_map_name_with(navi_tables(loader), current, |map| map_alias(loader, map))
}

fn navi_map_name_with(tables: &NaviTables, current: &str, alias: impl Fn(&str) -> String) -> String {
    if tables.maps.contains_key(current) {
        return current.to_owned();
    }
    let aliased = alias(current);
    match tables.maps.contains_key(&aliased) {
        true => aliased,
        false => current.to_owned(),
    }
}

pub fn parse_navi(files: &[Vec<u8>]) -> mlua::Result<NaviTables> {
    let lua = mlua::Lua::new();
    for bytes in files {
        lua.load(bytes.as_slice()).exec()?;
    }
    let globals = lua.globals();
    let mut tables = NaviTables::default();
    if let Ok(rows) = globals.get::<mlua::Table>("Navi_Map") {
        for row in rows.sequence_values::<mlua::Table>().flatten() {
            let name: String = row.get(1).unwrap_or_default();
            tables.map_rows.push(name.to_ascii_lowercase());
            tables.maps.insert(name.to_ascii_lowercase(), NaviMap {
                display: lua_text(row.get(2).ok()),
                kind: row.get(3).unwrap_or(0),
                width: row.get(4).unwrap_or(0),
                height: row.get(5).unwrap_or(0),
            });
        }
    }
    if let Ok(rows) = globals.get::<mlua::Table>("Navi_Npc") {
        for row in rows.sequence_values::<mlua::Table>().flatten() {
            tables.npcs.push(NaviNpc {
                map: row.get::<String>(1).unwrap_or_default().to_ascii_lowercase(),
                id: row.get(2).unwrap_or(0),
                job: row.get(4).unwrap_or(0),
                name: lua_text(row.get(5).ok()),
                x: row.get(7).unwrap_or(0),
                y: row.get(8).unwrap_or(0),
            });
        }
    }
    if let Ok(rows) = globals.get::<mlua::Table>("Navi_Mob") {
        for row in rows.sequence_values::<mlua::Table>().flatten() {
            let (kind, packed) = (row.get(3).unwrap_or(0), row.get(4).unwrap_or(0));
            tables.mobs.push(NaviMob {
                map: row.get::<String>(1).unwrap_or_default().to_ascii_lowercase(),
                id: row.get(2).unwrap_or(0),
                class: mob_key(kind, packed),
                kind,
                packed,
                name: lua_text(row.get(5).ok()),
                sprite: lua_text(row.get(6).ok()),
                level: row.get(7).unwrap_or(0),
                info: row.get(8).unwrap_or(0),
            });
        }
    }
    if let Ok(rows) = globals.get::<mlua::Table>("Navi_Link") {
        for row in rows.sequence_values::<mlua::Table>().flatten() {
            let link = NaviLink {
                map: row.get::<String>(1).unwrap_or_default().to_ascii_lowercase(),
                id: row.get(2).unwrap_or(0),
                kind: row.get(3).unwrap_or(0),
                name: lua_text(row.get(5).ok()),
                x: row.get(7).unwrap_or(0),
                y: row.get(8).unwrap_or(0),
                destination: row.get::<String>(9).unwrap_or_default().to_ascii_lowercase(),
                dx: row.get(10).unwrap_or(0),
                dy: row.get(11).unwrap_or(0),
            };
            tables.link_index.insert(link.id, tables.links.len());
            tables.links.push(link);
        }
    }
    // Both distance tables are flat lists "map", count, { {id, {.., to, distance}, .., terminator}, .. }, ...
    let edges = |name: &str, marker: Option<&str>| -> HashMap<u32, Vec<(u32, u32)>> {
        let mut edges = HashMap::new();
        let Ok(list) = globals.get::<mlua::Table>(name) else { return edges };
        for group in list.sequence_values::<mlua::Value>().flatten() {
            let mlua::Value::Table(group) = group else { continue };
            for entry in group.sequence_values::<mlua::Table>().flatten() {
                let id: u32 = entry.get(1).unwrap_or(0);
                let list: Vec<(u32, u32)> = entry
                    .sequence_values::<mlua::Value>()
                    .skip(1)
                    .flatten()
                    .filter_map(|edge| match edge {
                        mlua::Value::Table(edge) => Some(edge),
                        _ => None,
                    })
                    .filter(|edge| marker.is_none_or(|marker| edge.get::<String>(1).is_ok_and(|kind| kind == marker)))
                    .map(|edge| (edge.get(2).unwrap_or(0), edge.get(3).unwrap_or(0)))
                    .filter(|&(to, _)| to != 0)
                    .collect();
                edges.insert(id, list);
            }
        }
        edges
    };
    tables.link_edges = edges("Navi_Distance", Some("E"));
    tables.npc_edges = edges("Navi_NpcDistance", None);
    Ok(tables)
}

/// One worldview map row {group, rsw, x1, y1, x2, y2, display, level} (worldviewdata_table, group < 100 = dungeon tag).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMap {
    pub group: u32,
    pub map: String,
    pub rect: (i32, i32, i32, i32),
    pub display: String,
    pub level: String,
}

/// One worldview dungeon row {group, x1, y1, x2, y2, name, level range} (the wv_dunPos marker).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldDungeon {
    pub group: u32,
    pub rect: (i32, i32, i32, i32),
    pub name: String,
    pub level: String,
}

/// One World_List world {name, table, dungeon table, image}.
#[derive(Clone, Debug, PartialEq)]
pub struct World {
    pub name: String,
    pub image: String,
    pub maps: Vec<WorldMap>,
    pub dungeons: Vec<WorldDungeon>,
}

/// worldview_info colours (DungeonBox, Dungeon_SelectColor, ...) by key.
#[derive(Default)]
pub struct WorldView {
    pub worlds: Vec<World>,
    pub info: HashMap<String, i64>,
}

impl WorldView {
    /// worldview_info `<prefix>R/G/B` (or `<prefix>ColorR/...`) as a colour with `alpha`.
    pub fn color(&self, red: &str, green: &str, blue: &str, alpha: Option<&str>) -> crate::graphics::Color {
        let value = |key: &str| self.info.get(key).copied().unwrap_or(255).clamp(0, 255) as u8;
        crate::graphics::Color::rgba_u8(value(red), value(green), value(blue), alpha.map_or(255, value))
    }
}

pub fn world_view(loader: &GameFileLoader) -> &'static WorldView {
    static VIEW: OnceLock<WorldView> = OnceLock::new();
    VIEW.get_or_init(|| {
        let folder = "data\\luafiles514\\lua files\\worldviewdata\\";
        let files: Vec<Vec<u8>> = [
            "worldviewdata_language.lub",
            "worldviewdata_list.lub",
            "worldviewdata_table.lub",
            "worldviewdata_info.lub",
        ]
        .iter()
        .filter_map(|file| loader.get(&format!("{folder}{file}")).ok())
        .collect();
        parse_world_view(&files).unwrap_or_default()
    })
}

pub fn parse_world_view(files: &[Vec<u8>]) -> mlua::Result<WorldView> {
    let lua = mlua::Lua::new();
    for bytes in files {
        lua.load(bytes.as_slice()).exec()?;
    }
    let globals = lua.globals();
    let rect = |row: &mlua::Table, first: usize| -> (i32, i32, i32, i32) {
        (
            row.get(first).unwrap_or(0),
            row.get(first + 1).unwrap_or(0),
            row.get(first + 2).unwrap_or(0),
            row.get(first + 3).unwrap_or(0),
        )
    };
    let text = |row: &mlua::Table, index: usize| -> String {
        match row.get::<mlua::Value>(index) {
            Ok(mlua::Value::String(text)) => lua_text(Some(text)),
            Ok(mlua::Value::Integer(number)) => number.to_string(),
            Ok(mlua::Value::Number(number)) => number.to_string(),
            _ => String::new(),
        }
    };
    let mut view = WorldView::default();
    if let Ok(list) = globals.get::<mlua::Table>("World_List") {
        for world in list.sequence_values::<mlua::Table>().flatten() {
            let table_name: String = world.get(2).unwrap_or_default();
            let dungeon_name: String = world.get(3).unwrap_or_default();
            let mut entry = World {
                name: lua_text(world.get(1).ok()),
                image: world.get(4).unwrap_or_default(),
                maps: Vec::new(),
                dungeons: Vec::new(),
            };
            if let Ok(rows) = globals.get::<mlua::Table>(table_name.as_str()) {
                for row in rows.sequence_values::<mlua::Table>().flatten() {
                    let map: String = row.get(2).unwrap_or_default();
                    entry.maps.push(WorldMap {
                        group: row.get(1).unwrap_or(0),
                        map: map.to_ascii_lowercase().trim_end_matches(".rsw").to_owned(),
                        rect: rect(&row, 3),
                        display: text(&row, 7),
                        level: text(&row, 8),
                    });
                }
            }
            if let Ok(rows) = globals.get::<mlua::Table>(dungeon_name.as_str()) {
                for row in rows.sequence_values::<mlua::Table>().flatten() {
                    entry.dungeons.push(WorldDungeon {
                        group: row.get(1).unwrap_or(0),
                        rect: rect(&row, 2),
                        name: text(&row, 6),
                        level: text(&row, 7),
                    });
                }
            }
            view.worlds.push(entry);
        }
    }
    if let Ok(info) = globals.get::<mlua::Table>("worldview_info") {
        for (key, value) in info.pairs::<String, i64>().flatten() {
            view.info.insert(key, value);
        }
    }
    Ok(view)
}

/// The client folder [0x113B820]: GetCurrentDirectoryA at startup, so a later working directory change does not move
/// the memo or Navigationdata folders.
pub fn client_folder() -> &'static std::path::Path {
    static FOLDER: OnceLock<std::path::PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| std::env::current_dir().unwrap_or_default())
}

/// The memo file of a map (0xA75D60, fmt [0xEB6594] "%s\Memo\$$%s.txt" with the client folder [0x113B820]).
pub fn memo_path(map: &str) -> std::path::PathBuf {
    client_folder().join("Memo").join(format!("$${map}.txt"))
}

/// Memo lines "x y text": at most 40 lines and 20 points, text up to 30 chars.
pub fn parse_memo(text: &str) -> Vec<super::state::MemoPoint> {
    text.lines()
        .take(40)
        .filter_map(|line| {
            let mut parts = line.trim_end_matches('\r').splitn(3, ['\t', ' ']);
            let x = parts.next()?.trim().parse().ok()?;
            let y = parts.next()?.trim().parse().ok()?;
            let text: String = parts.next().unwrap_or_default().chars().take(30).collect();
            Some(super::state::MemoPoint { x, y, text })
        })
        .take(20)
        .collect()
}

/// The memo file lines "%d\t%d\t%s\r\n".
pub fn format_memo(points: &[super::state::MemoPoint]) -> String {
    points.iter().map(|point| format!("{}\t{}\t{}\r\n", point.x, point.y, point.text)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memo_round_trip() {
        let points = parse_memo("10\t20\tKafra\r\n5 6 a b c\r\nbad\r\n");
        assert_eq!(points.len(), 2);
        assert_eq!(points[0], super::super::state::MemoPoint { x: 10, y: 20, text: "Kafra".into() });
        assert_eq!(points[1].text, "a b c");
        assert_eq!(format_memo(&points[..1]), "10\t20\tKafra\r\n");
        assert_eq!(memo_path("prontera"), client_folder().join("Memo").join("$$prontera.txt"));
    }

    /// 0x684180 / 0x68C120 / 0x682B90 / 0x684B60: the server name first, its resnametable name on a miss, else unchanged.
    #[test]
    fn current_map_falls_back_to_the_resnametable_name() {
        let tables = parse_navi(&[b"Navi_Map = { { \"iz_int\", \"I\", 1, 10, 10 }, { \"prontera\", \"P\", 1, 10, 10 } }".to_vec()]).unwrap();
        let alias = |map: &str| match map {
            "iz_int01" => "iz_int".to_owned(),
            "prontera" => "iz_int".to_owned(),
            other => other.to_owned(),
        };
        assert_eq!(navi_map_name_with(&tables, "iz_int01", alias), "iz_int");
        assert_eq!(navi_map_name_with(&tables, "prontera", alias), "prontera");
        assert_eq!(navi_map_name_with(&tables, "nowhere", alias), "nowhere");
    }

    #[test]
    fn navi_and_world_tables() {
        let tables = parse_navi(&[
            b"Navi_Map = { { \"prontera\", \"P\", 5001, 312, 392 } }".to_vec(),
            b"Navi_Npc = { { \"prontera\", 25043, 101, 117, \"K\", \"2\", 146, 89 } }".to_vec(),
            b"Navi_Mob = { { \"prt_fild08\", 10001, 300, 1311722, \"P\", \"PORING\", 1, 0 } }".to_vec(),
            b"Navi_Link = { { \"abbey01\", 21394, 200, 99999, \"Step\", \"\", 87, 122, \"abbey02\", 12, 200 } }".to_vec(),
            b"Navi_Distance = { \"abbey01\", 1, { { 21394, { \"E\", 21395, 678 }, { \"E\", 21403, 6 }, { \"NULL\", 0, 0 } } }, \"abbey03\", 0 }".to_vec(),
            b"Navi_NpcDistance = { \"abyss_03\", 1, { { 27821, { \"abyss_02\", 20624, 69 }, { \"\", 0, 0 } } } }".to_vec(),
        ])
        .unwrap();
        assert_eq!(tables.maps["prontera"].width, 312);
        assert_eq!((tables.npcs[0].x, tables.npcs[0].y), (146, 89));
        assert_eq!(tables.mobs[0].class, 1002);
        // GHOUL 0x39040C -> 1036; another column 3 keeps the whole value (0x67CB40)
        assert_eq!(mob_key(300, 0x39040C), 1036);
        assert_eq!(mob_key(302, 0x39040C), 0x39040C);
        assert_eq!(tables.links[tables.link_index[&21394]].destination, "abbey02");
        assert_eq!((tables.links[0].dx, tables.links[0].dy), (12, 200));
        assert_eq!(tables.link_edges[&21394], vec![(21395, 678), (21403, 6)]);
        assert_eq!(tables.npc_edges[&27821], vec![(20624, 69)]);
        let view = parse_world_view(&[
            b"World_List = { { \"Midgard\", \"t\", \"d\", \"worldmap.jpg\" } } t = { { 1, \"tha_t01.rsw\", 552, 5, 646, 45, \"Thanatos\", 110 } } d = { { 1, 725, 17, 745, 37, \"Tower\", \"110~130\" } } worldview_info = { DungeonBox_Alpha = 180 }".to_vec(),
        ])
        .unwrap();
        assert_eq!(view.worlds[0].maps[0].map, "tha_t01");
        assert_eq!(view.worlds[0].maps[0].level, "110");
        assert_eq!(view.worlds[0].dungeons[0].rect, (725, 17, 745, 37));
        assert_eq!(view.info["DungeonBox_Alpha"], 180);
    }

    #[test]
    fn exception_table() {
        let maps = parse_exception_maps("1@air1#\n1@cata#\n// comment\n");
        assert!(maps.contains("1@air1") && maps.contains("1@cata") && maps.len() == 2);
    }

    #[test]
    fn town_and_map_tables() {
        let towns = parse_town_info(
            b"mapNPCInfoTable = { prontera = { { name = [=[Kafra Employee]=], X = 146, Y = 89, TYPE = 6, }, }, }",
        )
        .unwrap();
        assert_eq!(towns["prontera"], vec![TownEntry {
            name: "Kafra Employee".into(),
            x: 146,
            y: 89,
            kind: 6
        }]);
        let maps = parse_map_info(
            b"mapTbl = { [\"rachel.rsw\"] = { displayName = \"Rachel\", notifyEnter = true, signName = { subTitle = \"Beyond\", mainTitle = \"Rachel\" }, backgroundBmp = \"noname\" } }",
        )
        .unwrap();
        assert_eq!(maps["rachel"].main_title, "Rachel");
        assert_eq!(maps["rachel"].background, "noname");
        assert!(maps["rachel"].notify_enter);
    }
}
