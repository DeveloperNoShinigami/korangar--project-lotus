//! Input events of the pushcart (`UIMerchantItemWnd` SendMsg 0x61D390 / right click 0x6159D0, mode SendMsg 0x789F10
//! messages 0x4C..0x4F and 0x9A).

use korangar_networking::InventoryItem;
use ragnarok_packets::InventoryIndex;

use super::state::{CartMove, CartStatePathExt};
use super::windows::CartWindow;
use crate::Client;
use crate::features::storage::StorageStatePathExt;
use crate::input::InputEvent;
use crate::interface::windows::{AmountBox, WindowClass};
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// An event triggered by the user through the cart window, Alt+W or MCP (`InputEvent::Cart`).
#[derive(Clone, Debug)]
pub enum CartInput {
    /// Alt+W (hotkey.lub MSI_HK_CARTWND_ONOFF, 0xAFA253): closes window 0x28, or opens it while a cart is attached and
    /// the purchase message window 0xE3 is not open.
    ToggleWindow,
    /// The close button (0x578590 "Alt+W", id 0xC1: window 0x28 deleted).
    Close,
    /// An inventory item dropped on the cart window (mode `+0x300` 1 -> message 0x4C): a stack asks for the amount.
    DropFromInventory { index: InventoryIndex },
    /// A storage row dropped on the cart window (mode `+0x300` 6 -> message 0x4E): a stack asks for the amount.
    DropFromStorage { index: u16 },
    /// A cart item dropped on the inventory (message 0x4D) or the storage (message 0x4F).
    DropToInventory { index: u16 },
    DropToStorage { index: u16 },
    /// Right click on a cart item (0x6159D0): with Alt the whole stack goes to the open storage (0x4F) or else to the
    /// open inventory (0x4D), one stack until 0x0125 answers; without Alt the item info window (0xC).
    RightClick { index: u16 },
    /// OK of the amount box.
    QuantityConfirm,
    /// The requests themselves (amounts clamped to the stack).
    Move { kind: CartMove, index: u16, amount: u32 },
    /// 0x01AF (message 0x9A without an identity).
    Change { number: u16 },
    /// 0x0980 (message 0x9A with the identity of 0x097F).
    Select { kind: u8 },
}

impl Client {
    /// Opens window 0x28 (MakeWindow 0x63638C: Create(280, 120), Move Exe640(200, 120)). Every open goes through here:
    /// on a map type without property 0x28 the exe shows the chat window (0x642FB0(3), always shown here), posts MSI
    /// 2380 in red (0x642FB0(1, 0x94C, 0xFF)) and opens nothing (0x6363D6).
    pub(crate) fn cart_open_window(&mut self) {
        if !self.client_state.follow(client_state().cart()).usable_here() {
            let text = self.msg_text(2380);
            self.talk_line(text, super::network::RED, crate::features::chat::ChatChannel::System, 0x099B);
            #[cfg(feature = "mcp")]
            if let Some(mcp) = self.mcp.as_ref() {
                mcp.push_event("cart_map_blocked", serde_json::json!({ "map_type": self.client_state.follow(client_state().cart().map_type()) }));
            }
            return;
        }
        if !self.interface.is_window_with_class_open(WindowClass::Cart) {
            let title = self.msg_text(222);
            self.interface.open_window(CartWindow { title });
        }
    }

    /// 0x789970: true while window 0x122 (UILapineBoxWnd), 0x12E (UILapineUpgradeBoxWnd), 0x15C (UIItemReformWnd) or
    /// 0x15B (UIEnchantWnd) is open; the item move messages then do nothing. This client has none of those windows yet,
    /// so the check goes by class name and holds once they are added. RODEX uses this one check too.
    pub(crate) fn cart_item_window_busy(&self) -> bool {
        self.interface.windows_info().iter().any(|(class, ..)| {
            class.is_some_and(|class| matches!(format!("{class:?}").as_str(), "LapineBox" | "LapineUpgradeBox" | "ItemReform" | "Enchant"))
        })
    }

    /// The amount of the stack at `index` of the list `kind` moves from, `None` when there is no such item.
    fn cart_stack(&self, kind: CartMove, index: u16) -> Option<(String, u32)> {
        use crate::features::storage::amount_of;
        let find = |items: &[InventoryItem<crate::world::ResourceMetadata>]| {
            items
                .iter()
                .find(|item| item.index.0 == index)
                .map(|item| (item.metadata.name.clone(), amount_of(item)))
        };
        match kind {
            CartMove::Put => find(self.client_state.follow(client_state().inventory().items())),
            CartMove::FromStorage => find(self.client_state.follow(client_state().storage().items())),
            CartMove::Take | CartMove::ToStorage => find(self.client_state.follow(client_state().cart().items())),
        }
    }

