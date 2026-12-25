//! The effect id registry of kro_c1.exe (CEffectMgr::Launch 0x96ACA0, registrations 0x96B7E0, STR path switch 0x9997A0) as
//! data. The exe-baked part is `data\korangar\exe\effect_registry.ron` (read through the game file loader, so any archive
//! layer overrides it; the same file is built in when none loads or it does not parse). The files the exe reads at run
//! time stay as they are: `data\contentdata\effectdata\ez2streffect.bson` (id = 10000 + index) and the hat effect Lua
//! `GetHatEfResName`.

use std::collections::HashMap;
use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use mlua::{Function, Lua, Table};
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const PATH: &str = "data\\korangar\\exe\\effect_registry.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/effect_registry.ron");

/// Which loader the switch uses for a path: 0x9828B0 plain, 0x982A50 tries `dir\min_file.str` first while the
/// "minimise effects" option is on and that file exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Loader {
    Plain,
    Min,
}

#[derive(Debug, Deserialize)]
pub struct HatSpec {
    pub first: u32,
    pub base: u32,
    pub file: String,
    /// 0x999710: every hat id is persistent, which 0x996150 turns into loop + unique-per-owner (it runs until "off").
    #[serde(default)]
    pub persistent: bool,
}

#[derive(Debug, Deserialize)]
pub struct BsonSpec {
    pub base: u32,
    pub file: String,
}

#[allow(dead_code)] // owner_path: ids whose path the owner supplies (not drawn yet)
#[derive(Debug, Deserialize)]
pub struct EffectRegistryExe {
    pub min_command: String,
    pub max_id: u32,
    pub hat: HatSpec,
    pub bson: BsonSpec,
    /// Registered ids per allocator class (first, last).
    pub classes: Vec<(String, Vec<(u32, u32)>)>,
    /// (id, path below `data\texture\effect`, mineffect path, loader).
    #[serde(rename = "str")]
    pub strs: Vec<(u32, String, Option<String>, Loader)>,
    /// (id, printf path, count): the path with a random number 1..=count.
    pub random: Vec<(u32, String, u32)>,
    /// (id, printf path, index): `test_effect\%02d\%02d.str` by id - 0x4DC.
    pub indexed: Vec<(u32, String, u32)>,
    /// Ids whose path comes from the owner (Lua driven).
    pub owner_path: Vec<u32>,
    pub looping: Vec<(u32, u32)>,
    pub unique: Vec<(u32, u32)>,
    /// (id, sound below `data\wav`).
    pub waves: Vec<(u32, String)>,
    /// The allocator classes this client draws.
    pub engine_drawn: Vec<String>,
}

/// One entry of ez2streffect.bson (CEZ2STREffectEx data).
#[allow(dead_code)] // above_ui, sound_loop and quake_delay: no render pass, loop or camera shake here
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BsonEntry {
    pub name: String,
    pub file_path: String,
    pub above_ui: bool,
    pub floor: bool,
    pub infinite: bool,
    pub sound_loop: bool,
    pub pos_x: f32,
    pub pos_y: f32,
    pub quake_delay: i32,
    pub sound_path: String,
    pub start_delay_time: i32,
}

/// What launching an id does.
#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    /// Path below `data\texture\effect` (None: a sound only).
    pub path: Option<String>,
    /// The mineffect path of a pair, or (loader `Min`) the `min_` file next to `path`.
    pub min_path: Option<String>,
    pub min_loader: bool,
    pub looped: bool,
    pub unique: bool,
    pub delay_ms: u32,
    /// Sound below `data\wav`.
    pub sound: Option<String>,
    pub offset: Option<[f32; 2]>,
    /// A CRibbonEffect id (heal.rs): drawn by the class animator, not by an STR.
    pub rows: bool,
}

/// Why an id draws nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    /// Above `max_id` or never registered: the old CRagEffect engine.
    OldEngine,
    /// A registered class this client does not draw.
    Pending(String),
    /// Registered for an STR class, but no path is known (data missing).
    NoPath,
}

