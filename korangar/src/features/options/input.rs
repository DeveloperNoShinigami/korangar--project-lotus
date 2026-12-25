//! Input events of the option windows and the ON/OFF chat commands.

use korangar_networking::MessageColor;

use super::windows::{CommandListWindow, ShortcutListWindow, ShortcutSettingsWindow};
use super::{COMMAND_ALIASES, COMMAND_MESSAGES, data};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// Colour of the command lines (exe 0x77EA4E push 0x64FFFF).
const COMMAND_COLOR: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 100 };

/// An event of the option windows (`InputEvent::Options`).
#[derive(Clone, Debug)]
pub enum OptionsInput {
    ToggleShortcutSettings,
    ToggleShortcutList,
    ToggleCommandList,
    /// Set (`Some`) or toggle (`None`) an ON/OFF command (`/noctrl`, `/bgm`, ...) and print its chat line.
    SetCommand { name: String, value: Option<bool> },
    /// Game Settings sliders, 0..=127.
    SetVolume { bgm: Option<u8>, effect: Option<u8> },
    /// Game Settings "Reset": every option back to its default (keys and macros stay).
    ResetGameSettings,
    /// Send the text of Shortcut List row `index` (Alt+1..Alt+0).
    RunMacro { index: usize },
    /// Shortcut Settings: wait for a key for row `index` of hotkey table `table`.
    StartCapture { table: usize, index: usize },
    /// Shortcut Settings: the key for the waiting row ((0, 0) removes it).
    AssignKey { key: (u16, u16) },
    ShortcutOk,
    /// Cancel and close: back to the keys of the moment the window opened.
    ShortcutCancel,
    /// Every key back to hotkey.lub.
    ShortcutReset,
    /// Re-read the settings into the audio engine and the key bindings (after a direct settings change).
    Apply,
}

impl Client {
    /// Handles one `InputEvent::Options`.
    pub(crate) fn handle_options_input(&mut self, event: OptionsInput) {
        let in_game = self.client_state.try_follow(this_entity()).is_some();
        match event {
            OptionsInput::ToggleShortcutSettings => match self.interface.is_window_with_class_open(WindowClass::ShortcutSettings) {
                true => self.handle_options_input(OptionsInput::ShortcutCancel),
                false => {
                    let settings = self.client_state.follow(client_state().game_settings());
                    let backup = (settings.hotkeys.clone(), settings.battle_mode);
                    let options = self.client_state.follow_mut(client_state().options());
                    options.shortcut_backup = Some(backup);
                    options.capture = None;
                    options.shortcut_row = None;
                    self.interface.open_window(ShortcutSettingsWindow);
                }
            },
            OptionsInput::ToggleShortcutList if in_game => match self.interface.is_window_with_class_open(WindowClass::ShortcutList) {
                true => self.interface.close_window_with_class(WindowClass::ShortcutList),
                false => self.interface.open_window(ShortcutListWindow),
            },
            OptionsInput::ToggleCommandList if in_game => match self.interface.is_window_with_class_open(WindowClass::CommandList) {
                true => self.interface.close_window_with_class(WindowClass::CommandList),
                false => self.interface.open_window(CommandListWindow),
            },
            OptionsInput::ToggleShortcutList | OptionsInput::ToggleCommandList => {}
            OptionsInput::SetCommand { name, value } => self.set_command(&name, value),
            OptionsInput::SetVolume { bgm, effect } => {
                let settings = self.client_state.follow_mut(client_state().game_settings());
                if let Some(bgm) = bgm {
                    settings.bgm_volume = bgm.min(127);
                }
                if let Some(effect) = effect {
                    settings.effect_volume = effect.min(127);
                }
                self.apply_options();
            }
            OptionsInput::ResetGameSettings => {
                self.client_state.follow_mut(client_state().game_settings()).reset_options();
                self.apply_options();
            }
            OptionsInput::RunMacro { index } => {
                let text = self
                    .client_state
                    .follow(client_state().game_settings())
                    .macros
                    .get(index)
                    .cloned()
                    .unwrap_or_default();
                if !text.is_empty() {
                    self.input_event_buffer.push(InputEvent::SendMessage { text });
                }
            }
            OptionsInput::StartCapture { table, index } => {
                let options = self.client_state.follow_mut(client_state().options());
                options.capture = Some((table, index));
            }
            OptionsInput::AssignKey { key } => {
                let Some((table, index)) = self.client_state.follow_mut(client_state().options()).capture.take() else { return };
                self.assign_key(table, index, key);
            }
            OptionsInput::ShortcutOk => {
                let options = self.client_state.follow_mut(client_state().options());
                options.shortcut_backup = None;
                options.capture = None;
                self.interface.close_window_with_class(WindowClass::ShortcutSettings);
            }
            OptionsInput::ShortcutCancel => {
                let options = self.client_state.follow_mut(client_state().options());
                options.capture = None;
                if let Some((hotkeys, battle_mode)) = options.shortcut_backup.take() {
                    let settings = self.client_state.follow_mut(client_state().game_settings());
                    settings.hotkeys = hotkeys;
                    settings.battle_mode = battle_mode;
                }
                self.interface.close_window_with_class(WindowClass::ShortcutSettings);
                self.apply_options();
            }
            OptionsInput::ShortcutReset => {
                self.client_state.follow_mut(client_state().game_settings()).hotkeys.clear();
                self.apply_options();
            }
            OptionsInput::Apply => self.apply_options(),
        }
    }

