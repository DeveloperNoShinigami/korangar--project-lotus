//! Network events of the bank (kro_c1.exe: the 0x09A6 reply toggles the window; 0x09B7 and 0x09B9 are no-ops).

use korangar_networking::BankEvent;
use ragnarok_packets::ClientTick;

use super::state::BankStatePathExt;
use super::windows::BankWindow;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

impl Client {
    /// Handles one `NetworkEvent::Bank`.
    pub(crate) fn handle_bank_event(&mut self, event: BankEvent, _client_tick: ClientTick) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("bank_event", serde_json::json!({ "event": format!("{event:?}") }));
        }
        match event {
            BankEvent::Opened => {
                // 0x09B7 is a no-op in kro_c1.exe (dispatch slot 0x7AAB40 + (0x9B7 - 0x73) * 4 = 0x7A0818, the loop tail): the
                // client never sends 0x09B6, so a server that answers it anyway changes nothing.
            }
            BankEvent::Closed => {
                // 0x09B9 is a no-op in kro_c1.exe (dispatch slot 0x7A0818): the client never sends 0x09B8 and closes locally.
            }
            BankEvent::Balance { money, reason } => {
                let bank = self.client_state.follow_mut(client_state().bank());
                bank.balance = money;
                bank.balance_known = true;
                bank.last_result = Some(("check", reason));
                // 0x7AEF00 (0x09A6, reason 0): store the balance, then toggle window 0x113: 0x62B6C0 closes it when open,
                // else MakeWindow (0x6349A0). Reason 2 / other print a message (0xBD7 / 0x996, not drawn here).
                if reason == 0 {
                    match self.interface.is_window_with_class_open(WindowClass::Bank) {
                        true => {
                            self.interface.close_window_with_class(WindowClass::Bank);
                            *self.client_state.follow_mut(client_state().bank().open()) = false;
                        }
                        false => {
                            let title = self.msg_text(0xAD3);
                            let texts = [0xAD4, 0xAD5, 0xAD6, 0xAD7, 0xAD8, 0xAD9, 0xADA].map(|id| self.msg_text(id));
                            self.interface.open_window(BankWindow { title, texts });
                            *self.client_state.follow_mut(client_state().bank().open()) = true;
                        }
                    }
                }
            }
            BankEvent::Deposit { reason, money, .. } => {
                let bank = self.client_state.follow_mut(client_state().bank());
                bank.balance = money;
                bank.balance_known = true;
                bank.last_result = Some(("deposit", reason));
            }
            BankEvent::Withdraw { reason, money, .. } => {
                let bank = self.client_state.follow_mut(client_state().bank());
                bank.balance = money;
                bank.balance_known = true;
                bank.last_result = Some(("withdraw", reason));
            }
        }
    }
}
