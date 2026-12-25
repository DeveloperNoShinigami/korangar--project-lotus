//! MCP tools of the option windows: `kg_settings` (Game Settings / Command List values and Shortcut Settings keys)
//! and `kg_macro` (Shortcut List).

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::options::{OptionsInput, OptionsStatePathExt, TAB_TABLES, data, key_of};
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::settings::GraphicsSettingsPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the option tools that run on the main thread.
#[derive(Debug)]
pub enum OptionsOp {
    Get,
    /// `key=value` pairs: an ON/OFF command (`noctrl`, `/bgm`, ...), `bgm` / `effect` (0..=127) or a flag
    /// (`expand_damage`, `battle_mode`, ...).
    Set { pairs: Vec<(String, String)> },
    /// `<table>-<row>=<key>`: row (1-based) of hotkey table 1..=4 gets the key ("F5", "Alt+1", "none").
    Hotkey { spec: String },
    MacroSet { index: usize, text: String },
    MacroRun { index: usize },
    /// `kg_audio`: optionally plays a wave of `data\wav` as a sound effect.
    Audio { play: Option<String> },
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_settings",
        title: "Game settings",
        description: "Reads or changes the options of Game Settings, the Command List (ON/OFF commands) and Shortcut Settings. \
                      Without arguments it returns everything. 'set': space separated key=value pairs, keys are ON/OFF commands \
                      (noctrl, fog, bgm_on, /sound...), bgm / effect (volume 0-127) or expand_damage, display_map_name, \
                      rodex_from_all, fullscreen, fixed_mouse, trilinear, emblem_frame, battle_mode, enhanced_effects (Graphics Settings: modern particles with the official skill effects), or reset_keys=true \
                      (Shortcut Settings Reset). 'hotkey': \
                      '<table>-<row>=<key>' with table 1 Skill Bar, 2 Interface, 3 Macros, 4 Skill Bar 2, row 1-based, key a \
                      hotkey.lub key name with an optional Alt+ / Ctrl+ / Shift+ ('none' removes it).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "set": { "type": "string", "description": "key=value pairs, e.g. 'noctrl=false bgm=0'." },
                "hotkey": { "type": "string", "description": "e.g. '1-1=F5' or '2-15=Alt+Y'." }
            }})
        },
    },
    ToolSpec {
        name: "kg_macro",
        title: "Shortcut List macro",
        description: "Sets the text of a Shortcut List row (Alt+1..Alt+0, index 1-10) or runs it like its key (the text is sent \
                      as a chat line, so commands and emotions work).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["set", "run"] },
                "index": { "type": "integer", "description": "1-10 (10 = Alt+0)." },
                "text": { "type": "string", "description": "New text for 'set' (at most 50 characters)." }
            }, "required": ["action", "index"] })
        },
    },
    ToolSpec {
        name: "kg_audio",
        title: "Audio state",
        description: "The audio values of kg_get_state plus every sound effect the audio engine registered: path (below data\\wav), \
                      loaded, sample_rate, frames (0 for a format the original client can't play: it loads and stays silent), \
                      plays (times handed to a track), the last load error, and of the last non-spatial play played_seconds \
                      (play position; the whole played length once it stopped) and playing. 'play' loads and plays a wave of data\\wav as a \
                      sound effect, the call a server sound (0x01D3) ends in.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "play": { "type": "string", "description": "Wave below data\\wav, e.g. 'charge.wav'." }
            }})
        },
    },
];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_settings" => settings(args, context),
        "kg_macro" => macro_tool(args, context),
        "kg_audio" => call_json(context, Op::Options(OptionsOp::Audio { play: args.string("play") })).map(ToolResult::json),
        _ => return None,
    })
}

fn settings(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    if let Some(spec) = args.string("hotkey") {
        call_json(context, Op::Options(OptionsOp::Hotkey { spec }))?;
    }
    if let Some(set) = args.string("set") {
        let pairs = set
            .split_whitespace()
            .map(|pair| {
                pair.split_once('=')
                    .map(|(key, value)| (key.to_owned(), value.to_owned()))
                    .ok_or_else(|| format!("'{pair}' is not key=value."))
            })
            .collect::<Result<Vec<_>, String>>()?;
        call_json(context, Op::Options(OptionsOp::Set { pairs }))?;
    }
    call_json(context, Op::Options(OptionsOp::Get)).map(ToolResult::json)
}

