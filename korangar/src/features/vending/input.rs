//! Input events of vending and the buying store: the setup window `UIMerchantShopMakeWnd` (SendMsg 0x61DC40), the
//! shop / purchase windows (0x61CE90 / 0x61C3C0), the deal confirmation (0x61C350), the own shop (0x61BBE0) and the
//! shop signs (0x52F560).

use korangar_loaders::FileLoader;
use ragnarok_packets::{AccountId, ItemId};

use super::network::{RED, colorref, vending_event};
use super::state::{VendQuantity, VendQuestion, VendRow, VendingStatePathExt};
use super::windows;
use crate::Client;
use crate::features::cart::CartStatePathExt;
use crate::features::chat::ChatChannel;
use crate::features::party::fill;
use crate::features::storage::amount_of;
use crate::graphics::ScreenPosition;
use crate::input::InputEvent;
use crate::interface::resource::ItemSource;
use crate::interface::windows::{AmountBox, WindowClass};
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state, this_player};

/// 0x61DC40 / 0x61C3C0: at most 30000 of one item per row.
const ROW_MAXIMUM: u32 = 30000;
/// 0x61DC40: a price over one billion asks MSI 2467 (and becomes one billion).
pub(crate) const BILLION: u64 = 1_000_000_000;

/// An event of the vending windows, the shop signs or MCP (`InputEvent::Vending`).
#[derive(Clone, Debug)]
pub enum VendingInput {
    /// A left click (`double` the second one) on a shop sign (0x52F560): 0x0130 / 0x0817 for another player's sign,
    /// on a single click only with /shopping on ([0x1138C94]).
    SignClick { account_id: u32, buying: bool, double: bool },
    /// A right click on a shop sign (0x5306C0): with /shopping on, mode message 0xF5 and 0x84FC60.
    SignRightClick,
    /// The extend / close button 0x1F2 of a timed own shop (MSI 2925, 0x61BE66).
    TimedClose,
    /// Import (0x228) of the setup window (0x61F197).
    Import,
    /// A left press on the ground in the location mode (0x77A380): the cell of a reopened stall.
    LocationPick { x: u16, y: u16 },
    /// A left press on a row of the shop (`purchase` false, [+0xDC]) or purchase window ([+0xE0]).
    Select { purchase: bool, row: usize },
    /// A cart item (vending) or an inventory item (buying store) dropped on the setup window.
    MakeDrop { index: u16 },
    MakeAdd { index: u16, amount: u32 },
    /// OK (0xB0) of the setup window; `zero_ok` / `billion_ok` once the question was answered.
    MakeOk { zero_ok: bool, billion_ok: bool },
    /// Cancel (0xB1).
    MakeCancel,
    /// The answer of the MSI 604 / 2467 question.
    Question { accept: bool },
    /// A shop row dropped on the purchase list (vending).
    ShopToPurchase { row: usize },
    PurchaseAdd { row: usize, amount: u32 },
    /// An inventory item dropped on the sell list of a buying store.
    SellDrop { index: u16 },
    SellAdd { index: u16, amount: u32 },
    /// A purchase row dragged back out (0x850F50).
    PurchaseRemove { row: usize },
    /// Buy / Sell (0xB0) and cancel (0xB1) of the purchase window.
    PurchaseOk,
    PurchaseCancel,
    /// Buy / cancel of the deal confirmation 0xE6.
    ConfirmBuy,
    ConfirmCancel,
    /// The close button 0xC1 of the own shop.
    MyShopClose,
    LogClose,
    QuantityConfirm,
    /// Right click on a row: with Alt the row moves to the counterpart window (SendMsg 0x26), else the item info.
    RightClick { source: ItemSource, index: u16 },
}

/// The value of a price edit as the exe reads it: "%s " (0x4BCF10), 0x851540 (commas removed, only digits and spaces
/// pass, else `None`), then _atoi64 (leading blanks skipped, digits up to the first other character, saturating).
pub(crate) fn price_value(text: &str) -> Option<u64> {
    let text = text.replace(',', "");
    if !text.chars().all(|character| character.is_ascii_digit() || character == ' ') {
        return None;
    }
    let digits = text.trim_start().chars().take_while(char::is_ascii_digit);
    Some(digits.fold(0u64, |value, digit| {
        value
            .saturating_mul(10)
            .saturating_add(u64::from(digit as u8 - b'0'))
            .min(i64::MAX as u64)
    }))
}

/// 0x4769E0: the tax percent of a price (5 over 10,000,000).
pub(crate) fn tax_percent(price: u64) -> u64 {
    if price >= 10_000_001 { 5 } else { 0 }
}

/// The row total of the setup window (0x60F47B / 0x60F029): price with the tax off (vending, * -0.01 at 0xD274D8) or
/// on (buying store, * 0.01 at 0xD274D0), truncated toward zero.
pub(crate) fn taxed(price: u64, buying: bool) -> u64 {
    let tax = (price as f64 * (tax_percent(price) as f64 * 0.01)) as u64;
    match buying {
        true => price + tax,
        false => price - tax,
    }
}

/// The zeny limit OnProcess 0x6145A0 writes into the buying store's edit [+0x10C] every frame: the sum over the rows of
/// (price + trunc(price * tax * 0.01)) * amount ("%lld").
pub(crate) fn buying_limit(rows: &[(u64, u64)]) -> u64 {
    rows.iter().map(|&(price, amount)| taxed(price, true).saturating_mul(amount)).fold(0, u64::saturating_add)
}