pub struct EffectRegistry {
    exe: EffectRegistryExe,
    strs: HashMap<u32, usize>,
    bson: Vec<BsonEntry>,
    hat: Vec<String>,
}

fn in_ranges(ranges: &[(u32, u32)], id: u32) -> bool {
    ranges.iter().any(|&(first, last)| (first..=last).contains(&id))
}

impl EffectRegistry {
    fn new(exe: EffectRegistryExe, bson: Vec<BsonEntry>, hat: Vec<String>) -> Self {
        let strs = exe.strs.iter().enumerate().map(|(index, row)| (row.0, index)).collect();
        Self { exe, strs, bson, hat }
    }

    #[cfg(test)]
    pub fn exe(&self) -> &EffectRegistryExe {
        &self.exe
    }

    pub fn min_command(&self) -> &str {
        &self.exe.min_command
    }

    /// Index into the hat names of a hat effect id (`GetHatEfResName(id - base)`), None for any other id.
    fn hat_index(&self, id: u32) -> Option<usize> {
        let n = id.checked_sub(self.exe.hat.base).filter(|_| id >= self.exe.hat.first)? as usize;
        n.checked_sub(1).filter(|&index| index < self.hat.len())
    }

    /// The Launch id of a hat effect entry (`GetHatEfResName(entry)`): 0x950 + entry in the exe (0x749A00 subtracts it again).
    pub fn hat_id(&self, entry: u16) -> u32 {
        self.exe.hat.base.saturating_add(u32::from(entry))
    }

    /// True when the id is registered in the effect manager (CEffectMgr::Launch runs its class, not the old CRagEffect).
    pub fn is_registered(&self, id: u32) -> bool {
        self.strs.contains_key(&id) || self.class_of(id).is_some()
    }

    /// The allocator class of a registered id.
    pub fn class_of(&self, id: u32) -> Option<&str> {
        if id >= self.exe.bson.base && ((id - self.exe.bson.base) as usize) < self.bson.len() {
            return Some("CEZ2STREffectEx");
        }
        if self.hat_index(id).is_some() {
            return Some("CEZ2STREffect");
        }
        self.exe.classes.iter().find(|(_, ranges)| in_ranges(ranges, id)).map(|(name, _)| name.as_str())
    }

    /// CEffectMgr::Launch: the effect an id starts. `pick(count)` returns a random number in `1..=count`.
    pub fn launch(&self, id: u32, mut pick: impl FnMut(u32) -> u32) -> Result<Launch, Skip> {
        let exe = &self.exe;
        let looped = in_ranges(&exe.looping, id);
        let unique = in_ranges(&exe.unique, id);
        let sound = exe.waves.iter().find(|row| row.0 == id).map(|row| row.1.clone());
        let mut launch = Launch { path: None, min_path: None, min_loader: false, looped, unique, delay_ms: 0, sound, offset: None, rows: false };

        if id >= exe.bson.base && ((id - exe.bson.base) as usize) < self.bson.len() {
            let entry = &self.bson[(id - exe.bson.base) as usize];
            launch.path = Some(entry.file_path.clone()).filter(|path| !path.is_empty());
            launch.looped = entry.infinite;
            launch.delay_ms = entry.start_delay_time.max(0) as u32;
            launch.sound = Some(entry.sound_path.clone()).filter(|path| !path.is_empty());
            launch.offset = Some([entry.pos_x, entry.pos_y]);
            return Ok(launch);
        }
        if id > exe.max_id {
            return Err(Skip::OldEngine);
        }
        if let Some(index) = self.hat_index(id) {
            launch.path = self.hat.get(index).cloned().filter(|path| !path.is_empty());
            launch.looped |= exe.hat.persistent;
            launch.unique |= exe.hat.persistent;
            return launch.path.is_some().then_some(launch).ok_or(Skip::NoPath);
        }
        if let Some(&index) = self.strs.get(&id) {
            let (_, path, min_path, loader) = &exe.strs[index];
            launch.path = Some(path.clone());
            launch.min_path = min_path.clone();
            launch.min_loader = *loader == Loader::Min;
            return Ok(launch);
        }
        if let Some((_, path, count)) = exe.random.iter().find(|row| row.0 == id) {
            launch.path = Some(path.replace("%d", &pick((*count).max(1)).to_string()));
            return Ok(launch);
        }
        if let Some((_, path, index)) = exe.indexed.iter().find(|row| row.0 == id) {
            launch.path = Some(path.replace("%02d", &format!("{index:02}")));
            return Ok(launch);
        }
        let rows = super::ribbon::spec();
        // CEZ2STR-built classes (composite.rs) and the enhanced stand-ins (standin.rs) keep the id's wave
        if rows.str_class(id).is_some() || rows.standin(id).is_some() {
            launch.rows = true;
            return Ok(launch);
        }
        if let Some(sound) = rows.effect(id).map(|effect| effect.sound.clone()).or_else(|| rows.throw(id).map(|row| row.sound.clone())) {
            launch.rows = true;
            launch.sound = sound;
            return Ok(launch);
        }
        match self.class_of(id) {
            None => match launch.sound.is_some() {
                true => Ok(launch),
                false => Err(Skip::OldEngine),
            },
            Some(class) if exe.engine_drawn.iter().any(|drawn| drawn == class) => match launch.sound.is_some() {
                true => Ok(launch),
                false => Err(Skip::NoPath),
            },
            Some(class) => match launch.sound.is_some() {
                true => Ok(launch),
                false => Err(Skip::Pending(class.to_owned())),
            },
        }
    }
}

