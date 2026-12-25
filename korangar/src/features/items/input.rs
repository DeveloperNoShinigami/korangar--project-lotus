//! Input events of the item feature (`InputEvent::Items`): sent by the item windows and the MCP tools.

use ragnarok_packets::{AccountId, EquipPosition, InventoryIndex, ItemId, ItemListWindowMaterial};
use korangar_networking::{SellItem, ShopItem};

use super::windows::QuantityWindow;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state, this_entity};

#[derive(Clone, Debug)]
pub enum ItemsInput {
    /// Use (double-click) an inventory item.
    UseItem { index: InventoryIndex },
    /// Drop an amount of an inventory item.
    DropItem { index: InventoryIndex, amount: u16 },
    /// Pick an item of the magnifier list; `None` closes the list.
    Identify { index: Option<InventoryIndex> },
    /// Identify with a magnifier from the inventory in one step.
    OneClickIdentify { index: InventoryIndex },
    /// Ask which equipment the card fits.
    RequestCompositionList { card_index: InventoryIndex },
    /// Insert a card into an equipment.
    Compound { card_index: InventoryIndex, equip_index: InventoryIndex },
    /// Cancel the card list without compounding.
    CancelComposition,
    SetFavorite { index: InventoryIndex, favorite: bool },
    Merge { indices: Vec<InventoryIndex> },
    CancelMerge,
    EquipSwitchAdd { index: InventoryIndex, position: EquipPosition },
    EquipSwitchRemove { index: InventoryIndex },
    EquipSwitchAll,
    EquipSwitchSingle { index: InventoryIndex },
    OpenExtendInventory,
    /// Answer of the expansion confirmation.
    ExtendInventory { confirm: bool },
    TakeOffAll,
    SetShowEquip { show: bool },
    /// Answer of the item selection window (0x07E4).
    ItemListSelect { confirm: bool, materials: Vec<(InventoryIndex, u16)> },
    UsePackageItem { index: InventoryIndex, item_id: ItemId, box_index: u32 },
    /// Right click on an inventory item: the item info window.
    ShowInfo { item_id: ItemId, identified: bool },
    CloseInfo,
    /// Cancel of the deal type box.
    CancelDeal,
    /// A shop list row dropped on the basket: added right away or after the quantity box (`shop_drop_asks`).
    QuantityAsk { buy: bool, row: usize },
    /// OK of the quantity box.
    QuantityConfirm,
    /// A basket row dropped on the shop list: taken out right away or after the quantity box (`shop_drop_asks`).
    CartRemove { buy: bool, row: usize },
    /// Answer of the bind on equip confirmation (window 0x8A, handler 0x5AA050): OK (button 0xB0) sends the equip
    /// request 0x0998, Cancel (0xB1) only closes.
    BindEquip { index: InventoryIndex, position: EquipPosition, confirm: bool },
}

/// Whether equipping asks the bind on equip confirmation first: the exe checks the item's bind type word for 1
/// (0x78C8EC) before it sends 0x0998.
pub fn needs_bind_confirm(details: &korangar_networking::InventoryItemDetails) -> bool {
    matches!(details, korangar_networking::InventoryItemDetails::Equippable { bind_on_equip_type: 1, .. })
}

/// Whether a shop drop asks the amount in the count box (`true`) or moves the row right away, as the original drop
/// handlers decide: purchase basket 0x6004A0 (item types 4, 5, 8, 9 and 11..15 add one at once, byte map 0x600554,
/// the other types ask), sell basket 0x600560 and shop list 0x600760 (a single item, or any stack with "Toggle Item
/// Amount." 0xEE8828 for the sell side, moves at once). `remove`: a basket row dropped back on the list.
pub(crate) fn shop_drop_asks(buy: bool, remove: bool, item_type: u8, amount: u32, toggle: bool) -> bool {
    match (buy, remove) {
        (true, false) => !matches!(item_type, 4 | 5 | 8 | 9 | 11..=15),
        (true, true) => amount != 1,
        (false, _) => amount != 1 && !toggle,
    }
}

