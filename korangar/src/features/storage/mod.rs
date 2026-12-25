//! Kafra storage (R13/F-06, w3-r13-storage): the storage window, deposit and withdraw by drag, the tabs, the search
//! box, the sort combo, the filter windows and the count footer, after kro_c1.exe (`UIItemStoreWnd` window 0x21,
//! vtable 0xD25D98), and the guild storage log (0x09DA, `UIMerchantItemLogWnd` window 0xFD).
//!
//! - `state.rs`: [`StorageState`] (`ClientState::storage`).
//! - `network.rs`: `Client::handle_storage_event` for `NetworkEvent::Storage` (0x00F2 0x00F6 0x00F8 0x0B44 0x09DA and
//!   the storage item lists 0x0B08..0x0B0B type 2/3; 0x023A / 0x023C are ignored as in the exe).
//! - `input.rs`: [`StorageInput`] and `Client::handle_storage_input` (0x0364 0x0365 0x0193).
//! - The row names (0x5802B0) and their creator cache come from the shared `item_name` slice (one cache 0x8F1BE0).
//! - `windows/`: the storage window, its filter windows and the log window. MCP tools in `mcp/tools/storage.rs`.

mod input;
mod network;
mod state;
pub mod windows;

use std::collections::HashSet;
use std::sync::LazyLock;

use korangar_networking::{InventoryItem, InventoryItemDetails};

pub use self::input::StorageInput;
#[allow(unused_imports)]
pub use self::state::{StorageState, StorageStatePathExt};
use crate::features::item_name::{NameItem, NameSources, card_table, item_name};
use crate::interface::windows::WindowClass;
use crate::world::ResourceMetadata;

/// The filter windows (`UIItemStoreSubWnd`, ids 0x92..0x98 and 0x135), one per category of the tab control.
pub(crate) const FILTER_CLASSES: [WindowClass; 8] = [
    WindowClass::StorageFilterItem,
    WindowClass::StorageFilterCash,
    WindowClass::StorageFilterArmor,
    WindowClass::StorageFilterWeapon,
    WindowClass::StorageFilterCostume,
    WindowClass::StorageFilterAmmo,
    WindowClass::StorageFilterCard,
    WindowClass::StorageFilterEtc,
];

/// Titles of the filter windows (MakeWindow 0x635B15 / 0x635C24): msgstringtable 1465 + i for i < 4, 3151 for the
/// costume window, 1464 + i above it (the tooltips of the filter buttons are the same rows).
pub(crate) const FILTER_TITLES: [u32; 8] = [1465, 1466, 1467, 1468, 3151, 1469, 1470, 1471];

/// The sort combo (0x53E5A0, SendMsg 0x27): msgstringtable 3276 (server order), 3274 (0x621FD0: by name), 3275
/// (0x621250: by name, then reversed).
pub(crate) const SORT_TITLES: [u32; 3] = [3276, 3274, 3275];

/// Item ids with `costume = true` in `System/itemInfo_EN.lua` (the costume table 0x669E00).
static COSTUME_IDS: LazyLock<HashSet<u32>> = LazyLock::new(|| {
    crate::loaders::client_file("data\\korangar\\costume_ids.txt")
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect()
});

/// The costume flag of an item (0x669E00: map [0x1118ABC] field +0x84, set by `AddItemIsCostume`).
pub(crate) fn is_costume_id(item_id: u32) -> bool {
    COSTUME_IDS.contains(&item_id)
}

/// Tab filter (SendMsg 0x17, 0x61AB07 with table 0x61B250) on the item type `t` of the item lists: a costume shows
/// only in tab 4, which shows nothing else; 0 Item {0, 1, 2}, 1 Cash 18, 2 Armor {4, 11..=14}, 3 Weapon {5, 8, 9,
/// 15}, 5 Ammo {10, 16, 17, 19}, 6 Card 6, 7 Misc {3, 7}.
pub(crate) fn in_tab(tab: usize, item_type: u8, costume: bool) -> bool {
    if costume {
        return tab == 4;
    }
    match tab {
        0 => matches!(item_type, 0..=2),
        1 => item_type == 18,
        2 => matches!(item_type, 4 | 11..=14),
        3 => matches!(item_type, 5 | 8 | 9 | 15),
        5 => matches!(item_type, 10 | 16 | 17 | 19),
        6 => item_type == 6,
        7 => matches!(item_type, 3 | 7),
        _ => false,
    }
}

