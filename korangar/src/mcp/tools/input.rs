//! `kg_key` and `kg_mouse`: raw keyboard and mouse input through the real input
//! path.
//!
//! Where `kg_toggle_window` & co. queue the interface events directly, these
//! feed key codes, mouse positions, buttons and wheel steps into the same
//! `InputSystem` that winit events feed, so shortcut tables (`handle_keyboard_input`),
//! hover tests, drag and drop and the wheel are exercised exactly like a player
//! would. A call is a small script of frames: every frame the input system gets
//! one batch of changes (the frame structure matters: a key is "pressed" in the
//! frame after it went down, a drag needs mouse movement while the button is
//! down). The answer is sent after the last frame.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::mpsc::Sender;

use serde_json::{Value, json};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::KeyCode;

use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::mcp::{MainReply, Op};

/// Frames the pointer rests on a pixel before a button goes down (the entity
/// picker answer of a frame arrives one or two frames later).
const HOVER_FRAMES: usize = 4;
/// Frames after the last change before the script answers.
const SETTLE_FRAMES: usize = 2;
/// Hard limit for the length of one script, so a call never outlives the
/// 10 second main thread timeout of the server at a normal frame rate.
const MAX_FRAMES: usize = 90;
/// Wall-clock limit of a script (the server's main thread timeout is 10 s).
const SCRIPT_TIME_LIMIT: std::time::Duration = std::time::Duration::from_secs(6);

/// What `kg_key` / `kg_mouse` ask the main thread for.
#[derive(Debug)]
pub struct InputOp {
    /// Label for the answer, for example `alt+e`.
    label: String,
    /// The script, one batch of actions per frame.
    frames: Vec<Vec<Action>>,
    /// Clear all held keys and buttons before the script.
    release_all: bool,
    /// Pixel the mouse ends on (for the hover report), when it moves.
    end_position: Option<(f32, f32)>,
}

#[derive(Debug, Clone)]
enum Action {
    Key(KeyCode, ElementState),
    Characters(String),
    MouseMove(f32, f32),
    MouseButton(MouseButton, ElementState),
    Scroll(f32),
}

pub(in crate::mcp) const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_key",
        title: "Press key",
        description: "Presses a key through the client's real input path (the same key table the window shortcuts use), for example \
                      Escape, alt+e (inventory), alt+q (equipment), ctrl+h, F1, Enter. key may carry modifiers joined with + \
                      (ctrl+alt+s) or they come in modifiers; a bare modifier name presses only that modifier. action press (default) \
                      presses and releases after hold_frames frames, down keeps the key held until an up or release_all. text types \
                      characters into the focused text box. Returns the open windows before and after, so a shortcut can be checked \
                      without a state call. Key names: letters, digits, F1-F24, Escape, Enter, Tab, Space, Backspace, Delete, Insert, \
                      Home, End, PageUp, PageDown, ArrowUp/Down/Left/Right, Backquote, Minus, Equal, Comma, Period, Slash, Semicolon, \
                      Quote, BracketLeft/Right, Backslash, Numpad0-9, NumpadAdd/Subtract/Multiply/Divide/Enter, CapsLock, PrintScreen.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "key": { "type": "string", "description": "Key name, optionally with modifiers: Escape, e, alt+e, ctrl+shift+s." },
                "modifiers": { "type": "array", "items": { "type": "string", "enum": ["ctrl", "alt", "shift", "meta"] }, "description": "Modifier keys held during the press." },
                "action": { "type": "string", "enum": ["press", "down", "up", "release_all"], "description": "Default press." },
                "hold_frames": { "type": "integer", "description": "Frames the key stays down for press (default 2, 1-30)." },
                "text": { "type": "string", "description": "Characters to type (into a focused text box) instead of / after the key." },
                "wait_ms": { "type": "integer", "description": "Extra time before reading the open windows afterwards (default 300)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_mouse",
        title: "Mouse input",
        description: "Low-level mouse input at window pixels (the frame of kg_screenshot and kg_get_state.ui window rects), through the \
                      client's real input path: move/hover, down, up, drag (press at from, move to to in steps, release), scroll (wheel \
                      lines, positive scrolls up/away) and click with button left/right. Use it for drag and drop (inventory to hotbar, \
                      moving windows, sliders), hover tooltips and scroll views, which kg_click_screen cannot do. Returns what was under \
                      the cursor at the end (tile, entity, ground item, window) and the open windows.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["move", "down", "up", "click", "drag", "scroll"], "description": "What to do." },
                "x": { "type": "number", "description": "Pixel x (move, down, up, click, scroll; the end for drag)." },
                "y": { "type": "number", "description": "Pixel y." },
                "from_x": { "type": "number", "description": "drag: start pixel x." },
                "from_y": { "type": "number", "description": "drag: start pixel y." },
                "button": { "type": "string", "enum": ["left", "right"], "description": "Default left." },
                "steps": { "type": "integer", "description": "drag: number of movement frames (default 8, 1-40)." },
                "lines": { "type": "number", "description": "scroll: wheel lines (default 1; negative scrolls down)." },
                "wait_ms": { "type": "integer", "description": "Extra time before reading the state afterwards (default 300)." }
            }, "required": ["action"] })
        },
    },
];

