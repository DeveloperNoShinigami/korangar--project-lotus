use std::cell::RefCell;

use korangar_interface::element::StateElement;
use korangar_networking::InventoryItem;
use rust_state::RustState;

use crate::world::ResourceMetadata;

/// Most stall slots of the setup window (0x7A69EC: clamp(count, 3, 13)) and of the buying store (0x7CD450:
/// clamp(count, 2, 5)).
pub const VENDING_SLOTS: usize = 13;

/// A priced row: a stall item (`item.index` the vend index), a wanted item of a buying store (`item.index` its row),
/// a row of the purchase list (`item.index` the vend index or, selling to a buying store, the inventory index).
#[derive(Clone, Debug)]
pub struct VendRow {
    pub item: InventoryItem<ResourceMetadata>,
    pub amount: u32,
    pub price: u32,
}

/// A shop sign above a player (`UIMerchantShopTitleWnd` ctor 0x522280, buying flag at +0x88).
#[derive(Clone, Debug)]
pub struct Sign {
    pub account_id: u32,
    pub text: String,
    pub buying: bool,
}

/// One entry of the sell / purchase history windows 0x101 / 0x102 (SendMsg 0x17 of 0xA79590).
#[derive(Clone, Debug)]
pub struct LogEntry {
    pub item: InventoryItem<ResourceMetadata>,
    pub amount: u32,
    pub zeny: i64,
    /// time32 of the sale (0x0137: the client's clock; 0x09E5 / 0x09E6: the server's).
    pub date: u32,
}

/// What the amount box of the vending windows moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VendQuantity {
    /// A cart stack into the stall setup (cart index).
    Make { index: u16 },
    /// A shop row into the purchase list (row of `shop_rows`).
    Purchase { row: usize },
    /// An inventory stack into the sell list of a buying store (inventory index).
    Sell { index: u16 },
}

/// The yes / no boxes of the vending windows (0x62E260 type 2, "Message", 280 x 120). The exe asks them modally; here
/// the answer resumes the step that asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VendQuestion {
    /// MSI 604: an item at 0 zeny (OK, 0x61E963).
    ZeroPrice,
    /// MSI 2467: a price over one billion with the safe check off (OK, 0x61E9AE).
    Billion,
    /// MSI 2467 of 0x5FF830 (0x5FF99C) for the price edit `slot`; yes sets "1000000000" and goes on with `then`.
    EditBillion { slot: usize, then: Option<usize>, ok: bool },
    /// MSI 2473 + 2475 / 2477 + 2478 of 0x5FF830 (0x5FFBE0) for `slot` at `value`.
    EditLarge { slot: usize, value: u64, then: Option<usize>, ok: bool },
    /// MSI 2467 of OnProcess 0x6145A0 (0x6148F1) while typing in `slot` (`value` the typed price).
    TypedBillion { slot: usize, value: u64 },
    /// MSI 2915 of the location pick (0x77A380): yes sends 0x0A7F / 0x0A92.
    Location,
    /// MSI 2926 of the timed shop's button 0x1F2 (0x61BE87): yes sends 0x0A80.
    CloseTimed,
}

/// Everything the client knows about stalls and buying stores.
#[derive(Default, RustState, StateElement)]
pub struct VendingState {
    /// The shop signs of 0x0131 / 0x0814.
    #[hidden_element]
    pub signs: Vec<Sign>,
    /// Where the signs were drawn last frame: (account id, buying, x, y, width, height) in window pixels, and the inputs
    /// of 0x74DAB9 (actor screen x, y and the head term, interface units) with the head term's inputs (pixels per world
    /// unit, size scale, window height in pixels, interface scale).
    #[hidden_element]
    pub sign_hits: RefCell<Vec<(u32, bool, [f32; 4], [f32; 7])>>,
    /// `유저인터페이스\shop.bmp` and `buyingshop.bmp` as (width, height, rgba), loaded with the first sign.
    #[hidden_element]
    pub sign_bitmaps: Option<[(u32, u32, Vec<u8>); 2]>,
    /// Throttle of the sign clicks ([edi + 0x284], 1000 ms).
    #[hidden_element]
    pub last_request: Option<std::time::Instant>,