/// The amount of a stored item (1 for equipment).
pub(crate) fn amount_of(item: &InventoryItem<ResourceMetadata>) -> u32 {
    match &item.details {
        InventoryItemDetails::Regular { amount, .. } => u32::from(*amount),
        InventoryItemDetails::Equippable { .. } => 1,
    }
}

/// The grade icon of a row (OnDraw 0x60CFC5 / 0x60CA43: word item+0x90 > 0 draws
/// `grade_enchant\grade_icon%d.bmp`, 0xD209B0) for any item type: 0x0B44 stores its grade byte for every type
/// (0x7B5700 / 0x7B589D); the regular item lists carry none.
pub(crate) fn grade_icon(item: &InventoryItem<ResourceMetadata>) -> Option<String> {
    let grade = match &item.details {
        InventoryItemDetails::Equippable { enchantment_level, .. } => *enchantment_level,
        InventoryItemDetails::Regular { grade, .. } => *grade,
    };
    (grade > 0).then(|| format!("grade_icon{grade}"))
}

/// Orders `rows` like the combo: 0 keeps the server order, 1 sorts by name (std::list::sort with the byte compare
/// 0x92D360, stable), 2 sorts by name and then reverses the whole list.
pub(crate) fn sort_rows<T>(rows: &mut [T], sort: usize, name: impl Fn(&T) -> String) {
    if sort == 0 {
        return;
    }
    // `String` orders by its bytes, as the byte compare does.
    rows.sort_by_cached_key(|row| name(row));
    if sort == 2 {
        rows.reverse();
    }
}

/// The name a row shows and sorts by (0x6226E0: 0x5802B0 into the node name).
pub(crate) fn row_name(item: &InventoryItem<ResourceMetadata>, names: &NameSources) -> String {
    item_name(&NameItem::of(item), card_table(), names, false).text()
}

/// The rows the window lists: the items of `tab` whose name contains `search` (search button 0x165, 0x884020),
/// in the order of the sort combo (by the row names).
/// ponytail: the exe's search compare (0x884020) is not traced; a case-insensitive substring match.
pub(crate) fn visible_items<'a>(
    items: &'a [InventoryItem<ResourceMetadata>],
    tab: usize,
    search: &str,
    sort: usize,
    names: &NameSources,
) -> Vec<&'a InventoryItem<ResourceMetadata>> {
    let search = search.trim().to_lowercase();
    let mut rows: Vec<_> = items
        .iter()
        .filter(|item| in_tab(tab, item.item_type, is_costume_id(item.item_id.0)))
        .filter(|item| search.is_empty() || item.metadata.name.to_lowercase().contains(&search))
        .collect();
    sort_rows(&mut rows, sort, |item| row_name(item, names));
    rows
}

/// A saved window rect is used only when it lies on the screen and is not below the minimum size (main window
/// 0x623550: 280 x 120, filter windows 0x6235A0: 140 x 145, the chat room 0x622ED0: 280 x 120); the exe falls back to
/// the defaults otherwise.
pub(crate) fn saved_rect_valid(class: WindowClass, position: (f32, f32), size: (f32, f32), screen: (f32, f32), scale: f32) -> bool {
    let minimum = match class {
        WindowClass::Storage | WindowClass::ChatRoom => (280.0, 120.0),
        class if FILTER_CLASSES.contains(&class) => (140.0, 145.0),
        _ => return true,
    };
    let (x, y) = position;
    let (width, height) = size;
    // Half a pixel of slack: the saved sizes are floats in screen pixels.
    width + 0.5 >= minimum.0 * scale
        && height + 0.5 >= minimum.1 * scale
        && x >= -0.5
        && y >= -0.5
        && x <= screen.0 - width + 0.5
        && y <= screen.1 - height + 0.5
}

#[cfg(test)]
mod tests {
    use super::windows::count_color;
    use super::{in_tab, is_costume_id, saved_rect_valid, sort_rows};
    use crate::graphics::Color;
    use crate::interface::windows::WindowClass;

