//! 0x028E / 0x08FD / 0x020D / 0x08B9 / 0x0074 answers.

use korangar_networking::CharServerEvent;
use ragnarok_packets::{CharacterId, ClientTick};

use super::input::CharServerInput;
use super::{RenameAfter, rename_result};
use crate::features::char_server::CharServerStatePathExt;
use crate::input::InputEvent;
use crate::interface::windows::ErrorWindow;
use crate::state::{ClientStatePathExt, client_state};
use crate::Client;

impl Client {
    /// Handles one `NetworkEvent::CharServer`.
    pub(crate) fn handle_char_server_event(&mut self, event: CharServerEvent, _client_tick: ClientTick) {
        match event {
            // 0x00821603: result 0 = MSI 10, otherwise the question of MSI 0x4BD whose "yes" sends 0x028F.
            CharServerEvent::NameChecked { accepted } => {
                let pending = self.client_state.follow(client_state().char_server().pending_rename()).clone();
                match (accepted, pending) {
                    (true, Some((character_id, name))) => self.interface.open_window(ErrorWindow::confirm(
                        super::confirm_rename_text(&name),
                        InputEvent::CharServer(CharServerInput::SendRename { character_id: CharacterId(character_id), name }),
                    )),
                    _ => self.interface.open_window(ErrorWindow::new(super::NAME_EXISTS.to_owned())),
                }
            }
            CharServerEvent::Renamed { result } => {
                let pending = self.client_state.follow_mut(client_state().char_server().pending_rename()).take();
                *self.client_state.follow_mut(client_state().char_server().rename_result()) = Some(result);
                *self.client_state.follow_mut(client_state().char_server().rename_answers()) += 1;
                let Some((text, after)) = rename_result(result) else {
                    return;
                };
                if result == 0
                    && let Some((character_id, name)) = pending.as_ref()
                {
                    self.rename_character_slot(CharacterId(*character_id), name);
                }
                match (after, pending) {
                    (RenameAfter::Reopen, Some((character_id, _))) => self.interface.open_window(ErrorWindow::then(
                        text.to_owned(),
                        InputEvent::CharServer(CharServerInput::OpenRename {
                            character_id: CharacterId(character_id),
                        }),
                    )),
                    _ => self.interface.open_window(ErrorWindow::new(text.to_owned())),
                }
            }
            CharServerEvent::Blocked { characters } => {
                *self.client_state.follow_mut(client_state().char_server().blocked()) =
                    characters.into_iter().map(|(character_id, time)| (character_id.0, time)).collect();
            }
            CharServerEvent::Pincode { seed, state } => self.char_server_pincode(seed, state),
            // 0x00821945: no usable entry gives the box of MSI 0x713; otherwise mode 0x1E (0x00821A87) opens the list window
            // (UISelectServerWnd).
            CharServerEvent::AccessibleMaps { maps } => {
                *self.client_state.follow_mut(client_state().char_server().accessible_maps_received()) += 1;
                let none = maps.is_empty();
                *self.client_state.follow_mut(client_state().char_server().accessible_maps()) = maps;
                match none {
                    true => self.interface.open_window(ErrorWindow::new(super::MAP_NOT_AVAILABLE.to_owned())),
                    false => {
                        self.interface.close_window_with_class(crate::interface::windows::WindowClass::AccessibleMaps);
                        self.interface.open_window(super::windows::AccessibleMapsWindow::new());
                    }
                }
            }
            // 0x00821962: the size is no multiple of 20.
            CharServerEvent::AccessibleMapsMismatch { size } => {
                *self.client_state.follow_mut(client_state().char_server().accessible_maps_received()) += 1;
                self.interface.open_window(ErrorWindow::new(super::mismatch_text(size)));
            }
            // 0x008212EA: MSI 9, then the connection is closed and the client returns to the login.
            CharServerEvent::EnterRefused { .. } => self.interface.open_window(ErrorWindow::then(
                super::REJECTED_FROM_SERVER.to_owned(),
                InputEvent::LogOutCharacter,
            )),
        }
    }

    /// The name shown in the slot after an accepted rename.
    fn rename_character_slot(&mut self, character_id: CharacterId, name: &str) {
        self.client_state
            .follow_mut(client_state().character_slots())
            .rename_with_id(character_id, name);
    }

    /// 0x0081C440: the state word of 0x08B9 (jump table 0x0081C724).
    pub(crate) fn char_server_pincode(&mut self, seed: u32, state: u16) {
        let wrong = *self.client_state.follow(client_state().char_server().pin_wrong());
        *self.client_state.follow_mut(client_state().char_server().pin_seed()) = seed;
        *self.client_state.follow_mut(client_state().char_server().pin_state()) = state;
        let mode = match state {
            0 => Some(0),
            7 => Some(1),
            1 => Some(2),
            3 => Some(3),
            2 => Some(4),
            4 => Some(5),
            _ => None,
        };
        if let Some(mode) = mode {
            *self.client_state.follow_mut(client_state().char_server().pin_mode()) = mode;
            if state == 1 {
                *self.client_state.follow_mut(client_state().char_server().pin_wrong()) = 0;
            }
            // 0x005ADCF0: the pad opens for the modes 2 to 5 and closes when the pin has passed.
            match mode {
                2..=5 => self.open_pincode_window(mode),
                _ => {
                    self.interface.close_window_with_class(crate::interface::windows::WindowClass::Pincode);
                    // The injection of the tools ends with the passed state: later pincode packets go out again.
                    *self.client_state.follow_mut(client_state().char_server().pin_simulated()) = false;
                }
            }
            return;
        }
        match state {
            5 | 6 => {
                // 0x0081C4C5 / 0x0081C599: the pad (window 0xC7) closes behind the box.
                self.interface.close_window_with_class(crate::interface::windows::WindowClass::Pincode);
                let text = if state == 5 { super::PIN_RESTRICTED } else { super::PIN_KSSN };
                self.interface.open_window(ErrorWindow::new(text.to_owned()));
            }
            8 => {
                let wrong = wrong + 1;
                *self.client_state.follow_mut(client_state().char_server().pin_wrong()) = wrong;
                // 0x0081C5D7: the pad closes and the client sets mode 7, which opens a fresh pad (new random place, entry and
                // keys from the start) behind the box.
                let mode = *self.client_state.follow(client_state().char_server().pin_mode());
                self.interface.close_window_with_class(crate::interface::windows::WindowClass::Pincode);
                if wrong < 3 {
                    self.open_pincode_window(mode);
                }
                match wrong < 3 {
                    true => self.interface.open_window(ErrorWindow::new(super::PIN_INCORRECT.to_owned())),
                    false => self
                        .interface
                        .open_window(ErrorWindow::then(super::PIN_SHUTDOWN.to_owned(), InputEvent::Exit)),
                }
            }
            9..=11 => self
                .interface
                .open_window(ErrorWindow::new(format!("{}({})", super::SYSTEM_ERROR, state))),
            _ => {}
        }
    }
}