impl Launch {
    /// The paths to try in order, `exists` telling whether a path below `data\texture\effect` exists.
    /// With the option on, a pair uses its mineffect path and a `Min` row tries `dir\min_file.str` first (0x982A50).
    pub fn candidates(&self, minimise: bool, exists: impl Fn(&str) -> bool) -> Vec<String> {
        let Some(path) = &self.path else { return Vec::new() };
        if !minimise {
            return vec![path.clone()];
        }
        if let Some(min_path) = self.min_path.as_ref().filter(|_| !self.min_loader) {
            return vec![min_path.clone()];
        }
        if self.min_loader {
            let split = path.rfind('\\').map_or(0, |at| at + 1);
            let min_file = format!("{}min_{}", &path[..split], &path[split..]);
            if exists(&min_file) {
                return vec![min_file];
            }
        }
        vec![path.clone()]
    }
}

static TABLE: OnceLock<EffectRegistry> = OnceLock::new();

fn original_exe() -> EffectRegistryExe {
    ron::from_str(ORIGINAL).expect("data/korangar/exe/effect_registry.ron parses")
}

/// The loaded registry, the built-in values and no run-time files before [`load`].
pub fn table() -> &'static EffectRegistry {
    TABLE.get_or_init(|| EffectRegistry::new(original_exe(), Vec::new(), Vec::new()))
}

/// The table of a loaded file: an archive layer's file when it parses, else the built-in one.
fn parse_exe(bytes: Option<Vec<u8>>) -> EffectRegistryExe {
    bytes.and_then(|bytes| ron::from_str(&String::from_utf8_lossy(&bytes)).ok()).unwrap_or_else(original_exe)
}

/// Loads the registry once (startup): the .ron when it parses, else the built-in one, plus the bson and the hat Lua as
/// the exe reads them (a file that is missing or broken leaves its ids unrouted).
pub fn load(loader: &GameFileLoader) {
    TABLE.get_or_init(|| {
        let exe = parse_exe(loader.get(PATH).ok());
        let bson = loader.get(&exe.bson.file).ok().map(|bytes| parse_bson(&bytes)).unwrap_or_default();
        let hat = loader.get(&exe.hat.file).ok().map(|bytes| hat_names(&bytes)).unwrap_or_default();
        EffectRegistry::new(exe, bson, hat)
    });
}