impl Client {
    /// Adds `amount` of the shop list row `row` to the basket (capped at what the dealer has / the stack size).
    fn items_add_to_cart(&mut self, buy: bool, row: usize, amount: u32) {
        if amount == 0 {
            return;
        }
        match buy {
            true => {
                let Some(item) = self.client_state.follow(client_state().shop_items()).get(row).cloned() else {
                    return;
                };
                let cart = self.client_state.follow_mut(client_state().buy_cart());
                match cart.iter_mut().find(|entry| entry.item_id == item.item_id) {
                    Some(entry) => entry.metadata.1 += amount,
                    None => cart.push(ShopItem {
                        metadata: (item.metadata.clone(), amount),
                        item_id: item.item_id,
                        item_type: item.item_type,
                        price: item.price,
                        quantity: item.quantity,
                        weight: item.weight,
                        location: item.location,
                    }),
                }
            }
            false => {
                let Some(item) = self.client_state.follow(client_state().sell_items()).get(row).cloned() else {
                    return;
                };
                let cart = self.client_state.follow_mut(client_state().sell_cart());
                let in_cart = cart.iter().find(|entry| entry.inventory_index == item.inventory_index).map_or(0, |entry| entry.metadata.1);
                let amount = (amount.min(u32::from(item.metadata.1.saturating_sub(in_cart)))) as u16;
                if amount == 0 {
                    return;
                }
                match cart.iter_mut().find(|entry| entry.inventory_index == item.inventory_index) {
                    Some(entry) => entry.metadata.1 += amount,
                    None => cart.push(SellItem {
                        metadata: (item.metadata.0.clone(), amount),
                        inventory_index: item.inventory_index,
                        price: item.price,
                        overcharge_price: item.overcharge_price,
                    }),
                }
            }
        }
    }

    /// Takes `amount` of basket row `row` out of the basket (the whole row when it is all of it).
    fn items_remove_from_cart(&mut self, buy: bool, row: usize, amount: u32) {
        match buy {
            true => {
                let cart = self.client_state.follow_mut(client_state().buy_cart());
                if let Some(entry) = cart.get_mut(row) {
                    entry.metadata.1 = entry.metadata.1.saturating_sub(amount);
                    if entry.metadata.1 == 0 {
                        cart.remove(row);
                    }
                }
            }
            false => {
                let cart = self.client_state.follow_mut(client_state().sell_cart());
                if let Some(entry) = cart.get_mut(row) {
                    entry.metadata.1 = entry.metadata.1.saturating_sub(amount.min(u32::from(u16::MAX)) as u16);
                    if entry.metadata.1 == 0 {
                        cart.remove(row);
                    }
                }
            }
        }
    }

    /// Opens the count box for `target` (buy list, row, remove) starting at `amount`.
    fn items_ask_quantity(&mut self, name: String, amount: u32, target: (bool, usize, bool)) {
        let state = self.client_state.follow_mut(client_state().items());
        state.quantity_target = Some(target);
        state.quantity_text = amount.to_string();
        self.interface.close_window_with_class(WindowClass::ItemConfirm);
        self.interface.open_window(QuantityWindow { name });
    }

