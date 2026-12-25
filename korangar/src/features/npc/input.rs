//! Input events of NPC scripts (w2-r07-npc).

use ragnarok_packets::{BarterPurchaseInformation, BuyShopItemInformation, ExpandedBarterPurchaseInformation, ItemId};

use super::state::{NpcInputKind, NpcStatePathExt};
use crate::Client;
use crate::state::{ClientStatePathExt, client_state};

/// An event triggered by the user through the NPC windows (`InputEvent::Npc`).
#[derive(Clone, Debug)]
pub enum NpcInput {
    /// OK in the number input box (0x0143).
    SubmitNumber { value: i32 },
    /// OK in the text input box (0x01D5).
    SubmitText { text: String },
    /// Cancel in an input box: ends the script like the close button (0x0146).
    CancelInput,
    /// Buy from the NPC market (0x09D6): (item id, amount).
    MarketBuy { items: Vec<(u32, u32)> },
    /// Close the NPC market (0x09D8).
    CloseMarket,
    /// Buy barter offers (0x0B0F): (shop index, amount).
    BarterBuy { items: Vec<(u32, u32)> },
    /// Close the barter shop (0x0B12).
    CloseBarter,
    /// Buy extended barter offers (0x0B57): (shop index, amount).
    ExpandedBarterBuy { items: Vec<(u32, u32)> },
    /// Close the extended barter shop (0x0B58).
    CloseExpandedBarter,
    /// Ask the server for a UI (0x0A68): 5 = attendance.
    OpenUi { ui_type: u8 },
}

impl Client {
    /// Handles one `InputEvent::Npc`.
    pub(crate) fn handle_npc_input(&mut self, event: NpcInput) {
        let npc = client_state().npc();

        match event {
            NpcInput::SubmitNumber { value } => {
                let input = self.client_state.follow_mut(npc.input()).take_if(|input| input.kind == NpcInputKind::Number);
                if let Some(input) = input {
                    let _ = self.networking_system.npc_input_number(input.npc_id, value);
                }
            }
            NpcInput::SubmitText { text } => {
                let input = self.client_state.follow_mut(npc.input()).take_if(|input| input.kind == NpcInputKind::Text);
                if let Some(input) = input {
                    let _ = self.networking_system.npc_input_text(input.npc_id, text);
                }
            }
            NpcInput::CancelInput => {
                if let Some(input) = self.client_state.follow_mut(npc.input()).take() {
                    // The server ends the script on 0x0146, so the dialog closes with the input box.
                    let _ = self.networking_system.close_dialog(input.npc_id);
                    self.client_state.follow_mut(client_state().dialog_window()).end();
                    self.interface.close_window_with_class(crate::interface::windows::WindowClass::Dialog);
                    self.npc_windows_sync();
                }
            }
            NpcInput::MarketBuy { items } => {
                let items = items
                    .into_iter()
                    .map(|(item_id, amount)| BuyShopItemInformation {
                        item_id: ItemId(item_id),
                        amount,
                    })
                    .collect();
                let _ = self.networking_system.npc_market_purchase(items);
            }
            NpcInput::CloseMarket => {
                *self.client_state.follow_mut(npc.market_open()) = false;
                self.client_state.follow_mut(npc.market()).clear();
                let _ = self.networking_system.close_market();
            }
            NpcInput::BarterBuy { items } => {
                let offers = self.client_state.follow(npc.barter());
                let items = items
                    .into_iter()
                    .filter_map(|(shop_index, amount)| {
                        let offer = offers.iter().find(|offer| offer.shop_index == shop_index)?;
                        Some(BarterPurchaseInformation {
                            item_id: offer.item_id,
                            amount,
                            inventory_index: 0,
                            shop_index,
                        })
                    })
                    .collect();
                let _ = self.networking_system.barter_purchase(items);
            }
            NpcInput::CloseBarter => {
                *self.client_state.follow_mut(npc.barter_open()) = false;
                self.client_state.follow_mut(npc.barter()).clear();
                let _ = self.networking_system.close_barter();
            }
            NpcInput::ExpandedBarterBuy { items } => {
                let offers = self.client_state.follow(npc.expanded_barter());
                let items = items
                    .into_iter()
                    .filter_map(|(shop_index, amount)| {
                        let offer = offers.iter().find(|offer| offer.shop_index == shop_index)?;
                        Some(ExpandedBarterPurchaseInformation {
                            item_id: offer.item_id,
                            shop_index,
                            amount,
                        })
                    })
                    .collect();
                let _ = self.networking_system.expanded_barter_purchase(items);
            }
            NpcInput::CloseExpandedBarter => {
                *self.client_state.follow_mut(npc.expanded_barter_open()) = false;
                self.client_state.follow_mut(npc.expanded_barter()).clear();
                let _ = self.networking_system.close_expanded_barter();
            }
            NpcInput::OpenUi { ui_type } => {
                let _ = self.networking_system.open_ui(ui_type);
            }
        }

        self.npc_windows_sync();
    }
}
