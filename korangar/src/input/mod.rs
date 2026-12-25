mod binding;
mod event;
mod key;
mod mode;

use std::mem::variant_count;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ragnarok_packets::ClientTick;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::KeyCode;

pub use self::binding::{KeyAction, KeyBinding, key_code};
pub use self::event::InputEvent;
pub use self::key::Key;
pub use self::mode::{Grabbed, MouseInputMode, MouseModeExt};
use crate::graphics::{PickerTarget, ScreenPosition, ScreenSize};

const MOUSE_SCOLL_MULTIPLIER: f32 = 30.0;
const KEY_COUNT: usize = variant_count::<KeyCode>();
const DOUBLE_CLICK_TIME_MS: u32 = 250;

#[derive(Debug, Clone, Copy)]
struct PreviousMouseButton {
    button: MouseButton,
    tick: ClientTick,
}

// TODO: Rename
pub struct InputReport {
    pub mouse_click: Option<korangar_interface::layout::MouseButton>,
    pub mouse_position: ScreenPosition,
    pub mouse_delta: ScreenSize,
    pub mouse_button_released: bool,
    /// The right button went up this frame, whatever the left one did (UIWindowMgr 0x63F820 sends the right release
    /// 0x63FED6 and the left release 0x63FEEA in the same pass).
    pub right_mouse_button_released: bool,
    pub left_mouse_button_down: bool,
    pub scroll: Option<f32>,
    pub drag: Option<ScreenSize>,
    pub characters: Vec<char>,
    pub mouse_target: PickerTarget,
}

/// Counters for the dev diagnostics of a lost `kg_click_screen` (mcp `click_diag`).
#[cfg(feature = "mcp")]
#[derive(Debug, Clone, Copy, Default)]
pub struct InputDiag {
    /// OS `CursorMoved` events.
    pub os_cursor_moves: u32,
    /// `Focused(false)` events (`reset`).
    pub focus_losses: u32,
    /// Resets that hit a press `update_delta` had not read yet (the press is dropped, like the exe's 0x907980).
    pub presses_eaten_by_reset: u32,
    /// Frames whose `update_delta` reported a click.
    pub clicks_reported: u32,
}

pub struct InputSystem {
    #[cfg(feature = "mcp")]
    pub diag: InputDiag,
    previous_mouse_position: ScreenPosition,
    new_mouse_position: ScreenPosition,
    mouse_delta: ScreenSize,
    previous_scroll_position: f32,
    new_scroll_position: f32,
    scroll_delta: f32,
    left_mouse_button: Key,
    right_mouse_button: Key,
    keys: [Key; KEY_COUNT],
    input_buffer: Vec<char>,
    picker_value: Arc<AtomicU64>,
    previous_mouse_button: Option<PreviousMouseButton>,
    bindings: Vec<KeyBinding>,
}

impl InputSystem {
    pub fn new(picker_value: Arc<AtomicU64>) -> Self {
        let previous_mouse_position = ScreenPosition::default();
        let new_mouse_position = ScreenPosition::default();
        let mouse_delta = ScreenSize::default();

        let previous_scroll_position = 0.0;
        let new_scroll_position = 0.0;
        let scroll_delta = 0.0;

        let left_mouse_button = Key::default();
        let right_mouse_button = Key::default();
        let keys = [Key::default(); KEY_COUNT];

        let input_buffer = Vec::new();
        let previous_mouse_button = None;

        Self {
            #[cfg(feature = "mcp")]
            diag: InputDiag::default(),
            previous_mouse_position,
            new_mouse_position,
            mouse_delta,
            previous_scroll_position,
            new_scroll_position,
            scroll_delta,
            left_mouse_button,
            right_mouse_button,
            keys,
            input_buffer,
            picker_value,
            previous_mouse_button,
            bindings: Vec::new(),
        }
    }

    pub fn reset(&mut self) {
        #[cfg(feature = "mcp")]
        {
            self.diag.focus_losses += 1;
            if self.left_mouse_button.press_pending() || self.right_mouse_button.press_pending() {
                self.diag.presses_eaten_by_reset += 1;
            }
        }
        self.left_mouse_button.reset();
        self.right_mouse_button.reset();
        self.keys.iter_mut().for_each(|key| key.reset());
    }

    pub fn update_mouse_position(&mut self, position: PhysicalPosition<f64>) {
        self.new_mouse_position = ScreenPosition {
            left: position.x as f32,
            top: position.y as f32,
        };
    }

    pub fn update_mouse_buttons(&mut self, button: MouseButton, state: ElementState) {
        let pressed = matches!(state, ElementState::Pressed);

        match button {
            MouseButton::Left => self.left_mouse_button.set_down(pressed),
            MouseButton::Right => self.right_mouse_button.set_down(pressed),
            _ignored => {}
        }
    }

