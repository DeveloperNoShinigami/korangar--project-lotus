//! Input events of the bank window (UIBank_NewWnd, OnCreate 0xA4E6D0).

use ragnarok_packets::ClientTick;

use super::state::BankStatePathExt;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_entity, this_player};

/// An event of the bank window (`InputEvent::Bank`).
#[derive(Clone, Debug)]
pub enum BankInput {
    /// The Basic Info tray Bank icon (id 0x1C5, 0xA433D7) and Ctrl+B (0x63F2B1): 0x09AB; the 0x09A6 reply toggles the window.
    Open,
    /// Button id 0x1C6 (btn_deposit): 0x09A7 with the amount of the edit.
    Deposit,
    /// Button id 0x1C7 (btn_withdraw): 0x09A9 with the amount of the edit.
    Withdraw,
    /// Buttons id 0x180 / 0x17F / 0x17E (btn_10mil / btn_100mil / btn_1000mil): add to the edit.
    Add(i64),
    /// Button id 0x17D (btn_max).
    Max,
    /// Buttons id 0x10F (btn_upper) / 0x110 (btn_buttom): step the edit by one.
    Step(i64),
    /// The title close button: closes the window locally, no packet.
    Close,
}

/// The edit text as an amount (digits only; the server clamps at zero).
pub(crate) fn amount_of(text: &str) -> i64 {
    text.chars().filter(char::is_ascii_digit).collect::<String>().parse::<i64>().unwrap_or(0).min(i64::from(i32::MAX))
}

impl Client {
    pub(crate) fn bank_account_id(&self) -> Option<u32> {
        self.client_state.try_follow(this_entity()).map(|entity| entity.get_entity_id().0)
    }

    /// Opens the bank like the exe (tray icon 0xA433D7, Ctrl+B 0x63F2B1, UI open type 0 0x7AF764): CZ_REQ_BANKING_CHECK 0x09AB
    /// with the account id. The exe never sends 0x09B6 (the only 0x09B6/0x09B7 hits in kro_c1.exe are the packet length
    /// table); the window opens, or closes when it is already open, on the 0x09A6 reply (0x7AEF00).
    pub(crate) fn bank_request_open(&mut self) {
        if let Some(account_id) = self.bank_account_id() {
            let _ = self.networking_system.bank_check(account_id);
        }
    }

    /// Handles one `InputEvent::Bank`.
    pub(crate) fn handle_bank_input(&mut self, event: BankInput) {
        let Some(account_id) = self.bank_account_id() else { return };
        let amount = amount_of(self.client_state.follow(client_state().bank().amount()).as_str());
        let zeny = self.client_state.try_follow(this_player()).map_or(0, |player| i64::from(player.zeny));
        match event {
            BankInput::Open => self.bank_request_open(),
            BankInput::Deposit => {
                let _ = self.networking_system.bank_deposit(account_id, amount as i32);
            }
            BankInput::Withdraw => {
                let _ = self.networking_system.bank_withdraw(account_id, amount as i32);
            }
            BankInput::Add(value) => self.bank_set_amount((amount + value).min(i64::from(i32::MAX))),
            BankInput::Max => self.bank_set_amount(zeny.min(i64::from(i32::MAX))),
            BankInput::Step(value) => self.bank_set_amount((amount + value).clamp(0, i64::from(i32::MAX))),
            BankInput::Close => {
                // The exe never sends 0x09B8: the close button just closes window 0x113 locally.
                self.interface.close_window_with_class(WindowClass::Bank);
                *self.client_state.follow_mut(client_state().bank().open()) = false;
            }
        }
        let _ = ClientTick(0);
        let _ = WindowClass::Bank;
    }

    pub(crate) fn bank_set_amount(&mut self, value: i64) {
        *self.client_state.follow_mut(client_state().bank().amount()) = value.to_string();
    }
}
