//! Input events of the character server extras.

use ragnarok_packets::{AccountId, CharacterId};

use crate::input::InputEvent;
use crate::interface::windows::ErrorWindow;
use crate::state::{ClientStatePathExt, client_state};
use crate::{Client, features::char_server::CharServerStatePathExt};

#[derive(Clone, Debug)]
pub enum CharServerInput {
    /// Opens the rename window of a character (the exe's command 0x157).
    OpenRename { character_id: CharacterId },
    /// OK / Enter of the rename window (command 0xB0): checks the name, then the question of MSI 0x4BD.
    SubmitRename,
    /// The name of the rename window was entered: the question of MSI 0x4BD, its "yes" sends 0x08FC (0x005D5E5F).
    Rename { character_id: CharacterId, name: String },
    /// The "yes" of that question: 0x08FC.
    SendRename { character_id: CharacterId, name: String },
    /// The right click on a character card whose rename count is above 0 (UINewSelectCharWnd::SendMsg 0x00AA51A0, the
    /// 0xDA branch 0x00AA58B5): the popup (UIMenuWnd, `0x0081D720`) with the item "Rename" (MSI 0x875, kind 0x2F).
    SlotMenu { slot: usize },
    /// "Moving Book" (MSI 0x873, cmd 0x1A8 -> 0x00AA5BC5): the clicked slot becomes the move source (`[this+0x118]`).
    MovingBook { slot: usize },
    /// "Move" (MSI 0x874, cmd 0x1A9 -> 0x00AA5BD7): asks MSI 0x7E0; Yes sends 0x08D4.
    MoveHere { slot: usize },
    /// The map chosen in the list of 0x0840 (mode msg 0x272C -> mode 0x1F): 0x0841 with the slot that went out with Game Start
    /// (0x0081FE2F).
    PickMap { map_number: u8 },
    /// The Cancel of the list window.
    CloseMaps,
    /// 0x08C5, the button of the select window that asks for the pincode window (command 14, 0x00AA5B3F).
    RequestPincode,
    /// 0x08B8: the pin typed on the keypad (`[0x1138F5C]` seed).
    AnswerPincode { pin: String },
    /// 0x08BA: the first pin.
    CreatePincode { pin: String },
    /// 0x08BE: the old and the new pin.
    ChangePincode { old_pin: String, new_pin: String },
    /// 0x0841 for the map chosen in the list of 0x0840 (0x0081FE2F).
    SelectMap { slot: u8, map_number: u8 },
    /// A key of the pad (commands 0x11D..0x126 at the slots of the pad, 0x005A6074..): the slot decides the digit.
    PinKey { slot: u8 },
    /// The reset key (command 0x127).
    PinReset,
    /// The "change" button (command 0x11C).
    PinChange,
    /// OK (0xB0) / Next (0xD2).
    PinConfirm,
    /// Cancel (0xB1): the question of MSI 0x11.
    PinCancel,
    /// The "yes" of that question: the window closes and the connection returns to the login (0x005A4385).
    PinQuit,
}

impl Client {
    fn char_server_account_id(&self) -> Option<AccountId> {
        self.saved_login_data.as_ref().map(|data| data.account_id)
    }