    pub fn update_mouse_wheel(&mut self, delta: MouseScrollDelta) {
        match delta {
            MouseScrollDelta::LineDelta(_x, y) => self.new_scroll_position += y * MOUSE_SCOLL_MULTIPLIER,
            MouseScrollDelta::PixelDelta(position) => self.new_scroll_position += position.y as f32,
        }
    }

    pub fn update_keyboard(&mut self, key_code: KeyCode, state: ElementState) {
        let pressed = matches!(state, ElementState::Pressed);
        self.keys[key_code as usize].set_down(pressed);
    }

    pub fn buffer_character(&mut self, character: char) {
        // An Alt combination is a hotkey, not text (WM_SYSKEYDOWN -> 0x8A6EF9 -> 0x640140): an edit with the focus
        // does not get its character. AltGr (Ctrl + Alt) still types.
        if self.alt_down() && !self.control_down() {
            return;
        }
        self.input_buffer.push(character);
    }

    #[cfg_attr(feature = "debug", korangar_debug::profile("update input system"))]
    pub fn update_delta(&mut self, client_tick: ClientTick) -> InputReport {
        self.mouse_delta = self.new_mouse_position - self.previous_mouse_position;
        self.previous_mouse_position = self.new_mouse_position;

        self.scroll_delta = self.new_scroll_position - self.previous_scroll_position;
        self.previous_scroll_position = self.new_scroll_position;

        self.left_mouse_button.update();
        self.right_mouse_button.update();
        self.keys.iter_mut().for_each(|key| key.update());

        let mouse_button_released = self.left_mouse_button.released() || self.right_mouse_button.released();

        let last_pixel_value = self.picker_value.load(Ordering::Acquire);
        let mouse_target = PickerTarget::from(last_pixel_value);

        let mut mouse_click = None;

        if self.left_mouse_button.pressed() {
            if let Some(previous_mouse_button) = self.previous_mouse_button
                && previous_mouse_button.button == MouseButton::Left
                && client_tick.0.wrapping_sub(previous_mouse_button.tick.0) <= DOUBLE_CLICK_TIME_MS
            {
                self.previous_mouse_button = None;

                mouse_click = Some(korangar_interface::layout::MouseButton::DoubleLeft);
            } else {
                self.previous_mouse_button = Some(PreviousMouseButton {
                    button: MouseButton::Left,
                    tick: client_tick,
                });

                mouse_click = Some(korangar_interface::layout::MouseButton::Left);
            }
        } else if self.right_mouse_button.pressed() {
            if let Some(previous_mouse_button) = self.previous_mouse_button
                && previous_mouse_button.button == MouseButton::Right
                && client_tick.0.wrapping_sub(previous_mouse_button.tick.0) <= DOUBLE_CLICK_TIME_MS
            {
                self.previous_mouse_button = None;

                mouse_click = Some(korangar_interface::layout::MouseButton::DoubleRight);
            } else {
                self.previous_mouse_button = Some(PreviousMouseButton {
                    button: MouseButton::Right,
                    tick: client_tick,
                });

                mouse_click = Some(korangar_interface::layout::MouseButton::Right);
            }
        }

        #[cfg(feature = "mcp")]
        {
            self.diag.clicks_reported += u32::from(mouse_click.is_some());
        }

        InputReport {
            mouse_click,
            mouse_position: self.new_mouse_position,
            mouse_delta: self.mouse_delta,
            mouse_button_released,
            right_mouse_button_released: self.right_mouse_button.released(),
            left_mouse_button_down: self.left_mouse_button.down(),
            scroll: (self.scroll_delta != 0.0).then_some(self.scroll_delta),
            drag: self.left_mouse_button.down().then_some(self.mouse_delta),
            characters: self.input_buffer.drain(..).collect(),
            mouse_target,
        }
    }

    pub fn set_bindings(&mut self, bindings: Vec<KeyBinding>) {
        self.bindings = bindings;
    }

    /// Either shift key held (GetAsyncKeyState(VK_SHIFT) of the item windows' shift-clicks).
    pub fn shift_down(&self) -> bool {
        self.get_key(KeyCode::ShiftLeft).down() || self.get_key(KeyCode::ShiftRight).down()
    }

