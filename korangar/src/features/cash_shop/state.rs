use korangar_interface::element::StateElement;
use rust_state::RustState;

/// The cash shop as the server last described it.
#[derive(Default, RustState, StateElement)]
pub struct CashShopState {
    pub open: bool,
    /// Cash points (0x0B6E, 0x0849, 0x0287, 0x0289).
    pub cash_points: u32,
    pub kafra_points: u32,
    pub tab: u32,
    /// `(tab, item id, price)` of every item of 0x08CA.
    #[hidden_element]
    pub items: Vec<(u16, u32, u32)>,
    /// `(item id, result)` of the last 0x0849.
    #[hidden_element]
    pub last_buy: Option<(u32, u16)>,
    /// The NPC cash shop (0x0287): `(item id, price, discount price, item type)`.
    #[hidden_element]
    pub npc_items: Vec<(u32, u32, u32, u8)>,
    pub npc_open: bool,
    /// `error` of the last 0x0289.
    #[hidden_element]
    pub last_npc_result: Option<u16>,
    pub sale_open: bool,
    /// The typed "Use Free points" value (the edit at (636, 448), 10 characters, UICashShopWnd_Cart).
    pub use_points: String,
    /// The page of the current tab (9 cells a page, UICashShopWnd OnCreate 0xA9DC05..).
    pub page: u32,
    /// (item id, name) of the listed items, resolved when 0x08CA / 0x0287 arrives.
    #[hidden_element]
    pub names: Vec<(u32, String)>,
    /// The cart: (item id, tab, price, name) (UICashShopWnd_Cart).
    #[hidden_element]
    pub cart: Vec<(u32, u16, u32, String)>,
    /// The inventory icons (`item\<resource>.bmp`, 24 x 24) of the items the cash shop, roulette and attendance windows show,
    /// by item id (filled by `Client::request_item_icon` and the item sprite load).
    #[hidden_element]
    pub icons: Vec<(u32, std::sync::Arc<crate::graphics::Texture>)>,
}

impl CashShopState {
    /// The loaded icon of an item.
    pub fn icon(&self, item_id: u32) -> Option<&std::sync::Arc<crate::graphics::Texture>> {
        self.icons.iter().find(|(id, _)| *id == item_id).map(|(_, texture)| texture)
    }
}