    /// Handles one `InputEvent::CharServer`.
    pub(crate) fn handle_char_server_input(&mut self, event: CharServerInput) {
        let seed = *self.client_state.follow(client_state().char_server().pin_seed());
        match event {
            CharServerInput::OpenRename { character_id } => {
                // The choice of the UIMenuWnd closes it (0x00823B14 kind 0x2F -> msg 0x157 to the select window).
                self.interface.close_window_with_class(crate::interface::windows::WindowClass::PartyMenu);
                self.open_rename_window(character_id)
            }
            CharServerInput::SubmitRename => self.submit_rename(),
            CharServerInput::Rename { character_id, name } => {
                let text = super::confirm_rename_text(&name);
                self.interface
                    .open_window(ErrorWindow::confirm(text, InputEvent::CharServer(CharServerInput::SendRename { character_id, name })));
            }
            CharServerInput::SendRename { character_id, name } => {
                // 0x005D5EE9: the window closes after the "yes" (the question of MSI 0x4BD).
                self.interface.close_window_with_class(crate::interface::windows::WindowClass::ChangeName);
                *self.client_state.follow_mut(client_state().char_server().pending_rename()) = Some((character_id.0, name.clone()));
                let _ = self.networking_system.rename_character(character_id, name);
            }
            CharServerInput::SlotMenu { slot } => self.open_slot_menu(slot),
            CharServerInput::MovingBook { slot } => {
                self.interface.close_window_with_class(crate::interface::windows::WindowClass::PartyMenu);
                *self.client_state.follow_mut(client_state().switch_request()) = Some(slot);
            }
            CharServerInput::MoveHere { slot } => {
                self.interface.close_window_with_class(crate::interface::windows::WindowClass::PartyMenu);
                if let Some(origin_slot) = *self.client_state.follow(client_state().switch_request()) {
                    // The source is cleared after the box whatever the answer (0x00AA5C86); the answer needs only `origin_slot`.
                    *self.client_state.follow_mut(client_state().switch_request()) = None;
                    let text = self.msg_text(0x7E0);
                    self.interface.open_window(ErrorWindow::confirm(
                        text,
                        InputEvent::SwitchCharacterSlot { origin_slot, destination_slot: slot },
                    ));
                }
            }
            CharServerInput::PickMap { map_number } => {
                self.interface.close_window_with_class(crate::interface::windows::WindowClass::AccessibleMaps);
                let slot = *self.client_state.follow(client_state().char_server().selected_slot());
                // Recorded for the tools: the 0x0841 that goes out ("slot:map_number").
                *self.client_state.follow_mut(client_state().char_server().map_pick_sent()) = format!("{slot}:{map_number}");
                let _ = self.networking_system.select_accessible_map(slot, map_number);
            }
            CharServerInput::CloseMaps => self.interface.close_window_with_class(crate::interface::windows::WindowClass::AccessibleMaps),
            CharServerInput::RequestPincode => {
                if let Some(account_id) = self.char_server_account_id() {
                    let _ = self.networking_system.request_pincode_window(account_id);
                }
            }
            CharServerInput::AnswerPincode { pin } => {
                if let Some(positions) = super::pin_positions(seed, &pin) {
                    match self.pin_simulated() {
                        true => self.record_pin_packet("0x08B8", &[positions]),
                        false => {
                            if let Some(account_id) = self.char_server_account_id() {
                                let _ = self.networking_system.answer_pincode(account_id, positions);
                            }
                        }
                    }
                }
            }
            CharServerInput::CreatePincode { pin } => {
                if let Some(positions) = super::pin_positions(seed, &pin) {
                    match self.pin_simulated() {
                        true => self.record_pin_packet("0x08BA", &[positions]),
                        false => {
                            if let Some(account_id) = self.char_server_account_id() {
                                let _ = self.networking_system.create_pincode(account_id, positions);
                            }
                        }
                    }
                }
            }
            CharServerInput::ChangePincode { old_pin, new_pin } => {
                if let (Some(old_positions), Some(new_positions)) = (super::pin_positions(seed, &old_pin), super::pin_positions(seed, &new_pin)) {
                    match self.pin_simulated() {
                        true => self.record_pin_packet("0x08BE", &[old_positions, new_positions]),
                        false => {
                            if let Some(account_id) = self.char_server_account_id() {
                                let _ = self.networking_system.change_pincode(account_id, old_positions, new_positions);
                            }
                        }
                    }
                }
            }
            CharServerInput::SelectMap { slot, map_number } => {
                let _ = self.networking_system.select_accessible_map(slot, map_number);
            }
            CharServerInput::PinKey { slot } => {
                // The key at that place of the pad (0x005ADA20 moves the keys) shows `keypad[key]`.
                let key = self.client_state.follow(client_state().char_server()).pin_key_at(slot as usize);
                let digit = super::keypad(seed)[key as usize];
                let text = self.client_state.follow_mut(client_state().char_server()).pin_key(digit);
                if let Some(text) = text {
                    self.interface.open_window(ErrorWindow::new(text.to_owned()));
                }
            }
            CharServerInput::PinReset => self.client_state.follow_mut(client_state().char_server()).pin_reset(),
            CharServerInput::PinChange => self.client_state.follow_mut(client_state().char_server()).pin_change(),
            CharServerInput::PinConfirm => {
                let action = self.client_state.follow_mut(client_state().char_server()).pin_confirm();
                match action {
                    super::PinAction::None => {}
                    super::PinAction::Message(text) => self.interface.open_window(ErrorWindow::new(text.to_owned())),
                    super::PinAction::Answer(pin) => self.handle_char_server_input(CharServerInput::AnswerPincode { pin }),
                    super::PinAction::Create(pin) => self.handle_char_server_input(CharServerInput::CreatePincode { pin }),
                    super::PinAction::Change(old_pin, new_pin) => {
                        self.handle_char_server_input(CharServerInput::ChangePincode { old_pin, new_pin })
                    }
                }
            }
            CharServerInput::PinCancel => self.interface.open_window(ErrorWindow::confirm(
                super::PIN_QUIT.to_owned(),
                InputEvent::CharServer(CharServerInput::PinQuit),
            )),
            CharServerInput::PinQuit => {
                self.interface.close_window_with_class(crate::interface::windows::WindowClass::Pincode);
                self.networking_system.disconnect_from_character_server();
            }
        }
    }