fn macro_tool(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let index = args.required_int("index")?;
    if !(1..=10).contains(&index) {
        return Err("index must be 1-10.".to_owned());
    }
    let index = index as usize - 1;
    let op = match args.required_string("action")?.as_str() {
        "set" => OptionsOp::MacroSet {
            index,
            text: args.string("text").unwrap_or_default(),
        },
        "run" => OptionsOp::MacroRun { index },
        other => return Err(format!("Unknown action '{other}' (set, run).")),
    };
    call_json(context, Op::Options(op)).map(ToolResult::json)
}

fn parse_bool(value: &str) -> Result<bool, String> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Ok(true),
        "0" | "false" | "off" | "no" => Ok(false),
        _ => Err(format!("'{value}' is not on/off.")),
    }
}

/// "F5", "Alt+1", "ctrl + F12", "none" -> (virtual key, modifier).
fn parse_key(text: &str) -> Result<(u16, u16), String> {
    let text = text.replace(' ', "");
    if text.eq_ignore_ascii_case("none") || text.is_empty() {
        return Ok((0, 0));
    }
    let (modifier, name) = match text.split_once('+') {
        Some((modifier, name)) if !name.is_empty() => (Some(modifier), name),
        _ => (None, text.as_str()),
    };
    let modifier = match modifier.map(str::to_ascii_lowercase).as_deref() {
        None => 0,
        Some("alt") => 18,
        Some("ctrl") | Some("control") => 17,
        Some("shift") => 16,
        Some(other) => return Err(format!("Unknown modifier '{other}' (Alt, Ctrl, Shift).")),
    };
    let key = data::data().key_code(name).ok_or_else(|| format!("'{name}' is not a hotkey.lub key name."))?;
    Ok((key, modifier))
}

impl Client {
    /// The option values, for `kg_settings` and the option windows in `kg_ui`.
    pub(crate) fn mcp_options_json(&self) -> Value {
        let settings = self.client_state.follow(client_state().game_settings());
        let options = self.client_state.follow(client_state().options());
        let data = data::data();
        let commands: serde_json::Map<String, Value> = data
            .on_off
            .iter()
            .map(|name| (name.clone(), Value::Bool(settings.command(name))))
            .collect();
        let keys: Vec<Value> = TAB_TABLES
            .iter()
            .map(|&table| {
                json!({
                    "table": table,
                    "rows": data.hotkeys[table - 1]
                        .iter()
                        .enumerate()
                        .map(|(index, entry)| {
                            let key = key_of(settings, table, index);
                            // bound: the row's key reaches its action (a binding is built for it, battle mode aside).
                            let bound = crate::input::key_code(key.0).is_some() && crate::features::options::action(&entry.name).is_some();
                            json!({ "row": index + 1, "name": entry.name, "label": entry.label, "key": data.key_text(key), "bound": bound })
                        })
                        .collect::<Vec<Value>>(),
                })
            })
            .collect();
        json!({
            "commands": commands,
            "bgm_volume": settings.bgm_volume,
            "effect_volume": settings.effect_volume,
            "expand_damage": settings.expand_damage,
            "display_map_name": settings.display_map_name,
            "rodex_from_all": settings.rodex_from_all,
            "fullscreen": settings.fullscreen,
            "fixed_mouse": settings.fixed_mouse,
            "trilinear": settings.trilinear,
            "emblem_frame": settings.emblem_frame,
            "battle_mode": settings.battle_mode,
            "enhanced_effects": *self.client_state.follow(client_state().graphics_settings().enhanced_effects()),
            "macros": settings.macros,
            "hotkeys": keys,
            "audio": self.mcp_audio_json(),
            "windows": {
                "game_settings": self.interface.is_window_with_class_open(WindowClass::GameSettings),
                "shortcut_settings": self.interface.is_window_with_class_open(WindowClass::ShortcutSettings),
                "shortcut_list": self.interface.is_window_with_class_open(WindowClass::ShortcutList),
                "command_list": self.interface.is_window_with_class_open(WindowClass::CommandList),
            },
            "game_tab": options.game_tab,
            "command_tab": options.command_tab,
            "shortcut_tab": options.shortcut_tab,
            "shortcut_page": options.shortcut_page,
            "capture": options.capture.map(|(table, index)| json!({ "table": table, "row": index + 1 })),
        })
    }

