//! Input of the store search window (SendMsg 0x5DB6D0, LBtnUp 0x5D15C0).

use ragnarok_packets::{AccountId, ItemId};

use super::state::{PAGE_ROWS, prices};
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// An event of the store search window or MCP (`InputEvent::SearchStore`).
#[derive(Clone, Debug)]
pub enum SearchStoreInput {
    /// The radios MSI 1778 / 1779 ([esi+0xC4]).
    Kind { kind: u8 },
    /// The "searching item including the word" box ([esi+0xCD]).
    TogglePartial,
    /// btn_find (0x165).
    Find,
    /// The Prev (0x134) / Next (0x135) links.
    Prev,
    Next,
    /// A click on row `row` of the page; `shop` when it was on the shop name column (x 51..158, 0x5D1616).
    Row { row: usize, shop: bool },
    /// The answer of the MSI 1785 question.
    Confirm { accept: bool },
    /// The close button (SendMsg 6): 0x083B and the window goes.
    Close,
}

impl Client {
    fn search_store_line(&mut self, id: u32) {
        let text = self.msg_text(id);
        let state = self.client_state.follow_mut(client_state().search_store());
        state.error = text;
        state.searching = false;
    }

    /// 0x5D168F: 0x083C for the row, the shop position forgotten until 0x083D; the row's AID goes to [0x113946C]
    /// (0x5D16F1), whose sign gets the 0x7DFAFF frame.
    fn search_store_click(&mut self, index: usize) {
        let state = self.client_state.follow_mut(client_state().search_store());
        let Some(row) = state.rows.get(index).cloned() else { return };
        state.position = None;
        self.client_state.follow_mut(client_state().vending()).search_selected = Some(row.account_id);
        let _ = self
            .networking_system
            .search_store_click(AccountId(row.account_id), row.store_id, ItemId(row.item.item_id.0));
    }

    /// Handles one `InputEvent::SearchStore`.
    pub(crate) fn handle_search_store_input(&mut self, event: SearchStoreInput) {
        match event {
            SearchStoreInput::Kind { kind } => self.client_state.follow_mut(client_state().search_store()).kind = kind.min(1),
            SearchStoreInput::TogglePartial => {
                let state = self.client_state.follow_mut(client_state().search_store());
                state.partial = !state.partial;
            }
            // 0x5DBB11: item text required (MSI 1809), item names (MSI 1799) and card names (MSI 1812) must resolve, at most
            // 20 ids (else the 0x3C failure 1, MSI 1784), the prices must be numbers with the minimum not over the
            // maximum (MSI 1804); then 0x0835 and the find button stays disabled until the answer.
            SearchStoreInput::Find => {
                let state = self.client_state.follow(client_state().search_store());
                if state.searching {
                    return;
                }
                let (item_text, card_text, partial, kind) = (state.item_text.clone(), state.card_text.clone(), state.partial, state.kind);
                let (minimum_text, maximum_text) = (state.minimum_text.clone(), state.maximum_text.clone());
                self.client_state.follow_mut(client_state().search_store()).searching = true;
                if item_text.is_empty() {
                    return self.search_store_line(1809);
                }
                // 0x5DBBEC / 0x5DBC68: the lookup 0x930130 with kind 0, then kind 1 for a card text.
                let names = self.library.identified_names();
                let table = crate::features::item_name::card_table();
                let items = table.lookup(&names, &item_text, 0, partial);
                if items.is_empty() {
                    return self.search_store_line(1799);
                }
                let cards = match card_text.is_empty() {
                    true => Vec::new(),
                    false => table.lookup(&names, &card_text, 1, partial),
                };
                if !card_text.is_empty() && cards.is_empty() {
                    return self.search_store_line(1812);
                }
                if items.len() + cards.len() > 20 {
                    return self.search_store_line(1784);
                }
                let Some((minimum, maximum)) = prices(&minimum_text, &maximum_text) else {
                    return self.search_store_line(1804);
                };
                self.client_state.follow_mut(client_state().search_store()).error.clear();
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("search_store_find", serde_json::json!({ "items": items, "cards": cards, "kind": kind }));
                }
                let _ = self.networking_system.search_store(kind, maximum, minimum, &items, &cards);
            }
            SearchStoreInput::Prev => {
                let state = self.client_state.follow_mut(client_state().search_store());
                state.selected = None;
                state.page = state.page.saturating_sub(1).max(1);
            }
            // 0x5DB741: the next page of the list, else 0x0838 while 0x0B64 said there is one.
            SearchStoreInput::Next => {
                let state = self.client_state.follow_mut(client_state().search_store());
                state.selected = None;
                if state.page * PAGE_ROWS < state.rows.len() {
                    state.page += 1;
                } else if state.more_pages {
                    state.page += 1;
                    let _ = self.networking_system.search_store_next_page();
                }
            }
            SearchStoreInput::Row { row, shop } => {
                let state = self.client_state.follow_mut(client_state().search_store());
                let index = (state.page.max(1) - 1) * PAGE_ROWS + row;
                if index >= state.rows.len() {
                    return;
                }
                state.selected = Some(row);
                if !shop {
                    return;
                }
                match state.effect {
                    0 => self.search_store_click(index),
                    _ => {
                        state.pending = Some(index);
                        let text = self.msg_text(1785);
                        self.interface.close_window_with_class(WindowClass::SearchStoreQuestion);
                        self.interface.open_window(super::windows::SearchStoreQuestionWindow { text });
                    }
                }
            }
            SearchStoreInput::Confirm { accept } => {
                self.interface.close_window_with_class(WindowClass::SearchStoreQuestion);
                let pending = self.client_state.follow_mut(client_state().search_store()).pending.take();
                if let (true, Some(index)) = (accept, pending) {
                    self.search_store_click(index);
                }
            }
            SearchStoreInput::Close => {
                let _ = self.networking_system.search_store_close();
                // 0x5DBA89..0x5DBA9D: the shop position and [0x113946C] are reset.
                self.client_state.follow_mut(client_state().search_store()).position = None;
                self.client_state.follow_mut(client_state().vending()).search_selected = None;
                self.interface.close_window_with_class(WindowClass::SearchStore);
                self.interface.close_window_with_class(WindowClass::SearchStoreQuestion);
            }
        }
    }
}
