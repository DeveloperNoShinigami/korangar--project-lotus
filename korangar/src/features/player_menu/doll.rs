//! The doll of the viewed equipment window: which worn items show on it, per tab. Exe facts:
//! work/phase2/exe-facts/player-menu.md (viewed doll: handler 0x7BCA00, slot lists 0x855360 / 0x877000, window data fill
//! 0x5AB940, doll ctor 0xAAF4C0).
//!
//! Every item record of 0x0B37 goes into the General list (tab 0) or, when its wear mask is in the costume / shadow set
//! (0x883A80), into the Costume list (tab 1). The mask is folded (0x84D9C0) and each bit 0 .. 9 of the folded mask is a
//! slot (0x84DAC0). The doll reads slot 8 (top headgear), 9 (middle), 0 (lower) and 2 (robe) of the active tab's list,
//! each the view sprite id of the record (+0x25). It has no weapon or shield input.

/// The view sprite ids that reach the doll constructor (0 = none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DollSlots {
    /// Slot 0 (doll +0x1C, accessory key 5).
    pub lower: u16,
    /// Slot 8 (doll +0x1E, key 4).
    pub top: u16,
    /// Slot 9 (doll +0x20, key 3).
    pub middle: u16,
    /// Slot 2 (doll +0x24, key 6).
    pub robe: u16,
}

/// 0x883A80: the wear masks that go to the Costume list.
const COSTUME_MASKS: [u32; 15] = [
    0x400, 0x800, 0xC00, 0x1000, 0x1400, 0x1800, 0x1C00, 0x2000, 0x4000, 0x10000, 0x20000, 0x40000, 0x80000, 0x100000, 0x200000,
];

/// 0x883A80.
pub fn is_costume_mask(mask: u32) -> bool {
    COSTUME_MASKS.contains(&mask)
}

/// 0x84D9C0: a costume / shadow mask to the mask of the slots it occupies; any other mask is unchanged.
pub fn fold(mask: u32) -> u32 {
    match mask {
        0x400 => 0x100,
        0x800 => 0x200,
        0xC00 => 0x300,
        0x1000 => 0x1,
        0x1400 => 0x101,
        0x1800 => 0x201,
        0x1C00 => 0x301,
        0x2000 => 0x4,
        0x4000 | 0x20000 => 0x2,
        0x10000 => 0x10,
        0x40000 => 0x20,
        0x80000 => 0x40,
        0x100000 => 0x8,
        0x200000 => 0x80,
        other => other,
    }
}

/// What the doll shows for `tab` from the records `(wear mask rec+0x0B, view sprite rec+0x25)` in packet order. A later
/// record in the same slot replaces the earlier one (0x84E6D0 stores into the slot).
pub fn doll_slots(records: &[(u32, u16)], tab: usize) -> DollSlots {
    let mut slots = [0u16; 10];
    for &(mask, sprite) in records {
        if is_costume_mask(mask) != (tab == 1) {
            continue;
        }
        // 0x84DAC0: bits 0 .. 9 of the folded mask are the slot indexes (bit 15, the ammunition slot 0xF, is not drawn).
        let folded = fold(mask);
        for (slot, value) in slots.iter_mut().enumerate() {
            if folded & (1 << slot) != 0 {
                *value = sprite;
            }
        }
    }
    // 0x5ABA4C-0x5ABB37: slot 8 as it is; slot 9 only when it differs from slot 8, slot 0 only when it differs from both.
    let (top, middle, lower) = (slots[8], slots[9], slots[0]);
    DollSlots {
        lower: if lower != top && lower != middle { lower } else { 0 },
        top,
        middle: if middle != top { middle } else { 0 },
        robe: slots[2],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_table_of_0x84d9c0() {
        assert_eq!([0x400, 0x800, 0xC00, 0x1000, 0x1400, 0x1800, 0x1C00].map(fold), [0x100, 0x200, 0x300, 0x1, 0x101, 0x201, 0x301]);
        assert_eq!([0x2000, 0x4000, 0x20000, 0x10000, 0x40000, 0x80000, 0x100000, 0x200000].map(fold), [0x4, 0x2, 0x2, 0x10, 0x20, 0x40, 0x8, 0x80]);
        // Anything else stays as it is: the plain headgear masks and the weapon mask.
        assert_eq!([0x1, 0x100, 0x200, 0x4, 0x2].map(fold), [0x1, 0x100, 0x200, 0x4, 0x2]);
    }

    #[test]
    fn the_costume_set_is_the_exe_list() {
        for mask in COSTUME_MASKS {
            assert!(is_costume_mask(mask));
        }
        for mask in [0x1, 0x2, 0x4, 0x100, 0x200, 0x301, 0x8000] {
            assert!(!is_costume_mask(mask));
        }
    }

    #[test]
    fn general_tab_takes_the_plain_masks() {
        // top headgear 0x100, middle 0x200, lower 0x1, garment 0x4; a weapon (0x2) never reaches the doll.
        let records = [(0x100, 11), (0x200, 12), (0x1, 13), (0x4, 14), (0x2, 99), (0x20, 98)];
        assert_eq!(doll_slots(&records, 0), DollSlots { lower: 13, top: 11, middle: 12, robe: 14 });
        // The Costume tab holds none of them.
        assert_eq!(doll_slots(&records, 1), DollSlots::default());
    }

    #[test]
    fn costume_tab_folds_its_masks() {
        // costume top 0x400 -> slot 8, costume middle 0x800 -> slot 9, costume lower 0x1000 -> slot 0, costume garment
        // 0x2000 -> slot 2.
        let records = [(0x400, 21), (0x800, 22), (0x1000, 23), (0x2000, 24), (0x100, 5)];
        assert_eq!(doll_slots(&records, 1), DollSlots { lower: 23, top: 21, middle: 22, robe: 24 });
        assert_eq!(doll_slots(&records, 0), DollSlots { lower: 0, top: 5, middle: 0, robe: 0 });
    }

    #[test]
    fn a_multi_slot_mask_fills_each_slot_and_duplicates_drop() {
        // 0x301 (lower + top + middle in one item) puts the same sprite in slots 0, 8 and 9: the doll shows it once.
        assert_eq!(doll_slots(&[(0x301, 7)], 0), DollSlots { lower: 0, top: 7, middle: 0, robe: 0 });
        // Top and lower equal: the lower one drops. Middle equal to top: the middle one drops.
        assert_eq!(doll_slots(&[(0x100, 8), (0x1, 8)], 0), DollSlots { lower: 0, top: 8, middle: 0, robe: 0 });
        assert_eq!(doll_slots(&[(0x100, 8), (0x200, 8)], 0), DollSlots { lower: 0, top: 8, middle: 0, robe: 0 });
        // A lower item equal to the middle one drops as well.
        assert_eq!(doll_slots(&[(0x200, 9), (0x1, 9)], 0), DollSlots { lower: 0, top: 0, middle: 9, robe: 0 });
    }

    #[test]
    fn a_later_record_replaces_the_slot() {
        assert_eq!(doll_slots(&[(0x100, 1), (0x100, 2)], 0).top, 2);
    }
}
