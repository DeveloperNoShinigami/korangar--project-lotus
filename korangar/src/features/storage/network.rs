//! Network events of the Kafra storage (kro_c1.exe dispatcher 0x7A0570, table 0x7AAB40).

use korangar_networking::{InventoryItem, InventoryItemDetails, NoMetadata, StorageEvent};
use ragnarok_packets::{ClientTick, GuildStorageLogEntry, InventoryIndex};

use super::state::StorageStatePathExt;
use super::windows::{StorageFilterWindow, StorageLogTexts, StorageLogWindow, StorageWindow};
use super::{FILTER_CLASSES, FILTER_TITLES, SORT_TITLES};
use crate::Client;
use crate::features::item_name::NameItem;
use crate::interface::windows::{ErrorWindow, WindowClass};
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{ItemName, ItemNameKey};

/// Reports an MCP event (dev build only).
macro_rules! storage_event {
    ($client:expr, $name:expr, ($($json:tt)+)) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, serde_json::json!($($json)+));
        }
    };
}

impl Client {
    /// Closes the storage windows and forgets the store (0x00F8: window 0x21 deleted, 0x850000 clears the store).
    pub(crate) fn storage_close(&mut self) {
        self.interface.close_window_with_class(WindowClass::Storage);
        self.interface.close_window_with_class(WindowClass::StorageQuantity);
        for class in FILTER_CLASSES {
            self.interface.close_window_with_class(class);
        }
        self.client_state.follow_mut(client_state().storage()).closed();
        // The storage window's destructor clears guild storage mode [0x11394B0] (0x5FDF49).
        self.client_state.follow_mut(client_state().cart()).guild_storage = false;
    }

    /// Opens the filter window of `category` (MakeWindow 0x92 + i / 0x135, `UIItemStoreSubWnd` 140 x 145).
    pub(crate) fn storage_open_filter(&mut self, category: usize) {
        let title = self.msg_text(FILTER_TITLES[category]);
        self.interface.close_window_with_class(FILTER_CLASSES[category]);
        self.interface.open_window(StorageFilterWindow { category, title });
    }

    /// Adds `item` at the zero based storage `index` (0x0B44, 0x84EF00): a stack of the same item grows.
    fn storage_add(&mut self, index: u16, item: InventoryItem<NoMetadata>) {
        let item = InventoryItem {
            index: InventoryIndex(index),
            ..item
        };
        let item = self.async_loader.request_inventory_item_metadata_load(item);
        let items = self.client_state.follow_mut(client_state().storage().items());
        match items.iter_mut().find(|stored| stored.index.0 == index) {
            Some(stored) => match (&mut stored.details, &item.details) {
                (InventoryItemDetails::Regular { amount, .. }, InventoryItemDetails::Regular { amount: added, .. }) if stored.item_id == item.item_id => {
                    *amount = amount.saturating_add(*added);
                }
                _ => *stored = item,
            },
            None => items.push(item),
        }
    }

    /// Asks for every creator name a row shows while it is unknown, through the shared name cache (0x5802B0 ->
    /// 0x8F1BE0: one queue, so an id trade already asked for is not asked again); "Nameless" until 0x0194 answers.
    fn storage_request_creators(&mut self) {
        let items: Vec<NameItem> = self.client_state.follow(client_state().storage().items()).iter().map(NameItem::of).collect();
        for item in &items {
            self.item_name_request_creator(item);
        }
    }

