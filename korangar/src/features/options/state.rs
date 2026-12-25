use std::collections::BTreeMap;

use korangar_interface::element::StateElement;
use rust_state::RustState;

/// Window state of the option windows (the values themselves are `ClientState::game_settings`).
#[derive(Default, RustState, StateElement)]
pub struct OptionsState {
    /// Game Settings tab: 0 Basic, 1 Advanced.
    pub game_tab: usize,
    /// Command List tab: 0 ON/OFF, 1 EXE.
    pub command_tab: usize,
    pub command_scroll: usize,
    pub command_row: Option<usize>,
    /// Shortcut Settings tab position (0 Skill Bar, 1 Skill Bar 2, 2 Interface, 3 Macros) and page.
    pub shortcut_tab: usize,
    pub shortcut_page: usize,
    pub shortcut_row: Option<usize>,
    /// The row waiting for a key: (hotkey table 1..=4, index).
    #[hidden_element]
    pub capture: Option<(usize, usize)>,
    /// Keys and battle mode when Shortcut Settings opened, restored by cancel / close.
    #[hidden_element]
    pub shortcut_backup: Option<(BTreeMap<String, (u16, u16)>, bool)>,
    /// The map BGM that plays (or would play while `/bgm` is off).
    pub bgm_track: Option<String>,
}