    /// The item windows' own inputs (no packet, or a packet plus window handling). `None` when handled.
    fn handle_items_window_input(&mut self, event: ItemsInput) -> Option<ItemsInput> {
        match event {
            ItemsInput::ShowInfo { item_id, identified } => self.items_open_info_window(item_id, identified),
            ItemsInput::CloseInfo => {
                self.client_state.follow_mut(client_state().items()).info_item = None;
                self.interface.close_window_with_class(WindowClass::ItemInfo);
            }
            ItemsInput::CancelDeal => {
                let _ = self.networking_system.close_shop();
                self.interface.close_window_with_class(WindowClass::BuyOrSell);
            }
            ItemsInput::QuantityAsk { buy, row } => {
                // Purchase: one item, or the count box starting at 1; sale: the whole stack, or the box starting at it.
                let (name, item_type, amount) = match buy {
                    true => match self.client_state.follow(client_state().shop_items()).get(row) {
                        Some(item) => (item.metadata.name.clone(), item.item_type, 1),
                        None => return None,
                    },
                    false => match self.client_state.follow(client_state().sell_items()).get(row) {
                        Some(item) => (item.metadata.0.name.clone(), 0, u32::from(item.metadata.1)),
                        None => return None,
                    },
                };
                let toggle = self.client_state.follow(client_state().items()).skip_quantity;
                match shop_drop_asks(buy, false, item_type, amount, toggle) {
                    true => self.items_ask_quantity(name, amount, (buy, row, false)),
                    false => self.items_add_to_cart(buy, row, amount),
                }
            }
            ItemsInput::QuantityConfirm => {
                let state = self.client_state.follow_mut(client_state().items());
                let amount = state.quantity_text.trim().parse::<u32>().unwrap_or(0);
                match state.quantity_target.take() {
                    Some((buy, row, false)) => self.items_add_to_cart(buy, row, amount),
                    Some((buy, row, true)) => self.items_remove_from_cart(buy, row, amount),
                    None => {}
                }
                self.interface.close_window_with_class(WindowClass::ItemConfirm);
            }
            ItemsInput::CartRemove { buy, row } => {
                let (name, amount) = match buy {
                    true => match self.client_state.follow(client_state().buy_cart()).get(row) {
                        Some(item) => (item.metadata.0.name.clone(), item.metadata.1),
                        None => return None,
                    },
                    false => match self.client_state.follow(client_state().sell_cart()).get(row) {
                        Some(item) => (item.metadata.0.name.clone(), u32::from(item.metadata.1)),
                        None => return None,
                    },
                };
                let toggle = self.client_state.follow(client_state().items()).skip_quantity;
                match shop_drop_asks(buy, true, 0, amount, toggle) {
                    true => self.items_ask_quantity(name, amount, (buy, row, true)),
                    false => self.items_remove_from_cart(buy, row, amount),
                }
            }
            event => {
                // A pick, its cancel or the expansion answer ends the list / confirmation window (also when it came
                // from an MCP tool); the server's ack closes it as well.
                match &event {
                    ItemsInput::Identify { .. }
                    | ItemsInput::Compound { .. }
                    | ItemsInput::CancelComposition
                    | ItemsInput::Merge { .. }
                    | ItemsInput::CancelMerge
                    | ItemsInput::ItemListSelect { .. } => self.interface.close_window_with_class(WindowClass::ItemPick),
                    ItemsInput::ExtendInventory { .. } | ItemsInput::BindEquip { .. } => {
                        self.interface.close_window_with_class(WindowClass::ItemConfirm)
                    }
                    _ => {}
                }
                return Some(event);
            }
        }
        None
    }

