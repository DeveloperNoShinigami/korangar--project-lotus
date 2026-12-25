//! Tables of the original option windows, read once from the client's Lua files (mlua, like the Emoji List):
//!
//! - `lua files\optioninfo\cmdinfo.lub` `CmdOnOffOderList`: the ON/OFF commands of the Command List. The exe adds
//!   them in this order through `SetCmdOnOffList` / `c_SetCmdOnOffList` (0x771110, vector 0x1138B08) and draws that
//!   vector on the ON/OFF tab (0x590819). The EXE tab draws the vector 0x1138B14, which nothing fills: it is empty.
//! - `lua files\hotkey.lub` `HOTKEY_1..4` and `KEYNAME`: the rows of Shortcut Settings (`GetHotKey`, `GetKeyDes`).
//!   `EXE` is a `MsgStrID` key; its label comes from `lua files\msgstring_kr.lub`.
//! - `lua files\emotion\emotionlist.lub` `EmotionMsgList`: the emotion of a chat command (`ReqEmotionByMsgStr`).

use std::collections::HashMap;
use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use mlua::{Lua, Table};

use crate::loaders::GameFileLoader;

const CMDINFO: &str = "data\\luafiles514\\lua files\\optioninfo\\cmdinfo.lub";
const HOTKEY: &str = "data\\luafiles514\\lua files\\hotkey.lub";
const MSGSTRING: &str = "data\\luafiles514\\lua files\\msgstring_kr.lub";
const EMOTION: [&str; 2] = [
    "data\\luafiles514\\lua files\\emotion\\emotionlist_f.lub",
    "data\\luafiles514\\lua files\\emotion\\emotionlist.lub",
];

/// One row of a Shortcut Settings table.
#[derive(Clone, Debug)]
pub struct HotkeyEntry {
    /// The `MsgStrID` key of `EXE` (`MSI_HK_SKILLBAR1_1`, ...).
    pub name: String,
    pub label: String,
    /// Default key and modifier (Windows virtual key codes, 0 = none).
    pub key: (u16, u16),
}

#[derive(Default)]
pub struct OptionsData {
    pub on_off: Vec<String>,
    /// `HOTKEY_1..HOTKEY_4` (index = table number - 1).
    pub hotkeys: [Vec<HotkeyEntry>; 4],
    pub key_names: HashMap<u16, String>,
    pub emotions: HashMap<String, u8>,
}

static DATA: OnceLock<OptionsData> = OnceLock::new();

/// The tables; empty until [`load`] ran (and for a file that is missing).
pub fn data() -> &'static OptionsData {
    DATA.get_or_init(OptionsData::default)
}

/// Reads the tables (first call wins).
pub fn load(loader: &GameFileLoader) {
    DATA.get_or_init(|| {
        let message = |id: u32| crate::features::chat::msg_table(loader).0.get(id as usize).cloned().unwrap_or_default();
        OptionsData {
            on_off: on_off(loader).unwrap_or_default(),
            hotkeys: hotkeys(loader).unwrap_or_default(),
            key_names: key_names(loader).unwrap_or_default(),
            emotions: emotions(loader, &message).unwrap_or_default(),
        }
    });
}

impl OptionsData {
    /// `GetKeyDes`: "Alt + 1", "F1", "" for no key.
    pub fn key_text(&self, (key, modifier): (u16, u16)) -> String {
        let Some(name) = self.key_names.get(&key) else { return String::new() };
        match self.key_names.get(&modifier) {
            Some(modifier) => format!("{modifier} + {name}"),
            None => name.clone(),
        }
    }

    /// The key code of a `KEYNAME` entry ("F5", "Q", ...), case-insensitive.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn key_code(&self, name: &str) -> Option<u16> {
        self.key_names.iter().find(|(_, key)| key.eq_ignore_ascii_case(name)).map(|(code, _)| *code)
    }
}

fn read(loader: &GameFileLoader, state: &Lua, file: &str) -> mlua::Result<()> {
    let data = loader.get(file).map_err(|_| mlua::Error::runtime(format!("missing {file}")))?;
    state.load(&data).exec()
}

fn on_off(loader: &GameFileLoader) -> mlua::Result<Vec<String>> {
    let state = Lua::new();
    // CmdHelpList refers to MsgStrID, which this table does not need.
    state.load("MsgStrID = setmetatable({}, { __index = function(_, key) return key end })").exec()?;
    read(loader, &state, CMDINFO)?;
    state.globals().get::<Table>("CmdOnOffOderList")?.sequence_values::<String>().collect()
}

fn lua_with_names(loader: &GameFileLoader) -> mlua::Result<Lua> {
    let state = Lua::new();
    state.load("MsgStrID = setmetatable({}, { __index = function(_, key) return key end })").exec()?;
    read(loader, &state, HOTKEY)?;
    Ok(state)
}

fn hotkeys(loader: &GameFileLoader) -> mlua::Result<[Vec<HotkeyEntry>; 4]> {
    let state = lua_with_names(loader)?;
    // The English labels (the GRF copy is Korean); a missing label falls back to the key name.
    let labels = Lua::new();
    let labels = read(loader, &labels, MSGSTRING)
        .and_then(|_| labels.globals().get::<Table>("MsgStrID"))
        .ok();
    let mut tables: [Vec<HotkeyEntry>; 4] = Default::default();
    for (index, entries) in tables.iter_mut().enumerate() {
        let Ok(table) = state.globals().get::<Table>(format!("HOTKEY_{}", index + 1)) else { continue };
        for row in 0.. {
            let Ok(entry) = table.get::<Table>(row) else { break };
            let name: String = entry.get("EXE")?;
            let key = (entry.get::<Option<u16>>("KEY1")?.unwrap_or(0), entry.get::<Option<u16>>("KEY2")?.unwrap_or(0));
            let label = labels
                .as_ref()
                .and_then(|labels| labels.get::<Option<String>>(name.as_str()).ok().flatten())
                .unwrap_or_else(|| name.clone());
            entries.push(HotkeyEntry { name, label, key });
        }
    }
    Ok(tables)
}

fn key_names(loader: &GameFileLoader) -> mlua::Result<HashMap<u16, String>> {
    let state = lua_with_names(loader)?;
    state.globals().get::<Table>("KEYNAME")?.pairs::<u16, String>().collect()
}

fn emotions(loader: &GameFileLoader, message: &dyn Fn(u32) -> String) -> mlua::Result<HashMap<String, u8>> {
    let state = Lua::new();
    state.scope(|scope| {
        let get = scope.create_function(|_, id: u32| Ok(message(id)))?;
        state.globals().set("c_GetMsgString", get)?;
        for file in EMOTION {
            read(loader, &state, file)?;
        }
        Ok(())
    })?;
    let list = state.globals().get::<Table>("EmotionMsgList")?;
    Ok(list
        .pairs::<String, i64>()
        .filter_map(Result::ok)
        .filter_map(|(command, emotion)| Some((command, u8::try_from(emotion).ok()?)))
        .collect())
}
