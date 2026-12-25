//! Network events of the pushcart (kro_c1.exe dispatcher 0x7A0570, table 0x7AAB40).

use korangar_networking::{CartEvent, InventoryItem, InventoryItemDetails, MessageColor, NoMetadata};
use ragnarok_packets::ClientTick;

use super::state::CartStatePathExt;
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Reports an MCP event (dev build only).
macro_rules! cart_event {
    ($client:expr, $name:expr, ($($json:tt)+)) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, serde_json::json!($($json)+));
        }
    };
}

/// COLORREF 0xFF of the exe's chat lines.
pub(crate) const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 };

/// The chat line of 0x012C (0x7A663D): 0 -> msgstringtable 56, 1 -> 221; any other result shows nothing.
pub(crate) fn add_failed_message(result: u8) -> Option<u32> {
    match result {
        0 => Some(56),
        1 => Some(221),
        _ => None,
    }
}

impl Client {
    /// Adds `item` to the cart (0x0B45, 0x84E390): a stack at the same index grows.
    fn cart_add(&mut self, item: InventoryItem<NoMetadata>) {
        let item = self.async_loader.request_inventory_item_metadata_load(item);
        let items = self.client_state.follow_mut(client_state().cart().items());
        match items.iter_mut().find(|stored| stored.index == item.index) {
            Some(stored) => match (&mut stored.details, &item.details) {
                (InventoryItemDetails::Regular { amount, .. }, InventoryItemDetails::Regular { amount: added, .. }) if stored.item_id == item.item_id => {
                    *amount = amount.saturating_add(*added);
                }
                _ => *stored = item,
            },
            None => items.push(item),
        }
    }

    /// Handles one `NetworkEvent::Cart`.
    pub(crate) fn handle_cart_event(&mut self, event: CartEvent, _client_tick: ClientTick) {
        match event {
            // 0x7A61DE: the counts, then SendMsg 0x37 to the cart window; it opens nothing.
            CartEvent::Count {
                count,
                maximum,
                weight,
                maximum_weight,
            } => {
                let cart = self.client_state.follow_mut(client_state().cart());
                cart.active = true;
                cart.count = count;
                cart.maximum = maximum;
                cart.weight = weight / 10;
                cart.maximum_weight = maximum_weight / 10;
                cart_event!(self, "cart_count", ({ "count": count, "maximum": maximum, "weight": weight, "maximum_weight": maximum_weight }));
            }
            CartEvent::Items { items } => {
                let items = items
                    .into_iter()
                    .map(|item| self.async_loader.request_inventory_item_metadata_load(item))
                    .collect();
                self.client_state.follow_mut(client_state().cart()).items = items;
                cart_event!(self, "cart_items", ({}));
            }
            CartEvent::ItemAdded { item } => {
                cart_event!(self, "cart_added", ({ "index": item.index.0, "item_id": item.item_id.0 }));
                self.cart_add(item);
            }
            // 0x7A674F: 0x850CC0 (index, amount), then byte +0x5F0 = 1 (Alt + right click may move the next stack).
            CartEvent::ItemRemoved { index, amount } => {
                let cart = self.client_state.follow_mut(client_state().cart());
                cart.alt_waiting = false;
                let items = &mut cart.items;
                if let Some(position) = items.iter().position(|item| item.index.0 == index) {
                    match &mut items[position].details {
                        InventoryItemDetails::Regular { amount: stored, .. } if u32::from(*stored) > amount => *stored -= amount as u16,
                        _ => {
                            items.remove(position);
                        }
                    }
                }
                cart_event!(self, "cart_removed", ({ "index": index, "amount": amount }));
            }
            // 0x7A6622: 0x84FCC0 clears the cart, then window 0x28 is deleted.
            CartEvent::Off => {
                self.interface.close_window_with_class(WindowClass::Cart);
                self.interface.close_window_with_class(WindowClass::CartQuantity);
                self.client_state.follow_mut(client_state().cart()).off();
                cart_event!(self, "cart_off", ({}));
            }
            // 0x7A663D: 0x642FB0(3) then the red chat line.
            CartEvent::AddFailed { result } => {
                if let Some(id) = add_failed_message(result) {
                    let text = self.msg_text(id);
                    self.talk_line(text, RED, ChatChannel::System, 0x012C);
                }
                cart_event!(self, "cart_add_failed", ({ "result": result }));
            }
            // 0x7F5190: a non-empty list opens window 0x5F (SendMsg 0x22 with the list).
            CartEvent::SelectCart { identity, carts } => {
                cart_event!(self, "cart_select", ({ "identity": identity, "carts": carts }));
                if !carts.is_empty() {
                    self.cart_open_select(identity, carts);
                }
            }
            // 0x7B2609: only result 1 sets [0x11394B0] (the messages of 0x7B2570 belong to the storage window).
            #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
            CartEvent::GuildStorageOpen { result, permission } => {
                if result == 1 {
                    self.client_state.follow_mut(client_state().cart()).guild_storage = true;
                }
                cart_event!(self, "cart_guild_storage", ({ "open": result == 1, "result": result, "permission": permission }));
            }
            // 0x7B120C.
            #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
            CartEvent::GuildStorageClose { result } => {
                self.client_state.follow_mut(client_state().cart()).guild_storage = false;
                cart_event!(self, "cart_guild_storage", ({ "open": false, "result": result }));
            }
        }
    }
}