pub(in crate::mcp) fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    match name {
        "kg_key" => Some(run_key(args, context)),
        "kg_mouse" => Some(run_mouse(args, context)),
        _ => None,
    }
}

fn wait_after(args: &Args) -> Result<std::time::Duration, String> {
    Ok(std::time::Duration::from_millis(args.int("wait_ms")?.unwrap_or(300).clamp(0, 5_000) as u64))
}

fn run_key(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let action = args.string("action").unwrap_or_else(|| "press".to_owned()).to_lowercase();
    let hold = args.int("hold_frames")?.unwrap_or(2).clamp(1, 30) as usize;
    let text = args.string("text").filter(|text| !text.is_empty());

    let mut modifiers: Vec<KeyCode> = Vec::new();
    let mut main_key: Option<KeyCode> = None;
    let mut label_parts: Vec<String> = Vec::new();
    let add_modifier = |name: &str, list: &mut Vec<KeyCode>| -> bool {
        let code = match name.trim().to_lowercase().as_str() {
            "ctrl" | "control" => KeyCode::ControlLeft,
            "alt" | "option" => KeyCode::AltLeft,
            "shift" => KeyCode::ShiftLeft,
            "meta" | "super" | "win" | "windows" | "cmd" => KeyCode::SuperLeft,
            _ => return false,
        };
        if !list.contains(&code) {
            list.push(code);
        }
        true
    };
    if let Some(Value::Array(items)) = args.0.get("modifiers") {
        for item in items.iter().filter_map(Value::as_str) {
            if !add_modifier(item, &mut modifiers) {
                return Err(format!("Unknown modifier '{item}'. Use ctrl, alt, shift or meta."));
            }
            label_parts.push(item.to_lowercase());
        }
    }
    if let Some(key) = args.string("key") {
        let parts: Vec<&str> = if key.len() > 1 && key.contains('+') && !key.ends_with('+') {
            key.split('+').collect()
        } else {
            vec![key.as_str()]
        };
        for part in parts {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if add_modifier(part, &mut modifiers) {
                label_parts.push(part.to_lowercase());
            } else {
                if main_key.is_some() {
                    return Err(format!("More than one non-modifier key in '{key}'."));
                }
                main_key = Some(parse_key(part)?);
                label_parts.push(part.to_owned());
            }
        }
    }

    if action == "release_all" {
        let op = InputOp {
            label: "release_all".to_owned(),
            frames: vec![Vec::new()],
            release_all: true,
            end_position: None,
        };
        return finish_key(context, op, args);
    }
    if main_key.is_none() && modifiers.is_empty() && text.is_none() {
        return Err("Give key, modifiers and/or text.".to_owned());
    }

    let key_actions = |state: ElementState| -> Vec<Action> {
        let mut actions: Vec<Action> = Vec::new();
        match state {
            ElementState::Pressed => {
                actions.extend(modifiers.iter().map(|code| Action::Key(*code, ElementState::Pressed)));
                actions.extend(main_key.map(|code| Action::Key(code, ElementState::Pressed)));
            }
            ElementState::Released => {
                actions.extend(main_key.map(|code| Action::Key(code, ElementState::Released)));
                actions.extend(modifiers.iter().rev().map(|code| Action::Key(*code, ElementState::Released)));
            }
        }
        actions
    };

    // A real key press carries the character it produces (winit `event.text`, buffered by the window event handler);
    // text boxes edit and submit only from those characters (letters, Backspace, Enter, Tab, Escape).
    let key_text = main_key
        .filter(|_| action != "up" && !modifiers.iter().any(|code| *code != KeyCode::ShiftLeft))
        .and_then(|code| key_character(code, modifiers.contains(&KeyCode::ShiftLeft)));
    let typed = match (key_text, &text) {
        (Some(character), Some(text)) => Some(format!("{character}{text}")),
        (Some(character), None) => Some(character.to_string()),
        (None, text) => text.clone(),
    };

    let mut frames: Vec<Vec<Action>> = Vec::new();
    match action.as_str() {
        "press" => {
            let mut first = key_actions(ElementState::Pressed);
            if let Some(text) = &typed {
                first.push(Action::Characters(text.clone()));
            }
            frames.push(first);
            frames.extend((1..hold).map(|_| Vec::new()));
            frames.push(key_actions(ElementState::Released));
        }
        "down" => {
            let mut first = key_actions(ElementState::Pressed);
            if let Some(text) = &typed {
                first.push(Action::Characters(text.clone()));
            }
            frames.push(first);
        }
        "up" => frames.push(key_actions(ElementState::Released)),
        other => return Err(format!("Unknown action '{other}'. Use press, down, up or release_all.")),
    }
    frames.extend((0..SETTLE_FRAMES).map(|_| Vec::new()));

    let op = InputOp {
        label: if label_parts.is_empty() {
            "text".to_owned()
        } else {
            label_parts.join("+")
        },
        frames,
        release_all: false,
        end_position: None,
    };
    finish_key(context, op, args)
}