    /// `kg_get_state.audio`: the volumes the audio engine got and the map BGM.
    pub(crate) fn mcp_audio_json(&self) -> Value {
        let settings = self.client_state.follow(client_state().game_settings());
        let bgm_on = settings.command("/bgm");
        let sound_on = settings.command("/sound");
        json!({
            "bgm_volume": if bgm_on { 0.1 * f32::from(settings.bgm_volume) / 100.0 } else { 0.0 },
            "effect_volume": if sound_on { f32::from(settings.effect_volume) / 100.0 } else { 0.0 },
            "bgm_on": bgm_on,
            "sound_on": sound_on,
            "bgm": self.client_state.follow(client_state().options().bgm_track()),
        })
    }

    pub(crate) fn mcp_options_op(&mut self, op: OptionsOp) -> Result<Value, String> {
        match op {
            OptionsOp::Get => {}
            OptionsOp::Set { pairs } => {
                for (key, value) in pairs {
                    let lower = key.to_ascii_lowercase();
                    let command = format!("/{}", lower.trim_start_matches('/').trim_end_matches("_on"));
                    match lower.as_str() {
                        // Shortcut Settings "Reset": every key back to hotkey.lub.
                        "reset_keys" if parse_bool(&value)? => self.handle_options_input(OptionsInput::ShortcutReset),
                        "reset_keys" => {}
                        // Graphics Settings "Enhanced effects" (w3-e3-7): the enhanced particle layer.
                        "enhanced_effects" => {
                            let value = parse_bool(&value)?;
                            *self.client_state.follow_mut(client_state().graphics_settings().enhanced_effects()) = value;
                        }
                        "bgm" | "bgm_volume" | "effect" | "effect_volume" => {
                            let volume: u8 = value.parse().map_err(|_| format!("{key}: '{value}' is not 0-127."))?;
                            let volume = volume.min(127);
                            let (bgm, effect) = match lower.starts_with("bgm") {
                                true => (Some(volume), None),
                                false => (None, Some(volume)),
                            };
                            self.handle_options_input(OptionsInput::SetVolume { bgm, effect });
                        }
                        _ if self.client_state.follow_mut(client_state().game_settings()).flag_mut(&lower).is_some() => {
                            let value = parse_bool(&value)?;
                            if let Some(flag) = self.client_state.follow_mut(client_state().game_settings()).flag_mut(&lower) {
                                *flag = value;
                            }
                            self.apply_options();
                        }
                        _ if data::data().on_off.iter().any(|name| *name == command) => {
                            let value = parse_bool(&value)?;
                            self.handle_options_input(OptionsInput::SetCommand { name: command, value: Some(value) });
                        }
                        _ => return Err(format!("Unknown setting '{key}'.")),
                    }
                }
            }
            OptionsOp::Hotkey { spec } => {
                let (row, key) = spec.split_once('=').ok_or("hotkey: expected '<table>-<row>=<key>'.")?;
                let (table, row) = row.split_once('-').ok_or("hotkey: expected '<table>-<row>'.")?;
                let table: usize = table.trim().parse().map_err(|_| "hotkey: table must be 1-4.")?;
                let row: usize = row.trim().parse().map_err(|_| "hotkey: row must be a number.")?;
                let rows = data::data().hotkeys.get(table.wrapping_sub(1)).map_or(0, Vec::len);
                if row == 0 || row > rows {
                    return Err(format!("hotkey: table {table} has rows 1-{rows}."));
                }
                let key = parse_key(key)?;
                self.assign_key(table, row - 1, key);
            }
            OptionsOp::MacroSet { index, text } => {
                if text.chars().count() > 50 {
                    return Err("A Shortcut List text has at most 50 characters.".to_owned());
                }
                let settings = self.client_state.follow_mut(client_state().game_settings());
                if let Some(slot) = settings.macros.get_mut(index) {
                    *slot = text;
                }
            }
            OptionsOp::MacroRun { index } => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Options(OptionsInput::RunMacro { index }));
            }
            OptionsOp::Audio { play } => {
                if let Some(path) = play {
                    let key = self.audio_engine.load(&path);
                    self.audio_engine.play_sound_effect(key);
                }
                let mut audio = self.mcp_audio_json();
                audio["sound_effects"] = self
                    .audio_engine
                    .sound_effect_status()
                    .into_iter()
                    .map(|status| {
                        json!({
                            "path": status.path,
                            "loaded": status.loaded,
                            "sample_rate": status.sample_rate,
                            "frames": status.frames,
                            "plays": status.plays,
                            "error": status.error,
                            "played_seconds": status.played_seconds,
                            "playing": status.playing,
                        })
                    })
                    .collect();
                return Ok(audio);
            }
        }
        Ok(self.mcp_options_json())
    }
}
