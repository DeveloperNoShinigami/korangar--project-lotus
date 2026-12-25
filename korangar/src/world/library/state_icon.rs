//! Status icons of the original client (R5): `stateiconimginfo.lub` (EFST id -> `effect\*.tga`, priority) and
//! `stateiconinfo.lub` (tooltip lines, colours, time limit flags), both keyed through `efstids.lub`. The parsed table is
//! cached in `client/cache/stateicon.ron`, keyed by a hash of the three lub files (re-parsed when one changes).

use std::hash::{DefaultHasher, Hash, Hasher};

use hashbrown::HashMap;
use korangar_loaders::FileLoader;
use mlua::Lua;
use serde::{Deserialize, Serialize};

use super::state_icon_fallback::STATE_ICON_FALLBACK;
use super::{HashMapExt, Library, Table, fix_encoding};
use crate::loaders::GameFileLoader;

const STATE_ICON_DIRECTORY: &str = "data\\luafiles514\\lua files\\stateicon\\";
const STATE_ICON_CACHE: &str = "client/cache/stateicon.ron";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StateIcon {
    /// File name inside `data\texture\effect\` (empty when the id has no image).
    pub image: String,
    /// `PRIORITY_GOLD` 0 .. `PRIORITY_WHITE` 4 of `StateIconImgList` (the official sort key of the icon column).
    pub priority: u8,
    /// Tooltip lines (`descript`): text and RGB colour (`None` = default colour). `%s` is the remaining time.
    pub description: Vec<(String, Option<[u8; 3]>)>,
    /// `haveTimeLimit`.
    pub has_time_limit: bool,
    /// `posTimeLimitStr`: 1-based line that receives the remaining time.
    pub time_line: u8,
}

/// Every EFST id of `efstids.lub` that `StateIconImgList` or `StateIconList` references, and the ids referenced there that
/// `efstids.lub` does not define (kept for the loader check of `kg_state_icon_table`).
#[derive(Default, Serialize, Deserialize)]
pub struct StateIconStorage {
    pub icons: HashMap<u16, StateIcon>,
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub unresolved: Vec<String>,
}

/// Contents of `client/cache/stateicon.ron`.
#[derive(Serialize, Deserialize)]
struct StateIconCache {
    source_hash: u64,
    table: StateIconStorage,
}

/// A script string as text: valid UTF-8 (byte-as-char) goes through `fix_encoding`; raw bytes (not produced by the loaders) are mapped first.
fn lua_text(text: &mlua::String) -> String {
    match text.to_str() {
        Ok(text) => fix_encoding(text.to_string()),
        Err(_) => fix_encoding(text.as_bytes().iter().map(|&byte| byte as char).collect()),
    }
}

fn color(value: Option<mlua::Table>) -> Option<[u8; 3]> {
    let table = value?;
    Some([table.get(1).ok()?, table.get(2).ok()?, table.get(3).ok()?])
}

impl Table for StateIcon {
    type Key<'a> = u16;
    type Storage = StateIconStorage;

    fn load(game_file_loader: &GameFileLoader) -> mlua::Result<Self::Storage> {
        let data = ["efstids.lub", "stateiconimginfo.lub", "stateiconinfo.lub"].map(|file| {
            let path = format!("{STATE_ICON_DIRECTORY}{file}");
            game_file_loader.get(&path).unwrap_or_else(|_| panic!("failed to open lua file {path}"))
        });
        let mut hasher = DefaultHasher::new();
        data.hash(&mut hasher);
        let source_hash = hasher.finish();

        if let Some(cache) = std::fs::read_to_string(STATE_ICON_CACHE)
            .ok()
            .and_then(|text| ron::from_str::<StateIconCache>(&text).ok())
            .filter(|cache| cache.source_hash == source_hash)
        {
            return Ok(cache.table);
        }

        let table = Self::parse(&data)?;
        let cache = StateIconCache { source_hash, table };
        if let Ok(text) = ron::to_string(&cache) {
            // A cache that cannot be written only costs the parse on the next start.
            let _ = std::fs::create_dir_all("client/cache").and_then(|_| std::fs::write(STATE_ICON_CACHE, text));
        }
        Ok(cache.table)
    }