fn finish_key(context: &ServerContext, op: InputOp, args: &Args) -> Result<ToolResult, String> {
    let wait = wait_after(args)?;
    let mut answer = call_json(context, Op::Input(op))?;
    std::thread::sleep(wait);
    // Windows after the shortcut had time to open.
    let after = call_json(context, Op::State { chat_lines: 0, windows: false, head_probe: None })?;
    answer["open_windows_after"] = after.get("open_windows").cloned().unwrap_or(Value::Null);
    answer["changed"] = json!(answer["open_windows_before"] != answer["open_windows_after"]);
    Ok(ToolResult::json(answer))
}

fn run_mouse(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let action = args.required_string("action")?.to_lowercase();
    let button = match args.string("button").as_deref() {
        None | Some("left") => MouseButton::Left,
        Some("right") => MouseButton::Right,
        Some(other) => return Err(format!("Unknown button '{other}'. Use left or right.")),
    };
    let point = |x: &str, y: &str| -> Result<(f32, f32), String> {
        let x = args.float(x)?.ok_or_else(|| format!("{action} needs {x}."))? as f32;
        let y = args.float(y)?.ok_or_else(|| format!("{action} needs {y}."))? as f32;
        Ok((x, y))
    };
    let hover = |position: (f32, f32)| -> Vec<Vec<Action>> {
        let mut frames = vec![vec![Action::MouseMove(position.0, position.1)]];
        frames.extend((1..HOVER_FRAMES).map(|_| Vec::new()));
        frames
    };

    let mut frames: Vec<Vec<Action>>;
    let end;
    match action.as_str() {
        "move" => {
            end = point("x", "y")?;
            frames = hover(end);
        }
        "down" => {
            end = point("x", "y")?;
            frames = hover(end);
            frames.push(vec![Action::MouseButton(button, ElementState::Pressed)]);
        }
        "up" => {
            end = point("x", "y")?;
            frames = hover(end);
            frames.push(vec![Action::MouseButton(button, ElementState::Released)]);
        }
        "click" => {
            end = point("x", "y")?;
            frames = hover(end);
            frames.push(vec![Action::MouseButton(button, ElementState::Pressed)]);
            frames.push(vec![Action::MouseButton(button, ElementState::Released)]);
        }
        "drag" => {
            let start = point("from_x", "from_y")?;
            end = point("x", "y")?;
            let steps = args.int("steps")?.unwrap_or(8).clamp(1, 40) as usize;
            frames = hover(start);
            frames.push(vec![Action::MouseButton(button, ElementState::Pressed)]);
            // One extra frame with the button down before moving, so the press is seen first.
            frames.push(Vec::new());
            for step in 1..=steps {
                let fraction = step as f32 / steps as f32;
                frames.push(vec![Action::MouseMove(
                    start.0 + (end.0 - start.0) * fraction,
                    start.1 + (end.1 - start.1) * fraction,
                )]);
            }
            // Rest on the drop target (hover frames), then release.
            frames.extend((0..HOVER_FRAMES).map(|_| Vec::new()));
            frames.push(vec![Action::MouseButton(button, ElementState::Released)]);
        }
        "scroll" => {
            end = point("x", "y")?;
            let lines = args.float("lines")?.unwrap_or(1.0) as f32;
            frames = hover(end);
            frames.push(vec![Action::Scroll(lines)]);
        }
        other => return Err(format!("Unknown action '{other}'. Use move, down, up, click, drag or scroll.")),
    }
    frames.extend((0..SETTLE_FRAMES).map(|_| Vec::new()));

    let wait = wait_after(args)?;
    let op = InputOp {
        label: action,
        frames,
        release_all: false,
        end_position: Some(end),
    };
    let answer = call_json(context, Op::Input(op))?;
    std::thread::sleep(wait);
    Ok(ToolResult::json(answer))
}

