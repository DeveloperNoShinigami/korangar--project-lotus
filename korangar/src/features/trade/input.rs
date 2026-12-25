//! Input events of the player trade (`UIExchangeWnd` SendMsg 0x59DD30, `UIExchangeAcceptWnd` SendMsg 0x59D6F0).

use korangar_networking::InventoryItemDetails;
use ragnarok_packets::{AccountId, InventoryIndex};

use super::MAX_ITEMS;
use super::state::TradeStatePathExt;
use crate::Client;
use crate::input::InputEvent;
use crate::state::inventory::InventoryPathExt;
use crate::interface::windows::{AmountBox, ErrorWindow, WindowClass};
use crate::state::{ClientStatePathExt, client_state, this_player};

/// An event triggered by the user through the trade windows (`InputEvent::Trade`).
#[derive(Clone, Debug)]
pub enum TradeInput {
    /// Ask a player for a deal (context menu MSI 87, 0x00E4).
    Request { account_id: AccountId, name: String },
    /// OK (0x00E6 result 3) or Cancel (result 4) of the request box.
    Answer { accept: bool },
    /// An inventory item dropped on the trade window: a stack asks for the amount first.
    Drop { index: InventoryIndex },
    /// OK of the amount box.
    QuantityConfirm,
    /// Put `amount` of an inventory item into the deal (0x00E8).
    AddItem { index: InventoryIndex, amount: u32 },
    /// OK (0x59DE46): sends the zeny of the box, then locks (0x00EB).
    Lock,
    /// Trade (0x59DF64): 0x00EF.
    Commit,
    /// Cancel (0x59E004): 0x00ED.
    Cancel,
}

/// The zeny box value as the OK handler checks it: digits only (MSI 602 otherwise), clamped to 0..=0x7FFFFFFF and to
/// the own zeny. `None` when the text is not a number.
pub(crate) fn zeny_value(text: &str, own_zeny: u32) -> Option<u32> {
    let text = text.trim();
    if !text.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    let value = text.parse::<u64>().unwrap_or(if text.is_empty() { 0 } else { u64::MAX });
    Some(value.min(0x7FFF_FFFF).min(u64::from(own_zeny)) as u32)
}

impl Client {
    /// Handles one `InputEvent::Trade`.
    pub(crate) fn handle_trade_input(&mut self, event: TradeInput) {
        match event {
            TradeInput::Request { account_id, name } => {
                self.client_state.follow_mut(client_state().trade()).partner_name = name;
                let _ = self.networking_system.request_trade(account_id);
            }
            TradeInput::Answer { accept } => {
                self.interface.close_window_with_class(WindowClass::ExchangeAccept);
                let trade = self.client_state.follow_mut(client_state().trade());
                if let Some(request) = trade.request.take()
                    && accept
                {
                    trade.partner_name = request.name;
                }
                let _ = self.networking_system.answer_trade(accept);
            }
            TradeInput::Drop { index } => {
                let trade = self.client_state.follow(client_state().trade());
                if !trade.open || trade.my_locked || trade.my_items.len() >= MAX_ITEMS {
                    return;
                }
                let inventory = self.client_state.follow(client_state().inventory().items());
                let Some(item) = inventory.iter().find(|item| item.index == index) else { return };
                match &item.details {
                    // A stack opens UIItemDropCntWnd with the whole stack in the field (capture social-43: "8" of 8
                    // Red Potion, selected); everything else is sent as 1.
                    InventoryItemDetails::Regular { amount, .. } if *amount > 1 => {
                        let (name, amount) = (item.metadata.name.clone(), *amount);
                        let trade = self.client_state.follow_mut(client_state().trade());
                        trade.quantity_index = Some(index.0 + 2);
                        trade.quantity_text = amount.to_string();
                        AmountBox {
                            name,
                            text: client_state().trade().quantity_text(),
                            confirm: InputEvent::Trade(TradeInput::QuantityConfirm),
                            class: WindowClass::ExchangeQuantity,
                        }
                        .open(&mut self.interface);
                    }
                    _ => self.handle_trade_input(TradeInput::AddItem { index, amount: 1 }),
                }
            }
            TradeInput::QuantityConfirm => {
                self.interface.close_window_with_class(WindowClass::ExchangeQuantity);
                let trade = self.client_state.follow_mut(client_state().trade());
                let Some(raw) = trade.quantity_index.take() else { return };
                let Ok(amount) = trade.quantity_text.trim().parse::<u32>() else { return };
                if amount > 0 {
                    self.handle_trade_input(TradeInput::AddItem {
                        index: InventoryIndex(raw - 2),
                        amount,
                    });
                }
            }
            TradeInput::AddItem { index, amount } => {
                let trade = self.client_state.follow(client_state().trade());
                if !trade.open || trade.my_locked || trade.my_items.len() >= MAX_ITEMS {
                    return;
                }
                let inventory = self.client_state.follow(client_state().inventory().items());
                let Some(item) = inventory.iter().find(|item| item.index == index) else { return };
                let amount = match &item.details {
                    InventoryItemDetails::Regular { amount: owned, .. } => amount.min(u32::from(*owned)),
                    InventoryItemDetails::Equippable { .. } => 1,
                };
                self.client_state.follow_mut(client_state().trade()).pending = Some((index.0 + 2, amount));
                let _ = self.networking_system.trade_add_item(index.0 + 2, amount as i32);
            }
            TradeInput::Lock => {
                let trade = self.client_state.follow(client_state().trade());
                if !trade.open || trade.my_locked {
                    return;
                }
                let Some(value) = self.trade_zeny_value() else { return };
                let my_zeny = self.client_state.follow(client_state().trade().my_zeny());
                let _ = self.networking_system.trade_add_item(0, (my_zeny + value) as i32);
                self.client_state.follow_mut(client_state().trade()).pending = Some((0, value));
                let _ = self.networking_system.trade_lock();
            }
            TradeInput::Commit => {
                let trade = self.client_state.follow(client_state().trade());
                if !(trade.my_locked && trade.other_locked) || trade.committed {
                    return;
                }
                // 0x59DF71: with "Screenshot Trade" checked, mode message 0x44 with MSI 1832 ("[Trade_%s]", the
                // partner) before the commit.
                if trade.screenshot {
                    let partner = trade.partner_name.clone();
                    let text = self.msg_text(1832).replacen("%s", &partner, 1);
                    self.request_screenshot(text);
                }
                self.client_state.follow_mut(client_state().trade()).committed = true;
                let _ = self.networking_system.trade_commit();
            }
            TradeInput::Cancel => {
                let _ = self.networking_system.trade_cancel();
            }
        }
    }

    /// The zeny box as the OK handler reads it; a text that is not a number opens the MSI 602 box. A value of a
    /// billion or more is set to a billion with MSI 2467 (OnProcess 0x5985C0).
    fn trade_zeny_value(&mut self) -> Option<u32> {
        let own = self.client_state.try_follow(this_player()).map_or(0, |player| player.zeny);
        let text = self.client_state.follow(client_state().trade().zeny_text()).clone();
        if text.trim().parse::<u64>().is_ok_and(|value| value >= 1_000_000_000) {
            *self.client_state.follow_mut(client_state().trade().zeny_text()) = "1000000000".to_owned();
            let message = self.msg_text(2467);
            self.interface.open_window(ErrorWindow::new(message));
        }
        let text = self.client_state.follow(client_state().trade().zeny_text()).clone();
        match zeny_value(&text, own) {
            Some(value) => Some(value),
            None => {
                let message = self.msg_text(602);
                self.interface.open_window(ErrorWindow::new(message));
                None
            }
        }
    }
}
