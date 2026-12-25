//! Network events of the player trade (kro_c1.exe dispatcher 0x7A0570, table 0x7AAB40).

use korangar_networking::{MessageColor, TradeEvent};
use ragnarok_packets::{ClientTick, InventoryIndex, ItemId};

use super::state::{TradeItem, TradeRequest, TradeStatePathExt};
use super::{MAX_ITEMS, TradeState};
use crate::Client;
use crate::state::inventory::InventoryPathExt;
use crate::features::chat::ChatChannel;
use crate::interface::windows::WindowClass;
use crate::loaders::ImageType;
use crate::state::{ClientStatePathExt, client_state, this_player};
use crate::features::item_name::NameItem;
use crate::world::{ItemInfo, ItemName, ItemNameKey, ItemResource, ItemResourceKey};

/// Failure lines of the exe go to the chat in COLORREF 0xFF (red).
pub(crate) const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 };
/// MSI 75 is printed with COLORREF 0xFFFF00, i.e. RGB(0, 255, 255).
const CYAN: MessageColor = MessageColor::Rgb { red: 0, green: 255, blue: 255 };

/// msgstringtable row of a failed 0x01F5 result (jump table 0x7B15CC); 3 opens the window, 5 is MSI 1708 with the
/// name.
pub(crate) fn request_result_message(result: u8) -> Option<u32> {
    match result {
        0 => Some(70),
        1 => Some(71),
        2 => Some(72),
        4 => Some(69),
        5 => Some(1708),
        _ => None,
    }
}

/// msgstringtable row of a failed 0x00EA result (jump table 0x7B10F4); 2 prints nothing.
pub(crate) fn add_item_message(result: u8) -> Option<u32> {
    match result {
        1 => Some(73),
        3 => Some(1938),
        4 => Some(1939),
        _ => None,
    }
}

/// Reports an MCP event (dev build only).
macro_rules! trade_event {
    ($client:expr, $name:expr, ($($json:tt)+)) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, serde_json::json!($($json)+));
        }
    };
}

impl Client {
    fn trade_chat(&mut self, text: String, color: MessageColor, packet: u16) {
        self.talk_line(text, color, ChatChannel::System, packet);
    }

    /// A row of the trade lists: the icon (0x852FC0, `item\%s.bmp` of the identified or unidentified resource) and what
    /// 0x579D00 composes the name from. Unknown creator names are asked for (0x8F1BE0 -> 0x0369).
    pub(crate) fn trade_item(&mut self, mut item: NameItem, amount: i32) -> TradeItem {
        let (item_id, is_identified) = (ItemId(item.item_id), item.identified);
        item.name = self.library.get::<ItemName>(ItemNameKey { item_id, is_identified }).to_string();
        item.slots = self.library.get::<ItemInfo>(item_id).slot_count();
        let resource = self.library.get::<ItemResource>(ItemResourceKey { item_id, is_identified });
        let texture = self
            .texture_loader
            .get_or_load(&format!("유저인터페이스\\item\\{resource}.bmp"), ImageType::Color)
            .ok();
        self.item_name_sources_ready();
        self.item_name_request_creator(&item);
        TradeItem {
            item_id,
            amount,
            item,
            texture,
        }
    }

    /// Closes both trade windows and forgets the deal.
    pub(crate) fn trade_close(&mut self) {
        self.interface.close_window_with_class(WindowClass::Exchange);
        self.interface.close_window_with_class(WindowClass::ExchangeAccept);
        self.interface.close_window_with_class(WindowClass::ExchangeQuantity);
        *self.client_state.follow_mut(client_state().trade()) = TradeState::default();
    }


