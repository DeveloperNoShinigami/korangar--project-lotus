use korangar_interface::element::StateElement;
use korangar_networking::NetworkingSystem;
use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{HotbarSlot, HotbarTab, HotkeyData, HotkeyType};
use rust_state::RustState;

use crate::state::skills::LearnableSkill;

/// Rows of the original shortcut bar (F12 cycles them).
pub const HOTBAR_ROWS: usize = 4;
/// Slots per row (F1-F9).
pub const HOTBAR_COLUMNS: usize = 9;
pub const HOTBAR_SLOTS: usize = HOTBAR_ROWS * HOTBAR_COLUMNS;

/// The shortcut bar: 4 rows of 9 slots, numbered row * 9 + column like the
/// original client and the server's hotkey tab 0.
#[derive(RustState, StateElement)]
pub struct Hotbar {
    skills: [Option<LearnableSkill>; HOTBAR_SLOTS],
    /// Row that F1-F9 trigger (0..HOTBAR_ROWS, F12 cycles it).
    active_row: usize,
    /// Rows the shortcut bar shows (1..=HOTBAR_ROWS).
    visible_rows: usize,
}

impl Default for Hotbar {
    fn default() -> Self {
        Self {
            skills: std::array::from_fn(|_| None),
            active_row: 0,
            // R16 (2022 client after game start) shows two rows.
            visible_rows: 2,
        }
    }
}

impl Hotbar {
    /// Absolute slot of column `column` (0..9) in the active row.
    pub fn active_slot(&self, column: usize) -> HotbarSlot {
        HotbarSlot((self.active_row * HOTBAR_COLUMNS + column) as u16)
    }

    /// Ctrl+F12 (exe 0x63F31D, MSI_HK_SHORTCUTWND_ROTATE): next row, wrapping after the last one.
    pub fn cycle_row(&mut self) {
        self.active_row = (self.active_row + 1) % HOTBAR_ROWS;
    }

    /// The row saved by the server (0x0B20 rotate); out of range values fall back to the first row.
    pub fn set_active_row(&mut self, row: usize) {
        self.active_row = if row < HOTBAR_ROWS { row } else { 0 };
    }

    /// F12 on a shown bar (exe 0x5DC7C8, shortcut button 0xD0): one row more; past the last row it is back to one
    /// row and the bar hides (returns true).
    pub fn step_visible_rows(&mut self) -> bool {
        self.visible_rows += 1;
        let hide = self.visible_rows > HOTBAR_ROWS;
        if hide {
            self.visible_rows = 1;
        }
        hide
    }

    /// `delta` +1 / -1 rows shown, clamped to 1..=HOTBAR_ROWS.
    pub fn change_visible_rows(&mut self, delta: isize) {
        self.visible_rows = self.visible_rows.saturating_add_signed(delta).clamp(1, HOTBAR_ROWS);
    }

    /// Set the slot without notifying the map server.
    pub fn set_slot(&mut self, slot: HotbarSlot, skill: LearnableSkill) {
        self.skills[slot.0 as usize] = Some(skill);
    }

    /// Update the slot and notify the map server.
    pub fn update_slot<Callback>(&mut self, networking_system: &mut NetworkingSystem<Callback>, slot: HotbarSlot, skill: LearnableSkill)
    where
        Callback: PacketCallback + Send,
    {
        let _ = networking_system.set_hotkey_data(HotbarTab(0), slot, HotkeyData {
            hotkey_type: HotkeyType::Skill,
            item_or_skill_id: skill.skill_id.0 as u32,
            quantity_or_skill_level: skill.maximum_level.0,
        });

        self.skills[slot.0 as usize] = Some(skill);
    }

    /// Swap two slots in the hotbar and notify the map server.
    pub fn swap_slot<Callback>(
        &mut self,
        networking_system: &mut NetworkingSystem<Callback>,
        source_slot: HotbarSlot,
        destination_slot: HotbarSlot,
    ) where
        Callback: PacketCallback + Send,
    {
        if source_slot != destination_slot {
            let first = self.skills[source_slot.0 as usize].take();
            let second = self.skills[destination_slot.0 as usize].take();

            let first_data = first
                .as_ref()
                .map(|skill| HotkeyData {
                    hotkey_type: HotkeyType::Skill,
                    item_or_skill_id: skill.skill_id.0 as u32,
                    quantity_or_skill_level: skill.maximum_level.0,
                })
                .unwrap_or(HotkeyData::UNBOUND);

            let second_data = second
                .as_ref()
                .map(|skill| HotkeyData {
                    hotkey_type: HotkeyType::Skill,
                    item_or_skill_id: skill.skill_id.0 as u32,
                    quantity_or_skill_level: skill.maximum_level.0,
                })
                .unwrap_or(HotkeyData::UNBOUND);

            let _ = networking_system.set_hotkey_data(HotbarTab(0), destination_slot, first_data);
            let _ = networking_system.set_hotkey_data(HotbarTab(0), source_slot, second_data);

            self.skills[source_slot.0 as usize] = second;
            self.skills[destination_slot.0 as usize] = first;
        }
    }

    /// Clear the slot without notifying the map server.
    pub fn unset_slot(&mut self, slot: HotbarSlot) {
        self.skills[slot.0 as usize] = None;
    }

    /// Clear the slot and notify the map server.
    pub fn clear_slot<Callback>(&mut self, networking_system: &mut NetworkingSystem<Callback>, slot: HotbarSlot)
    where
        Callback: PacketCallback + Send,
    {
        let _ = networking_system.set_hotkey_data(HotbarTab(0), slot, HotkeyData::UNBOUND);

        self.skills[slot.0 as usize] = None;
    }

    pub fn get_skill_in_slot(&self, slot: HotbarSlot) -> &Option<LearnableSkill> {
        &self.skills[slot.0 as usize]
    }

    pub fn active_row_index(&self) -> usize {
        self.active_row
    }

    pub fn visible_row_count(&self) -> usize {
        self.visible_rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_cycle_and_clamp() {
        let mut hotbar = Hotbar::default();
        assert_eq!(hotbar.active_slot(0), HotbarSlot(0));
        hotbar.cycle_row();
        assert_eq!(hotbar.active_slot(8), HotbarSlot(17));
        (0..3).for_each(|_| hotbar.cycle_row());
        assert_eq!(hotbar.active_row_index(), 0);
        hotbar.change_visible_rows(-1);
        assert_eq!(hotbar.visible_row_count(), 1);
        (0..9).for_each(|_| hotbar.change_visible_rows(1));
        assert_eq!(hotbar.visible_row_count(), HOTBAR_ROWS);
        assert!(hotbar.step_visible_rows(), "F12 past row 4 hides the bar");
        assert_eq!(hotbar.visible_row_count(), 1);
        assert!(!hotbar.step_visible_rows());
        assert_eq!(hotbar.visible_row_count(), 2);
        assert_eq!(Hotbar::default().visible_row_count(), 2);
    }
}