/// The text of the 0x5FF830 question for a large price (MSI 2473 with the item name, MSI 2475 with value / 1e8 when
/// non zero (0x5FFAAB), MSI 2477 with (value % 1e8) / 1e7 when non zero (0x5FFB2C), MSI 2478). The colour codes stay in
/// the text (the message box draws them).
pub(crate) fn large_price_text(name: &str, value: u64, msg: impl Fn(u32) -> String) -> String {
    let mut text = fill(&msg(2473), &[name]);
    let hundreds = value / msg(2474).trim().parse::<u64>().unwrap_or(100_000_000).max(1);
    if hundreds > 0 {
        text.push_str(&fill(&msg(2475), &[&hundreds.to_string()]));
    }
    let tens = (value % 100_000_000) / msg(2476).trim().parse::<u64>().unwrap_or(10_000_000).max(1);
    if tens > 0 {
        text.push_str(&fill(&msg(2477), &[&tens.to_string()]));
    }
    text.push_str(&msg(2478));
    text
}

/// 0x8598B0: the ids of BuyingStoreItemList.txt, one "id#" per line, "//" starts a comment.
pub(crate) fn parse_buying_items(text: &str) -> std::collections::HashSet<u32> {
    text.lines()
        .filter_map(|line| line.split("//").next()?.split('#').next()?.trim().parse().ok())
        .collect()
}

/// Whether a drop from `source` on `destination` is a vending move (routed to [`Client::vending_move_item`]).
pub(crate) fn is_vending_move(source: ItemSource, destination: ItemSource) -> bool {
    matches!(
        (source, destination),
        (ItemSource::VendMirror, ItemSource::VendMake)
            | (ItemSource::VendShop { .. }, ItemSource::VendPurchase { .. })
            | (ItemSource::VendMirror, ItemSource::VendPurchase { .. })
            | (ItemSource::VendPurchase { .. }, ItemSource::VendShop { .. })
            | (ItemSource::VendPurchase { .. }, ItemSource::VendMirror)
    )
}

impl Client {
    fn vending_box(&mut self, id: u32, arguments: &[&str]) {
        let text = fill(&self.msg_text(id), arguments);
        self.guild_message(text, "Message", (280.0, 120.0));
    }

    fn vending_own_account(&self) -> u32 {
        self.guild_account_id()
    }

    /// [0xEE8A28] (UIChatRoomWnd 0x1C) or [0xEE8A20] (UIChatRoomMakeWnd 0x1B) open: w3-r15-chatroom's
    /// `WindowClass::ChatRoom` / `ChatRoomMake` (wired at staging).
    pub(crate) fn vending_chat_room_open(&self) -> bool {
        self.interface.is_window_with_class_open(WindowClass::ChatRoom) || self.interface.is_window_with_class_open(WindowClass::ChatRoomMake)
    }

    /// Mode +0x300 non zero: an item is being dragged.
    pub(crate) fn vending_dragging(&self) -> bool {
        matches!(
            self.interface.get_mouse_mode(),
            korangar_interface::MouseMode::Custom {
                mode: crate::input::MouseInputMode::MoveItem { .. }
            }
        )
    }

    /// The vending setup's source item `index`: the cart, or for a stall reopened by 0x0A7E the inventory items of its
    /// indices (0x89A500).
    fn vending_make_source(&self, index: u16) -> Option<korangar_networking::InventoryItem<crate::world::ResourceMetadata>> {
        match self.client_state.follow(client_state().vending().mirror_indices()) {
            Some(indices) => indices
                .contains(&index)
                .then(|| self.client_state.follow(client_state().inventory().items()).iter().find(|item| item.index.0 == index).cloned())
                .flatten(),
            None => self.client_state.follow(client_state().cart().items()).iter().find(|item| item.index.0 == index).cloned(),
        }
    }

    fn vending_zeny(&self) -> u64 {
        self.client_state.try_follow(this_player()).map_or(0, |player| u64::from(player.zeny))
    }

    /// Opens the setup window 0x29 / 0xAE and its item list 0x2A / 0xAF; `import` adds the Import button (0x602E30,
    /// only the openers of 0x012D 0x7A6A78 and 0x0810 0x7CD4E7).
    pub(crate) fn vending_open_make(&mut self, buying: bool, slots: usize, import: bool) {
        self.client_state.follow_mut(client_state().vending()).reset_make(buying, slots);
        self.client_state.follow_mut(client_state().vending()).make_import = import;
        if buying {
            self.vending_load_buying_items();
        }
        self.interface.close_window_with_class(WindowClass::VendShopMake);
        self.interface.close_window_with_class(WindowClass::VendMirror);
        self.vending_show_make();
    }

    /// Session +0x1718 (0x8598B0): the item ids of `data\BuyingStoreItemList.txt` ("id#" lines, "//" comments).
    fn vending_load_buying_items(&mut self) {
        if self.client_state.follow(client_state().vending().buying_items()).is_some() {
            return;
        }
        let bytes = self.game_file_loader.get("data\\buyingstoreitemlist.txt").unwrap_or_default();
        let items = parse_buying_items(&String::from_utf8_lossy(&bytes));
        self.client_state.follow_mut(client_state().vending()).buying_items = Some(items);
    }

    /// Opens the setup window and its mirror from the state (also after the location mode, 0x620050(0)).
    pub(crate) fn vending_show_make(&mut self) {
        let vending = self.client_state.follow(client_state().vending());
        let (buying, slots, import) = (vending.make_buying, vending.make_slots, vending.make_import);
        let title = self.msg_text(if buying { 1720 } else { 224 });
        let texts = windows::MakeTexts {
            name: self.msg_text(282),
            price: self.msg_text(if buying { 1721 } else { 369 }),
            total: self.msg_text(3222),
            hint: self.msg_text(if buying { 3224 } else { 3223 }),
            check: self.msg_text(2479),
            limit: self.msg_text(1723),
            money: self.msg_text(1722),
            each: self.msg_text(588),
            import: self.msg_text(3637),
            import_tip: self.msg_text(3638),
        };
        self.interface.open_window(windows::ShopMakeWindow {
            buying,
            slots,
            title,
            texts,
            import,
        });
        let mirror = self.msg_text(if buying { 1733 } else { 232 });
        self.interface.open_window(windows::MirrorWindow {
            mode: u8::from(buying),
            title: mirror,
        });
    }