    /// The key pressed this frame for Shortcut Settings as (virtual key, modifier): Esc removes the key (0, 0).
    pub fn pressed_virtual_key(&self) -> Option<(u16, u16)> {
        if self.get_key(KeyCode::Escape).pressed() {
            return Some((0, 0));
        }
        let modifier = match () {
            _ if self.get_key(KeyCode::AltLeft).down() || self.get_key(KeyCode::AltRight).down() => binding::ALT,
            _ if self.get_key(KeyCode::ControlLeft).down() || self.get_key(KeyCode::ControlRight).down() => binding::CONTROL,
            _ if self.get_key(KeyCode::ShiftLeft).down() || self.get_key(KeyCode::ShiftRight).down() => binding::SHIFT,
            _ => 0,
        };
        (0..=255u16).find_map(|key| {
            let code = binding::key_code(key)?;
            self.get_key(code).pressed().then_some((key, modifier))
        })
    }

    /// Whether Alt is held (the exe's GetAsyncKeyState(VK_MENU) checks, e.g. the cart right click 0x615A30).
    pub fn alt_down(&self) -> bool {
        self.get_key(KeyCode::AltLeft).down() || self.get_key(KeyCode::AltRight).down()
    }

    fn get_key(&self, key_code: KeyCode) -> &Key {
        &self.keys[key_code as usize]
    }

    fn control_down(&self) -> bool {
        self.get_key(KeyCode::ControlLeft).down() || self.get_key(KeyCode::ControlRight).down()
    }

    /// The keys of Shortcut Settings (hotkey.lub HOTKEY_1..3 plus the user's keys, built by the options feature). The
    /// modifier must match exactly (GetBehaviorOfHotKey compares KEY1 and KEY2), Alt before Ctrl before Shift
    /// (0x62A900). With `alt_ctrl_only` only the Alt and Ctrl keys: those always take the hotkey path, also while an
    /// edit has the focus (the class test 0x640206 sends them to 0x640237 -> 0x63E620 before the edit-focus test).
    fn push_bindings(&self, events: &mut Vec<InputEvent>, alt_ctrl_only: bool) {
        let shift_down = self.get_key(KeyCode::ShiftLeft).down() || self.get_key(KeyCode::ShiftRight).down();
        let modifier = match () {
            _ if self.alt_down() => binding::ALT,
            _ if self.control_down() => binding::CONTROL,
            _ if shift_down => binding::SHIFT,
            _ => 0,
        };
        for binding in &self.bindings {
            if alt_ctrl_only && binding.modifier != binding::ALT && binding.modifier != binding::CONTROL {
                continue;
            }
            let key = self.get_key(binding.key);
            match &binding.action {
                KeyAction::Hotbar { row, column } => {
                    let column = *column;
                    if key.pressed() && binding.modifier == modifier {
                        events.push(match row {
                            None => InputEvent::CastHotbarKey { column },
                            Some(row) => InputEvent::CastSkill {
                                slot: ragnarok_packets::HotbarSlot((row * 9 + column) as u16),
                            },
                        });
                    }
                    if key.released() {
                        events.push(match row {
                            None => InputEvent::StopHotbarKey { column },
                            Some(row) => InputEvent::StopSkill {
                                slot: ragnarok_packets::HotbarSlot((row * 9 + column) as u16),
                            },
                        });
                    }
                }
                KeyAction::Event(event) => {
                    if key.pressed() && binding.modifier == modifier {
                        events.push(event.clone());
                    }
                }
            }
        }
    }

    /// The keys while an edit has the focus: only the Alt and Ctrl bindings (0x640206); the edit gets everything else.
    pub fn handle_focused_keyboard_input(&mut self, events: &mut Vec<InputEvent>) {
        self.push_bindings(events, true);
    }