    #[test]
    fn tabs_and_count() {
        // Table 0x61B250.
        assert!(in_tab(0, 0, false) && in_tab(0, 1, false) && in_tab(0, 2, false) && !in_tab(0, 11, false));
        assert!(in_tab(1, 18, false));
        assert!((11..=14).all(|t| in_tab(2, t, false)) && in_tab(2, 4, false) && !in_tab(2, 4, true) && in_tab(4, 4, true));
        assert!([5, 8, 9, 15].iter().all(|t| in_tab(3, *t, false)));
        assert!([10, 16, 17, 19].iter().all(|t| in_tab(5, *t, false)));
        assert!(in_tab(6, 6, false) && in_tab(7, 3, false) && in_tab(7, 7, false));
        assert!(!in_tab(7, 8, false) && !in_tab(4, 4, false) && !in_tab(8, 0, false));
        assert_eq!(count_color(5, 600), Color::rgb_u8(0x23, 0x23, 0x23));
        assert_eq!(count_color(600, 600), Color::rgb_u8(255, 0, 0));
    }

    #[test]
    fn costume_table() {
        // itemInfo_EN.lua: 5909 `costume = true`, 501 (Red Potion) `costume = false`.
        if crate::loaders::test_client_dir().is_some() {
            assert!(is_costume_id(5909) && !is_costume_id(501) && !is_costume_id(2301));
        }
    }

    #[test]
    fn sort_orders() {
        let names = ["b", "a", "c", "a"];
        let mut rows: Vec<(usize, &str)> = names.iter().copied().enumerate().collect();
        sort_rows(&mut rows, 0, |row| row.1.to_owned());
        assert_eq!(rows.iter().map(|row| row.0).collect::<Vec<_>>(), [0, 1, 2, 3]);
        sort_rows(&mut rows, 1, |row| row.1.to_owned());
        assert_eq!(rows.iter().map(|row| row.0).collect::<Vec<_>>(), [1, 3, 0, 2]);
        let mut rows: Vec<(usize, &str)> = names.iter().copied().enumerate().collect();
        sort_rows(&mut rows, 2, |row| row.1.to_owned());
        // Sorted (1, 3, 0, 2), then reversed: equal names swap too.
        assert_eq!(rows.iter().map(|row| row.0).collect::<Vec<_>>(), [2, 0, 3, 1]);
    }

    #[test]
    fn sort_by_row_names() {
        use korangar_networking::{InventoryItem, InventoryItemDetails};
        use ragnarok_packets::{EquipPosition, EquippableItemFlags, InventoryIndex, ItemId, ItemOptions};

        use crate::world::ResourceMetadata;

        // The row name (0x5802B0) is the sort key: "+9 Knife" sorts before "Apple", the bare names would not.
        let item = |index: u16, item_id: u32, item_type: u8, name: &str, refinement_level: u8| InventoryItem {
            metadata: ResourceMetadata {
                texture: None,
                name: name.to_owned(),
                slot_count: 0,
            },
            index: InventoryIndex(index),
            item_id: ItemId(item_id),
            item_type,
            slot: [0; 4],
            hire_expiration_date: 0,
            details: InventoryItemDetails::Equippable {
                equip_position: EquipPosition::empty(),
                equipped_position: EquipPosition::empty(),
                bind_on_equip_type: 0,
                w_item_sprite_number: 0,
                option_count: 0,
                option_data: std::array::from_fn(|_| ItemOptions {
                    index: 0,
                    value: 0,
                    parameter: 0,
                }),
                refinement_level,
                enchantment_level: 0,
                flags: EquippableItemFlags::IDENTIFIED,
            },
        };
        let items = [item(0, 1201, 5, "Knife", 9), item(1, 2101, 4, "Apple Guard", 0)];
        let names = super::NameSources::default();
        let order = |sort| super::visible_items(&items, 3, "", sort, &names).iter().map(|item| item.index.0).collect::<Vec<_>>();
        assert_eq!(super::row_name(&items[0], &names), "+9 Knife");
        assert_eq!(order(0), [0]);
        let all = |sort| {
            let mut rows: Vec<_> = items.iter().collect();
            super::sort_rows(&mut rows, sort, |item| super::row_name(item, &names));
            rows.iter().map(|item| item.index.0).collect::<Vec<_>>()
        };
        assert_eq!(all(1), [0, 1]);
        assert_eq!(all(2), [1, 0]);

        // Grade icon (word item+0x90 > 0): grade_enchant\grade_icon%d.bmp.
        assert_eq!(super::grade_icon(&items[0]), None);
        let mut graded = items[0].clone();
        if let InventoryItemDetails::Equippable { enchantment_level, .. } = &mut graded.details {
            *enchantment_level = 3;
        }
        assert_eq!(super::grade_icon(&graded).as_deref(), Some("grade_icon3"));
        // A graded stackable (0x0B44 keeps the grade for every type, 0x7B589D) draws its icon too.
        let potion = InventoryItem {
            item_type: 0,
            details: InventoryItemDetails::Regular {
                amount: 5,
                equipped_position: EquipPosition::NONE,
                flags: ragnarok_packets::RegularItemFlags::IDENTIFIED,
                grade: 2,
            },
            ..items[0].clone()
        };
        assert_eq!(super::grade_icon(&potion).as_deref(), Some("grade_icon2"));
        let ungraded = InventoryItem {
            details: InventoryItemDetails::Regular {
                amount: 5,
                equipped_position: EquipPosition::NONE,
                flags: ragnarok_packets::RegularItemFlags::IDENTIFIED,
                grade: 0,
            },
            ..potion
        };
        assert_eq!(super::grade_icon(&ungraded), None);
    }

