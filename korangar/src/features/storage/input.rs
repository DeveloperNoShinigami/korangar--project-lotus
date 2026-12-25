//! Input events of the Kafra storage (`UIItemStoreWnd` SendMsg 0x61A2E0, mode SendMsg 0x789F10).

use korangar_networking::InventoryItemDetails;
use ragnarok_packets::InventoryIndex;

use super::state::StorageStatePathExt;
use crate::Client;
use crate::input::InputEvent;
use crate::interface::windows::{AmountBox, WindowClass};
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// An event triggered by the user through the storage window (`InputEvent::Storage`).
#[derive(Clone, Debug)]
pub enum StorageInput {
    /// An inventory item dropped on the storage window: a stack asks for the amount first.
    Deposit { index: InventoryIndex },
    /// A storage row dropped on the inventory (zero based storage index): a stack asks for the amount first.
    Withdraw { index: u16 },
    /// OK of the amount box.
    QuantityConfirm,
    /// 0x0364 (0x78F4EC).
    Put { index: InventoryIndex, amount: u32 },
    /// 0x0365 (0x78F572).
    Take { index: u16, amount: u32 },
    /// The search button (id 0x165) applies the search box.
    Search,
    /// The close button (id 0xC1, 0x61A46F): closes the sub windows and sends 0x0193; the window waits for 0x00F8.
    Close,
    /// A filter button (ids 0x92..0x98, 0x135; 0x61A757 / 0x61A7F3): checking it opens the filter window of the
    /// category, unchecking closes it.
    Filter { category: usize },
    /// An entry of the sort combo (SendMsg 0x27, 0x61AFC3).
    Sort { index: usize },
    /// The tab control of the log window (SendMsg 0x16: page 1 of the tab).
    LogTab { tab: usize },
    /// The previous / next page buttons of the log window (stickon / stickoff, 0xA6A540).
    LogPage { next: bool },
    /// The close button of the log window.
    LogClose,
}

/// Pages of the log window: 10 rows a page, at least one (the page text shows "/ 01" for an empty list).
pub(crate) fn log_pages(rows: usize) -> usize {
    rows.div_ceil(10).max(1)
}

impl Client {
    /// Handles one `InputEvent::Storage`.
    pub(crate) fn handle_storage_input(&mut self, event: StorageInput) {
        // The log window works without the storage window.
        match event {
            StorageInput::LogTab { tab } => {
                let storage = self.client_state.follow_mut(client_state().storage());
                storage.log_tab = tab.min(2);
                storage.log_page = 1;
                return;
            }
            StorageInput::LogPage { next } => {
                let storage = self.client_state.follow_mut(client_state().storage());
                let pages = log_pages(super::windows::log_rows(&storage.log, storage.log_tab).len());
                storage.log_page = match next {
                    true if storage.log_page < pages => storage.log_page + 1,
                    false if storage.log_page > 1 => storage.log_page - 1,
                    _ => storage.log_page,
                };
                return;
            }
            StorageInput::LogClose => {
                self.interface.close_window_with_class(WindowClass::StorageLog);
                return;
            }
            _ => {}
        }
        if !self.client_state.follow(client_state().storage().open()) {
            return;
        }
        match event {
            StorageInput::LogTab { .. } | StorageInput::LogPage { .. } | StorageInput::LogClose => {}
            StorageInput::Filter { category } => {
                let storage = self.client_state.follow_mut(client_state().storage());
                let checked = !storage.filters[category];
                storage.filters[category] = checked;
                match checked {
                    true => self.storage_open_filter(category),
                    false => self.interface.close_window_with_class(super::FILTER_CLASSES[category]),
                }
            }
            StorageInput::Sort { index } => {
                let storage = self.client_state.follow_mut(client_state().storage());
                storage.sort = index.min(2);
            }
            StorageInput::Deposit { index } => {
                let inventory = self.client_state.follow(client_state().inventory().items());
                let Some(item) = inventory.iter().find(|item| item.index == index) else { return };
                match &item.details {
                    // The amount box (UIItemDropCntWnd) starts at the whole stack, selected (capture nn-47-dep).
                    InventoryItemDetails::Regular { amount, .. } if *amount > 1 => {
                        let (name, amount) = (item.metadata.name.clone(), *amount);
                        self.storage_ask_amount(name, true, index.0, u32::from(amount));
                    }
                    _ => self.handle_storage_input(StorageInput::Put { index, amount: 1 }),
                }
            }
            StorageInput::Withdraw { index } => {
                let items = self.client_state.follow(client_state().storage().items());
                let Some(item) = items.iter().find(|item| item.index.0 == index) else { return };
                match &item.details {
                    InventoryItemDetails::Regular { amount, .. } if *amount > 1 => {
                        let (name, amount) = (item.metadata.name.clone(), *amount);
                        self.storage_ask_amount(name, false, index, u32::from(amount));
                    }
                    _ => self.handle_storage_input(StorageInput::Take { index, amount: 1 }),
                }
            }
            StorageInput::QuantityConfirm => {
                self.interface.close_window_with_class(WindowClass::StorageQuantity);
                let storage = self.client_state.follow_mut(client_state().storage());
                let Some((deposit, index)) = storage.quantity.take() else { return };
                let Ok(amount) = storage.quantity_text.trim().parse::<u32>() else { return };
                if amount == 0 {
                    return;
                }
                self.handle_storage_input(match deposit {
                    true => StorageInput::Put {
                        index: InventoryIndex(index),
                        amount,
                    },
                    false => StorageInput::Take { index, amount },
                });
            }
            StorageInput::Put { index, amount } => {
                let inventory = self.client_state.follow(client_state().inventory().items());
                let Some(item) = inventory.iter().find(|item| item.index == index) else { return };
                let amount = match &item.details {
                    InventoryItemDetails::Regular { amount: owned, .. } => amount.min(u32::from(*owned)),
                    InventoryItemDetails::Equippable { .. } => 1,
                };
                let _ = self.networking_system.storage_deposit(index, amount);
            }
            StorageInput::Take { index, amount } => {
                let items = self.client_state.follow(client_state().storage().items());
                let Some(item) = items.iter().find(|item| item.index.0 == index) else { return };
                let amount = amount.min(super::amount_of(item));
                let _ = self.networking_system.storage_withdraw(index, amount);
            }
            StorageInput::Search => {
                let storage = self.client_state.follow_mut(client_state().storage());
                storage.search = storage.search_text.clone();
            }
            StorageInput::Close => {
                self.interface.close_window_with_class(WindowClass::StorageQuantity);
                for class in super::FILTER_CLASSES {
                    self.interface.close_window_with_class(class);
                }
                let storage = self.client_state.follow_mut(client_state().storage());
                if !storage.closing {
                    storage.closing = true;
                    let _ = self.networking_system.storage_close();
                }
            }
        }
    }

    fn storage_ask_amount(&mut self, name: String, deposit: bool, index: u16, amount: u32) {
        let storage = self.client_state.follow_mut(client_state().storage());
        storage.quantity = Some((deposit, index));
        storage.quantity_text = amount.to_string();
        AmountBox {
            name,
            text: client_state().storage().quantity_text(),
            confirm: InputEvent::Storage(StorageInput::QuantityConfirm),
            class: WindowClass::StorageQuantity,
        }
        .open(&mut self.interface);
    }
}