use std::collections::BTreeMap;

#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, print_debug};
use korangar_interface::element::StateElement;
use ron::ser::PrettyConfig;
use rust_state::RustState;
use serde::{Deserialize, Serialize};

/// The options of the original Game Settings, Shortcut Settings, Command List and Shortcut List windows.
///
/// Every ON/OFF command of the Command List (`CmdOnOffOderList`) is one value: `/noctrl` is [`Self::auto_attack`],
/// the others live in [`Self::commands`] (the Game Settings checkboxes run the same commands, exe SendMsg 0xAB7C40).
#[derive(Clone, Serialize, Deserialize, RustState, StateElement)]
pub struct GameSettings {
    /// `/noctrl`: attack by clicking a monster once (Game Settings "NoCtrl").
    #[serde(default = "yes")]
    pub auto_attack: bool,
    /// The other ON/OFF commands by name (`/fog`, `/bgm`, ...); a missing name has its default.
    #[hidden_element]
    #[serde(default)]
    pub commands: BTreeMap<String, bool>,
    /// BGM slider, 0..=127 (range 0x568FB0(0x7F, 1, 0x80); `OptionInfoList.Bgm_Volume` default 100).
    #[serde(default = "volume")]
    pub bgm_volume: u8,
    /// Effect slider, 0..=127 (`OptionInfoList.Effect_Volume` default 100).
    #[serde(default = "volume")]
    pub effect_volume: u8,
    #[serde(default = "yes")]
    pub expand_damage: bool,
    #[serde(default = "yes")]
    pub display_map_name: bool,
    #[serde(default)]
    pub rodex_from_all: bool,
    /// Advanced tab checkboxes (stored; the Korangar renderer has no equivalent).
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default)]
    pub fixed_mouse: bool,
    #[serde(default)]
    pub trilinear: bool,
    #[serde(default)]
    pub emblem_frame: bool,
    /// Shortcut Settings "Enable Battle mode" (optioninfo.lub CmdOnOffList ["/battlemode"] = 0: OFF).
    #[serde(default)]
    pub battle_mode: bool,
    /// UIFriendOptionWnd (SaveData\OptionInfo.lua, written on exit by 0x86DD00, read by 0x86BB30, default 1): AutoOpen1to1Window
    /// (strangers, 0x1134B58), AutoOpen1to1Window_Friend (0x1134B60) and PlaySound_Open1to1Window (0x1134B5C).
    #[hidden_element]
    #[serde(default = "whisper_options")]
    pub whisper_options: [bool; 3],
    /// MESSENGERGROUPWNDINFO: the one record of UIMessengerGroupWnd, shared by its friend and party mode.
    #[hidden_element]
    #[serde(default)]
    pub messenger: MessengerRecord,
    /// Shortcut List texts of Alt+1..Alt+0.
    #[hidden_element]
    #[serde(default = "default_macros")]
    pub macros: Vec<String>,
    /// Keys the user assigned in Shortcut Settings, `"<table>-<index>"` -> (key, modifier) as Windows virtual key
    /// codes (`USERKEY_%d` of hotkey.lub; (0, 0) removes the key).
    #[hidden_element]
    #[serde(default)]
    pub hotkeys: BTreeMap<String, (u16, u16)>,
    /// SHOWTIPSATSTARTUP [0xE9678C] (static default 1; the exe keeps it in HKLM as a REG_DWORD, read at start by
    /// 0x8A57D9 and normalised to 0 / 1 at 0x8A580F): the tip window opens on the first map entry (0x771C1B) and
    /// its "Open on Startup" checkbox starts from it (0x58D2DD).
    #[hidden_element]
    #[serde(default = "yes")]
    pub show_tips_at_startup: bool,
}

