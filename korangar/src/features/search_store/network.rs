//! Network events of the store search: 0x083A (0x7CD590), 0x0837 (0x7D2560), 0x0B64 (0x7D1F00), 0x083D (0x7A916C);
//! the failures land in the window's SendMsg 0x3C (0x5DB824).

use korangar_networking::SearchStoreEvent;
use ragnarok_packets::ClientTick;

use super::state::{SearchRow};
use super::windows::SearchStoreWindow;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

impl Client {
    /// The search ends (0x5DB955): the find button is enabled again.
    fn search_store_done(&mut self) {
        self.client_state.follow_mut(client_state().search_store()).searching = false;
    }

    /// Handles one `NetworkEvent::SearchStore`.
    pub(crate) fn handle_search_store_event(&mut self, event: SearchStoreEvent, _client_tick: ClientTick) {
        match event {
            // 0x7CD590: the effect and the uses, MakeWindow 0xB5 (the ctor resets the window state).
            SearchStoreEvent::Open { effect, uses } => {
                let state = self.client_state.follow_mut(client_state().search_store());
                *state = Default::default();
                state.effect = effect;
                state.uses = uses;
                self.interface.close_window_with_class(WindowClass::SearchStore);
                let texts = super::windows::SearchTexts::new(|id| self.msg_text(id));
                self.interface.open_window(SearchStoreWindow { texts });
                self.interface.focus_element(super::windows::SearchItemField);
            }
            // 0x5DB85C (table 0x5DC074): 0 MSI 1803 (the list is cleared, page 1, one use spent), 1 MSI 1784, 2 MSI 1798
            // in the red line; 3 box MSI 1800, 4 box MSI 1797 (the shop position is forgotten).
            SearchStoreEvent::Failed { reason } => {
                let line = match reason {
                    0 => Some(1803),
                    1 => Some(1784),
                    2 => Some(1798),
                    _ => None,
                };
                let state = self.client_state.follow_mut(client_state().search_store());
                state.error.clear();
                if reason == 0 {
                    state.rows.clear();
                    state.page = 1;
                    state.more_pages = false;
                    state.uses = state.uses.saturating_sub(1);
                }
                if reason == 4 {
                    // 0x5DB926..0x5DB93A: the shop position and [0x113946C] are reset.
                    state.position = None;
                    self.client_state.follow_mut(client_state().vending()).search_selected = None;
                }
                match line {
                    Some(id) => {
                        let text = self.msg_text(id);
                        self.client_state.follow_mut(client_state().search_store()).error = text;
                    }
                    None if reason <= 4 => {
                        let text = self.msg_text(if reason == 3 { 1800 } else { 1797 });
                        // 0x5DB8DB: "Message" 0x118 x 0x78.
                        self.guild_message(text, "Message", (280.0, 120.0));
                    }
                    None => {}
                }
                self.search_store_done();
            }
            // 0x7D1F00: the first page clears the list; the rows are appended, [0x1139461] next page, the uses; then
            // SendMsg 0x3C 0x17B (page 1 on the first page).
            SearchStoreEvent::Results {
                first_page,
                next_page,
                uses,
                rows,
            } => {
                let rows: Vec<SearchRow> = rows
                    .into_iter()
                    .map(|row| SearchRow {
                        account_id: row.account_id.0,
                        store_id: row.store_id,
                        shop_name: row.shop_name,
                        item: self.async_loader.request_inventory_item_metadata_load(row.item),
                        amount: row.amount,
                        price: row.price,
                    })
                    .collect();
                let state = self.client_state.follow_mut(client_state().search_store());
                if first_page {
                    state.rows.clear();
                    state.page = 1;
                    state.selected = None;
                }
                state.rows.extend(rows);
                state.more_pages = next_page;
                state.uses = uses;
                state.error.clear();
                self.search_store_done();
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    let count = self.client_state.follow(client_state().search_store()).rows.len();
                    mcp.push_event("search_store_results", serde_json::json!({ "first_page": first_page, "count": count }));
                }
            }
            // 0x7A916C: the shop position (the mini map mark of 0x7A02B0).
            SearchStoreEvent::ClickAck { x, y } => {
                self.client_state.follow_mut(client_state().search_store()).position = Some((x, y));
            }
        }
    }
}