/// A compiled Lua 5.1 chunk of the 32-bit client (`size_t` 4 bytes) rewritten for this 64-bit Lua (`size_t` 8 bytes):
/// only the header byte and the string lengths change. Text, 64-bit and unknown chunks come back as they are.
pub fn widen_lua_chunk(data: &[u8]) -> Vec<u8> {
    fn copy(data: &[u8], at: &mut usize, out: &mut Vec<u8>, count: usize) -> Option<()> {
        out.extend_from_slice(data.get(*at..*at + count)?);
        *at += count;
        Some(())
    }
    fn int(data: &[u8], at: &mut usize, out: &mut Vec<u8>) -> Option<usize> {
        let value = u32::from_le_bytes(data.get(*at..*at + 4)?.try_into().ok()?);
        copy(data, at, out, 4)?;
        Some(value as usize)
    }
    fn string(data: &[u8], at: &mut usize, out: &mut Vec<u8>) -> Option<()> {
        let length = u32::from_le_bytes(data.get(*at..*at + 4)?.try_into().ok()?);
        *at += 4;
        out.extend_from_slice(&u64::from(length).to_le_bytes());
        copy(data, at, out, length as usize)
    }
    fn function(data: &[u8], at: &mut usize, out: &mut Vec<u8>) -> Option<()> {
        string(data, at, out)?;
        copy(data, at, out, 8 + 4)?;
        let code = int(data, at, out)?;
        copy(data, at, out, code * 4)?;
        for _ in 0..int(data, at, out)? {
            match *data.get(*at)? {
                0 => copy(data, at, out, 1)?,
                1 => copy(data, at, out, 2)?,
                3 => copy(data, at, out, 9)?,
                4 => {
                    copy(data, at, out, 1)?;
                    string(data, at, out)?
                }
                _ => return None,
            }
        }
        for _ in 0..int(data, at, out)? {
            function(data, at, out)?;
        }
        let lines = int(data, at, out)?;
        copy(data, at, out, lines * 4)?;
        for _ in 0..int(data, at, out)? {
            string(data, at, out)?;
            copy(data, at, out, 8)?;
        }
        for _ in 0..int(data, at, out)? {
            string(data, at, out)?;
        }
        Some(())
    }
    // Header: signature, version 0x51, format 0, little endian, sizeof int 4, size_t 4, instruction 4, number 8, floating.
    if data.len() < 12 || &data[..5] != b"\x1bLua\x51" || data[6] != 1 || data[7] != 4 || data[8] != 4 || data[9] != 4 || data[10] != 8 {
        return data.to_vec();
    }
    let mut out = data[..12].to_vec();
    out[8] = 8;
    let mut at = 12;
    match function(data, &mut at, &mut out) {
        Some(()) if at == data.len() => out,
        _ => data.to_vec(),
    }
}

/// `GetHatEfResName(n)` for n = 1 ..= the size of `hatEffectTable` (0x9A5CDA); an id without a file gives "".
pub fn hat_names(lua_bytes: &[u8]) -> Vec<String> {
    let lua = Lua::new();
    if lua.load(widen_lua_chunk(lua_bytes)).exec().is_err() {
        return Vec::new();
    }
    let Ok(function) = lua.globals().get::<Function>("GetHatEfResName") else { return Vec::new() };
    let count = lua.globals().get::<Table>("hatEffectTable").map_or(0, |table| table.raw_len());
    (1..=count).map(|n| function.call::<Option<String>>(n).ok().flatten().unwrap_or_default()).collect()
}

enum Value {
    Number(f64),
    Text(String),
    Bool(bool),
    Document(Vec<(String, Value)>),
}

fn read_document(bytes: &[u8]) -> Option<(Vec<(String, Value)>, usize)> {
    let total = usize::try_from(i32::from_le_bytes(bytes.get(..4)?.try_into().ok()?)).ok()?;
    let body = bytes.get(4..total)?;
    let mut fields = Vec::new();
    let mut at = 0;
    loop {
        let kind = *body.get(at)?;
        at += 1;
        if kind == 0 {
            return Some((fields, total));
        }
        let name_len = body.get(at..)?.iter().position(|&byte| byte == 0)?;
        let name = String::from_utf8_lossy(&body[at..at + name_len]).into_owned();
        at += name_len + 1;
        let rest = body.get(at..)?;
        let (value, used) = match kind {
            0x01 => (Value::Number(f64::from_le_bytes(rest.get(..8)?.try_into().ok()?)), 8),
            0x02 => {
                let len = usize::try_from(i32::from_le_bytes(rest.get(..4)?.try_into().ok()?)).ok()?;
                let text = rest.get(4..len.checked_sub(1)?.checked_add(4)?)?;
                (Value::Text(String::from_utf8_lossy(text).into_owned()), 4 + len)
            }
            0x03 => {
                let (document, used) = read_document(rest)?;
                (Value::Document(document), used)
            }
            0x08 => (Value::Bool(*rest.first()? != 0), 1),
            0x10 => (Value::Number(f64::from(i32::from_le_bytes(rest.get(..4)?.try_into().ok()?))), 4),
            0x12 => (Value::Number(i64::from_le_bytes(rest.get(..8)?.try_into().ok()?) as f64), 8),
            _ => return None,
        };
        fields.push((name, value));
        at += used;
    }
}

