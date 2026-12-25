use korangar_interface::element::StateElement;
use ragnarok_packets::{InventoryIndex, ItemId};
use rust_state::RustState;

/// Inventory tab of the original inventory window (`tab_itm_01..03`).
// Read by the MCP tools and the item windows.
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryTab {
    Item,
    Equip,
    Etc,
}

#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
impl InventoryTab {
    pub fn name(self) -> &'static str {
        match self {
            InventoryTab::Item => "item",
            InventoryTab::Equip => "equip",
            InventoryTab::Etc => "etc",
        }
    }

    /// The tab the original client sorts an item into by its packet `item_type`: healing, usable, delayed consume and
    /// cash items go to Item; armor, weapon, pet armor, ammo and shadow gear to Equip; etc, card and pet egg to Etc.
    pub fn of(item_type: u8) -> Self {
        match item_type {
            0 | 2 | 11 | 18 => InventoryTab::Item,
            4 | 5 | 8 | 10 | 12 => InventoryTab::Equip,
            _ => InventoryTab::Etc,
        }
    }
}

/// Last `ZC_USE_ITEM_ACK2` for the own character.
#[derive(Clone, Debug)]
pub struct ItemUse {
    pub index: InventoryIndex,
    pub item_id: ItemId,
    pub amount_left: u16,
    pub success: bool,
}

/// Everything the item feature keeps besides the inventory list (which stays in `ClientState::inventory`).
#[derive(RustState, StateElement)]
pub struct ItemsState {
    /// Current and maximum weight (from `UpdateStat`), shown in the inventory footer.
    pub weight: u32,
    pub maximum_weight: u32,
    /// Percentage from 0x0ADE at which natural regeneration stops (rAthena default 50).
    pub weight_limit_percent: u32,
    #[hidden_element]
    pub(super) over_limit: bool,
    #[hidden_element]
    pub(super) over_ninety: bool,
    /// Attack range from 0x013A.
    pub attack_range: u16,
    /// Inventory index of the equipped ammunition (0x013C).
    #[hidden_element]
    pub ammunition: Option<InventoryIndex>,
    /// Items the open magnifier list offers (0x0177), empty when no list is open.
    #[hidden_element]
    pub identify_list: Vec<InventoryIndex>,
    /// Equipment the used card fits into (0x017B) and the card that was used.
    #[hidden_element]
    pub composition_list: Vec<InventoryIndex>,
    #[hidden_element]
    pub composition_card: Option<InventoryIndex>,
    /// Stacks that can be merged (0x096D).
    #[hidden_element]
    pub merge_list: Vec<InventoryIndex>,
    /// Open item selection window type (0x07E3).
    #[hidden_element]
    pub item_list_window: Option<u32>,
    /// Items in the favorite tab (0x0908).
    #[hidden_element]
    pub favorites: Vec<InventoryIndex>,
    /// Equip switch window entries: index and slot bits.
    #[hidden_element]
    pub equip_switch: Vec<(InventoryIndex, u32)>,
    /// Extra inventory slots (0x0B18).
    pub inventory_expansion: u16,
    /// Pending expansion confirmation (0x0B15 result 0): the item it consumes.
    #[hidden_element]
    pub expansion_offer: Option<ItemId>,
    /// Whether other players may open the equipment window (0x02DA).
    pub show_equip: bool,
    /// Open book (0x0294): book id and page.
    #[hidden_element]
    pub book: Option<(u32, u32)>,
    /// Items that became bound (0x02D3).
    #[hidden_element]
    pub bound: Vec<InventoryIndex>,
    #[hidden_element]
    pub last_use: Option<ItemUse>,
    /// Number of own item uses the server answered (lets tools wait for the next answer).
    pub use_count: u32,
    /// Shop: add the whole stack / one item without the quantity box (msgstringtable 295 "Toggle Item Amount.").
    pub skip_quantity: bool,
    /// Shop quantity box: the typed amount and the row it is for (buy list or sell list, row number, and whether the
    /// amount is taken out of the basket instead of added).
    #[hidden_element]
    pub quantity_text: String,
    #[hidden_element]
    pub quantity_target: Option<(bool, usize, bool)>,
    /// Item of the open item info window.
    #[hidden_element]
    pub info_item: Option<ItemId>,
    /// ATK/DEF row of the purchase window (`UIItemParamChangeDisplayWnd`): current ATK, new ATK, current DEF, new DEF.
    #[hidden_element]
    pub param_change: [i32; 4],
    /// Equip window tab (0 General, 1 Costume, 2 Title; `UIEquipWnd` [+0xCC]).
    #[hidden_element]
    pub equip_tab: usize,
}

impl Default for ItemsState {
    fn default() -> Self {
        Self {
            weight: 0,
            maximum_weight: 0,
            weight_limit_percent: 50,
            over_limit: false,
            over_ninety: false,
            attack_range: 1,
            ammunition: None,
            identify_list: Vec::new(),
            composition_list: Vec::new(),
            composition_card: None,
            merge_list: Vec::new(),
            item_list_window: None,
            favorites: Vec::new(),
            equip_switch: Vec::new(),
            inventory_expansion: 0,
            expansion_offer: None,
            show_equip: false,
            book: None,
            bound: Vec::new(),
            last_use: None,
            use_count: 0,
            skip_quantity: false,
            quantity_text: String::new(),
            quantity_target: None,
            info_item: None,
            param_change: [0; 4],
            equip_tab: 0,
        }
    }
}

/// The arrow of one ATK/DEF pair (`UIItemParamChangeDisplayWnd::OnDraw` 0x592140): blue up when the value rises, red
/// down when it falls, a grey bar when it stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParamArrow {
    Up,
    Same,
    Down,
}

impl ParamArrow {
    pub fn of(current: i32, new: i32) -> Self {
        match current.cmp(&new) {
            std::cmp::Ordering::Less => ParamArrow::Up,
            std::cmp::Ordering::Equal => ParamArrow::Same,
            std::cmp::Ordering::Greater => ParamArrow::Down,
        }
    }
}

impl ItemsState {
    /// Weight in percent of the maximum (0 while the maximum is unknown).
    pub fn weight_percent(&self) -> u32 {
        match self.maximum_weight {
            0 => 0,
            maximum => (u64::from(self.weight) * 100 / u64::from(maximum)) as u32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_and_weight() {
        assert_eq!(InventoryTab::of(0), InventoryTab::Item);
        assert_eq!(InventoryTab::of(5), InventoryTab::Equip);
        assert_eq!(InventoryTab::of(10), InventoryTab::Equip);
        assert_eq!(InventoryTab::of(6), InventoryTab::Etc);
        let state = ItemsState {
            weight: 1500,
            maximum_weight: 3000,
            ..Default::default()
        };
        assert_eq!(state.weight_percent(), 50);
        assert_eq!(ParamArrow::of(17, 34), ParamArrow::Up);
        assert_eq!(ParamArrow::of(17, 17), ParamArrow::Same);
        assert_eq!(ParamArrow::of(17, 0), ParamArrow::Down);
    }
}