/// The character a key press produces on a US layout (what winit puts into `KeyEvent::text`).
fn key_character(code: KeyCode, shift: bool) -> Option<char> {
    if let Some(index) = LETTERS.iter().position(|letter| *letter == code) {
        let letter = (b'a' + index as u8) as char;
        return Some(if shift { letter.to_ascii_uppercase() } else { letter });
    }
    if let Some(index) = DIGITS.iter().chain(NUMPAD.iter()).position(|digit| *digit == code) {
        let digit = (index % 10) as u8;
        return Some(if shift && index < 10 { b")!@#$%^&*("[digit as usize] as char } else { (b'0' + digit) as char });
    }
    let (plain, shifted) = match code {
        KeyCode::Backspace => ('\x08', '\x08'),
        KeyCode::Enter | KeyCode::NumpadEnter => ('\r', '\r'),
        KeyCode::Tab => ('\t', '\t'),
        KeyCode::Escape => ('\x1b', '\x1b'),
        KeyCode::Space => (' ', ' '),
        KeyCode::Minus => ('-', '_'),
        KeyCode::Equal => ('=', '+'),
        KeyCode::Comma => (',', '<'),
        KeyCode::Period => ('.', '>'),
        KeyCode::Slash => ('/', '?'),
        KeyCode::Backslash => ('\\', '|'),
        KeyCode::Semicolon => (';', ':'),
        KeyCode::Quote => ('\'', '"'),
        KeyCode::BracketLeft => ('[', '{'),
        KeyCode::BracketRight => (']', '}'),
        KeyCode::Backquote => ('`', '~'),
        _ => return None,
    };
    Some(if shift { shifted } else { plain })
}

