//! Input events of the refine windows (button ids and handlers of kro_c1.exe in the comments) and the functions that open
//! them (MakeWindow ids: refine class UIRefiningWnd 0xAC15C0, grade 0xAB2D00, enchant 0x15B, reform 0x15C, Laphine 0x122,
//! upgrade 0x12E, repair 0x6B, weapon refine 0x6F, making arrow 0x5E).

use ragnarok_packets::{InventoryIndex, ItemId, LaphineMaterial, RepairEntry};

use super::data::load_enchant_group;
use super::state::{EnchantCandidate, ListKind, ListRow, RefineStatePathExt};
use super::windows::{
    EnchantWindow, GradeWindow, LaphineUpgradeWindow, LaphineWindow, RefineListWindow, RefiningWindow, ReformWindow,
};
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// An event of a refine window (`InputEvent::Refine`).
#[derive(Clone, Debug)]
pub enum RefineInput {
    /// Equipment chosen in the refine window: 0x0AA1 (stage 0 -> waits for 0x0AA2).
    RefiningSelect(InventoryIndex),
    /// A material slot (`slot_select_blue`).
    RefiningMaterial(usize),
    /// The Blacksmith's Blessing toggle.
    RefiningBlessing,
    /// The refine button (BtnRefining): 0x0AA3.
    RefiningStart,
    /// The Return button of the result stages: back to the wait stage (a new equipment).
    RefiningReturn,
    /// The Again button of the result stages: the same equipment, ready stage (0x0AA1 again).
    RefiningAgain,
    /// Close (title close, or the window closing): 0x0AA4.
    RefiningClose,

    GradeSelect(InventoryIndex),
    GradeMaterial(usize),
    /// Blessing count up / down (`btn_chance_up` / `btn_chance_down`).
    GradeBlessing { up: bool },
    /// `btn_unbroken`: the protection item.
    GradeProtect,
    GradeStart,
    GradeClose,

    EnchantSelect(InventoryIndex),
    EnchantRandom,
    EnchantPerfect { item_id: ItemId },
    EnchantUpgrade { slot: i16 },
    EnchantReset,
    /// A tab of the window (Normal / Perfect / Upgrade / Reset).
    EnchantTab(u8),
    /// A socket of the item.
    EnchantPickSlot(u8),
    /// A row of the option list (Perfect tab).
    EnchantPickOption(usize),
    /// The mouse wheel over the option list: rows up (negative) or down.
    EnchantScroll(i32),
    /// The big button: the packet of the tab (0x0B9B / 0x0B9C / 0x0B9D / 0x0B9E).
    EnchantGo,
    EnchantClose,

    ReformSelect(InventoryIndex),
    ReformStart,
    ReformClose,

    LaphineAdd { index: InventoryIndex, amount: u16 },
    LaphineClear,
    /// The `btn_moveitem` button: the inventory list the materials are taken from.
    LaphinePicker,
    /// A row of the material list: take it out again.
    LaphineRemove(usize),
    LaphineMake,
    LaphineClose,
    UpgradeSelect(InventoryIndex),
    UpgradeStart,
    UpgradeClose,

    /// A row of the list window.
    ListPick(usize),
    ListScroll(i32),
    ListClose,
}

impl Client {
    /// Rows of the inventory equipment (equippable items) for the picker lists.
    fn refine_equipment_rows(&self) -> (Vec<ListRow>, Vec<InventoryIndex>) {
        let items = self.client_state.follow(client_state().inventory().items());
        let mut rows = Vec::new();
        let mut indices = Vec::new();
        for item in items.iter() {
            if let korangar_networking::InventoryItemDetails::Equippable { refinement_level, .. } = &item.details {
                rows.push(ListRow {
                    name: format!("+{} {}", refinement_level, self.refine_inventory_name(item.index)),
                    detail: String::new(),
                });
                indices.push(item.index);
            }
        }
        (rows, indices)
    }

    /// Every inventory item that is not worn: the Laphine material list (the exe takes the items by drag).
    fn refine_unequipped_rows(&self) -> (Vec<ListRow>, Vec<InventoryIndex>) {
        let items = self.client_state.follow(client_state().inventory().items());
        let mut rows = Vec::new();
        let mut indices = Vec::new();
        for item in items.iter() {
            let (korangar_networking::InventoryItemDetails::Regular { equipped_position, .. }
            | korangar_networking::InventoryItemDetails::Equippable { equipped_position, .. }) = &item.details;
            if equipped_position.bits() == 0 {
                rows.push(ListRow {
                    name: self.refine_inventory_name(item.index),
                    detail: String::new(),
                });
                indices.push(item.index);
            }
        }
        (rows, indices)
    }