    /// Handles one `InputEvent::Items`.
    pub(crate) fn handle_items_input(&mut self, event: ItemsInput) {
        let Some(event) = self.handle_items_window_input(event) else {
            return;
        };
        let networking = &mut self.networking_system;
        let _ = match event {
            ItemsInput::UseItem { index } => match self.client_state.try_follow(this_entity()) {
                Some(entity) => networking.use_item(index, AccountId(entity.get_entity_id().0)),
                None => Ok(()),
            },
            ItemsInput::DropItem { index, amount } => networking.drop_item(index, amount),
            ItemsInput::Identify { index } => {
                self.client_state.follow_mut(client_state().items()).identify_list.clear();
                networking.identify_item(index)
            }
            ItemsInput::OneClickIdentify { index } => networking.one_click_identify(index),
            ItemsInput::RequestCompositionList { card_index } => {
                self.client_state.follow_mut(client_state().items()).composition_card = Some(card_index);
                networking.request_composition_list(card_index)
            }
            ItemsInput::Compound { card_index, equip_index } => networking.compound_card(card_index, equip_index),
            ItemsInput::CancelComposition => {
                let state = self.client_state.follow_mut(client_state().items());
                state.composition_list.clear();
                state.composition_card = None;
                Ok(())
            }
            ItemsInput::SetFavorite { index, favorite } => networking.set_item_favorite(index, favorite),
            ItemsInput::Merge { indices } => networking.merge_items(indices),
            ItemsInput::CancelMerge => {
                self.client_state.follow_mut(client_state().items()).merge_list.clear();
                networking.cancel_merge_items()
            }
            ItemsInput::EquipSwitchAdd { index, position } => networking.equip_switch_add(index, position),
            ItemsInput::EquipSwitchRemove { index } => networking.equip_switch_remove(index),
            ItemsInput::EquipSwitchAll => networking.equip_switch_all(),
            ItemsInput::EquipSwitchSingle { index } => networking.equip_switch_single(index),
            ItemsInput::OpenExtendInventory => networking.open_extend_inventory(),
            ItemsInput::ExtendInventory { confirm } => {
                self.client_state.follow_mut(client_state().items()).expansion_offer = None;
                match confirm {
                    true => networking.extend_inventory(),
                    false => networking.close_extend_inventory(),
                }
            }
            ItemsInput::TakeOffAll => networking.take_off_all_equipment(),
            ItemsInput::BindEquip { index, position, confirm } => match confirm {
                true => networking.request_item_equip(index, position),
                false => Ok(()),
            },
            ItemsInput::SetShowEquip { show } => networking.set_show_equip(show),
            ItemsInput::ItemListSelect { confirm, materials } => {
                let window_type = self.client_state.follow_mut(client_state().items()).item_list_window.take().unwrap_or(0);
                // 0x07E3 carries only the window type (length 6 in the exe's table, 0x47D1E7), so the amounts are
                // the chosen stacks' own amounts (equipment counts 1).
                let items = self.client_state.follow(client_state().inventory().items());
                let materials = materials
                    .into_iter()
                    .map(|(index, amount)| ItemListWindowMaterial {
                        index,
                        amount: match items.iter().find(|item| item.index == index).map(|item| &item.details) {
                            Some(korangar_networking::InventoryItemDetails::Regular { amount, .. }) => *amount,
                            _ => amount,
                        },
                    })
                    .collect();
                networking.item_list_window_select(window_type, confirm, materials)
            }
            ItemsInput::UsePackageItem { index, item_id, box_index } => match self.client_state.try_follow(this_entity()) {
                Some(entity) => networking.use_package_item(index, AccountId(entity.get_entity_id().0), item_id, box_index),
                None => Ok(()),
            },
            // Handled in `handle_items_window_input`.
            ItemsInput::ShowInfo { .. }
            | ItemsInput::CloseInfo
            | ItemsInput::CancelDeal
            | ItemsInput::QuantityAsk { .. }
            | ItemsInput::QuantityConfirm
            | ItemsInput::CartRemove { .. } => Ok(()),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::shop_drop_asks;

    #[test]
    fn shop_drop_rules() {
        // Purchase basket: a weapon (type 5) or armor (4) adds one at once; potions (0) and arrows (10) ask.
        assert!(!shop_drop_asks(true, false, 5, 1, false));
        assert!(!shop_drop_asks(true, false, 4, 1, false));
        assert!(shop_drop_asks(true, false, 0, 1, false));
        assert!(shop_drop_asks(true, false, 10, 1, true));
        // Back to the list: one item at once, more ask (the purchase side ignores the toggle).
        assert!(!shop_drop_asks(true, true, 0, 1, false));
        assert!(shop_drop_asks(true, true, 0, 3, true));
        // Sale: a single item or the toggle moves at once.
        assert!(!shop_drop_asks(false, false, 0, 1, false));
        assert!(shop_drop_asks(false, false, 0, 5, false));
        assert!(!shop_drop_asks(false, true, 0, 5, true));
    }

    #[test]
    fn bind_on_equip_asks_only_for_type_one() {
        use korangar_networking::InventoryItemDetails;
        use ragnarok_packets::{EquipPosition, EquippableItemFlags, RegularItemFlags};

        let equippable = |bind_on_equip_type| InventoryItemDetails::Equippable {
            equip_position: EquipPosition::ARMOR,
            equipped_position: EquipPosition::NONE,
            bind_on_equip_type,
            w_item_sprite_number: 0,
            option_count: 0,
            option_data: std::array::from_fn(|_| ragnarok_packets::ItemOptions { index: 0, value: 0, parameter: 0 }),
            refinement_level: 0,
            enchantment_level: 0,
            flags: EquippableItemFlags::IDENTIFIED,
        };
        assert!(super::needs_bind_confirm(&equippable(1)));
        // 0: not bound, 2: already bound to the character (rAthena bound items) - equipped right away.
        assert!(!super::needs_bind_confirm(&equippable(0)));
        assert!(!super::needs_bind_confirm(&equippable(2)));
        assert!(!super::needs_bind_confirm(&InventoryItemDetails::Regular {
            amount: 1,
            equipped_position: EquipPosition::NONE,
            flags: RegularItemFlags::IDENTIFIED,
            grade: 0,
        }));
    }
}