/// Key name (as `kg_key` documents) to a winit key code.
fn parse_key(name: &str) -> Result<KeyCode, String> {
    let lower = name.trim().to_lowercase();
    let code = match lower.as_str() {
        "escape" | "esc" => KeyCode::Escape,
        "enter" | "return" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "space" | "spacebar" => KeyCode::Space,
        "backspace" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "insert" | "ins" => KeyCode::Insert,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" | "pgup" => KeyCode::PageUp,
        "pagedown" | "pgdn" => KeyCode::PageDown,
        "arrowup" | "up" => KeyCode::ArrowUp,
        "arrowdown" | "down" => KeyCode::ArrowDown,
        "arrowleft" | "left" => KeyCode::ArrowLeft,
        "arrowright" | "right" => KeyCode::ArrowRight,
        "backquote" | "grave" | "tilde" | "`" | "~" => KeyCode::Backquote,
        "minus" | "-" => KeyCode::Minus,
        "equal" | "=" => KeyCode::Equal,
        "comma" | "," => KeyCode::Comma,
        "period" | "." => KeyCode::Period,
        "slash" | "/" => KeyCode::Slash,
        "backslash" | "\\" => KeyCode::Backslash,
        "semicolon" | ";" => KeyCode::Semicolon,
        "quote" | "'" => KeyCode::Quote,
        "bracketleft" | "[" => KeyCode::BracketLeft,
        "bracketright" | "]" => KeyCode::BracketRight,
        "capslock" => KeyCode::CapsLock,
        "printscreen" => KeyCode::PrintScreen,
        "scrolllock" => KeyCode::ScrollLock,
        "pause" => KeyCode::Pause,
        "numpadadd" => KeyCode::NumpadAdd,
        "numpadsubtract" => KeyCode::NumpadSubtract,
        "numpadmultiply" => KeyCode::NumpadMultiply,
        "numpaddivide" => KeyCode::NumpadDivide,
        "numpadenter" => KeyCode::NumpadEnter,
        "numpaddecimal" => KeyCode::NumpadDecimal,
        other => {
            let bytes = other.as_bytes();
            if bytes.len() == 1 && bytes[0].is_ascii_lowercase() {
                return Ok(LETTERS[(bytes[0] - b'a') as usize]);
            }
            if bytes.len() == 1 && bytes[0].is_ascii_digit() {
                return Ok(DIGITS[(bytes[0] - b'0') as usize]);
            }
            if let Some(letter) = other.strip_prefix("key").filter(|rest| rest.len() == 1)
                && letter.as_bytes()[0].is_ascii_lowercase()
            {
                return Ok(LETTERS[(letter.as_bytes()[0] - b'a') as usize]);
            }
            if let Some(digit) = other.strip_prefix("digit").filter(|rest| rest.len() == 1)
                && digit.as_bytes()[0].is_ascii_digit()
            {
                return Ok(DIGITS[(digit.as_bytes()[0] - b'0') as usize]);
            }
            if let Some(digit) = other.strip_prefix("numpad").filter(|rest| rest.len() == 1)
                && digit.as_bytes()[0].is_ascii_digit()
            {
                return Ok(NUMPAD[(digit.as_bytes()[0] - b'0') as usize]);
            }
            if let Some(number) = other.strip_prefix('f').and_then(|rest| rest.parse::<usize>().ok())
                && (1..=FUNCTION_KEYS.len()).contains(&number)
            {
                return Ok(FUNCTION_KEYS[number - 1]);
            }
            return Err(format!("Unknown key '{name}'. See the kg_key description for the key names."));
        }
    };
    Ok(code)
}

const LETTERS: [KeyCode; 26] = [
    KeyCode::KeyA,
    KeyCode::KeyB,
    KeyCode::KeyC,
    KeyCode::KeyD,
    KeyCode::KeyE,
    KeyCode::KeyF,
    KeyCode::KeyG,
    KeyCode::KeyH,
    KeyCode::KeyI,
    KeyCode::KeyJ,
    KeyCode::KeyK,
    KeyCode::KeyL,
    KeyCode::KeyM,
    KeyCode::KeyN,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyQ,
    KeyCode::KeyR,
    KeyCode::KeyS,
    KeyCode::KeyT,
    KeyCode::KeyU,
    KeyCode::KeyV,
    KeyCode::KeyW,
    KeyCode::KeyX,
    KeyCode::KeyY,
    KeyCode::KeyZ,
];