    #[cfg_attr(feature = "debug", korangar_debug::profile)]
    pub fn handle_keyboard_input(
        &mut self,
        events: &mut Vec<InputEvent>,
        #[cfg(feature = "debug")] process_mouse: bool,
        #[cfg(feature = "debug")] use_debug_camera: bool,
    ) {
        let control_down = self.control_down();

        if self.get_key(KeyCode::Escape).pressed() {
            events.push(InputEvent::ToggleMenuWindow);
        }

        if control_down && self.get_key(KeyCode::KeyS).pressed() {
            events.push(InputEvent::ToggleGameSettingsWindow);
        }

        if control_down && self.get_key(KeyCode::KeyI).pressed() {
            events.push(InputEvent::ToggleInterfaceSettingsWindow);
        }

        if control_down && self.get_key(KeyCode::KeyA).pressed() {
            events.push(InputEvent::ToggleAudioSettingsWindow);
        }

        if control_down && self.get_key(KeyCode::KeyH).pressed() {
            events.push(InputEvent::ToggleShowInterface);
        }

        if control_down && self.get_key(KeyCode::KeyQ).pressed() {
            events.push(InputEvent::CloseTopWindow);
        }

        #[cfg(feature = "debug")]
        let shift_down = self.get_key(KeyCode::ShiftLeft).down() || self.get_key(KeyCode::ShiftRight).down();
        self.push_bindings(events, false);
        // w3-r25-minimap: Tab without Ctrl toggles the world map's Monster check box (0x63E2FE, a no-op while the world
        // map is closed).
        if !control_down && !self.alt_down() && self.get_key(KeyCode::Tab).pressed() {
            events.push(InputEvent::Minimap(crate::features::minimap::MinimapInput::ToggleMonster));
        }
        #[cfg(feature = "debug")]
        if control_down && self.get_key(KeyCode::KeyM).pressed() {
            events.push(InputEvent::ToggleMapsWindow);
        }

        #[cfg(feature = "debug")]
        if control_down && self.get_key(KeyCode::KeyC).pressed() {
            events.push(InputEvent::ToggleClientStateInspectorWindow);
        }

        // Ctrl+G and Ctrl+R are original bindings (clan, mercenary): these Korangar windows moved to Ctrl+Shift.

        #[cfg(feature = "debug")]
        if control_down && shift_down && self.get_key(KeyCode::KeyG).pressed() {
            events.push(InputEvent::ToggleGraphicsSettingsWindow);
        }

        #[cfg(feature = "debug")]
        if control_down && shift_down && self.get_key(KeyCode::KeyR).pressed() {
            events.push(InputEvent::ToggleRenderOptionsWindow);
        }

        #[cfg(feature = "debug")]
        if control_down && self.get_key(KeyCode::KeyP).pressed() {
            events.push(InputEvent::ToggleProfilerWindow);
        }

        #[cfg(feature = "debug")]
        if control_down && self.get_key(KeyCode::KeyO).pressed() {
            events.push(InputEvent::ToggleCommandsWindow);
        }

        #[cfg(feature = "debug")]
        if control_down && self.get_key(KeyCode::KeyN).pressed() {
            events.push(InputEvent::TogglePacketInspectorWindow);
        }

        #[cfg(feature = "debug")]
        if self.get_key(KeyCode::ShiftLeft).pressed() && use_debug_camera {
            events.push(InputEvent::CameraAccelerate);
        }

        #[cfg(feature = "debug")]
        if self.get_key(KeyCode::ShiftLeft).released() && use_debug_camera {
            events.push(InputEvent::CameraDecelerate);
        }

        // TODO: This should be moved.
        #[cfg(feature = "debug")]
        if self.right_mouse_button.down() && !self.right_mouse_button.pressed() && process_mouse && use_debug_camera {
            let offset = -cgmath::Vector2::new(self.mouse_delta.width, self.mouse_delta.height);
            events.push(InputEvent::CameraLookAround { offset });
        }

        #[cfg(feature = "debug")]
        if self.get_key(KeyCode::KeyW).down() && use_debug_camera {
            events.push(InputEvent::CameraMoveForward);
        }

        #[cfg(feature = "debug")]
        if self.get_key(KeyCode::KeyS).down() && use_debug_camera {
            events.push(InputEvent::CameraMoveBackward);
        }

        #[cfg(feature = "debug")]
        if self.get_key(KeyCode::KeyA).down() && use_debug_camera {
            events.push(InputEvent::CameraMoveLeft);
        }

        #[cfg(feature = "debug")]
        if self.get_key(KeyCode::KeyD).down() && use_debug_camera {
            events.push(InputEvent::CameraMoveRight);
        }

        #[cfg(feature = "debug")]
        if self.get_key(KeyCode::Space).down() && use_debug_camera {
            events.push(InputEvent::CameraMoveUp);
        }

        self.input_buffer.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;

    use ragnarok_packets::ClientTick;
    use winit::event::{ElementState, MouseButton};

    #[test]
    fn right_release_in_the_same_frame_as_the_left_release() {
        // UIWindowMgr 0x63F820 handles both releases in one pass: the right one (0x63FED6), then the left (0x63FEEA).
        let mut input = super::InputSystem::new(Arc::new(AtomicU64::new(0)));
        input.update_mouse_buttons(MouseButton::Left, ElementState::Pressed);
        input.update_mouse_buttons(MouseButton::Right, ElementState::Pressed);
        assert!(!input.update_delta(ClientTick(0)).right_mouse_button_released);
        input.update_mouse_buttons(MouseButton::Left, ElementState::Released);
        input.update_mouse_buttons(MouseButton::Right, ElementState::Released);
        let report = input.update_delta(ClientTick(1000));
        assert!(report.mouse_button_released && report.right_mouse_button_released);
        // A left release alone is not a right release.
        input.update_mouse_buttons(MouseButton::Left, ElementState::Pressed);
        input.update_delta(ClientTick(2000));
        input.update_mouse_buttons(MouseButton::Left, ElementState::Released);
        let report = input.update_delta(ClientTick(3000));
        assert!(report.mouse_button_released && !report.right_mouse_button_released);
    }
}