    #[test]
    fn saved_rects() {
        let screen = (1024.0, 768.0);
        assert!(saved_rect_valid(WindowClass::Storage, (360.0, 200.0), (280.0, 458.0), screen, 1.0));
        assert!(!saved_rect_valid(WindowClass::Storage, (-1.0, 200.0), (280.0, 458.0), screen, 1.0));
        assert!(!saved_rect_valid(WindowClass::Storage, (800.0, 200.0), (280.0, 458.0), screen, 1.0));
        assert!(!saved_rect_valid(WindowClass::Storage, (360.0, 400.0), (280.0, 458.0), screen, 1.0));
        assert!(!saved_rect_valid(WindowClass::Storage, (360.0, 200.0), (279.0, 458.0), screen, 1.0));
        assert!(saved_rect_valid(WindowClass::StorageFilterCard, (210.0, 515.0), (140.0, 145.0), screen, 1.0));
        assert!(!saved_rect_valid(WindowClass::StorageFilterCard, (210.0, 700.0), (140.0, 145.0), screen, 1.0));
        assert!(saved_rect_valid(WindowClass::Inventory, (-50.0, -50.0), (1.0, 1.0), screen, 1.0));
        // The chat room (0x622ED0): at least 280 x 120 and on the screen.
        assert!(saved_rect_valid(WindowClass::ChatRoom, (500.0, 180.0), (280.0, 120.0), screen, 1.0));
        assert!(!saved_rect_valid(WindowClass::ChatRoom, (800.0, 180.0), (280.0, 120.0), screen, 1.0));
        // At skin scale 2 the minimum is 560 x 240 screen pixels.
        assert!(!saved_rect_valid(WindowClass::Storage, (0.0, 0.0), (280.0, 458.0), (1920.0, 1080.0), 2.0));
    }

    #[test]
    fn log_tabs_and_pages() {
        use ragnarok_packets::{GuildStorageLogEntry, ItemId};

        let entry = |action: u8| {
            let entry = GuildStorageLogEntry {
                id: 0,
                item_id: ItemId(501),
                amount: 1,
                action,
                refine: 0,
                unique_id: 0,
                identified: 1,
                item_type: 0,
                cards: [0; 4],
                name: String::new(),
                time: String::new(),
                attribute: 0,
            };
            (entry, String::new())
        };
        let log: Vec<_> = [1, 0, 1, 2].into_iter().map(entry).collect();
        // 0xA6A540: tab 0 all, 1 the deposits (action 1), 2 the rest.
        assert_eq!(super::windows::log_rows(&log, 0).len(), 4);
        assert_eq!(super::windows::log_rows(&log, 1).len(), 2);
        assert_eq!(super::windows::log_rows(&log, 2).len(), 2);
        assert_eq!(super::input::log_pages(0), 1);
        assert_eq!(super::input::log_pages(10), 1);
        assert_eq!(super::input::log_pages(11), 2);
    }
}