const DIGITS: [KeyCode; 10] = [
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

const NUMPAD: [KeyCode; 10] = [
    KeyCode::Numpad0,
    KeyCode::Numpad1,
    KeyCode::Numpad2,
    KeyCode::Numpad3,
    KeyCode::Numpad4,
    KeyCode::Numpad5,
    KeyCode::Numpad6,
    KeyCode::Numpad7,
    KeyCode::Numpad8,
    KeyCode::Numpad9,
];

const FUNCTION_KEYS: [KeyCode; 24] = [
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::F10,
    KeyCode::F11,
    KeyCode::F12,
    KeyCode::F13,
    KeyCode::F14,
    KeyCode::F15,
    KeyCode::F16,
    KeyCode::F17,
    KeyCode::F18,
    KeyCode::F19,
    KeyCode::F20,
    KeyCode::F21,
    KeyCode::F22,
    KeyCode::F23,
    KeyCode::F24,
];

type Reply = Sender<Result<MainReply, String>>;

/// The script that is running (one at a time).
struct Running {
    reply: Reply,
    label: String,
    frames: VecDeque<Vec<Action>>,
    end_position: Option<(f32, f32)>,
    open_windows_before: Value,
    frames_done: usize,
    started: std::time::Instant,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

impl Client {
    /// True while a MCP click or `kg_key` / `kg_mouse` script drives the pointer. The OS pointer is ignored then (D33):
    /// a real mouse move between the MCP position and the press would put the press on the wrong pixel.
    pub(crate) fn mcp_drives_pointer(&self) -> bool {
        self.mcp.as_ref().is_some_and(|mcp| mcp.pending_click.is_some()) || RUNNING.lock().unwrap().is_some()
    }

    /// Starts a `kg_key` / `kg_mouse` script. Called from `mcp_process_commands`;
    /// the answer is sent by [`Self::mcp_input_step`] after the last frame.
    pub(crate) fn mcp_input_start(&mut self, op: InputOp, reply: Reply) {
        let mut running = RUNNING.lock().unwrap();
        if running.is_some() {
            let _ = reply.send(Err("Another kg_key / kg_mouse call is still running.".to_owned()));
            return;
        }
        if op.frames.len() > MAX_FRAMES {
            let _ = reply.send(Err(format!("The input script has {} frames (limit {MAX_FRAMES}).", op.frames.len())));
            return;
        }
        if let (Some((x, y)), Some(size)) = (op.end_position, self.window.as_ref().map(|window| window.inner_size()))
            && (x < 0.0 || y < 0.0 || x >= size.width as f32 || y >= size.height as f32)
        {
            let _ = reply.send(Err(format!("({x}, {y}) is outside the {}x{} window.", size.width, size.height)));
            return;
        }
        if op.release_all {
            self.input_system.reset();
        }
        *running = Some(Running {
            reply,
            label: op.label,
            frames: op.frames.into(),
            end_position: op.end_position,
            open_windows_before: json!(self.mcp_open_window_names()),
            frames_done: 0,
            started: std::time::Instant::now(),
        });
    }

    /// Applies the next frame of the running script. Called once per frame from
    /// `mcp_process_commands`, after the frame's input was read, so the changes
    /// are seen by the next frame.
    pub(crate) fn mcp_input_step(&mut self) {
        let Some(mut running) = RUNNING.lock().unwrap().take() else {
            return;
        };

        // At a low frame rate the script must still answer before the server's 10 s reply timeout: apply what is left
        // (releases included) in this frame instead of waiting for more frames.
        let late = running.started.elapsed() > SCRIPT_TIME_LIMIT;
        match running.frames.pop_front().map(|mut actions| {
            if late {
                actions.extend(running.frames.drain(..).flatten());
            }
            actions
        }) {
            Some(actions) => {
                for action in actions {
                    match action {
                        Action::Key(code, state) => self.input_system.update_keyboard(code, state),
                        Action::Characters(text) => text.chars().for_each(|character| self.input_system.buffer_character(character)),
                        Action::MouseMove(x, y) => self
                            .input_system
                            .update_mouse_position(PhysicalPosition::new(f64::from(x), f64::from(y))),
                        Action::MouseButton(button, state) => self.input_system.update_mouse_buttons(button, state),
                        Action::Scroll(lines) => self.input_system.update_mouse_wheel(MouseScrollDelta::LineDelta(0.0, lines)),
                    }
                }
                running.frames_done += 1;
                *RUNNING.lock().unwrap() = Some(running);
            }
            None => {
                let hover = running.end_position.map(|_| self.mcp_hover_json());
                let answer = json!({
                    "action": running.label,
                    "frames": running.frames_done,
                    "open_windows_before": running.open_windows_before,
                    "open_windows_now": self.mcp_open_window_names(),
                    "hover": hover,
                });
                let _ = running.reply.send(Ok(MainReply::Json(answer)));
            }
        }
    }
}
