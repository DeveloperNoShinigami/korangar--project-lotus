//! Network events of vending and the buying store (kro_c1.exe dispatcher 0x7A0570).

use korangar_networking::{MessageColor, ShopRow, VendingEvent};
use ragnarok_packets::{ClientTick, InventoryIndex};

use super::state::{LogEntry, Sign, VendRow, VendingStatePathExt};
use crate::Client;
use crate::features::cart::CartStatePathExt;
use crate::features::chat::ChatChannel;
use crate::features::party::fill;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// Reports an MCP event (dev build only).
macro_rules! vending_event {
    ($client:expr, $name:expr, ($($json:tt)+)) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, serde_json::json!($($json)+));
        }
    };
}
pub(crate) use vending_event;

/// COLORREF to colour.
pub(crate) const fn colorref(value: u32) -> MessageColor {
    MessageColor::Rgb {
        red: value as u8,
        green: (value >> 8) as u8,
        blue: (value >> 16) as u8,
    }
}

pub(crate) const RED: MessageColor = colorref(0x0000FF);
/// 0xFFFF64: the sold lines (MSI 231, 1746).
pub(crate) const SOLD: MessageColor = colorref(0xFFFF64);
/// 0x6464FF: the purchase result lines of 0x0135.
pub(crate) const BUY_RESULT: MessageColor = colorref(0x6464FF);
/// 0x00FF00: MSI 311 (sold out).
pub(crate) const GREEN: MessageColor = colorref(0x00FF00);

/// The chat line of 0x0135 (0x7E0E80), `None` for 3 and for the codes without a line. `name` is the item name.
pub(crate) fn buy_result_line(result: u8, name: &str, amount: u16, msg: impl Fn(u32) -> String) -> Option<(String, MessageColor)> {
    let failed = |reason: u32| fill(&msg(229), &[name, &msg(reason)]);
    Some(match result {
        6 => (msg(1695), BUY_RESULT),
        7 => (msg(1797), RED),
        15 => (msg(3701), RED),
        1 => (failed(55), BUY_RESULT),
        2 => (failed(56), BUY_RESULT),
        4 => (fill(&msg(240), &[name, &amount.to_string()]), BUY_RESULT),
        5 => (msg(281), BUY_RESULT),
        8 => (failed(1878), BUY_RESULT),
        _ => return None,
    })
}

impl Client {
    pub(crate) fn vending_rows(&self, rows: Vec<ShopRow>) -> Vec<VendRow> {
        rows.into_iter()
            .map(|row| VendRow {
                item: self.async_loader.request_inventory_item_metadata_load(row.item),
                amount: row.amount,
                price: row.price,
            })
            .collect()
    }

    pub(crate) fn vending_red(&mut self, id: u32, packet: u16) {
        let text = self.msg_text(id);
        self.talk_line(text, RED, ChatChannel::System, packet);
    }