    pub(crate) fn open_refine_list(&mut self, kind: ListKind, rows: Vec<ListRow>, indices: Vec<InventoryIndex>) {
        let title = match kind {
            ListKind::Repair => self.msg_text(812),
            ListKind::Weapon => self.msg_text(910),
            _ => self.msg_text(2942),
        };
        let refine = self.client_state.follow_mut(client_state().refine());
        refine.list_kind = Some(kind);
        refine.list_rows = rows;
        refine.list_scroll = 0;
        refine.list_indices = indices;
        self.interface.close_window_with_class(WindowClass::RefineList);
        self.interface.open_window(RefineListWindow { title });
    }

    /// MakeWindow of UIRefiningWnd (0xAC15C0): the wait stage and the equipment picker.
    pub(crate) fn open_refining_window(&mut self) {
        let refine = self.client_state.follow_mut(client_state().refine());
        refine.refining_open = true;
        refine.refining_stage = 0;
        refine.refining_index = None;
        refine.refining_rows.clear();
        refine.refining_use_blessing = false;
        refine.refining_result = None;
        self.interface.close_window_with_class(WindowClass::Refining);
        let texts = [2973, 2975, 3713, 3712, 2969].map(|id| self.msg_text(id));
        self.interface.open_window(RefiningWindow { texts });
        let (rows, indices) = self.refine_equipment_rows();
        self.open_refine_list(ListKind::PickRefine, rows, indices);
    }

    /// MakeWindow of UIGradeEnchantWnd (0xAB2D00).
    pub(crate) fn open_grade_window(&mut self) {
        let refine = self.client_state.follow_mut(client_state().refine());
        let first = !refine.grade_open;
        refine.grade_open = true;
        if first {
            refine.grade_index = None;
            refine.grade_rows.clear();
        }
        if !self.interface.is_window_with_class_open(WindowClass::GradeEnchant) {
            let texts = [3712, 3713, 3721].map(|id| self.msg_text(id)).to_vec();
            self.interface.open_window(GradeWindow { texts });
        }
        if self.client_state.follow(client_state().refine().grade_index()).is_none() {
            let (rows, indices) = self.refine_equipment_rows();
            self.open_refine_list(ListKind::PickGrade, rows, indices);
        }
    }

    /// ZC_UI_OPEN type 10: the enchant window with the client lua group (MakeWindow 0x15B).
    pub(crate) fn open_enchant_window(&mut self, group: u64) {
        let refine = self.client_state.follow_mut(client_state().refine());
        refine.enchant_open = true;
        refine.enchant_group = group;
        refine.enchant_index = None;
        refine.enchant_response = None;
        refine.enchant_message.clear();
        refine.enchant_tab = 0;
        refine.enchant_pick_slot = None;
        refine.enchant_pick_option = None;
        refine.enchant_scroll = 0;
        refine.enchant_cards = [0; 4];
        // Table[group] of the client lua, with the display names of its items.
        let data = load_enchant_group(&self.game_file_loader, group).map(|mut data| {
            for (aegis, id) in &data.ids {
                data.names.insert(aegis.clone(), self.refine_item_name(ItemId(*id)));
            }
            data
        });
        let candidates = self.enchant_candidates(data.as_ref());
        let refine = self.client_state.follow_mut(client_state().refine());
        refine.enchant_data = data;
        refine.enchant_candidates = candidates;
        self.interface.close_window_with_class(WindowClass::Enchant);
        // 0xEF9..0xEFC the tabs (msgs 3833-3836), 0xEFE..0xF01 the button of each tab (3838-3841).
        let texts = [3833, 3834, 3835, 3836, 3838, 3839, 3840, 3841].map(|id| self.msg_text(id)).to_vec();
        self.interface.open_window(EnchantWindow { texts });
    }