    fn pin_simulated(&self) -> bool {
        *self.client_state.follow(client_state().char_server().pin_simulated())
    }

    /// Records a pincode packet instead of sending it (`pin_simulated`).
    fn record_pin_packet(&mut self, id: &str, pins: &[[u8; 4]]) {
        let positions: Vec<String> = pins.iter().map(|pin| pin.iter().map(|byte| *byte as char).collect()).collect();
        *self.client_state.follow_mut(client_state().char_server().pin_sent()) = format!("{id}:{}", positions.join(":"));
    }

    /// Opens the pad of the second password for a `pin_mode` of 2 to 5 (kro_c1.exe OnCreate 0x005ADCF0).
    pub(crate) fn open_pincode_window(&mut self, mode: u8) {
        use crate::features::char_server::windows::PincodeWindow;

        self.client_state.follow_mut(client_state().char_server()).pin_start(mode);
        *self.client_state.follow_mut(client_state().char_server().pin_opened()) += 1;
        self.interface.close_window_with_class(crate::interface::windows::WindowClass::Pincode);
        // MakeWindow 0xC7 / 0xC8 (0x0063A0CA..0x0063A10A): the 540x365 window goes to a random point of the lower right
        // part of the screen: x = rand % (W - 540) retried until > (W - 540) / 2, y = rand % (H - 365) until > (H - 365) / 2.
        // The window is placed in interface pixels: the screen in interface pixels.
        let size = self.quest_screen();
        let left = random_above_half(size.0 as i64 - 540);
        let top = random_above_half(size.1 as i64 - 365);
        self.interface.open_window_at(
            PincodeWindow::new(),
            crate::graphics::ScreenPosition { left: left as f32, top: top as f32 },
        );
    }

    /// The 0x08D4 that went out (tools and tests).
    pub(crate) fn note_switch_sent(&mut self, text: String) {
        *self.client_state.follow_mut(client_state().char_server().switch_sent()) = text;
    }

    /// The slot of Game Start (`[0x1131AEA]`), kept for 0x0841.
    pub(crate) fn note_selected_slot(&mut self, slot: u8) {
        *self.client_state.follow_mut(client_state().char_server().selected_slot()) = slot;
    }