    /// A drop: a stack of more than one asks for the amount (UIItemDropCntWnd, whole stack preset), else it moves.
    fn cart_drop(&mut self, kind: CartMove, index: u16) {
        let Some((name, amount)) = self.cart_stack(kind, index) else { return };
        if amount <= 1 {
            self.handle_cart_input(CartInput::Move { kind, index, amount: 1 });
            return;
        }
        let cart = self.client_state.follow_mut(client_state().cart());
        cart.quantity = Some((kind, index));
        cart.quantity_text = amount.to_string();
        AmountBox {
            name,
            text: client_state().cart().quantity_text(),
            confirm: InputEvent::Cart(CartInput::QuantityConfirm),
            class: WindowClass::CartQuantity,
        }
        .open(&mut self.interface);
    }

    /// Handles one `InputEvent::Cart`.
    pub(crate) fn handle_cart_input(&mut self, event: CartInput) {
        match event {
            CartInput::ToggleWindow => {
                if self.client_state.try_follow(this_entity()).is_none() {
                    return;
                }
                // 0xAFA253: nothing while window 0xE3 (the item merge window) is open; the client has no merge window
                // yet, so the check has nothing to test.
                match self.interface.is_window_with_class_open(WindowClass::Cart) {
                    true => self.interface.close_window_with_class(WindowClass::Cart),
                    false if *self.client_state.follow(client_state().cart().active()) => self.cart_open_window(),
                    false => {}
                }
            }
            CartInput::Close => {
                self.interface.close_window_with_class(WindowClass::Cart);
                self.interface.close_window_with_class(WindowClass::CartQuantity);
            }
            CartInput::DropFromInventory { index } => self.cart_drop(CartMove::Put, index.0),
            CartInput::DropFromStorage { index } => self.cart_drop(CartMove::FromStorage, index),
            CartInput::DropToInventory { index } => self.cart_drop(CartMove::Take, index),
            CartInput::DropToStorage { index } => self.cart_drop(CartMove::ToStorage, index),
            CartInput::RightClick { index } => {
                let Some(item) = self.client_state.follow(client_state().cart().items()).iter().find(|item| item.index.0 == index).cloned() else {
                    return;
                };
                if !self.input_system.alt_down() {
                    // Without Alt: MakeWindow 0xC with the item (the shared item info window).
                    self.items_open_info_window(item.item_id, item.is_identified());
                    return;
                }
                // 0x615A41: nothing while window [0xEE8A30] or [0xEE8AAC] is open; the storage [0xEE8A38] first, else
                // the inventory [0xEE8984].
                if *self.client_state.follow(client_state().cart().alt_waiting()) {
                    return;
                }
                let kind = if *self.client_state.follow(client_state().storage().open()) {
                    CartMove::ToStorage
                } else if self.interface.is_window_with_class_open(WindowClass::Inventory) {
                    CartMove::Take
                } else {
                    return;
                };
                let amount = self.cart_stack(kind, index).map_or(1, |(_, amount)| amount);
                self.client_state.follow_mut(client_state().cart()).alt_waiting = true;
                self.handle_cart_input(CartInput::Move { kind, index, amount });
            }
            CartInput::QuantityConfirm => {
                self.interface.close_window_with_class(WindowClass::CartQuantity);
                let cart = self.client_state.follow_mut(client_state().cart());
                let Some((kind, index)) = cart.quantity.take() else { return };
                let Ok(amount) = cart.quantity_text.trim().parse::<u32>() else { return };
                if amount > 0 {
                    self.handle_cart_input(CartInput::Move { kind, index, amount });
                }
            }
            // Mode messages 0x4C..0x4F (0x78F5EB / 0x78F640 / 0x78F695 / 0x78F729): 0x789970 first, then the packet.
            CartInput::Move { kind, index, amount } => {
                if self.cart_item_window_busy() {
                    return;
                }
                let Some((_, owned)) = self.cart_stack(kind, index) else { return };
                let amount = amount.min(owned);
                let guild = *self.client_state.follow(client_state().cart().guild_storage());
                let _ = match kind {
                    CartMove::Put => self.networking_system.cart_put(InventoryIndex(index), amount),
                    CartMove::Take => self.networking_system.cart_take(index, amount),
                    CartMove::FromStorage => self.networking_system.cart_from_storage(index, amount, guild),
                    CartMove::ToStorage => self.networking_system.cart_to_storage(index, amount, guild),
                };
            }
            CartInput::Change { number } => {
                let _ = self.networking_system.cart_change(number);
            }
            // 0x5A6F8E: a look button sends message 0x9A (type, identity), then window 0x5F is deleted.
            CartInput::Select { kind } => {
                self.interface.close_window_with_class(WindowClass::SelectCart);
                // 0x792251: 0x0980 with the identity of 0x097F, 0x01AF without one.
                let _ = match *self.client_state.follow(client_state().cart().select_identity()) {
                    0 => self.networking_system.cart_change(u16::from(kind)),
                    identity => self.networking_system.cart_select(identity, kind),
                };
            }
        }
    }
}