    /// The unworn equipment the window can take: the items of the group's TargetItemTbl with the minimum refine (every
    /// unworn equipment when the lua is missing, the server checks anyway).
    fn enchant_candidates(&self, data: Option<&super::data::EnchantGroup>) -> Vec<EnchantCandidate> {
        let items = self.client_state.follow(client_state().inventory().items());
        let mut rows = Vec::new();
        for item in items.iter() {
            let korangar_networking::InventoryItemDetails::Equippable {
                refinement_level,
                equipped_position,
                ..
            } = &item.details
            else {
                continue;
            };
            if equipped_position.bits() != 0 {
                continue;
            }
            if let Some(data) = data {
                let wanted = data.targets.iter().any(|name| data.ids.get(name) == Some(&item.item_id.0));
                if !wanted || *refinement_level < data.min_refine {
                    continue;
                }
            }
            rows.push(EnchantCandidate {
                index: item.index,
                name: self.refine_inventory_name(item.index),
                refine: *refinement_level,
                cards: item.slot,
            });
        }
        rows
    }

    /// MakeWindow 0x15C (0x8E3AE0).
    pub(crate) fn open_reform_window(&mut self, item_id: ItemId) {
        let refine = self.client_state.follow_mut(client_state().refine());
        refine.reform_open = true;
        refine.reform_item = item_id.0;
        refine.reform_index = None;
        refine.reform_result = None;
        self.interface.close_window_with_class(WindowClass::ItemReform);
        let texts = [218, 3847, 3849].map(|id| self.msg_text(id)).to_vec();
        self.interface.open_window(ReformWindow { texts });
        let (rows, indices) = self.refine_equipment_rows();
        self.open_refine_list(ListKind::PickReform, rows, indices);
    }

    /// MakeWindow 0x122 (0x8E68F0).
    pub(crate) fn open_laphine_window(&mut self, item_id: ItemId) {
        let refine = self.client_state.follow_mut(client_state().refine());
        refine.laphine_open = true;
        refine.laphine_item = item_id.0;
        refine.laphine_picked.clear();
        refine.laphine_names.clear();
        refine.laphine_result = None;
        self.interface.close_window_with_class(WindowClass::Laphine);
        let texts = [218, 3847].map(|id| self.msg_text(id)).to_vec();
        self.interface.open_window(LaphineWindow { texts });
    }

    /// MakeWindow 0x12E (0x8EAFA0).
    pub(crate) fn open_laphine_upgrade_window(&mut self, item_id: ItemId) {
        let refine = self.client_state.follow_mut(client_state().refine());
        refine.laphine_upgrade_open = true;
        refine.laphine_upgrade_item = item_id.0;
        refine.laphine_upgrade_index = None;
        refine.laphine_result = None;
        self.interface.close_window_with_class(WindowClass::LaphineUpgrade);
        let texts = [218, 3847].map(|id| self.msg_text(id)).to_vec();
        self.interface.open_window(LaphineUpgradeWindow { texts });
        let (rows, indices) = self.refine_equipment_rows();
        self.open_refine_list(ListKind::PickUpgrade, rows, indices);
    }

