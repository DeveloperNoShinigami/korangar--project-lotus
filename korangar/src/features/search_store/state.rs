use korangar_interface::element::StateElement;
use korangar_networking::InventoryItem;
use rust_state::RustState;

use crate::world::ResourceMetadata;

/// Rows per page of the result list (0x5D01F8: page * 10).
pub const PAGE_ROWS: usize = 10;

/// One result row (0x0B64 entry, 0x148 bytes in the exe's list 0x1139450).
#[derive(Clone, Debug)]
pub struct SearchRow {
    pub account_id: u32,
    pub store_id: u32,
    pub shop_name: String,
    pub item: InventoryItem<ResourceMetadata>,
    pub amount: u16,
    pub price: u32,
}

/// The store search (`UISearchStoreWnd`, window 0xB5; ctor 0x5B4F60).
#[derive(RustState, StateElement)]
pub struct SearchStoreState {
    /// [0x1139462]: the effect word of 0x083A (non zero: a row click asks MSI 1785 first).
    pub effect: u16,
    /// [0x113945C]: searches left (MSI 1802).
    pub uses: u8,
    /// [esi+0xC4]: 0 sell, 1 purchase (the radios MSI 1778 / 1779).
    pub kind: u8,
    /// The edits [esi+0xA0] item, [esi+0x9C] card, [esi+0xA4] minimum, [esi+0xA8] maximum price.
    pub item_text: String,
    pub card_text: String,
    pub minimum_text: String,
    pub maximum_text: String,
    /// [esi+0xCD]: "searching item including the word" (default on, ctor word 0x100 at +0xCC).
    pub partial: bool,
    /// [esi+0xCC]: a search is out (the find button is disabled).
    pub searching: bool,
    /// [esi+0xD0]: the red line at (5, h - 20).
    pub error: String,
    #[hidden_element]
    pub rows: Vec<SearchRow>,
    /// [esi+0xBC]: 1 based page.
    pub page: usize,
    /// [0x1139461]: 0x0B64 said there is a next page.
    pub more_pages: bool,
    /// [esi+0xC0]: the selected row on the page (-1 none).
    #[hidden_element]
    pub selected: Option<usize>,
    /// [0x1139464] / [0x1139468]: the shop position of 0x083D.
    #[hidden_element]
    pub position: Option<(i16, i16)>,
    /// The row a confirmation waits for.
    #[hidden_element]
    pub pending: Option<usize>,
}

impl Default for SearchStoreState {
    fn default() -> Self {
        Self {
            effect: 0,
            uses: 0,
            kind: 0,
            item_text: String::new(),
            card_text: String::new(),
            minimum_text: String::new(),
            maximum_text: String::new(),
            partial: true,
            searching: false,
            error: String::new(),
            rows: Vec::new(),
            page: 1,
            more_pages: false,
            selected: None,
            position: None,
            pending: None,
        }
    }
}

impl SearchStoreState {
    /// The rows of the current page.
    pub fn page_rows(&self) -> &[SearchRow] {
        let start = ((self.page.max(1) - 1) * PAGE_ROWS).min(self.rows.len());
        &self.rows[start..(start + PAGE_ROWS).min(self.rows.len())]
    }

    /// The prev button shows from page 2, next while 0x0B64 has more or the list has another page (0x5DB9A2).
    pub fn buttons(&self) -> (bool, bool) {
        (self.page != 1, self.more_pages || self.page * PAGE_ROWS < self.rows.len())
    }
}

/// The checks of the find button (0x5DBB11): the price edits must be numbers and the minimum not over the maximum.
pub(crate) fn prices(minimum: &str, maximum: &str) -> Option<(u32, u32)> {
    // atoi, then "%d" of it must give the text back (0x503730).
    let value = |text: &str| -> Option<i64> {
        if text.is_empty() {
            return Some(0);
        }
        let number: i64 = text.parse().ok()?;
        (number.to_string() == text).then_some(number)
    };
    let (minimum_value, maximum_value) = (value(minimum)?, value(maximum)?);
    if minimum_value > maximum_value && !maximum.is_empty() {
        return None;
    }
    Some((minimum_value.clamp(0, u32::MAX as i64) as u32, maximum_value.clamp(0, u32::MAX as i64) as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn price_checks() {
        assert_eq!(prices("", ""), Some((0, 0)));
        assert_eq!(prices("10", "500"), Some((10, 500)));
        assert_eq!(prices("600", "500"), None);
        assert_eq!(prices("600", ""), Some((600, 0)));
        assert_eq!(prices("1a", ""), None);
        assert_eq!(prices("010", ""), None);
    }

    #[test]
    fn paging() {
        let mut state = SearchStoreState::default();
        assert_eq!(state.buttons(), (false, false));
        state.more_pages = true;
        assert_eq!(state.buttons(), (false, true));
        state.page = 2;
        assert_eq!(state.buttons(), (true, true));
        assert!(state.page_rows().is_empty());
    }
}
