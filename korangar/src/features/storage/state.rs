use korangar_interface::element::StateElement;
use korangar_networking::InventoryItem;
use ragnarok_packets::GuildStorageLogEntry;
use rust_state::RustState;

use crate::interface::skin::components::PageState;
use crate::world::ResourceMetadata;

/// Everything the client knows about the open storage (the store object 0x1133C50 and `UIItemStoreWnd`).
#[derive(Default, RustState, StateElement)]
pub struct StorageState {
    /// The window is open (0x00F2 until 0x00F8).
    pub open: bool,
    /// Count footer (`+0x168` / `+0x16C`, case 0x37).
    pub current: u16,
    pub maximum: u16,
    /// The stored items; `index` is the zero based storage index.
    #[hidden_element]
    pub items: Vec<InventoryItem<ResourceMetadata>>,
    /// Selected tab (SendMsg 0x16, 0..=7), shared with the tab control of the window.
    #[hidden_element]
    pub tab: PageState,
    /// The search box and the filter it applies (search button 0x165).
    pub search_text: String,
    pub search: String,
    /// The amount box of a dragged stack: its text, whether it deposits, and the index (inventory or storage).
    pub quantity_text: String,
    #[hidden_element]
    pub quantity: Option<(bool, u16)>,
    /// The close button sent 0x0193; the window waits for 0x00F8.
    pub closing: bool,
    /// Checked filter buttons (layout `+0x10` bit i; a checked button has its `UIItemStoreSubWnd` open). Kept when the
    /// storage closes: the layout restore (SendMsg 0x22) checks them again on the next open.
    #[hidden_element]
    pub filters: [bool; 8],
    /// Selection of the sort combo (the global flags 0x11399F7..0x11399F9, kept for the session).
    pub sort: usize,
    /// Guild storage log (0x09DA, list 0x11394C0): result 0 gathers entries in `log_pending`, result 1 adds its own
    /// and hands the whole list to the log window (`log`, with the item names).
    #[hidden_element]
    pub log_pending: Vec<GuildStorageLogEntry>,
    #[hidden_element]
    pub log: Vec<(GuildStorageLogEntry, String)>,
    /// Tab (0 all, 1 put, 2 taken) and one based page of the log window (`+0x13C`).
    pub log_tab: usize,
    pub log_page: usize,
}

impl StorageState {
    /// The state after 0x00F8: the store is forgotten, the filter buttons, the sort flags and the log stay.
    pub fn closed(&mut self) {
        *self = Self {
            filters: self.filters,
            sort: self.sort,
            log_pending: std::mem::take(&mut self.log_pending),
            log: std::mem::take(&mut self.log),
            log_tab: self.log_tab,
            log_page: self.log_page,
            ..Self::default()
        };
    }
}