    /// ZC_ACK_GUILDSTORAGE_LOG (0x7B1730): result 0 gathers the entries, 1 gathers them and opens the log window
    /// (MakeWindow 0xFD), 2 shows msgstringtable 2543, anything else 1816 (message boxes 0x642FB0).
    pub(crate) fn storage_guild_log(&mut self, result: u16, entries: Vec<GuildStorageLogEntry>) {
        let storage = self.client_state.follow_mut(client_state().storage());
        match result {
            0 => storage.log_pending.extend(entries),
            1 => {
                storage.log_pending.extend(entries);
                let pending = std::mem::take(&mut storage.log_pending);
                // The item column shows the item table name of the id (identified or not).
                let log = pending
                    .into_iter()
                    .map(|entry| {
                        let key = ItemNameKey {
                            item_id: entry.item_id,
                            is_identified: entry.identified != 0,
                        };
                        let name = self.library.get::<ItemName>(key).to_string();
                        (entry, name)
                    })
                    .collect();
                let storage = self.client_state.follow_mut(client_state().storage());
                storage.log = log;
                storage.log_tab = 0;
                storage.log_page = 1;
                let title = self.msg_text(2547);
                let texts = StorageLogTexts {
                    notice: self.msg_text(2548),
                    headers: [2542, 2538, 2539, 2540, 2541].map(|id| self.msg_text(id)),
                    tabs: [2544, 2545, 2546].map(|id| self.msg_text(id)),
                };
                self.interface.close_window_with_class(WindowClass::StorageLog);
                self.interface.open_window(StorageLogWindow { title, texts });
            }
            2 => {
                let text = self.msg_text(2543);
                self.interface.open_window(ErrorWindow::new(text));
            }
            _ => {
                let text = self.msg_text(1816);
                self.interface.open_window(ErrorWindow::new(text));
            }
        }
    }

    /// Handles one `NetworkEvent::Storage`.
    pub(crate) fn handle_storage_event(&mut self, event: StorageEvent, _client_tick: ClientTick) {
        match event {
            // 0x7A48FA: MakeWindow(0x21), then SendMsg 0x37 with the count.
            StorageEvent::Count { current, maximum } => {
                let storage = self.client_state.follow_mut(client_state().storage());
                storage.current = current;
                storage.maximum = maximum;
                if !storage.open {
                    storage.open = true;
                    let tab = storage.tab;
                    tab.set(0);
                    let filters = storage.filters;
                    self.item_name_sources_ready();
                    let title = self.msg_text(169);
                    let sorts = SORT_TITLES.map(|id| self.msg_text(id));
                    self.interface.open_window(StorageWindow { tab, title, sorts });
                    // The layout restore (SendMsg 0x22, 0x61A37D) checks the remembered filter buttons again.
                    for (category, _) in filters.iter().enumerate().filter(|(_, checked)| **checked) {
                        self.storage_open_filter(category);
                    }
                }
                storage_event!(self, "storage_count", ({ "current": current, "maximum": maximum }));
            }
            StorageEvent::Items { items } => {
                // The list handler already turned the wire index (storage index + 1) into the storage index.
                let items = items
                    .into_iter()
                    .map(|item| self.async_loader.request_inventory_item_metadata_load(item))
                    .collect();
                self.client_state.follow_mut(client_state().storage()).items = items;
                self.storage_request_creators();
            }
            StorageEvent::ItemAdded { index, item } => {
                storage_event!(self, "storage_added", ({ "index": index, "item_id": item.item_id.0 }));
                self.storage_add(index, item);
                self.storage_request_creators();
            }
            // 0x7A4874: 0x851320 (index, amount).
            StorageEvent::ItemRemoved { index, amount } => {
                let items = self.client_state.follow_mut(client_state().storage().items());
                if let Some(position) = items.iter().position(|item| item.index.0 == index) {
                    match &mut items[position].details {
                        InventoryItemDetails::Regular { amount: stored, .. } if u32::from(*stored) > amount => *stored -= amount as u16,
                        _ => {
                            items.remove(position);
                        }
                    }
                }
                storage_event!(self, "storage_removed", ({ "index": index, "amount": amount }));
            }
            StorageEvent::Closed => {
                self.storage_close();
                storage_event!(self, "storage_closed", ({}));
            }
            StorageEvent::GuildLog { result, entries } => {
                storage_event!(self, "guild_storage_log", ({ "result": result, "entries": entries.len() }));
                self.storage_guild_log(result, entries);
            }
        }
    }
}