    /// The popup of the select window at the mouse (UIMenuWnd, 0x0081D8D7; UINewSelectCharWnd::SendMsg 0x00AA51A0, val2 0xDA,
    /// sent by the card's OnRBtnUp 0x00560360). Items: "Moving Book" (MSI 0x873) when the clicked character's slot-change count
    /// (`[info + 0xA6]`) is above 0; "Move" (MSI 0x874) when a source is set and another slot is clicked (0x00AA5861);
    /// "Rename" (MSI 0x875, kind 0x2F -> 0x00823B30 msg 0x157) when its rename count (`[info + 0xAA]`) is above 0.
    pub(crate) fn open_slot_menu(&mut self, slot: usize) {
        use crate::features::party::windows::PartyMenuWindow;
        use crate::graphics::ScreenPosition;

        self.interface.close_window_with_class(crate::interface::windows::WindowClass::PartyMenu);
        let source = *self.client_state.follow(client_state().switch_request());
        let character = self.client_state.follow(client_state().character_slots()).at_slot(slot);
        let (character_id, slot_moves, name_changes) = match character {
            Some(character) => (Some(character.character_id), character.character_slot_change_count, character.character_name_change_count),
            None => (None, 0, 0),
        };
        let mut items = Vec::new();
        // Order of the exe: Move (0x00AA5861), Moving Book (0x00AA5894), Rename; the source card itself shows only Rename
        // (0x00AA584E).
        if source.is_some_and(|source| source != slot) {
            items.push((self.msg_text(0x874), InputEvent::CharServer(CharServerInput::MoveHere { slot })));
        }
        if slot_moves > 0 && source != Some(slot) {
            items.push((self.msg_text(0x873), InputEvent::CharServer(CharServerInput::MovingBook { slot })));
        }
        if let (Some(character_id), true) = (character_id, name_changes > 0) {
            items.push((self.msg_text(0x875), InputEvent::CharServer(CharServerInput::OpenRename { character_id })));
        }
        if items.is_empty() {
            return;
        }
        let (left, top) = super::mouse();
        self.interface.open_window_at(PartyMenuWindow { items }, ScreenPosition { left: left + 1.0, top: top + 1.0 });
    }
    /// The box of a blocked character (MSI 0x337) instead of Game Start / Delete; `true` when it was shown.
    pub(crate) fn char_server_block_gate(&mut self, character_id: CharacterId) -> bool {
        let until = self
            .client_state
            .follow(client_state().char_server())
            .blocked_until(character_id.0)
            .map(str::to_owned);
        match until {
            Some(until) => {
                self.interface.open_window(ErrorWindow::new(super::blocked_text(&until)));
                true
            }
            None => false,
        }
    }
}

/// The check of the name before the question (kro_c1.exe 0x005D5C8C..0x005D5D0D, the messages of the character
/// creation): fewer than 4 characters MSI 0x15, a space at the start or the end MSI 0xC7, 24 or more MSI 0x213.
pub fn rename_name_error(name: &str) -> Option<&'static str> {
    match name {
        _ if name.chars().count() < 4 => Some("Character Name must be at least 4 characters long."),
        _ if name.starts_with(' ') || name.ends_with(' ') => Some("You cannot put a space at the beginning or end of a name."),
        _ if name.len() >= 24 => Some("Name is too long. Please enter a name up to 23 english characters."),
        _ => None,
    }
}

impl Client {
    /// Opens the rename window of a character (the exe's command 0x157 / the list button).
    pub(crate) fn open_rename_window(&mut self, character_id: CharacterId) {
        use crate::features::char_server::windows::ChangeNameWindow;

        self.client_state.follow_mut(client_state().char_server().rename_text()).clear();
        *self.client_state.follow_mut(client_state().char_server().rename_character()) = character_id.0;
        *self.client_state.follow_mut(client_state().char_server().rename_opened()) += 1;
        self.interface.open_window(ChangeNameWindow::new(client_state().char_server().rename_text()));
    }

    fn submit_rename(&mut self) {
        let name = self.client_state.follow(client_state().char_server().rename_text()).clone();
        let character_id = CharacterId(*self.client_state.follow(client_state().char_server().rename_character()));
        match rename_name_error(&name) {
            Some(text) => self.interface.open_window(ErrorWindow::new(text.to_owned())),
            None => {
                self.handle_char_server_input(CharServerInput::Rename { character_id, name });
            }
        }
    }
}

/// `rand() % range` retried until it is above `range / 2` (0x0063A0CA..0x0063A10A); 0 when the screen is not larger than
/// the window.
fn random_above_half(range: i64) -> i64 {
    if range <= 2 {
        return 0;
    }
    let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |time| time.as_nanos() as u64);
    loop {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let value = ((seed >> 33) as i64) % range;
        if value > range / 2 {
            return value;
        }
    }
}