    /// Handles one `InputEvent::Refine`.
    pub(crate) fn handle_refine_input(&mut self, event: RefineInput) {
        if self.client_state.try_follow(this_entity()).is_none() {
            return;
        }
        let cards = match &event {
            RefineInput::EnchantSelect(index) => self
                .client_state
                .follow(client_state().inventory().items())
                .iter()
                .find(|item| item.index == *index)
                .map_or([0; 4], |item| item.slot),
            _ => [0; 4],
        };
        let name = match &event {
            RefineInput::EnchantSelect(index) | RefineInput::ReformSelect(index) | RefineInput::UpgradeSelect(index) | RefineInput::LaphineAdd { index, .. } => self.refine_inventory_name(*index),
            _ => String::new(),
        };
        // An item was chosen: the equipment picker window closes (it reopens on Return).
        if matches!(event, RefineInput::RefiningSelect(_) | RefineInput::GradeSelect(_) | RefineInput::EnchantSelect(_) | RefineInput::ReformSelect(_) | RefineInput::UpgradeSelect(_)) {
            self.interface.close_window_with_class(WindowClass::RefineList);
        }
        let refine = self.client_state.follow_mut(client_state().refine());
        match event {
            RefineInput::RefiningSelect(index) => {
                refine.refining_stage = 0;
                let _ = self.networking_system.refining_select_item(index);
            }
            RefineInput::RefiningMaterial(slot) => {
                if slot < refine.refining_rows.len() {
                    refine.refining_choice = slot;
                }
            }
            RefineInput::RefiningBlessing => {
                refine.refining_use_blessing = !refine.refining_use_blessing && refine.refining_blessing_owned > 0;
            }
            RefineInput::RefiningStart => {
                let (Some(index), Some(row)) = (refine.refining_index, refine.refining_rows.get(refine.refining_choice)) else {
                    return;
                };
                let blessing = u8::from(refine.refining_use_blessing);
                let item_id = row.item_id;
                // [+0xA4] 1 -> 2: the process animation until 0x0188.
                refine.refining_stage = 2;
                let _ = self.networking_system.refining_request(index, item_id, blessing);
            }
            RefineInput::RefiningReturn => {
                refine.refining_stage = 0;
                refine.refining_index = None;
                refine.refining_rows.clear();
                let (rows, indices) = self.refine_equipment_rows();
                self.open_refine_list(ListKind::PickRefine, rows, indices);
            }
            RefineInput::RefiningAgain => {
                if let Some(index) = refine.refining_index {
                    refine.refining_stage = 0;
                    let _ = self.networking_system.refining_select_item(index);
                }
            }
            RefineInput::RefiningClose => {
                refine.refining_open = false;
                self.interface.close_window_with_class(WindowClass::Refining);
                self.interface.close_window_with_class(WindowClass::RefineList);
                let _ = self.networking_system.refining_close();
            }

            RefineInput::GradeSelect(index) => {
                let _ = self.networking_system.grade_select(index);
            }
            RefineInput::GradeMaterial(slot) => {
                if slot < refine.grade_rows.len() {
                    refine.grade_choice = slot;
                }
            }
            RefineInput::GradeBlessing { up } => {
                let limit = refine.grade_blessing_max.min(refine.grade_blessing_owned);
                refine.grade_blessing_use = match up {
                    true => (refine.grade_blessing_use + 1).min(limit),
                    false => (refine.grade_blessing_use - 1).max(0),
                };
            }
            RefineInput::GradeProtect => {
                refine.grade_protect_use = !refine.grade_protect_use;
            }
            RefineInput::GradeStart => {
                let Some(index) = refine.grade_index else { return };
                let blessing_use = refine.grade_blessing_use;
                let protect = refine.grade_protect_use;
                let choice = refine.grade_choice as i32;
                let _ = self
                    .networking_system
                    .grade_request(index, choice, u8::from(blessing_use > 0), blessing_use, u8::from(protect));
            }
            RefineInput::GradeClose => {
                refine.grade_open = false;
                refine.grade_index = None;
                self.interface.close_window_with_class(WindowClass::GradeEnchant);
                self.interface.close_window_with_class(WindowClass::RefineList);
                let _ = self.networking_system.grade_close();
            }

            RefineInput::EnchantSelect(index) => {
                refine.enchant_index = Some(index);
                refine.enchant_name = name;
                refine.enchant_cards = cards;
                refine.enchant_pick_option = None;
                refine.enchant_scroll = 0;
                refine.enchant_message.clear();
                refine.enchant_pick_slot = refine.enchant_default_slot();
            }
            RefineInput::EnchantTab(tab) => {
                refine.enchant_tab = tab.min(3);
                refine.enchant_pick_option = None;
                refine.enchant_scroll = 0;
                refine.enchant_pick_slot = refine.enchant_default_slot();
            }
            RefineInput::EnchantPickSlot(slot) => {
                refine.enchant_pick_slot = Some(slot);
                refine.enchant_pick_option = None;
                refine.enchant_scroll = 0;
            }
            RefineInput::EnchantPickOption(row) => refine.enchant_pick_option = Some(row),
            RefineInput::EnchantScroll(rows) => refine.enchant_scroll = refine.enchant_scroll.saturating_add_signed(rows as isize),
            RefineInput::EnchantGo => {
                let Some(index) = refine.enchant_index else { return };
                let group = refine.enchant_group;
                match refine.enchant_tab {
                    0 => {
                        let _ = self.networking_system.enchant_random(group, index);
                    }
                    1 => {
                        let perfect = refine.enchant_data.as_ref().and_then(|data| {
                            let slot = data.slots.get(&refine.enchant_pick_slot?)?;
                            data.ids.get(&slot.perfect.get(refine.enchant_pick_option?)?.item).copied()
                        });
                        if let Some(item_id) = perfect {
                            let _ = self.networking_system.enchant_perfect(group, index, ItemId(item_id));
                        }
                    }
                    2 => {
                        if let Some(slot) = refine.enchant_pick_slot {
                            let _ = self.networking_system.enchant_upgrade(group, index, i16::from(slot));
                        }
                    }
                    _ => {
                        let _ = self.networking_system.enchant_reset(group, index);
                    }
                }
            }
            RefineInput::EnchantRandom => {
                if let Some(index) = refine.enchant_index {
                    let _ = self.networking_system.enchant_random(refine.enchant_group, index);
                }
            }
            RefineInput::EnchantPerfect { item_id } => {
                if let Some(index) = refine.enchant_index {
                    let _ = self.networking_system.enchant_perfect(refine.enchant_group, index, item_id);
                }
            }
            RefineInput::EnchantUpgrade { slot } => {
                if let Some(index) = refine.enchant_index {
                    let _ = self.networking_system.enchant_upgrade(refine.enchant_group, index, slot);
                }
            }
            RefineInput::EnchantReset => {
                if let Some(index) = refine.enchant_index {
                    let _ = self.networking_system.enchant_reset(refine.enchant_group, index);
                }
            }
            RefineInput::EnchantClose => {
                refine.enchant_open = false;
                self.interface.close_window_with_class(WindowClass::Enchant);
                self.interface.close_window_with_class(WindowClass::RefineList);
                let _ = self.networking_system.enchant_close();
            }

            RefineInput::ReformSelect(index) => {
                refine.reform_index = Some(index);
                refine.reform_name = name;
            }
            RefineInput::ReformStart => {
                if let Some(index) = refine.reform_index {
                    let item_id = ItemId(refine.reform_item);
                    let _ = self.networking_system.reform_request(item_id, index);
                }
            }
            RefineInput::ReformClose => {
                refine.reform_open = false;
                self.interface.close_window_with_class(WindowClass::ItemReform);
                self.interface.close_window_with_class(WindowClass::RefineList);
                let _ = self.networking_system.reform_close();
            }

            RefineInput::LaphineAdd { index, amount } => match refine.laphine_picked.iter_mut().find(|(known, _)| *known == index) {
                Some(slot) => slot.1 = amount,
                None => {
                    refine.laphine_picked.push((index, amount));
                    refine.laphine_names.push(name);
                }
            },
            RefineInput::LaphineClear => {
                refine.laphine_picked.clear();
                refine.laphine_names.clear();
            }
            RefineInput::LaphineRemove(row) => {
                if row < refine.laphine_picked.len() {
                    refine.laphine_picked.remove(row);
                    if row < refine.laphine_names.len() {
                        refine.laphine_names.remove(row);
                    }
                }
            }
            RefineInput::LaphinePicker => {
                let (rows, indices) = self.refine_unequipped_rows();
                self.open_refine_list(ListKind::PickLaphine, rows, indices);
            }
            RefineInput::LaphineMake => {
                let item_id = ItemId(refine.laphine_item);
                let materials: Vec<LaphineMaterial> = refine
                    .laphine_picked
                    .iter()
                    .map(|(index, amount)| LaphineMaterial { index: *index, amount: *amount })
                    .collect();
                let _ = self.networking_system.laphine_synthesis_request(item_id, materials);
            }
            RefineInput::LaphineClose => {
                refine.laphine_open = false;
                self.interface.close_window_with_class(WindowClass::Laphine);
                let _ = self.networking_system.laphine_synthesis_close();
            }
            RefineInput::UpgradeSelect(index) => {
                refine.laphine_upgrade_index = Some(index);
                refine.laphine_name = name;
            }
            RefineInput::UpgradeStart => {
                if let Some(index) = refine.laphine_upgrade_index {
                    let item_id = ItemId(refine.laphine_upgrade_item);
                    let _ = self.networking_system.laphine_upgrade_request(item_id, index);
                }
            }
            RefineInput::UpgradeClose => {
                refine.laphine_upgrade_open = false;
                self.interface.close_window_with_class(WindowClass::LaphineUpgrade);
                self.interface.close_window_with_class(WindowClass::RefineList);
                let _ = self.networking_system.laphine_upgrade_close();
            }

            RefineInput::ListPick(row) => self.refine_list_pick(row),
            RefineInput::ListScroll(rows) => refine.list_scroll = refine.list_scroll.saturating_add_signed(rows as isize).min(refine.list_rows.len().saturating_sub(1)),
            RefineInput::ListClose => {
                // 0x0B66 cancel form (kro_c1.exe 0x791A21: header + 0xFFFF): the server drops its pending Repair Weapon menu.
                if self.client_state.follow(client_state().refine().list_kind()) == &Some(ListKind::Repair) {
                    let cancel = RepairEntry { index: InventoryIndex(0xFFFD), item_id: ItemId(0), cards: [0; 4], refine: 0, grade: 0 };
                    let _ = self.networking_system.repair_request(cancel);
                }
                self.interface.close_window_with_class(WindowClass::RefineList);
            }
        }
    }