    fn try_get<'a, 'b>(library: &'a Library, key: Self::Key<'b>) -> Option<&'a Self> {
        library.state_icon_table.icons.get(&key)
    }

    fn get<'a, 'b>(library: &'a Library, key: Self::Key<'b>) -> &'a Self {
        static DEFAULT: StateIcon = StateIcon {
            image: String::new(),
            priority: 4,
            description: Vec::new(),
            has_time_limit: false,
            time_line: 0,
        };
        Self::try_get(library, key).unwrap_or(&DEFAULT)
    }
}

impl StateIcon {
    /// Runs `efstids.lub`, `stateiconimginfo.lub` and `stateiconinfo.lub` (in that order) and collects the icons.
    fn parse(data: &[Vec<u8>; 3]) -> mlua::Result<StateIconStorage> {
        // A key `EFST_IDs.X` with an undefined X evaluates to nil and makes the table constructor fail, so record the
        // missing names through a metatable that answers with a unique negative id instead.
        let state = Lua::new();
        state.load(&super::lua_source(data[0].clone())).exec()?;
        state
            .load(
                "__unresolved = {} local n = -1 setmetatable(EFST_IDs, { __index = function(t, k) table.insert(__unresolved, k) n = n - 1 \
                 rawset(t, k, n) return n end })",
            )
            .exec()?;
        for data in &data[1..] {
            state.load(&super::lua_source(data.clone())).exec()?;
        }

        let globals = state.globals();
        let mut icons: HashMap<u16, StateIcon> = HashMap::new();

        if let Ok(list) = globals.get::<mlua::Table>("StateIconImgList") {
            for (priority, images) in list.pairs::<u8, mlua::Table>().flatten() {
                // Text scripts were re-encoded by `lua_source` and bytecode by lunify (both byte-as-char UTF-8): read the string, then fix the encoding.
                for (id, image) in images.pairs::<i64, mlua::String>().flatten() {
                    if let Ok(id) = u16::try_from(id) {
                        let icon = icons.entry(id).or_default();
                        icon.image = lua_text(&image);
                        icon.priority = priority;
                    }
                }
            }
        }

        if let Ok(list) = globals.get::<mlua::Table>("StateIconList") {
            for (id, info) in list.pairs::<i64, mlua::Table>().flatten() {
                let Ok(id) = u16::try_from(id) else { continue };
                let icon = icons.entry(id).or_default();
                icon.has_time_limit = info.get::<u8>("haveTimeLimit").unwrap_or(0) != 0;
                icon.time_line = info.get::<u8>("posTimeLimitStr").unwrap_or(0);
                if let Ok(lines) = info.get::<mlua::Table>("descript") {
                    for line in lines.sequence_values::<mlua::Table>().flatten() {
                        let text = line
                            .get::<mlua::String>(1)
                            .map(|text| lua_text(&text))
                            .unwrap_or_default();
                        icon.description.push((text, color(line.get(2).ok())));
                    }
                }
            }
        }

        // The official client asks the lub first and falls back to its hard-coded table.
        for &(id, priority, image) in STATE_ICON_FALLBACK {
            let icon = icons.entry(id).or_default();
            if icon.image.is_empty() {
                icon.image = image.to_owned();
                icon.priority = priority;
            }
        }

        let unresolved = globals
            .get::<mlua::Table>("__unresolved")
            .map(|table| table.sequence_values::<String>().flatten().collect())
            .unwrap_or_default();

        Ok(StateIconStorage {
            icons: icons.compact(),
            unresolved,
        })
    }
}

impl Library {
    /// The parsed state icon tables (for the loader check).
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn state_icons(&self) -> &StateIconStorage {
        &self.state_icon_table
    }
}