    /// The name of the player `account_id` as the entity carries it.
    pub(crate) fn vending_owner(&self, account_id: u32) -> String {
        self.client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id().0 == account_id)
            .and_then(|entity| entity.get_details().clone())
            .map(|name| name.split('#').next().unwrap_or_default().to_owned())
            .unwrap_or_default()
    }

    /// [0xEE8AAC]: the vending setup 0x29 is open.
    pub(crate) fn vending_setup_open(&self) -> bool {
        self.interface.is_window_with_class_open(WindowClass::VendShopMake) && !*self.client_state.follow(client_state().vending().make_buying())
    }

    /// A timed stall or buying store list (0x0A8D / 0x0B62 / 0x0A91).
    #[allow(clippy::too_many_arguments)]
    fn vending_timed(&mut self, buying: bool, account_id: u32, store_id: u32, own: bool, milliseconds: u32, limit: u32, rows: Vec<VendRow>) {
        let now = std::time::Instant::now();
        if own {
            let vending = self.client_state.follow_mut(client_state().vending());
            vending.my_rows = rows;
            vending.my_buying = buying;
            vending.my_limit = limit;
            vending.my_timed = true;
            // [+0xEC] takes the +4 field (SendMsg 0x1C), 0x0A80 sends it back.
            vending.my_store_id = account_id;
            vending.my_expire = Some((now, milliseconds));
            vending.my_open = true;
            self.vending_open_my_shop();
            return;
        }
        let owner = self.vending_owner(account_id);
        self.vending_open_shop(buying, account_id, store_id, limit, owner, rows, Some((now, milliseconds)));
    }

    /// Plays effect\ef_steal.wav when the notify box ([0x1139494]) is checked.
    fn vending_notify(&mut self) {
        if *self.client_state.follow(client_state().vending().notify()) {
            let sound = self.audio_engine.load("effect\\ef_steal.wav");
            self.audio_engine.play_sound_effect(sound);
        }
    }

    /// Handles one `NetworkEvent::Vending`.
    pub(crate) fn handle_vending_event(&mut self, event: VendingEvent, _client_tick: ClientTick) {
        match event {
            // 0x7A69EC: slots clamp(count, 3, 13); a chat room open -> box MSI 587 and 0x012E; else MakeWindow 0x29.
            // (0x7A69F1: an item drag in progress (mode +0x300) sends message 0x51 (0x012E) and nothing opens.)
            VendingEvent::OpenStore { count } => {
                let chat_room = self.vending_chat_room_open();
                vending_event!(self, "vending_open_store", ({ "count": count, "chat_room": chat_room }));
                if self.vending_dragging() {
                    let _ = self.networking_system.vending_close();
                    return;
                }
                if chat_room {
                    let text = self.msg_text(587);
                    self.guild_message(text, "Message", (280.0, 120.0));
                    let _ = self.networking_system.vending_close();
                    return;
                }
                let slots = usize::from(count).clamp(3, super::state::VENDING_SLOTS);
                self.vending_open_make(false, slots, true);
            }
            // 0x7CD450: a drag in progress -> message 0x51 (0x012E); slots clamp(count, 2, 5) -> [0x1134B48]; a chat room
            // ([0xEE8A28] / [0xEE8A20]) or an open vending setup 0x29 ([0xEE8AAC], 0x7CD4C9) -> box MSI 587 and message
            // 0x10E (0x0815); else MakeWindow 0xAE + Import (0x7CD4E7).
            VendingEvent::BuyingOpen { count } => {
                let chat_room = self.vending_chat_room_open();
                vending_event!(self, "buying_open", ({ "count": count, "chat_room": chat_room }));
                if self.vending_dragging() {
                    let _ = self.networking_system.vending_close();
                    return;
                }
                if chat_room || self.vending_setup_open() {
                    let text = self.msg_text(587);
                    self.guild_message(text, "Message", (280.0, 120.0));
                    let _ = self.networking_system.buying_store_close();
                    return;
                }
                let slots = usize::from(count).clamp(2, 5);
                self.vending_open_make(true, slots, true);
            }
            // 0x803D30 (0x0A7E, kRO): a drag -> message 0x129 (0x0A8C); slots clamp(3, 13) -> [0x1134B44]; 0x84FCA0; a chat
            // room -> box MSI 587 + message 0x129; else MakeWindow 0x29 (no Import) and 0x620420: [+0x168] = 1, the mirror
            // 0x2A lists the inventory items at the indices (0x89A500).
            VendingEvent::Reopen { slots, indices } => {
                vending_event!(self, "vending_reopen", ({ "slots": slots, "indices": indices }));
                if self.vending_dragging() || self.vending_chat_room_open() {
                    if !self.vending_dragging() {
                        self.vending_message(587);
                    }
                    let _ = self.networking_system.vending_reopen_cancel();
                    return;
                }
                self.vending_open_make(false, usize::from(slots).clamp(3, super::state::VENDING_SLOTS), false);
                let vending = self.client_state.follow_mut(client_state().vending());
                vending.make_reopen = true;
                vending.mirror_indices = Some(indices);
            }
            // 0x803C50 (0x0A93, kRO): a drag -> message 0x12B (0x0A94); slots clamp(2, 5) -> [0x1134B48]; a chat room or
            // the vending setup [0xEE8AAC] -> box MSI 587 + 0x12B; else MakeWindow 0xAE + 0x620420(0, 0).
            VendingEvent::ReopenBuying { slots } => {
                vending_event!(self, "buying_reopen", ({ "slots": slots }));
                let dragging = self.vending_dragging();
                if dragging || self.vending_chat_room_open() || self.vending_setup_open() {
                    if !dragging {
                        self.vending_message(587);
                    }
                    let _ = self.networking_system.buying_store_reopen_cancel();
                    return;
                }
                self.vending_open_make(true, usize::from(slots).clamp(2, 5), false);
                self.client_state.follow_mut(client_state().vending()).make_reopen = true;
            }
            // 0x7F6B50 (0x0A81, kRO): r0 deletes the setup (0x84FCA0); r1-3 leave the location mode (0x620050(0)) when
            // open; r4, 6, 7 delete it (the buying store also 0xAF); r5 nothing; r8 vending nothing, buying as r1-3. Then
            // chat 0x7F6C37: r2 MSI 2983, r3 MSI 1954, r8 MSI 56, red.
            VendingEvent::ReopenResult { buying, result } => {
                vending_event!(self, "reopen_result", ({ "buying": buying, "result": result }));
                let open = self.interface.is_window_with_class_open(WindowClass::VendShopMake)
                    && *self.client_state.follow(client_state().vending().make_buying()) == buying;
                match result {
                    0 | 4 | 6 | 7 => self.vending_close_make(),
                    1..=3 => {
                        if open {
                            self.vending_location_mode(false);
                        }
                    }
                    8 if buying && open => self.vending_location_mode(false),
                    _ => {}
                }
                match result {
                    2 => self.vending_red(2983, 0x0A81),
                    3 => self.vending_red(1954, 0x0A81),
                    8 => self.vending_red(56, 0x0A81),
                    _ => {}
                }
            }
            // 0x806190 (0x0A8A, kRO): the actor whose [+0x110] is `id` is removed (mode message 0xD).
            VendingEvent::StoreActorRemoved { id } => {
                vending_event!(self, "store_actor_removed", ({ "id": id }));
                self.client_state.follow_mut(client_state().vending().signs()).retain(|sign| sign.account_id != id);
                // The actor list of the exe does not hold the player (entity 0 here).
                let entities = self.client_state.follow_mut(client_state().entities());
                let player = entities.first().map(|entity| entity.get_entity_id());
                entities.retain(|entity| entity.get_entity_id().0 != id || Some(entity.get_entity_id()) == player);
            }
            // 0x7FC390 (0x0A8D) / 0x7EAB20 (0x0B62), kRO. Own (flag 1): 0x84FD00 + rows, MakeWindow 0x2D, 0x620310 (button
            // 0x1F2, no notify), SendMsg 0x1C(+4) -> [+0xEC] (0x61C145, sent back by 0x0A80), 0x622CF0(ms), mode +0x24C = 1.
            // Else 0x2B (0x1C(+4), 0x622D10(ms): the countdown) and 0x2C.
            #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
            VendingEvent::TimedList {
                account_id,
                store_id,
                own,
                milliseconds,
                rows,
                packet,
            } => {
                let rows = self.vending_rows(rows);
                vending_event!(self, "timed_list", ({ "packet": packet, "own": own, "store_id": store_id, "ms": milliseconds, "count": rows.len() }));
                self.vending_timed(false, account_id, store_id, own, milliseconds, 0, rows);
            }
            // 0x7FBCC0 (0x0A91, kRO): own -> 0xB0 + 0x620310 + 0x77(limit) + 0x1C(AID) + 0x622CF0; else 0xB1 (0x1C, 0x77,
            // 0x622D10), 0xB2, 0xB3.
            VendingEvent::TimedBuyingList {
                account_id,
                store_id,
                own,
                milliseconds,
                zeny_limit,
                rows,
            } => {
                let rows = self.vending_rows(rows);
                vending_event!(self, "timed_buying_list", ({ "own": own, "store_id": store_id, "ms": milliseconds, "count": rows.len() }));
                self.vending_timed(true, account_id, store_id, own, milliseconds, zeny_limit, rows);
            }
            VendingEvent::Sign { account_id, name, buying } => {
                vending_event!(self, "vending_sign", ({ "account_id": account_id, "name": name, "buying": buying }));
                self.vending_load_sign_bitmaps();
                let signs = self.client_state.follow_mut(client_state().vending().signs());
                signs.retain(|sign| sign.account_id != account_id);
                signs.push(Sign { account_id, text: name, buying });
            }
            VendingEvent::SignRemoved { account_id, buying } => {
                vending_event!(self, "vending_sign_removed", ({ "account_id": account_id, "buying": buying }));
                self.client_state
                    .follow_mut(client_state().vending().signs())
                    .retain(|sign| !(sign.account_id == account_id && sign.buying == buying));
            }
            // 0x7A6AB5.
            VendingEvent::OpenResult { result } => {
                vending_event!(self, "vending_open_result", ({ "result": result }));
                self.vending_close_make();
                match result {
                    0 => {
                        let vending = self.client_state.follow_mut(client_state().vending());
                        vending.my_open = true;
                        vending.my_buying = false;
                        vending.my_timed = false;
                        vending.my_expire = None;
                        self.vending_open_my_shop();
                    }
                    1 => {
                        self.vending_close_shop();
                        let text = self.msg_text(2639);
                        self.guild_message(text, "Message", (280.0, 120.0));
                    }
                    3 => {
                        self.vending_close_shop();
                        self.vending_red(3229, 0x0A28);
                    }
                    _ => {}
                }
            }
            // 0x7E0BF0 (0x0136) / 0x804130 -> 0x7EB330 (0x0B40): [0x1119D38] (replay, never set here) would send mode
            // message 0x52; 0x84FD00 clears the own list; no rows -> mode message 0x28 (windows 0x2B / 0x2C deleted) and
            // 0x84FC60; else 0x84E550 adds every row. No window opens here (0x0A28 opens 0x2D).
            #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
            VendingEvent::MyList { rows, packet, .. } => {
                let rows = self.vending_rows(rows);
                vending_event!(
                    self,
                    "vending_my_list",
                    ({
                        "packet": packet,
                        "count": rows.len(),
                        "rows": rows.iter().map(|row| serde_json::json!({
                            "index": row.item.index.0, "item_id": row.item.item_id.0, "amount": row.amount, "price": row.price,
                        })).collect::<Vec<_>>(),
                    })
                );
                let empty = rows.is_empty();
                let vending = self.client_state.follow_mut(client_state().vending());
                vending.my_rows = rows;
                vending.my_buying = false;
                if empty {
                    self.vending_close_shop();
                }
            }
            // 0x803E10 / 0x7EB060: MakeWindow 0x2B (SendMsg 0x1C AID) and 0x2C (SendMsg 0x1C vender id).
            VendingEvent::List { account_id, vender_id, rows } => {
                let rows = self.vending_rows(rows);
                vending_event!(self, "vending_list", ({ "account_id": account_id, "vender_id": vender_id, "count": rows.len() }));
                let owner = self.vending_owner(account_id);
                self.vending_open_shop(false, account_id, vender_id, 0, owner, rows, None);
            }
            // 0x7E0E80.
            VendingEvent::BuyResult { index, amount, result } => {
                vending_event!(self, "vending_buy_result", ({ "index": index, "amount": amount, "result": result }));
                let name = self
                    .client_state
                    .follow(client_state().vending().shop_rows())
                    .iter()
                    .find(|row| row.item.index.0 == index)
                    .map(|row| row.item.metadata.name.clone())
                    .unwrap_or_default();
                if let Some((text, color)) = buy_result_line(result, &name, amount, |id| self.msg_text(id)) {
                    self.talk_line(text, color, ChatChannel::System, 0x0135);
                }
            }
            // 0x79FE40: log entry, the cart loses the stack, chat MSI 231 (0xFFFF64), MSI 311 once sold out.
            #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
            VendingEvent::Sold { index, amount, buyer, date, zeny } => {
                vending_event!(self, "vending_sold", ({ "index": index, "amount": amount, "buyer": buyer, "zeny": zeny }));
                let cart_item = self
                    .client_state
                    .follow(client_state().cart().items())
                    .iter()
                    .find(|item| item.index.0 == index)
                    .cloned();
                let date = match date {
                    0 => std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |time| time.as_secs() as u32),
                    date => date,
                };
                if let Some(item) = cart_item {
                    let name = item.metadata.name.clone();
                    let vending = self.client_state.follow_mut(client_state().vending());
                    vending.log.push(LogEntry {
                        item,
                        amount: u32::from(amount),
                        zeny: i64::from(zeny),
                        date,
                    });
                    vending.log_buying = false;
                    let text = fill(&self.msg_text(231), &[&name, &amount.to_string()]);
                    self.talk_line(text, SOLD, ChatChannel::System, 0x09E5);
                }
                self.handle_cart_event(korangar_networking::CartEvent::ItemRemoved { index, amount: u32::from(amount) }, _client_tick);
                let rows = self.client_state.follow_mut(client_state().vending().my_rows());
                if let Some(position) = rows.iter().position(|row| row.item.index.0 == index) {
                    rows[position].amount = rows[position].amount.saturating_sub(u32::from(amount));
                    if rows[position].amount == 0 {
                        rows.remove(position);
                    }
                }
                let left: u32 = rows.iter().map(|row| row.amount).sum();
                self.vending_notify();
                if left == 0 {
                    let text = self.msg_text(311);
                    self.talk_line(text, GREEN, ChatChannel::System, 0x09E5);
                    self.handle_vending_input(super::VendingInput::MyShopClose);
                }
            }
            // 0x7BD4E0.
            VendingEvent::BuyingOpenFailed { result, .. } => {
                vending_event!(self, "buying_open_failed", ({ "result": result }));
                match result {
                    1 => {
                        self.vending_red(1741, 0x0812);
                        self.vending_close_make();
                    }
                    2 => {
                        let text = self.msg_text(1742);
                        self.guild_message(text, "Message", (280.0, 120.0));
                    }
                    9 => self.vending_red(1797, 0x0812),
                    10 => {
                        self.vending_red(3229, 0x0812);
                        self.vending_close_make();
                    }
                    _ => {}
                }
            }
            // 0x7C5B60: delete 0xAE / 0xAF, MakeWindow 0xB0 (SendMsg 0x17, 0x77 limit).
            VendingEvent::MyBuyingList { zeny_limit, rows, .. } => {
                let rows = self.vending_rows(rows);
                vending_event!(self, "buying_my_list", ({ "zeny_limit": zeny_limit, "count": rows.len() }));
                self.vending_close_make();
                let vending = self.client_state.follow_mut(client_state().vending());
                vending.my_rows = rows;
                vending.my_limit = zeny_limit;
                vending.my_buying = true;
                vending.my_open = true;
                vending.my_timed = false;
                vending.my_expire = None;
                self.vending_open_my_shop();
            }
            // 0x7B2110: MakeWindow 0xB1 (AID, limit), 0xB2 (store id), 0xB3 (mirror mode 2).
            VendingEvent::BuyingList {
                account_id,
                store_id,
                zeny_limit,
                rows,
            } => {
                let rows = self.vending_rows(rows);
                vending_event!(self, "buying_list", ({ "account_id": account_id, "store_id": store_id, "zeny_limit": zeny_limit, "count": rows.len() }));
                let owner = self.vending_owner(account_id);
                self.vending_open_shop(true, account_id, store_id, zeny_limit, owner, rows, None);
            }
            // 0x7BD6A0: 3 MSI 1743, 4 MSI 1744 (red), then the own buying store closes.
            VendingEvent::BuyingBuyerFailed { result } => {
                vending_event!(self, "buying_buyer_failed", ({ "result": result }));
                match result {
                    3 => self.vending_red(1743, 0x081A),
                    4 => self.vending_red(1744, 0x081A),
                    _ => {}
                }
                self.interface.close_window_with_class(WindowClass::VendMyShop);
                self.client_state.follow_mut(client_state().vending()).my_open = false;
            }
            // 0x7C0AD0: chat MSI 1746 (name, amount, price * amount) in 0xFFFF64, the inventory loses the stack.
            VendingEvent::BuyingItemDelete { index, amount, price } => {
                vending_event!(self, "buying_item_delete", ({ "index": index, "amount": amount, "price": price }));
                let name = self
                    .client_state
                    .follow(client_state().inventory().items())
                    .iter()
                    .find(|item| item.index.0 == index)
                    .map(|item| item.metadata.name.clone())
                    .unwrap_or_default();
                let total = u64::from(price) * u64::from(amount);
                let text = fill(&self.msg_text(1746), &[&name, &amount.to_string(), &total.to_string()]);
                self.talk_line(text, SOLD, ChatChannel::System, 0x081C);
                self.client_state.follow_mut(client_state().inventory()).remove_item(InventoryIndex(index), amount);
                let purchase = self.client_state.follow_mut(client_state().vending().purchase());
                purchase.retain(|row| row.item.index.0 != index);
            }
            // 0x7BD740: 5 MSI 57, 6 MSI 1747 (item name), 7 MSI 1745 (red); the shop windows close.
            VendingEvent::BuyingSellerFailed { result, item_id } => {
                vending_event!(self, "buying_seller_failed", ({ "result": result, "item_id": item_id.0 }));
                match result {
                    5 => self.vending_red(57, 0x0824),
                    6 => {
                        let name = self
                            .client_state
                            .follow(client_state().vending().shop_rows())
                            .iter()
                            .find(|row| row.item.item_id == item_id)
                            .map(|row| row.item.metadata.name.clone())
                            .unwrap_or_default();
                        let text = fill(&self.msg_text(1747), &[&name]);
                        self.talk_line(text, RED, ChatChannel::System, 0x0824);
                    }
                    7 => self.vending_red(1745, 0x0824),
                    _ => {}
                }
                self.vending_close_shop();
            }
            // 0x7A02E0: log entry 0x102, the wanted amount drops, the limit updates; an empty list closes the store.
            VendingEvent::BuyingUpdate {
                item_id,
                amount,
                zeny,
                zeny_limit,
                date,
                ..
            } => {
                vending_event!(self, "buying_update", ({ "item_id": item_id.0, "amount": amount, "zeny": zeny, "zeny_limit": zeny_limit }));
                let vending = self.client_state.follow_mut(client_state().vending());
                vending.my_limit = zeny_limit;
                if let Some(position) = vending.my_rows.iter().position(|row| row.item.item_id == item_id) {
                    let item = vending.my_rows[position].item.clone();
                    vending.log.push(LogEntry {
                        item,
                        amount: u32::from(amount),
                        zeny: i64::from(zeny),
                        date,
                    });
                    vending.log_buying = true;
                    let row = &mut vending.my_rows[position];
                    row.amount = row.amount.saturating_sub(u32::from(amount));
                    if row.amount == 0 {
                        vending.my_rows.remove(position);
                    }
                }
                let empty = vending.my_rows.is_empty();
                self.vending_notify();
                if empty {
                    self.handle_vending_input(super::VendingInput::MyShopClose);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buy_result_lines() {
        let msg = |id: u32| match id {
            229 => "%s Purchase Failed %s".to_owned(),
            55 => "You do not have enough zeny.".to_owned(),
            240 => "Buying %s has been failed. Out of Stock. Current Stock %d.".to_owned(),
            other => format!("[{other}]"),
        };
        assert_eq!(buy_result_line(1, "Apple", 1, msg).unwrap().0, "Apple Purchase Failed You do not have enough zeny.");
        assert_eq!(buy_result_line(4, "Apple", 3, msg).unwrap().0, "Buying Apple has been failed. Out of Stock. Current Stock 3.");
        assert!(buy_result_line(3, "Apple", 1, msg).is_none());
        assert!(buy_result_line(0, "Apple", 1, msg).is_none());
        assert!(matches!(buy_result_line(7, "", 0, msg).unwrap().1, MessageColor::Rgb { red: 255, green: 0, blue: 0 }));
        assert!(matches!(SOLD, MessageColor::Rgb { red: 100, green: 255, blue: 255 }));
    }
}