/// The registry record MESSENGERGROUPWNDINFO of kro_c1.exe (`HKLM\Software\Gravity Soft\Ragnarok\UIRectInfo`, keys
/// `.X .Y .W .H .SHOW .RADIO .SIZEMODE`, strings 0xD28428-0xD284C0): loaded by 0x630170 (from WinMain 0x8A86ED) and saved by
/// 0x644B30 (from WinMain 0x8A8872, after 0x640F10 has closed the windows). Defaults 0x6246E0: (300, 200, 273, 326), SHOW 0,
/// RADIO 1, SIZEMODE 0; the loader keeps a record only when SIZEMODE <= 2, W >= 243 and H >= 166, else the defaults.
///
/// UIMessengerGroupWnd is one window with two modes, so the one record serves both: its save slot 0x9EAC40 copies X, Y, W, H,
/// the mode ([win+0x26C] -> RADIO, 0 friend, 1 party) and the layout ([win+0x248] -> SIZEMODE) into it; SHOW is set when the
/// window is created (0x63623D) and cleared when the user closes it (0x62C1FE), so it stays set at exit (0x640F10 closes the
/// windows without clearing it) and 0x634CD2 makes the window again while the game windows are set up.
///
/// X, Y, W and H are in design pixels (screen pixels over the interface scale), like the exe's pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MessengerRecord {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub show: bool,
    /// 0 = friend mode, 1 = party mode ([mgr+0x704]; Alt+H writes 0, Alt+Z 1, the tray icon opens this mode).
    pub radio: u8,
    /// The layout: 0 = 273 wide, 1 = 243 wide ([mgr+0x708]).
    pub size_mode: u8,
}

impl Default for MessengerRecord {
    fn default() -> Self {
        Self {
            x: 300.0,
            y: 200.0,
            w: 273.0,
            h: 326.0,
            show: false,
            radio: 1,
            size_mode: 0,
        }
    }
}

impl MessengerRecord {
    /// The loader's check (0x630170).
    pub fn is_valid(&self) -> bool {
        self.size_mode <= 2 && self.radio <= 1 && self.w >= 243.0 && self.h >= 166.0
    }
}

/// `CmdOnOffList` of `lua files\optioninfo\optioninfo.lub`: the commands that start ON (the others start OFF).
pub const COMMANDS_ON: &[&str] = &[
    "/noctrl", "/skillfail", "/showname", "/fog", "/aura", "/miss", "/effect", "/bgm", "/sound", "/loginout", "/shopping",
    "/stateinfo", "/skillsnap", "/btg",
];

/// Shortcut List defaults: msgstringtable 544..=554 without 548 (the emotion commands /! /? /ho /lv /swt /ic /an /ag
/// /$ /...).
pub const DEFAULT_MACROS: [&str; 10] = ["/!", "/?", "/ho", "/lv", "/swt", "/ic", "/an", "/ag", "/$", "/..."];

fn yes() -> bool {
    true
}

fn whisper_options() -> [bool; 3] {
    [true; 3]
}

fn volume() -> u8 {
    100
}

fn default_macros() -> Vec<String> {
    DEFAULT_MACROS.map(str::to_owned).to_vec()
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            auto_attack: true,
            commands: BTreeMap::new(),
            bgm_volume: 100,
            effect_volume: 100,
            expand_damage: true,
            display_map_name: true,
            rodex_from_all: false,
            fullscreen: false,
            fixed_mouse: false,
            trilinear: false,
            emblem_frame: false,
            battle_mode: false,
            whisper_options: [true; 3],
            messenger: MessengerRecord::default(),
            macros: DEFAULT_MACROS.map(str::to_owned).to_vec(),
            hotkeys: BTreeMap::new(),
            show_tips_at_startup: true,
        }
    }
}

impl GameSettings {
    const FILE_NAME: &'static str = "client/game_settings.ron";

    pub fn new() -> Self {
        let mut settings = Self::load().unwrap_or_else(|| {
            #[cfg(feature = "debug")]
            print_debug!("failed to load game settings from {}", Self::FILE_NAME.magenta());
            Default::default()
        });
        // The Shortcut List edits the ten texts by index.
        settings.macros.resize(DEFAULT_MACROS.len(), String::new());
        if !settings.messenger.is_valid() {
            settings.messenger = MessengerRecord::default();
        }
        settings
    }

    pub fn load() -> Option<Self> {
        #[cfg(feature = "debug")]
        print_debug!("loading game settings from {}", Self::FILE_NAME.magenta());
        std::fs::read_to_string(Self::FILE_NAME)
            .ok()
            .and_then(|data| ron::from_str(&data).ok())
    }

    pub fn save(&self) {
        #[cfg(feature = "debug")]
        print_debug!("saving game settings to {}", Self::FILE_NAME.magenta());

        let data = ron::ser::to_string_pretty(self, PrettyConfig::new()).unwrap();

        if let Err(_error) = std::fs::write(Self::FILE_NAME, data) {
            #[cfg(feature = "debug")]
            print_debug!(
                "failed to save game settings to {}: {:?}",
                Self::FILE_NAME.magenta(),
                _error.red()
            );
        }
    }