/// ez2streffect.bson: `{ EZ2STREffect: { <name>: { FilePath, IsAboveUI, IsFloor, IsInfinite, IsSoundLoop, PosX, PosY,
/// QuakeDelay, SoundPath, StartDelayTime } } }`, in file order (the id is 10000 + index, 0x9C9E20). A broken file gives
/// the entries read before the break.
pub fn parse_bson(bytes: &[u8]) -> Vec<BsonEntry> {
    let Some((root, _)) = read_document(bytes) else { return Vec::new() };
    let Some(Value::Document(entries)) = root.into_iter().find(|(name, _)| name == "EZ2STREffect").map(|(_, value)| value) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|(name, value)| {
            let Value::Document(fields) = value else { return None };
            let mut entry = BsonEntry { name: name.to_lowercase(), quake_delay: -1, ..Default::default() };
            for (key, value) in fields {
                match (key.as_str(), value) {
                    ("FilePath", Value::Text(text)) => entry.file_path = text,
                    ("SoundPath", Value::Text(text)) => entry.sound_path = text,
                    ("IsAboveUI", Value::Bool(flag)) => entry.above_ui = flag,
                    ("IsFloor", Value::Bool(flag)) => entry.floor = flag,
                    ("IsInfinite", Value::Bool(flag)) => entry.infinite = flag,
                    ("IsSoundLoop", Value::Bool(flag)) => entry.sound_loop = flag,
                    ("PosX", Value::Number(number)) => entry.pos_x = number as f32,
                    ("PosY", Value::Number(number)) => entry.pos_y = number as f32,
                    ("QuakeDelay", Value::Number(number)) => entry.quake_delay = number as i32,
                    ("StartDelayTime", Value::Number(number)) => entry.start_delay_time = number as i32,
                    _ => {}
                }
            }
            Some(entry)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built_in() -> EffectRegistry {
        EffectRegistry::new(original_exe(), Vec::new(), Vec::new())
    }

    fn bson_doc(name: &str, fields: &[u8]) -> Vec<u8> {
        let mut inner = vec![0x03];
        inner.extend_from_slice(name.as_bytes());
        inner.push(0);
        inner.extend_from_slice(&(fields.len() as i32 + 5).to_le_bytes());
        inner.extend_from_slice(fields);
        inner.push(0);
        inner
    }

    fn sample_bson() -> Vec<u8> {
        let mut fields = vec![0x02];
        fields.extend_from_slice(b"FilePath\0");
        fields.extend_from_slice(&7i32.to_le_bytes());
        fields.extend_from_slice(b"a\\b.st\0");
        fields.extend_from_slice(&[0x08]);
        fields.extend_from_slice(b"IsInfinite\0\x01");
        fields.extend_from_slice(&[0x01]);
        fields.extend_from_slice(b"PosY\0");
        fields.extend_from_slice(&10.0f64.to_le_bytes());
        fields.extend_from_slice(&[0x10]);
        fields.extend_from_slice(b"StartDelayTime\0");
        fields.extend_from_slice(&304i32.to_le_bytes());
        let mut entries = bson_doc("Akumu", &fields);
        entries.extend(bson_doc("Second", &[]));
        let mut group = vec![0x03];
        group.extend_from_slice(b"EZ2STREffect\0");
        group.extend_from_slice(&(entries.len() as i32 + 5).to_le_bytes());
        group.extend_from_slice(&entries);
        group.push(0);
        let mut root = (group.len() as i32 + 5).to_le_bytes().to_vec();
        root.extend_from_slice(&group);
        root.push(0);
        root
    }

    /// The shipped file parses and holds the values of the exe tables.
    #[test]
    fn built_in_table_values() {
        let table = built_in();
        let exe = table.exe();
        assert_eq!((exe.max_id, exe.min_command.as_str()), (60000, "/mineffect"));
        assert_eq!((exe.hat.first, exe.hat.base, exe.bson.base), (2385, 2384, 10000));
        assert_eq!(exe.strs.len(), 1013);
        assert_eq!(exe.random.len(), 2);
        assert_eq!(exe.indexed.len(), 10);
        assert_eq!(exe.waves.len(), 3);
    }

    /// A mod's file replaces the built-in one; a missing or broken file falls back to it, never panics.
    #[test]
    fn archive_file_overrides_and_broken_file_falls_back() {
        let modded = ORIGINAL.replace("max_id: 60000", "max_id: 1000");
        assert_eq!(parse_exe(Some(modded.into_bytes())).max_id, 1000);
        assert_eq!(parse_exe(None).max_id, 60000);
        assert_eq!(parse_exe(Some(b"( not ron".to_vec())).max_id, 60000);
        assert_eq!(parse_exe(Some(Vec::new())).strs.len(), 1013);
    }

    #[test]
    fn plain_and_mineffect_rows_route() {
        let table = built_in();
        let launch = table.launch(1589, |_| 1).unwrap();
        assert_eq!(launch.path.as_deref(), Some("new_soulexpansion\\new_soulexpansion_loop\\new_soulexpansion_loop.str"));
        assert_eq!(launch.min_path.as_deref(), Some("mineffect\\new_soulexpansion\\new_soulexpansion_loop\\new_soulexpansion_loop.str"));
        assert_eq!(launch.candidates(false, |_| false), vec![launch.path.clone().unwrap()]);
        assert_eq!(launch.candidates(true, |_| false), vec![launch.min_path.clone().unwrap()]);
    }

    #[test]
    fn min_loader_row_uses_min_file_only_when_it_exists() {
        let table = built_in();
        let launch = table.launch(1988, |_| 1).unwrap();
        assert!(launch.min_loader);
        let min_file = "4ig_oleumsanctum\\oleumsanctum\\min_oleumsanctum.str".to_owned();
        assert_eq!(launch.candidates(true, |path| path == min_file), vec![min_file.clone()]);
        assert_eq!(launch.candidates(true, |_| false), vec![launch.path.clone().unwrap()]);
        assert_eq!(launch.candidates(false, |_| true), vec![launch.path.clone().unwrap()]);
    }

    #[test]
    fn printf_paths_and_ids_without_files() {
        let table = built_in();
        assert_eq!(table.launch(141, |count| count).unwrap().path.as_deref(), Some("Pneuma3.str"));
        assert_eq!(table.launch(1163, |_| 2).unwrap().path.as_deref(), Some("MeteorStorm\\meteor2.str"));
        assert_eq!(table.launch(1245, |_| 1).unwrap().path.as_deref(), Some("test_effect\\01\\01.str"));
        assert_eq!(table.launch(60001, |_| 1), Err(Skip::OldEngine));
        assert_eq!(table.launch(0, |_| 1), Err(Skip::OldEngine));
    }

    #[test]
    fn flags_and_waves() {
        let table = built_in();
        assert!(table.launch(998, |_| 1).map_or(false, |launch| launch.looped));
        assert!(table.launch(1012, |_| 1).map_or(false, |launch| launch.unique));
        assert_eq!(table.launch(1772, |_| 1).unwrap().sound.as_deref(), Some("effect\\AG_MYSTERY_ILLUSION.wav"));
    }

    /// A registered class this client does not draw reports itself as pending.
    #[test]
    fn undrawn_class_is_pending() {
        let table = built_in();
        assert_eq!(table.launch(990, |_| 1), Err(Skip::Pending("CSpriteEffect".to_owned())));
    }

    #[test]
    fn bson_entries_route_by_index() {
        let entries = parse_bson(&sample_bson());
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "akumu");
        let table = EffectRegistry::new(original_exe(), entries, Vec::new());
        let launch = table.launch(10000, |_| 1).unwrap();
        assert_eq!(launch.path.as_deref(), Some("a\\b.st"));
        assert_eq!((launch.looped, launch.delay_ms, launch.offset), (true, 304, Some([0.0, 10.0])));
        assert_eq!(table.launch(10001, |_| 1).unwrap().path, None);
        assert_eq!(table.launch(10002, |_| 1), Err(Skip::OldEngine));
    }

    #[test]
    fn broken_bson_gives_no_entries() {
        assert!(parse_bson(b"nonsense").is_empty());
        assert!(parse_bson(&sample_bson()[..20]).is_empty());
    }

    #[test]
    fn negative_bson_string_length_does_not_panic() {
        for len in [-1i32, -2, -3, -4, i32::MIN] {
            let mut doc = vec![0x02, b'a', 0];
            doc.extend_from_slice(&len.to_le_bytes());
            doc.extend_from_slice(&[0, 0, 0, 0]);
            let mut bytes = (doc.len() as i32 + 5).to_le_bytes().to_vec();
            bytes.extend_from_slice(&doc);
            bytes.push(0);
            assert!(parse_bson(&bytes).is_empty());
        }
    }

    #[test]
    fn hat_entries_route_to_the_hat_names() {
        let table = EffectRegistry::new(original_exe(), Vec::new(), vec!["a.str".into(), "b.str".into()]);
        assert_eq!(table.hat_id(2), 2386);
        assert_eq!(table.launch(table.hat_id(2), |_| 1).unwrap().path.as_deref(), Some("b.str"));
        assert!(table.launch(table.hat_id(3), |_| 1).is_err());
    }

    #[test]
    fn hat_effects_are_persistent_from_the_data_not_from_the_id() {
        let names = vec!["a.str".to_string()];
        let table = EffectRegistry::new(original_exe(), Vec::new(), names.clone());
        let hat = table.launch(table.hat_id(1), |_| 1).unwrap();
        assert!(hat.looped && hat.unique);
        let mut exe = original_exe();
        exe.hat.persistent = false;
        let hat = EffectRegistry::new(exe, Vec::new(), names).launch(2385, |_| 1).unwrap();
        assert!(!hat.looped && !hat.unique);
    }

    #[test]
    fn modded_hat_range_below_base_does_not_panic() {
        let mut exe = original_exe();
        exe.hat.base = exe.hat.first + 5;
        let table = EffectRegistry::new(exe, Vec::new(), vec!["a.str".into(), "b.str".into()]);
        let first = table.exe().hat.first;
        for id in [first.saturating_sub(1), first, first + 5, first + 6, first + 7] {
            let _ = table.class_of(id);
            let _ = table.launch(id, |_| 1);
        }
    }

    /// The shipped ez2streffect.bson (of the client folder's GRF): 217 entries, the first one akumukesu.
    #[test]
    fn shipped_bson_when_present() {
        let path = r"data\contentdata\effectdata\ez2streffect.bson";
        let Some(bytes) = crate::loaders::test_grf_file(path) else { return };
        let entries = parse_bson(&bytes);
        assert_eq!(entries.len(), 217);
        assert_eq!(entries[0].name, "akumukesu");
        assert_eq!(entries[0].file_path, "SHINKIRO_SHIRANUI\\SS_AKUMUKESU\\akumukesu.str");
    }

    #[test]
    fn shipped_hat_lua_when_present() {
        let path = r"data\luafiles514\lua files\hateffectinfo\hateffectinfo.lub";
        let Some(bytes) = crate::loaders::test_grf_file(path) else { return };
        let names = hat_names(&bytes);
        assert_eq!(names.len(), 213);
        assert_eq!(names[0], "efst_blossom_fluttering\\sakura.str");
        assert_eq!(names[2], "rl_banishing_buster\\vanishing1.str");
    }
}