    pub(crate) fn vending_close_make(&mut self) {
        self.interface.close_window_with_class(WindowClass::VendShopMake);
        self.interface.close_window_with_class(WindowClass::VendMirror);
        self.interface.close_window_with_class(WindowClass::VendQuestion);
        self.interface.close_window_with_class(WindowClass::VendQuantity);
    }

    /// Mode message 0x28 (0x78AD9E): mode +0x24C = 0; an open NPC menu 0x11 gets SendMsg 0xA6 (0x59C70C: mode message
    /// 0x17 with -1, the cancel answer) and is deleted; an open NPC dialog 0x10 gets mode message 0x59 (0x78C70F: 0x0146,
    /// 0x10 / 0x11 deleted); then 0x19 / 0x16 / 0x17 / 0x18 (the NPC shop), 0x2B / 0x2C, 0xC (item info), 0x32, 0xB1 /
    /// 0xB2 / 0xB3, 0xFE / 0x100 / 0xFF and 0x14E / 0x14F / 0x155 / 0x156 are deleted (the para and barter windows and 0x32
    /// do not exist here); last mode message 0x64 ("", -1) resets the cursor bitmap, which this client never changes.
    pub(crate) fn vending_mode_28(&mut self) {
        let npc_id = self.client_state.follow(client_state().dialog_window()).npc_id();
        if self.interface.is_window_with_class_open(WindowClass::NpcChoice) {
            let _ = self.networking_system.choose_dialog_option(npc_id, -1);
            self.client_state.follow_mut(client_state().dialog_window()).clear_choices();
            self.interface.close_window_with_class(WindowClass::NpcChoice);
        }
        if self.interface.is_window_with_class_open(WindowClass::Dialog) {
            let _ = self.networking_system.close_dialog(npc_id);
            self.client_state.follow_mut(client_state().dialog_window()).end();
            self.interface.close_window_with_class(WindowClass::Dialog);
        }
        for class in [
            WindowClass::BuyOrSell,
            WindowClass::Buy,
            WindowClass::BuyCart,
            WindowClass::Sell,
            WindowClass::SellCart,
            WindowClass::VendShop,
            WindowClass::VendPurchase,
            WindowClass::ItemInfo,
        ] {
            self.interface.close_window_with_class(class);
        }
        // 0xB3 is the mirror of a buying store list; the setup window's mirror (0x2A / 0xAF) stays.
        if *self.client_state.follow(client_state().vending().shop_buying()) && !self.interface.is_window_with_class_open(WindowClass::VendShopMake) {
            self.interface.close_window_with_class(WindowClass::VendMirror);
        }
        self.npc_windows_sync();
    }

    /// Mode message 0x28, then 0x84FC60: the shop list and the purchase list are cleared.
    pub(crate) fn vending_close_shop(&mut self) {
        self.vending_mode_28();
        let vending = self.client_state.follow_mut(client_state().vending());
        vending.shop_rows.clear();
        vending.purchase.clear();
        vending.shop_selected = None;
        vending.purchase_selected = None;
    }