    /// Value of an ON/OFF command (`/noctrl`, `/fog`, ...), its default when it was never set.
    pub fn command(&self, name: &str) -> bool {
        match name {
            "/noctrl" => self.auto_attack,
            _ => self.commands.get(name).copied().unwrap_or_else(|| COMMANDS_ON.contains(&name)),
        }
    }

    pub fn set_command(&mut self, name: &str, value: bool) {
        match name {
            "/noctrl" => self.auto_attack = value,
            _ => {
                self.commands.insert(name.to_owned(), value);
            }
        }
    }

    /// The plain checkboxes of Game Settings by field name (`expand_damage`, `fullscreen`, ...).
    pub fn flag_mut(&mut self, name: &str) -> Option<&mut bool> {
        Some(match name {
            "expand_damage" => &mut self.expand_damage,
            "display_map_name" => &mut self.display_map_name,
            "rodex_from_all" => &mut self.rodex_from_all,
            "fullscreen" => &mut self.fullscreen,
            "fixed_mouse" => &mut self.fixed_mouse,
            "trilinear" => &mut self.trilinear,
            "emblem_frame" => &mut self.emblem_frame,
            "battle_mode" => &mut self.battle_mode,
            _ => return None,
        })
    }

    pub fn flag(&self, name: &str) -> bool {
        match name {
            "expand_damage" => self.expand_damage,
            "display_map_name" => self.display_map_name,
            "rodex_from_all" => self.rodex_from_all,
            "fullscreen" => self.fullscreen,
            "fixed_mouse" => self.fixed_mouse,
            "trilinear" => self.trilinear,
            "emblem_frame" => self.emblem_frame,
            "battle_mode" => self.battle_mode,
            _ => false,
        }
    }

    /// Everything back to the defaults except the keys, macros and SHOWTIPSATSTARTUP (Game Settings "Reset"; the
    /// exe's tip flag is a registry value, not an option).
    pub fn reset_options(&mut self) {
        let mut fresh = Self::default();
        std::mem::swap(&mut fresh.macros, &mut self.macros);
        std::mem::swap(&mut fresh.hotkeys, &mut self.hotkeys);
        fresh.battle_mode = self.battle_mode;
        fresh.show_tips_at_startup = self.show_tips_at_startup;
        fresh.whisper_options = self.whisper_options;
        fresh.messenger = self.messenger;
        std::mem::swap(self, &mut fresh);
        // The old values are not saved (Drop writes the file).
        std::mem::forget(fresh);
    }
}

impl Drop for GameSettings {
    fn drop(&mut self) {
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_default_and_alias() {
        let mut settings = GameSettings::default();
        assert!(settings.command("/noctrl") && settings.command("/fog") && !settings.command("/noshift"));
        settings.set_command("/noctrl", false);
        settings.set_command("/noshift", true);
        assert!(!settings.auto_attack && settings.command("/noshift"));
        settings.macros[0] = "hi".into();
        settings.reset_options();
        assert!(settings.auto_attack && !settings.command("/noshift") && settings.macros[0] == "hi");
        let old: GameSettings = ron::from_str("(auto_attack: false)").unwrap();
        assert!(!old.auto_attack && old.macros[1] == "/?");
        std::mem::forget(old);
        std::mem::forget(settings);
    }

    /// The defaults of 0x6246E0 and the loader check of 0x630170; a record written by an older file is read field by field.
    #[test]
    fn messenger_record_defaults_and_validity() {
        let record = MessengerRecord::default();
        assert_eq!((record.x, record.y, record.w, record.h), (300.0, 200.0, 273.0, 326.0));
        assert!(!record.show && record.radio == 1 && record.size_mode == 0 && record.is_valid());
        assert!(!MessengerRecord { size_mode: 3, ..record }.is_valid());
        assert!(!MessengerRecord { w: 242.0, ..record }.is_valid());
        assert!(!MessengerRecord { h: 165.0, ..record }.is_valid());
        assert!(MessengerRecord { w: 243.0, h: 166.0, size_mode: 2, ..record }.is_valid());
        let partial: MessengerRecord = ron::from_str("(x: 12.0, show: true)").unwrap();
        assert_eq!((partial.x, partial.y, partial.show, partial.radio), (12.0, 200.0, true, 1));
        // Game Settings "Reset" leaves the window record alone.
        let mut settings = GameSettings::default();
        settings.messenger = MessengerRecord { x: 5.0, show: true, radio: 0, ..record };
        settings.reset_options();
        assert!(settings.messenger.show && settings.messenger.radio == 0 && settings.messenger.x == 5.0);
        std::mem::forget(settings);
    }
}