    /// The setup window (0x29 vending, 0xAE buying store).
    pub make_buying: bool,
    pub make_slots: usize,
    pub make_name: String,
    #[hidden_element]
    pub make_rows: Vec<VendRow>,
    /// The price edits of the slots (always `VENDING_SLOTS` long).
    #[hidden_element]
    pub make_prices: Vec<String>,
    /// The quantity edits of the buying store slots (always `VENDING_SLOTS` long).
    #[hidden_element]
    pub make_amounts: Vec<String>,
    /// The text colours of the price edits (0x537DE0: [+0xA8], [+0xAC] the second pass or -1), 0xA8FD70 of the value.
    #[hidden_element]
    pub make_colors: Vec<(u32, Option<u32>)>,
    /// The zeny limit edit of the buying store ([+0x10C]).
    pub make_limit: String,
    /// [0x113947D]: "Safe check for over 10 mil zeny" (check box 0xCD, MSI 2479).
    pub price_check: bool,
    #[hidden_element]
    pub question: Option<VendQuestion>,
    /// ShopMake byte [+0x168] (0x620420: a stall reopened by 0x0A7E / 0x0A93) and byte [+0x169] (the location mode,
    /// set 0x62007C, cleared 0x6200B9); the cancel then sends 0x0A94 / 0x0A8C instead of 0x01B2.
    pub make_reopen: bool,
    pub make_location: bool,
    /// ShopMake [+0x16A] / [+0x16C] (-1 in the ctor 0x5FD5A0): the cell picked in the location mode (0x620010).
    #[hidden_element]
    pub make_cell: Option<(u16, u16)>,
    /// 0x89A500: the mirror of a stall reopened by 0x0A7E lists the inventory items at these indices.
    #[hidden_element]
    pub mirror_indices: Option<Vec<u16>>,
    /// Session +0x1718: the item ids of `data\BuyingStoreItemList.txt` (0x8598B0); the buying store setup's mirror
    /// lists the inventory items among them (0x869E20).
    #[hidden_element]
    pub buying_items: Option<std::collections::HashSet<u32>>,
    /// Import (0x602E30, id 0x228) only on the windows of 0x012D (0x7A6A78) and 0x0810 (0x7CD4E7); disabled ([+0xAC])
    /// from the click (0x61F1B8) until the load applied (0x5FF451 / 0x5FF7E2).
    pub make_import: bool,
    pub import_busy: bool,
    /// [+0xB8]: the price edit that had the focus (0x5FF830, -1 none); [+0x150] its text when it got it or was last
    /// formatted (0x614A3D / 0x614AA1); [+0x14C] the caret then (here the text, the caret is always at its end).
    #[hidden_element]
    pub make_focus: Option<usize>,
    #[hidden_element]
    pub make_saved: String,
    #[hidden_element]
    pub make_seen: String,
    /// 0x113B6BC: the stall title of the last OK (0x61F0BB), the "Title" of the save.
    pub saved_title: String,

    /// Another player's shop (0x2B / 0x2C vending, 0xB1 / 0xB2 / 0xB3 buying store).
    pub shop_buying: bool,
    pub shop_account: u32,
    pub shop_id: u32,
    pub shop_owner: String,
    pub shop_limit: u32,
    #[hidden_element]
    pub shop_rows: Vec<VendRow>,
    #[hidden_element]
    pub purchase: Vec<VendRow>,
    /// The selected row of the shop window ([+0xDC], 0x60E120) and of the purchase window ([+0xE0], 0x60DBF0): a left
    /// press on a row selects it (drawn colorchip (2, 6), 0xBF x 0x1C at (72, 19 + 32 r)).
    #[hidden_element]
    pub shop_selected: Option<usize>,
    #[hidden_element]
    pub purchase_selected: Option<usize>,
    /// The deal of the confirmation window 0xE6 (AID, vender id, rows).
    #[hidden_element]
    pub confirm: Option<(u32, u32, Vec<VendRow>)>,
    /// ItemShop [+0xF0] / [+0xF4] of a timed store (0x622D10: [+0xF8] 0x39, the window 36 px higher).
    #[hidden_element]
    pub shop_expire: Option<(std::time::Instant, u32)>,

    /// The own shop (0x2D vending, 0xB0 buying store).
    pub my_open: bool,
    pub my_buying: bool,
    pub my_name: String,
    pub my_limit: u32,
    #[hidden_element]
    pub my_rows: Vec<VendRow>,
    /// [0x1139494]: "Notify when item sells out" / "purchased" (MSI 2642 / 2698): plays effect\ef_steal.wav.
    pub notify: bool,
    /// MyShop byte [+0xE8] (0x620310: a timed stall of 0x0A8D); its close then sends nothing and saves nothing.
    pub my_timed: bool,
    /// MyShop [+0xF0] (timeGetTime when set) and [+0xF4] (ms left then), 0x622CF0; the countdown MSI 2927 of 0x60D9C0.
    #[hidden_element]
    pub my_expire: Option<(std::time::Instant, u32)>,
    /// MyShop [+0xEC]: the store id of SendMsg 0x1C (0x61C145), sent back by 0x0A80.
    pub my_store_id: u32,

    /// [0xEEBFA8] (0xEE87C8 + 0x37E0, set 1 at 0x628062): /showshop off hides every sign (0x643EF0, 0x75447F).
    pub hide_signs: bool,
    /// The last left click on a sign (account id, time) for the double click of /shopping off (0x52F560).
    #[hidden_element]
    pub sign_click: Option<(u32, std::time::Instant)>,
    /// [0x113946C]: the AID selected in the search store result list (0x5D16F1), whose sign gets the 0x7DFAFF frame.
    pub search_selected: Option<u32>,

    /// The history of 0x101 (sold) / 0x102 (bought).
    #[hidden_element]
    pub log: Vec<LogEntry>,
    pub log_buying: bool,

    pub quantity_text: String,
    #[hidden_element]
    pub quantity: Option<VendQuantity>,
}

impl VendingState {
    /// The empty edits of a new setup window.
    pub fn reset_make(&mut self, buying: bool, slots: usize) {
        self.make_buying = buying;
        self.make_slots = slots;
        self.make_rows.clear();
        // OnCreate 0x608F40: every edit starts with "0" (0xD1CC78).
        self.make_prices = vec!["0".to_owned(); VENDING_SLOTS];
        self.make_amounts = vec!["0".to_owned(); VENDING_SLOTS];
        self.make_colors = vec![(0, None); VENDING_SLOTS];
        self.make_limit = "0".to_owned();
        self.question = None;
        self.make_reopen = false;
        self.make_location = false;
        self.make_cell = None;
        self.mirror_indices = None;
        self.make_import = false;
        self.import_busy = false;
        self.make_focus = None;
        self.make_saved.clear();
        self.make_seen.clear();
    }

    /// Total of the purchase list (price * amount).
    pub fn purchase_total(&self) -> u64 {
        self.purchase.iter().map(|row| u64::from(row.price) * u64::from(row.amount)).sum()
    }
}