    /// Handles one `NetworkEvent::Trade`.
    pub(crate) fn handle_trade_event(&mut self, event: TradeEvent, _client_tick: ClientTick) {

        match event {
            TradeEvent::Requested { name, character_id, level } => {
                // 0x7A423D: with /notrade the exe answers 4 at once and opens nothing.
                if self.client_state.follow(client_state().game_settings()).command("/notrade") {
                    let _ = self.networking_system.answer_trade(false);
                    trade_event!(self, "trade_refused", ({ "name": name, "answer": 4, "reason": "/notrade" }));
                    return;
                }
                trade_event!(self, "trade_request", ({ "name": name, "character_id": character_id, "level": level }));
                self.interface.close_window_with_class(WindowClass::ExchangeAccept);
                let request = TradeRequest { name, character_id, level };
                self.client_state.follow_mut(client_state().trade()).request = Some(request.clone());
                self.trade_open_accept(request);
            }
            TradeEvent::RequestResult { result, character_id, level } => {
                if result == 3 {
                    let name = self.client_state.follow(client_state().trade().partner_name()).clone();
                    self.trade_close();
                    let trade = self.client_state.follow_mut(client_state().trade());
                    trade.open = true;
                    trade.partner_name = name.clone();
                    trade.partner_id = character_id;
                    trade.partner_level = level;
                    trade.zeny_text = "0".to_owned();
                    self.trade_open_window();
                    trade_event!(self, "trade_started", ({ "partner": name, "character_id": character_id, "level": level }));
                    return;
                }
                if let Some(id) = request_result_message(result) {
                    let text = match result {
                        5 => {
                            let name = self.client_state.follow(client_state().trade().partner_name()).clone();
                            self.msg_text(id).replacen("%s", &name, 1)
                        }
                        _ => self.msg_text(id),
                    };
                    self.trade_chat(text, RED, 0x01F5);
                }
                trade_event!(self, "trade_request_result", ({ "result": result }));
            }
            TradeEvent::AddItemResult { index, result } => {
                let pending = self.client_state.follow_mut(client_state().trade()).pending.take();
                if result == 0 {
                    match (index, pending) {
                        // 0x7B0F60 case 0, index 0: own zeny -= pending, the deal's zeny += pending.
                        (0, Some((0, amount))) => {
                            if let Some(player) = self.client_state.try_follow_mut(this_player()) {
                                player.zeny = player.zeny.saturating_sub(amount);
                            }
                            self.client_state.follow_mut(client_state().trade()).my_zeny += amount;
                        }
                        // Case 0, index != 0: the pending amount of the inventory item moves into the own list.
                        (index, Some((pending_index, amount))) if index != 0 && index == pending_index => {
                            let inventory_index = InventoryIndex(index - 2);
                            let inventory = self.client_state.follow(client_state().inventory().items());
                            let Some(item) = inventory.iter().find(|item| item.index == inventory_index) else { return };
                            let (_item_id, name_item) = (item.item_id, NameItem::of(item));
                            let row = self.trade_item(name_item, amount as i32);
                            self.client_state
                                .follow_mut(client_state().inventory())
                                .remove_item(inventory_index, amount as u16);
                            let items = &mut self.client_state.follow_mut(client_state().trade()).my_items;
                            if items.len() < MAX_ITEMS {
                                items.push(row);
                            }
                            trade_event!(self, "trade_item_added", ({ "side": "mine", "item_id": _item_id.0, "amount": amount }));
                        }
                        _ => {}
                    }
                    return;
                }
                if let Some(id) = add_item_message(result) {
                    let text = self.msg_text(id);
                    self.trade_chat(text, RED, 0x00EA);
                }
                trade_event!(self, "trade_add_failed", ({ "index": index, "result": result }));
            }
            TradeEvent::Locked { who } => {
                let trade = self.client_state.follow_mut(client_state().trade());
                match who {
                    0 => trade.my_locked = true,
                    _ => trade.other_locked = true,
                }
                trade_event!(self, "trade_locked", ({ "who": if who == 0 { "me" } else { "partner" } }));
            }
            TradeEvent::Cancelled => {
                // 0x7A4376: no client side restore (gated by a flag that is never set); the server re-adds the items.
                self.trade_close();
                let text = self.msg_text(74);
                self.trade_chat(text, RED, 0x00EE);
                trade_event!(self, "trade_cancelled", ({}));
            }
            TradeEvent::Completed { result } => {
                self.trade_close();
                match result {
                    0 => {
                        let text = self.msg_text(75);
                        self.trade_chat(text, CYAN, 0x00F0);
                    }
                    _ => {
                        let text = self.msg_text(76);
                        self.trade_chat(text, RED, 0x00F0);
                    }
                }
                trade_event!(self, "trade_completed", ({ "result": result }));
            }
            TradeEvent::ItemAdded {
                item_id,
                item_type,
                amount,
                identified,
                damaged,
                refine,
                cards,
            } => {
                // 0x7F8EC0: a negative amount sends mode message 0x35 (the Cancel button's 0x00ED, 0x59E01D) and the
                // entry is still added.
                if amount < 0 {
                    let _ = self.networking_system.trade_cancel();
                }
                if item_id.0 == 0 {
                    self.client_state.follow_mut(client_state().trade()).other_zeny = amount as u32;
                } else {
                    // The item struct of 0x7F8F05: type (+6), identified (+0xB -> +0x5C), damaged (+0xC -> +0x5D),
                    // cards (+0xD -> +0x1C), refine (+0x3C -> +0x60).
                    let name_item = NameItem {
                        item_id: item_id.0,
                        item_type,
                        identified,
                        damaged,
                        refine,
                        cards,
                        name: String::new(),
                        slots: 0,
                    };
                    let row = self.trade_item(name_item, amount);
                    let items = &mut self.client_state.follow_mut(client_state().trade()).other_items;
                    if items.len() < MAX_ITEMS {
                        items.push(row);
                    }
                }
                trade_event!(self, "trade_item_added", ({ "side": "partner", "item_id": item_id.0, "amount": amount }));
            }
        }
    }
}