    /// A row of the list window was chosen.
    fn refine_list_pick(&mut self, row: usize) {
        let refine = self.client_state.follow_mut(client_state().refine());
        let Some(kind) = refine.list_kind else { return };
        let picked = refine.list_indices.get(row).copied();
        match kind {
            ListKind::PickRefine => {
                if let Some(index) = picked {
                    self.handle_refine_input(RefineInput::RefiningSelect(index));
                }
            }
            ListKind::PickGrade => {
                if let Some(index) = picked {
                    self.handle_refine_input(RefineInput::GradeSelect(index));
                }
            }
            ListKind::PickReform => {
                let enchant = refine.enchant_open;
                if let Some(index) = picked {
                    self.handle_refine_input(match enchant {
                        true => RefineInput::EnchantSelect(index),
                        false => RefineInput::ReformSelect(index),
                    });
                }
            }
            ListKind::PickUpgrade => {
                if let Some(index) = picked {
                    self.handle_refine_input(RefineInput::UpgradeSelect(index));
                }
            }
            ListKind::PickLaphine => {
                if let Some(index) = picked {
                    // Every add path of the exe (drop 0x8E67F0, the add button 0x1F1) calls AddItem 0x8E9050 with the whole stack count, no prompt.
                    let amount = self
                        .client_state
                        .follow(client_state().inventory().items())
                        .iter()
                        .find(|item| item.index == index)
                        .map_or(1, |item| match &item.details {
                            korangar_networking::InventoryItemDetails::Regular { amount, .. } => *amount,
                            korangar_networking::InventoryItemDetails::Equippable { .. } => 1,
                        });
                    self.handle_refine_input(RefineInput::LaphineAdd { index, amount: amount.max(1) });
                }
            }
            // 0x0B66: the whole REPAIRITEM_INFO2 entry goes back.
            ListKind::Repair => {
                if let Some(entry) = refine.repair_entries.get(row).cloned() {
                    let _ = self.networking_system.repair_request(entry);
                }
            }
            // 0x0222 carries the wire index (InventoryIndex holds it minus 2, the packet field is a plain u32).
            ListKind::Weapon => {
                if let Some(entry) = refine.weapon_entries.get(row) {
                    let _ = self.networking_system.weapon_refine_request(u32::from(entry.index.0) + 2);
                }
            }
            ListKind::Makable => {
                if let Some(entry) = refine.makable_entries.get(row) {
                    let _ = self.networking_system.make_item_request(entry.item_id, entry.materials);
                }
            }
            ListKind::Arrow => {
                if let Some(id) = refine.making_ids.get(row).copied() {
                    let _ = self.networking_system.making_arrow_request(id);
                }
            }
            ListKind::Making => {
                let making_kind = refine.making_kind;
                if let Some(id) = refine.making_ids.get(row).copied() {
                    let _ = self.networking_system.making_item_request(making_kind, id);
                }
            }
        }
        // The equipment pickers close once an item is chosen (they reopen on Return); the Laphine picker takes several items.
        if matches!(kind, ListKind::PickRefine | ListKind::PickGrade | ListKind::PickReform | ListKind::PickUpgrade) && picked.is_some() {
            self.interface.close_window_with_class(WindowClass::RefineList);
        }
        // The server lists close on the answer.
        if matches!(kind, ListKind::Repair | ListKind::Weapon | ListKind::Makable | ListKind::Arrow | ListKind::Making) {
            self.interface.close_window_with_class(WindowClass::RefineList);
        }
    }
}