    /// 0x0B3D (0x803E10: lists 0x84FD40 / 0x84FD20 cleared, MakeWindow 0x2B / 0x2C) or 0x0818 (0xB1 / 0xB2 / 0xB3).
    /// `expire`: a timed store's ([+0xF0], [+0xF4]) (0x622D10).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn vending_open_shop(
        &mut self,
        buying: bool,
        account_id: u32,
        id: u32,
        limit: u32,
        owner: String,
        rows: Vec<VendRow>,
        expire: Option<(std::time::Instant, u32)>,
    ) {
        self.interface.close_window_with_class(WindowClass::VendShop);
        self.interface.close_window_with_class(WindowClass::VendPurchase);
        self.client_state.follow_mut(client_state().vending()).shop_selected = None;
        self.client_state.follow_mut(client_state().vending()).purchase_selected = None;
        let vending = self.client_state.follow_mut(client_state().vending());
        vending.shop_buying = buying;
        vending.shop_account = account_id;
        vending.shop_id = id;
        vending.shop_limit = limit;
        vending.shop_owner = owner.clone();
        vending.shop_rows = rows;
        vending.purchase.clear();
        vending.shop_expire = expire;
        let kind = self.msg_text(if buying { 1737 } else { 227 });
        let limit_text = fill(&self.msg_text(1735), &[&crate::features::items::windows::thousands(u64::from(limit))]);
        let countdown = self.msg_text(2927);
        self.interface.open_window(windows::ShopWindow {
            buying,
            title: format!("{owner} - {kind}"),
            limit: limit_text,
            timed: expire.is_some(),
            countdown,
        });
        let title = self.msg_text(if buying { 168 } else { 228 });
        self.interface.open_window(windows::PurchaseWindow { buying, title });
        if buying {
            self.interface.close_window_with_class(WindowClass::VendMirror);
            let title = self.msg_text(1738);
            self.interface.open_window(windows::MirrorWindow { mode: 2, title });
        }
    }

    /// MakeWindow 0x2D / 0xB0: "%s : %s" (MSI 226 / 1734, the shop name), the notify box MSI 2642 / 2698. A timed
    /// stall (0x620310, `my_timed`) gets button 0x1F2 (MSI 2925), the countdown and no notify box.
    pub(crate) fn vending_open_my_shop(&mut self) {
        let vending = self.client_state.follow(client_state().vending());
        let buying = vending.my_buying;
        let timed = vending.my_timed;
        let name = if timed { vending.my_name.clone() } else { vending.make_name.clone() };
        let limit = vending.my_limit;
        self.client_state.follow_mut(client_state().vending()).my_name = name.clone();
        let title = format!("{} : {name}", self.msg_text(if buying { 1734 } else { 226 }));
        let check = self.msg_text(if buying { 2698 } else { 2642 });
        let limit = fill(&self.msg_text(1735), &[&crate::features::items::windows::thousands(u64::from(limit))]);
        let button = self.msg_text(2925);
        let countdown = self.msg_text(2927);
        self.interface.close_window_with_class(WindowClass::VendMyShop);
        self.interface.close_window_with_class(WindowClass::VendLog);
        // The exe never makes a sign of its own: signs come only from actor message 0x37 (0x0131 / 0x0814 handlers).
        self.interface.open_window(windows::MyShopWindow {
            buying,
            title,
            check,
            limit,
            timed,
            button,
            countdown,
        });
    }

    /// Amount box for `quantity` with the whole stack preset.
    fn vending_quantity(&mut self, quantity: VendQuantity, name: String, amount: u32) {
        let vending = self.client_state.follow_mut(client_state().vending());
        vending.quantity = Some(quantity);
        vending.quantity_text = amount.to_string();
        AmountBox {
            name,
            text: client_state().vending().quantity_text(),
            confirm: InputEvent::Vending(VendingInput::QuantityConfirm),
            class: WindowClass::VendQuantity,
        }
        .open(&mut self.interface);
    }

    /// The setup OK (0x61DC40 case 0xB0, 0x61E6CF), in the exe's order of checks: a chat room ([0xEE8A28] /
    /// [0xEE8A20]) -> 0x61F0EA; the vending setup first runs 0x5FF830(-1) (`checked` once it passed).
    fn vending_make_ok(&mut self, zero_ok: bool, billion_ok: bool, checked: bool) {
        // 0x61F0EA: box MSI 587; a reopened setup sends mode message 0x12B (0x0A94, buying) / 0x129 (0x0A8C), else
        // window 0x29 is deleted (0x61F16B: 0x29 even for the buying store, whose window then stays).
        if self.vending_chat_room_open() {
            self.vending_box(587, &[]);
            let vending = self.client_state.follow(client_state().vending());
            let (buying, reopen) = (vending.make_buying, vending.make_reopen);
            vending_event!(self, "vending_make_chat_room", ({ "buying": buying, "reopen": reopen }));
            match (reopen, buying) {
                (true, true) => drop(self.networking_system.buying_store_reopen_cancel()),
                (true, false) => drop(self.networking_system.vending_reopen_cancel()),
                (false, true) => {}
                (false, false) => self.vending_close_make(),
            }
            return;
        }
        if !self.client_state.follow(client_state().vending()).make_buying && !checked && !self.vending_check_price(None, true) {
            return;
        }
        let vending = self.client_state.follow(client_state().vending());
        let buying = vending.make_buying;
        let rows = vending.make_rows.clone();
        let prices = vending.make_prices.clone();
        let amounts = vending.make_amounts.clone();
        let price_check = vending.price_check;
        let name = vending.make_name.trim().to_owned();
        let limit_text = vending.make_limit.clone();
        if buying && rows.is_empty() {
            return self.vending_box(1724, &[]);
        }
        let mut items = Vec::new();
        for (slot, row) in rows.iter().enumerate() {
            let item_name = row.item.metadata.name.clone();
            let Some(price) = price_value(prices.get(slot).map_or("", String::as_str)) else {
                return self.vending_box(602, &[]);
            };
            if buying {
                if price == 0 {
                    return self.vending_box(1725, &[&item_name]);
                }
                if price > 99_990_000 {
                    return self.vending_box(1726, &[&item_name]);
                }
                let Some(amount) = price_value(amounts.get(slot).map_or("", String::as_str)).filter(|amount| *amount > 0) else {
                    return self.vending_box(1727, &[&item_name]);
                };
                let held: u64 = self
                    .client_state
                    .follow(client_state().inventory().items())
                    .iter()
                    .filter(|item| item.item_id == row.item.item_id)
                    .map(|item| u64::from(amount_of(item)))
                    .sum();
                if amount + held > 9999 {
                    return self.vending_box(1728, &[&item_name]);
                }
                items.push((row.item.item_id, amount as u16, price as u32));
            } else {
                if !row.item.is_identified() {
                    return self.vending_box(603, &[]);
                }
                if price == 0 && !zero_ok {
                    return self.vending_ask(VendQuestion::ZeroPrice, 604);
                }
                if price > BILLION && !price_check && !billion_ok {
                    return self.vending_ask(VendQuestion::Billion, 2467);
                }
                let price = if billion_ok { price.min(BILLION) } else { price };
                items.push((ItemId(0), row.amount.min(u32::from(u16::MAX)) as u16, price as u32));
            }
        }
        let limit = match buying {
            true => {
                let Some(limit) = price_value(&limit_text) else {
                    return self.vending_box(602, &[]);
                };
                if limit > self.vending_zeny() {
                    let text = self.msg_text(3683);
                    self.talk_line(text, colorref(0x6464FF), ChatChannel::System, 0x0811);
                    return;
                }
                if limit > 0x7FFF_FFFF {
                    return self.vending_box(1870, &[]);
                }
                limit as u32
            }
            false => 0,
        };
        if name.is_empty() {
            return self.vending_box(225, &[]);
        }
        let reopen = *self.client_state.follow(client_state().vending().make_reopen());
        vending_event!(self, "vending_make_ok", ({ "buying": buying, "name": name, "count": items.len(), "reopen": reopen }));
        // 0x61F0BB: the title of the save.
        self.client_state.follow_mut(client_state().vending()).saved_title = name.clone();
        if buying {
            // 0x86C6B0: the amounts and prices go into the rows before message 0x10F (the cancel sends them as stored).
            for (row, (_, amount, price)) in self.client_state.follow_mut(client_state().vending().make_rows()).iter_mut().zip(&items) {
                row.amount = u32::from(*amount);
                row.price = *price;
            }
        } else {
            for (row, (_, _, price)) in self.client_state.follow_mut(client_state().vending().make_rows()).iter_mut().zip(&items) {
                row.price = *price;
            }
        }
        // 0x61F004 / 0x61F042: a reopened setup ([+0x168]) goes into the location mode 0x620050(1) instead.
        if reopen {
            self.vending_location_mode(true);
            return;
        }
        let _ = match buying {
            true => self.networking_system.buying_store_open(limit, true, name, &items),
            false => {
                let stall: Vec<(u16, u16, u32)> = rows.iter().zip(&items).map(|(row, (_, amount, price))| (row.item.index.0, *amount, *price)).collect();
                self.networking_system.vending_open(name, true, &stall)
            }
        };
    }

    /// The setup OK once 0x5FF830(-1) passed (an edit question answered yes).
    pub(crate) fn vending_make_ok_checked(&mut self) {
        self.vending_make_ok(false, false, true);
    }

    fn vending_ask(&mut self, question: VendQuestion, id: u32) {
        let text = self.msg_text(id);
        self.vending_question(question, text);
    }

    /// Routes a drop between the vending windows.
    pub(crate) fn vending_move_item(&mut self, source: ItemSource, destination: ItemSource, index: u16) {
        let buying = *self.client_state.follow(client_state().vending().shop_buying());
        let input = match (source, destination) {
            (ItemSource::VendMirror, ItemSource::VendMake) => VendingInput::MakeDrop { index },
            (ItemSource::VendShop { row }, ItemSource::VendPurchase { .. }) if !buying => VendingInput::ShopToPurchase { row },
            (ItemSource::VendMirror, ItemSource::VendPurchase { .. }) if buying => VendingInput::SellDrop { index },
            (ItemSource::VendPurchase { row }, _) => VendingInput::PurchaseRemove { row },
            _ => return,
        };
        self.handle_vending_input(input);
    }

    /// Handles one `InputEvent::Vending`.
    pub(crate) fn handle_vending_input(&mut self, event: VendingInput) {
        match event {
            // 0x52F560: with /shopping on ([0x1138C94]) one click asks, off a double click; not the own sign, the shop
            // window not open, one request per second ([edi + 0x284]).
            VendingInput::SignClick { account_id, buying, double } => {
                let shopping = self.client_state.follow(client_state().game_settings()).command("/shopping");
                vending_event!(self, "vending_sign_click", ({ "account_id": account_id, "buying": buying, "double": double, "shopping": shopping }));
                if !shopping && !double {
                    return;
                }
                if account_id == self.vending_own_account() || self.interface.is_window_with_class_open(WindowClass::VendShop) {
                    return;
                }
                let vending = self.client_state.follow_mut(client_state().vending());
                if vending.last_request.is_some_and(|time| time.elapsed().as_millis() < 1000) {
                    return;
                }
                vending.last_request = Some(std::time::Instant::now());
                vending_event!(self, "vending_sign_request", ({ "account_id": account_id, "buying": buying }));
                let _ = match buying {
                    true => self.networking_system.buying_store_list(AccountId(account_id)),
                    false => self.networking_system.vending_list(AccountId(account_id)),
                };
            }
            // 0x5306C0: with /shopping on, mode message 0xF5 (0x78AF14: +0x24C = 0, windows 0x2B, 0x2C, 0xC, 0xB1,
            // 0xB2, 0xB3 deleted) and 0x84FC60 (the shop and purchase lists cleared).
            VendingInput::SignRightClick => {
                let shopping = self.client_state.follow(client_state().game_settings()).command("/shopping");
                vending_event!(self, "vending_sign_right_click", ({ "shopping": shopping }));
                if !shopping {
                    return;
                }
                for class in [WindowClass::VendShop, WindowClass::VendPurchase, WindowClass::ItemInfo] {
                    self.interface.close_window_with_class(class);
                }
                if *self.client_state.follow(client_state().vending().shop_buying()) && !self.interface.is_window_with_class_open(WindowClass::VendShopMake) {
                    self.interface.close_window_with_class(WindowClass::VendMirror);
                }
                let vending = self.client_state.follow_mut(client_state().vending());
                vending.shop_rows.clear();
                vending.purchase.clear();
                vending.shop_selected = None;
                vending.purchase_selected = None;
                vending.shop_expire = None;
            }
            // 0x61BE66: button 0x1F2 of a timed own shop asks MSI 2926 (yes / no "Message" 280 x 120).
            VendingInput::TimedClose => {
                let text = self.msg_text(2926);
                self.vending_question(VendQuestion::CloseTimed, text);
            }
            VendingInput::Import => {
                if !*self.client_state.follow(client_state().vending().import_busy()) {
                    self.vending_import();
                }
            }
            VendingInput::LocationPick { x, y } => self.vending_location_pick(x, y),
            // 0x60E120 / 0x60DBF0 LBtnDown: the row under the mouse becomes [+0xDC] / [+0xE0].
            VendingInput::Select { purchase, row } => {
                let vending = self.client_state.follow_mut(client_state().vending());
                match purchase {
                    true => vending.purchase_selected = Some(row),
                    false => vending.shop_selected = Some(row),
                }
            }
            // 0x61DC40 drop: vending from the cart list (src 0xB), the buying store from the inventory list (src 0x14).
            VendingInput::MakeDrop { index } => {
                let vending = self.client_state.follow(client_state().vending());
                if vending.make_buying {
                    let Some(item) = self.client_state.follow(client_state().inventory().items()).iter().find(|item| item.index.0 == index).cloned() else {
                        return;
                    };
                    let vending = self.client_state.follow_mut(client_state().vending());
                    if vending.make_rows.iter().any(|row| row.item.item_id == item.item_id) {
                        return self.vending_box(1729, &[]);
                    }
                    if vending.make_rows.len() < vending.make_slots {
                        vending.make_rows.push(VendRow { item, amount: 0, price: 0 });
                        // 0x61E024: an empty price edit of the row gets "0" and the focus.
                        let slot = vending.make_rows.len() - 1;
                        if vending.make_prices[slot].is_empty() {
                            vending.make_prices[slot] = "0".to_owned();
                            self.vending_focus_price(slot);
                        }
                    }
                    return;
                }
                let Some(item) = self.vending_make_source(index) else {
                    return;
                };
                let amount = amount_of(&item);
                match amount > 1 {
                    true => self.vending_quantity(VendQuantity::Make { index }, item.metadata.name.clone(), amount),
                    false => self.handle_vending_input(VendingInput::MakeAdd { index, amount: 1 }),
                }
            }
            VendingInput::MakeAdd { index, amount } => {
                let Some(item) = self.vending_make_source(index) else {
                    return;
                };
                let amount = amount.min(amount_of(&item));
                let vending = self.client_state.follow_mut(client_state().vending());
                if let Some(row) = vending.make_rows.iter_mut().find(|row| row.item.index.0 == index) {
                    if row.amount + amount > ROW_MAXIMUM {
                        let text = fill(&self.msg_text(1705), &[&ROW_MAXIMUM.to_string()]);
                        self.talk_line(text, RED, ChatChannel::System, 0x01B2);
                        return;
                    }
                    row.amount = (row.amount + amount).min(amount_of(&item));
                } else if vending.make_rows.len() < vending.make_slots {
                    vending.make_rows.push(VendRow { item, amount, price: 0 });
                } else {
                    return;
                }
                // 0x61E046: the row's price edit is enabled (E8E8E8) with its text and gets the focus.
                if let Some(slot) = vending.make_rows.iter().position(|row| row.item.index.0 == index) {
                    if vending.make_prices[slot].is_empty() {
                        vending.make_prices[slot] = "0".to_owned();
                    }
                    self.vending_focus_price(slot);
                }
            }
            VendingInput::MakeOk { zero_ok, billion_ok } => self.vending_make_ok(zero_ok, billion_ok, false),
            // 0x61DC40 case 0xB1 (0x61E624..0x61E6B5): a reopened stall (0x0A7E, [+0x168]) in location mode ([+0x169])
            // sends message 0x12B (0x0A94), a reopened one message 0x129 (0x0A8C); else message 0x52 (0x01B2 closed) and
            // 0x29 is deleted. The buying store sends message 0x10F (0x7930B7: 0x0811 with limit 0, result 0, no name and
            // the rows as they are) and 0xAE is deleted.
            // (traced again at 0x61E610: the location mode only leaves itself, 0x620050(0); a reopened setup sends 0x0A94
            // / 0x0A8C and stays open; the window is deleted only on the 0x52 / 0x10F path.)
            VendingInput::MakeCancel => {
                let vending = self.client_state.follow(client_state().vending());
                let (buying, reopen, location) = (vending.make_buying, vending.make_reopen, vending.make_location);
                vending_event!(self, "vending_make_cancel", ({ "buying": buying, "reopen": reopen, "location": location }));
                if reopen && location {
                    self.vending_location_mode(false);
                    return;
                }
                if reopen {
                    let _ = match buying {
                        true => self.networking_system.buying_store_reopen_cancel(),
                        false => self.networking_system.vending_reopen_cancel(),
                    };
                    return;
                }
                match buying {
                    true => {
                        let items: Vec<(ItemId, u16, u32)> = vending.make_rows.iter().map(|row| (row.item.item_id, row.amount as u16, row.price)).collect();
                        let _ = self.networking_system.buying_store_open(0, false, String::new(), &items);
                    }
                    false => {
                        let _ = self.networking_system.vending_open(String::new(), false, &[]);
                    }
                }
                self.vending_close_make();
            }
            VendingInput::Question { accept } => {
                self.interface.close_window_with_class(WindowClass::VendQuestion);
                let Some(question) = self.client_state.follow_mut(client_state().vending()).question.take() else {
                    return;
                };
                vending_event!(self, "vending_question", ({ "question": format!("{question:?}"), "accept": accept }));
                match question {
                    VendQuestion::ZeroPrice if accept => self.vending_make_ok(true, false, true),
                    VendQuestion::Billion if accept => self.vending_make_ok(true, true, true),
                    VendQuestion::ZeroPrice | VendQuestion::Billion => {}
                    VendQuestion::Location => self.vending_location_answer(accept),
                    // 0x61BE87: yes -> mode message 0x12D (0x0A80 with [+0xEC]), 0x28, window 0xB0 / 0x2D deleted; no
                    // history and no save.
                    VendQuestion::CloseTimed => {
                        if accept {
                            let vending = self.client_state.follow_mut(client_state().vending());
                            let store_id = vending.my_store_id;
                            vending.my_open = false;
                            vending.my_rows.clear();
                            vending_event!(self, "timed_store_close", ({ "store_id": store_id }));
                            let _ = self.networking_system.timed_store_close(store_id);
                            self.vending_mode_28();
                            self.interface.close_window_with_class(WindowClass::VendMyShop);
                        }
                    }
                    question => self.vending_edit_answer(question, accept),
                }
            }
            VendingInput::ShopToPurchase { row } => {
                let Some(shop_row) = self.client_state.follow(client_state().vending().shop_rows()).get(row).cloned() else {
                    return;
                };
                match shop_row.amount > 1 {
                    true => self.vending_quantity(VendQuantity::Purchase { row }, shop_row.item.metadata.name.clone(), shop_row.amount),
                    false => self.handle_vending_input(VendingInput::PurchaseAdd { row, amount: 1 }),
                }
            }
            // 0x61C3C0 case 0x26, mode 0: over the stock MSI 1706, over 30000 MSI 1704, more than the zeny MSI 55.
            VendingInput::PurchaseAdd { row, amount } => {
                let zeny = self.vending_zeny();
                let vending = self.client_state.follow(client_state().vending());
                let Some(shop_row) = vending.shop_rows.get(row).cloned() else { return };
                let held = vending.purchase.iter().find(|line| line.item.index == shop_row.item.index).map_or(0, |line| line.amount);
                if held + amount > shop_row.amount {
                    return self.vending_box(1706, &[&shop_row.amount.to_string()]);
                }
                if held + amount > ROW_MAXIMUM {
                    return self.vending_box(1704, &[&ROW_MAXIMUM.to_string()]);
                }
                if vending.purchase_total() + u64::from(shop_row.price) * u64::from(amount) > zeny {
                    return self.vending_red(55, 0x0801);
                }
                let purchase = self.client_state.follow_mut(client_state().vending().purchase());
                match purchase.iter_mut().find(|line| line.item.index == shop_row.item.index) {
                    Some(line) => line.amount += amount,
                    None => purchase.push(VendRow { amount, ..shop_row }),
                }
            }
            VendingInput::SellDrop { index } => {
                let Some(item) = self.client_state.follow(client_state().inventory().items()).iter().find(|item| item.index.0 == index).cloned() else {
                    return;
                };
                let amount = amount_of(&item);
                match amount > 1 {
                    true => self.vending_quantity(VendQuantity::Sell { index }, item.metadata.name.clone(), amount),
                    false => self.handle_vending_input(VendingInput::SellAdd { index, amount: 1 }),
                }
            }
            // 0x61C3C0 case 0x26, mode 1: over the wanted amount MSI 1739, over 30000 MSI 1705, over the zeny cap MSI 694.
            VendingInput::SellAdd { index, amount } => {
                let zeny = self.vending_zeny();
                let Some(item) = self.client_state.follow(client_state().inventory().items()).iter().find(|item| item.index.0 == index).cloned() else {
                    return;
                };
                let vending = self.client_state.follow(client_state().vending());
                let Some(wanted) = vending.shop_rows.iter().find(|row| row.item.item_id == item.item_id).cloned() else {
                    return;
                };
                let held = vending.purchase.iter().find(|line| line.item.index.0 == index).map_or(0, |line| line.amount);
                let amount = amount.min(amount_of(&item));
                if held + amount > wanted.amount {
                    return self.vending_box(1739, &[&wanted.amount.to_string()]);
                }
                if held + amount > ROW_MAXIMUM {
                    return self.vending_box(1705, &[&ROW_MAXIMUM.to_string()]);
                }
                if zeny + u64::from(wanted.price) * u64::from(amount) + vending.purchase_total() > 0x7FFF_FFFF {
                    return self.vending_red(694, 0x0819);
                }
                let purchase = self.client_state.follow_mut(client_state().vending().purchase());
                match purchase.iter_mut().find(|line| line.item.index.0 == index) {
                    Some(line) => line.amount += amount,
                    None => purchase.push(VendRow {
                        item,
                        amount,
                        price: wanted.price,
                    }),
                }
            }
            VendingInput::PurchaseRemove { row } => {
                let purchase = self.client_state.follow_mut(client_state().vending().purchase());
                if row < purchase.len() {
                    purchase.remove(row);
                }
            }
            // 0x61C3C0 case 0xB0: vending MakeWindow 0xE6 and the shop windows close; the buying store sends 0x0819
            // unless the total is over the limit (MSI 1740).
            VendingInput::PurchaseOk => {
                let vending = self.client_state.follow(client_state().vending());
                if vending.purchase.is_empty() {
                    return;
                }
                let (account_id, id, rows, total, limit) = (
                    vending.shop_account,
                    vending.shop_id,
                    vending.purchase.clone(),
                    vending.purchase_total(),
                    vending.shop_limit,
                );
                if vending.shop_buying {
                    if total > u64::from(limit) {
                        return self.vending_box(1740, &[]);
                    }
                    let items: Vec<(u16, ItemId, u16)> = rows.iter().map(|row| (row.item.index.0, row.item.item_id, row.amount as u16)).collect();
                    vending_event!(self, "buying_sell", ({ "store_id": id, "count": items.len() }));
                    let _ = self.networking_system.buying_store_sell(AccountId(account_id), id, &items);
                    return;
                }
                // Message 0x28 deletes 0x2B / 0x2C; 0x84FC60 is not called here, the rows stay for the 0x0135 lines.
                self.vending_mode_28();
                self.client_state.follow_mut(client_state().vending()).confirm = Some((account_id, id, rows));
                let texts = [self.msg_text(2326), self.msg_text(2327), self.msg_text(2328), self.msg_text(2329)];
                self.interface.close_window_with_class(WindowClass::VendConfirm);
                self.interface.open_window(windows::ConfirmWindow { texts, total });
            }
            VendingInput::PurchaseCancel => self.vending_close_shop(),
            // 0x61C350: buy -> mode message 0x53 (0x0801), delete 0xE6, 0x84FC60.
            VendingInput::ConfirmBuy => {
                self.interface.close_window_with_class(WindowClass::VendConfirm);
                let Some((account_id, vender_id, rows)) = self.client_state.follow_mut(client_state().vending()).confirm.take() else {
                    return;
                };
                let items: Vec<(u16, u16)> = rows.iter().map(|row| (row.item.index.0, row.amount as u16)).collect();
                vending_event!(self, "vending_buy", ({ "account_id": account_id, "vender_id": vender_id, "count": items.len() }));
                let _ = self.networking_system.vending_buy(AccountId(account_id), vender_id, &items);
            }
            VendingInput::ConfirmCancel => {
                self.interface.close_window_with_class(WindowClass::VendConfirm);
                self.client_state.follow_mut(client_state().vending()).confirm = None;
            }
            // 0x61BBE0 case 0xC1 (0x61BF60..0x61C038): buying message 0x10E (0x0815), 0x28, delete 0xB0, MakeWindow 0x102;
            // a timed stall ([+0xE8], 0x61BFA2) only deletes 0x2D and sends 0x28; else message 0x51 (0x012E), 0x28,
            // delete 0x2D, MakeWindow 0x101. The history moves to the own shop's place (0x61BFF4: Move([+0x1C], [+0x20])).
            // Unless timed, 0x8EE7E0([+0xE0]) saves the stall; 0x84FD00 clears the own list.
            VendingInput::MyShopClose => {
                let vending = self.client_state.follow_mut(client_state().vending());
                if !vending.my_open {
                    return;
                }
                let (buying, timed) = (vending.my_buying, vending.my_timed);
                vending.my_open = false;
                vending.log_buying = buying;
                let _ = match (buying, timed) {
                    (true, _) => self.networking_system.buying_store_close(),
                    (false, false) => self.networking_system.vending_close(),
                    (false, true) => Ok(()),
                };
                self.vending_mode_28();
                let place = self
                    .interface
                    .windows_info()
                    .into_iter()
                    .find(|(class, ..)| *class == Some(WindowClass::VendMyShop))
                    .map(|(_, _, area)| ScreenPosition { left: area.left, top: area.top });
                self.interface.close_window_with_class(WindowClass::VendMyShop);
                if buying || !timed {
                    let title = self.msg_text(if buying { 2560 } else { 2559 });
                    self.interface.close_window_with_class(WindowClass::VendLog);
                    match place {
                        Some(place) => self.interface.open_window_at(windows::LogWindow { title }, place),
                        None => self.interface.open_window(windows::LogWindow { title }),
                    }
                    self.vending_save_stall(buying);
                }
                self.client_state.follow_mut(client_state().vending()).my_rows.clear();
            }
            VendingInput::LogClose => {
                self.interface.close_window_with_class(WindowClass::VendLog);
                self.client_state.follow_mut(client_state().vending()).log.clear();
            }
            VendingInput::QuantityConfirm => {
                self.interface.close_window_with_class(WindowClass::VendQuantity);
                let vending = self.client_state.follow_mut(client_state().vending());
                let Some(quantity) = vending.quantity.take() else { return };
                let Ok(amount) = vending.quantity_text.trim().parse::<u32>() else { return };
                if amount == 0 {
                    return;
                }
                self.handle_vending_input(match quantity {
                    VendQuantity::Make { index } => VendingInput::MakeAdd { index, amount },
                    VendQuantity::Purchase { row } => VendingInput::PurchaseAdd { row, amount },
                    VendQuantity::Sell { index } => VendingInput::SellAdd { index, amount },
                });
            }
            // 0x615B30 / 0x615890 / 0x6156F0: Alt moves the row to the counterpart window, else MakeWindow 0xC.
            VendingInput::RightClick { source, index } => {
                let buying = *self.client_state.follow(client_state().vending().shop_buying());
                let make_open = self.interface.is_window_with_class_open(WindowClass::VendShopMake);
                let item = match source {
                    ItemSource::VendMirror if make_open && !*self.client_state.follow(client_state().vending().make_buying()) => self.vending_make_source(index),
                    ItemSource::VendMirror => self.client_state.follow(client_state().inventory().items()).iter().find(|item| item.index.0 == index).cloned(),
                    ItemSource::VendShop { row } => self.client_state.follow(client_state().vending().shop_rows()).get(row).map(|row| row.item.clone()),
                    ItemSource::VendPurchase { row } => self.client_state.follow(client_state().vending().purchase()).get(row).map(|row| row.item.clone()),
                    ItemSource::VendMyShop => self.client_state.follow(client_state().vending().my_rows()).iter().find(|row| row.item.index.0 == index).map(|row| row.item.clone()),
                    _ => None,
                };
                let Some(item) = item else { return };
                if !self.input_system.alt_down() || source == ItemSource::VendMyShop {
                    self.items_open_info_window(item.item_id, item.is_identified());
                    return;
                }
                match source {
                    ItemSource::VendMirror if make_open => self.handle_vending_input(VendingInput::MakeDrop { index }),
                    ItemSource::VendMirror if buying => self.handle_vending_input(VendingInput::SellDrop { index }),
                    ItemSource::VendShop { row } if !buying => self.handle_vending_input(VendingInput::ShopToPurchase { row }),
                    ItemSource::VendPurchase { row } => self.handle_vending_input(VendingInput::PurchaseRemove { row }),
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices() {
        assert_eq!(price_value(""), Some(0));
        assert_eq!(price_value("1,000"), Some(1000));
        assert_eq!(price_value("12a"), None);
        // _atoi64: no 0x7FFFFFFF clamp; the checks compare the 64 bit value.
        assert_eq!(price_value("99999999999"), Some(99_999_999_999));
        assert_eq!(price_value(" 12 3"), Some(12));
        assert_eq!(price_value("99999999999999999999999"), Some(i64::MAX as u64));
        assert!(is_vending_move(ItemSource::VendMirror, ItemSource::VendMake));
        assert!(!is_vending_move(ItemSource::Cart, ItemSource::VendMake));
        assert_eq!(tax_percent(10_000_000), 0);
        assert_eq!(tax_percent(10_000_001), 5);
        assert_eq!(taxed(10_000_001, false), 9_500_001);
        assert_eq!(buying_limit(&[(100, 3), (20_000_000, 2)]), 300 + 42_000_000);
        let msg = |id: u32| match id {
            2473 => "%s for ".to_owned(),
            2474 => "100000000".to_owned(),
            2475 => "%d00m ".to_owned(),
            2476 => "10000000".to_owned(),
            2477 => "%d0m ".to_owned(),
            other => format!("[{other}]"),
        };
        assert_eq!(large_price_text("Apple", 230_000_000, msg), "Apple for 200m 30m [2478]");
        let items = parse_buying_items("//--comment\n512#\n909# // x\n\n7049#\n");
        assert!(items.contains(&512) && items.contains(&909) && items.contains(&7049) && items.len() == 3);
    }
}