    /// Gives row `index` of `table` the key, taking it away from every other row that has it.
    pub(crate) fn assign_key(&mut self, table: usize, index: usize, key: (u16, u16)) {
        let tables: Vec<usize> = (1..=data::data().hotkeys.len()).collect();
        let settings = self.client_state.follow_mut(client_state().game_settings());
        if key.0 != 0 {
            for &other_table in &tables {
                for other_index in 0..data::data().hotkeys[other_table - 1].len() {
                    if (other_table, other_index) != (table, index) && super::key_of(settings, other_table, other_index) == key {
                        settings.hotkeys.insert(format!("{other_table}-{other_index}"), (0, 0));
                    }
                }
            }
        }
        settings.hotkeys.insert(format!("{table}-{index}"), key);
        self.apply_options();
    }

    /// Volumes (`/bgm` and `/sound` off = 0) and key bindings from the settings.
    pub(crate) fn apply_options(&mut self) {
        let settings = self.client_state.follow(client_state().game_settings());
        let bgm = match settings.command("/bgm") {
            true => 0.1 * f32::from(settings.bgm_volume) / 100.0,
            false => 0.0,
        };
        let effect = match settings.command("/sound") {
            true => f32::from(settings.effect_volume) / 100.0,
            false => 0.0,
        };
        self.audio_engine.set_background_music_volume(bgm);
        self.audio_engine.set_sound_effect_volume(effect);
        self.audio_engine.set_spatial_sound_effect_volume(effect);
        let bindings = super::bindings(settings);
        self.input_system.set_bindings(bindings);
    }

    fn set_command(&mut self, name: &str, value: Option<bool>) {
        let settings = self.client_state.follow_mut(client_state().game_settings());
        let value = value.unwrap_or(!settings.command(name));
        settings.set_command(name, value);
        if let Some(&(_, on, off)) = COMMAND_MESSAGES.iter().find(|(command, ..)| *command == name) {
            let text = self.msg_text(if value { on } else { off });
            self.talk_line(text, COMMAND_COLOR, ChatChannel::System, 0);
        }
        self.apply_options();
    }

    /// The chat commands of the option windows: the ON/OFF commands of the Command List (and their short forms) and
    /// the emotion commands (`EmotionMsgList`). Returns `true` when the line was consumed.
    pub(crate) fn options_chat_command(&mut self, text: &str) -> bool {
        let text = text.trim();
        let name = COMMAND_ALIASES
            .iter()
            .find(|(alias, _)| alias.eq_ignore_ascii_case(text))
            .map_or(text, |(_, command)| command);
        // Not in CmdOnOffOderList: the exe handles 0xE3 apart from the Command List.
        if name.eq_ignore_ascii_case("/mineffect") {
            self.set_command("/mineffect", None);
            return true;
        }
        if let Some(command) = data::data().on_off.iter().find(|command| command.eq_ignore_ascii_case(name)) {
            let command = command.clone();
            self.set_command(&command, None);
            return true;
        }
        if let Some(&emotion) = data::data().emotions.get(text) {
            self.input_event_buffer.push(InputEvent::SendEmotion { emotion });
            return true;
        }
        false
    }
}
