use korangar_interface::element::StateElement;
use ragnarok_packets::{InventoryIndex, ItemId, MakableEntry, RepairEntry, WeaponRefineEntry};

use super::data::EnchantGroup;
use rust_state::RustState;

/// One material row (refine 0x0AA2, grade 0x0B5A, Laphine and upgrade), with the display name resolved when it arrived.
#[derive(Clone, Debug)]
pub struct MaterialRow {
    pub item_id: ItemId,
    pub name: String,
    /// Success chance (refine) or amount owned.
    pub chance: u8,
    pub zeny: i64,
    pub amount: i64,
    /// Grade: 1 when the material destroys the equipment on a failure.
    pub breakable: bool,
}

/// An equipment of the inventory the enchant window can take (the left list).
#[derive(Clone, Debug)]
pub struct EnchantCandidate {
    pub index: InventoryIndex,
    pub name: String,
    pub refine: u8,
    pub cards: [u32; 4],
}

/// What a row of the list window does when it is clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    /// Inventory equipment for the refine window (0x0AA1).
    PickRefine,
    /// Inventory equipment for the grade window (0x0B59).
    PickGrade,
    /// Inventory equipment for the item reform window (0x0B91).
    PickReform,
    /// Inventory equipment for the Laphine upgrade window (0x0AB6).
    PickUpgrade,
    /// Inventory items for the Laphine synthesis window.
    PickLaphine,
    /// 0x0B65 repair list, UIItemRepairWnd (class 0x6B).
    Repair,
    /// 0x0221 weapon list, UIWeaponRefineWnd (class 0x6F).
    Weapon,
    /// 0x018D Pharmacy / Create list.
    Makable,
    /// 0x01AD arrow list, UIMakingArrowListWnd (class 0x5E).
    Arrow,
    /// 0x025A element / cooking / etc. making list.
    Making,
}

/// One row of the list window.
#[derive(Clone, Debug)]
pub struct ListRow {
    pub name: String,
    pub detail: String,
}

/// Refine, repair, crafting, grade enchant, enchant, item reform and Laphine windows (one state, one slice).
#[derive(Default, RustState, StateElement)]
pub struct RefineState {
    // UIRefiningWnd (0xAC15C0): `stage` is [+0xA4] 0 wait, 1 ready, 2 process, 3 success, 4..6 fail.
    pub refining_open: bool,
    pub refining_stage: u8,
    #[hidden_element]
    pub refining_index: Option<InventoryIndex>,
    pub refining_name: String,
    pub refining_blessing_owned: u8,
    pub refining_use_blessing: bool,
    #[hidden_element]
    pub refining_rows: Vec<MaterialRow>,
    pub refining_choice: usize,
    /// 0x0188 result, `None` before the first answer.
    #[hidden_element]
    pub refining_result: Option<(u16, u16)>,

    // UIGradeEnchantWnd (0xAB2D00).
    pub grade_open: bool,
    #[hidden_element]
    pub grade_index: Option<InventoryIndex>,
    pub grade_name: String,
    pub grade_chance: i32,
    pub grade_blessing_item: i32,
    pub grade_blessing_owned: i32,
    pub grade_blessing_max: i32,
    pub grade_blessing_use: i32,
    pub grade_protect_item: i32,
    pub grade_protect_amount: i32,
    pub grade_protect_use: bool,
    #[hidden_element]
    pub grade_rows: Vec<MaterialRow>,
    pub grade_choice: usize,
    /// 0x0B5D (grade, result).
    #[hidden_element]
    pub grade_result: Option<(i16, i32)>,

    // UIEnchantWnd (0x8D2A70), opened by ZC_UI_OPEN type 10 with the client lua group.
    pub enchant_open: bool,
    pub enchant_group: u64,
    #[hidden_element]
    pub enchant_index: Option<InventoryIndex>,
    pub enchant_name: String,
    /// 0x0B9F (message id, item id).
    #[hidden_element]
    pub enchant_response: Option<(i32, u32)>,
    /// [+0xB0] of the exe window: 0 Normal, 1 Perfect, 2 Upgrade, 3 Reset.
    pub enchant_tab: u8,
    /// Table[group] of the client lua.
    #[hidden_element]
    pub enchant_data: Option<EnchantGroup>,
    #[hidden_element]
    pub enchant_candidates: Vec<EnchantCandidate>,
    /// The enchants (item ids) in the four slots of the chosen item.
    #[hidden_element]
    pub enchant_cards: [u32; 4],
    #[hidden_element]
    pub enchant_pick_slot: Option<u8>,
    #[hidden_element]
    pub enchant_pick_option: Option<usize>,
    pub enchant_scroll: usize,
    /// The 0x0B9F answer as the window shows it (msgstringtable text).
    pub enchant_message: String,
    // UIItemReformWnd (0x8E3AE0).
    pub reform_open: bool,
    pub reform_item: u32,
    #[hidden_element]
    pub reform_index: Option<InventoryIndex>,
    pub reform_name: String,
    #[hidden_element]
    pub reform_result: Option<(u16, u8)>,

    // UILapineBoxWnd (0x8E68F0) and UILapineUpgradeBoxWnd (0x8EAFA0).
    pub laphine_open: bool,
    pub laphine_item: u32,
    #[hidden_element]
    pub laphine_picked: Vec<(InventoryIndex, u16)>,
    #[hidden_element]
    pub laphine_names: Vec<String>,
    pub laphine_upgrade_open: bool,
    pub laphine_upgrade_item: u32,
    #[hidden_element]
    pub laphine_upgrade_index: Option<InventoryIndex>,
    pub laphine_name: String,
    #[hidden_element]
    pub laphine_result: Option<i32>,

    // The list window (repair 0x0B65, weapon 0x0221, crafting lists, equipment pickers).
    #[hidden_element]
    pub list_kind: Option<ListKind>,
    pub list_scroll: usize,
    #[hidden_element]
    pub list_rows: Vec<ListRow>,
    /// The inventory indices of the equipment pickers (same order as the rows).
    #[hidden_element]
    pub list_indices: Vec<InventoryIndex>,
    #[hidden_element]
    pub repair_entries: Vec<RepairEntry>,
    #[hidden_element]
    pub weapon_entries: Vec<WeaponRefineEntry>,
    #[hidden_element]
    pub makable_entries: Vec<MakableEntry>,
    #[hidden_element]
    pub making_ids: Vec<ItemId>,
    pub making_kind: u16,
    /// The last result line, for the tools (`kg_refine state`).
    pub last_result: String,
}

impl RefineState {
    /// The slot the next Normal / Perfect enchant fills (the server's Order rule), or for the Upgrade tab the first one holding an enchant.
    pub fn enchant_default_slot(&self) -> Option<u8> {
        let order: Vec<u8> = self.enchant_data.as_ref().map(|data| data.order.clone()).unwrap_or_else(|| vec![3, 2, 1, 0]);
        let filled = |slot: &u8| self.enchant_cards.get(usize::from(*slot)).copied().unwrap_or(0) != 0;
        match self.enchant_tab {
            2 => order.iter().copied().find(filled),
            _ => order.iter().copied().find(|slot| !filled(slot)),
        }
    }
}
