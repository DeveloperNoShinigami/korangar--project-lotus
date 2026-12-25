use std::sync::Arc;

use korangar_interface::element::StateElement;
use korangar_networking::{InventoryItem, InventoryItemDetails, NoMetadata};
use ragnarok_packets::{EquipPosition, EquippableItemFlags, InventoryIndex, ItemId, RegularItemFlags};
use rust_state::RustState;

use crate::graphics::Texture;
use crate::loaders::AsyncLoader;
use crate::world::ResourceMetadata;

#[derive(Default, RustState, StateElement)]
pub struct Inventory {
    // TODO: Unhide this.
    #[hidden_element]
    items: Vec<InventoryItem<ResourceMetadata>>,
}

impl Inventory {
    pub fn fill(&mut self, async_loader: &AsyncLoader, items: Vec<InventoryItem<NoMetadata>>) {
        self.items = items
            .into_iter()
            .map(|item| async_loader.request_inventory_item_metadata_load(item))
            .collect();
    }

    pub fn add_item(&mut self, async_loader: &AsyncLoader, item: InventoryItem<NoMetadata>) {
        if let Some(found_item) = self.items.iter_mut().find(|inventory_item| inventory_item.index == item.index) {
            match (&mut found_item.details, &item.details) {
                (InventoryItemDetails::Regular { amount, .. }, InventoryItemDetails::Regular { amount: added_amount, .. })
                    if found_item.item_id == item.item_id =>
                {
                    *amount += added_amount;
                }
                // The server reuses an index the client still holds (an item that left without a delete packet):
                // the new item replaces it.
                _ => *found_item = async_loader.request_inventory_item_metadata_load(item),
            }
        } else {
            let item = async_loader.request_inventory_item_metadata_load(item);

            self.items.push(item);
        }
    }

    pub fn update_item_sprite(&mut self, item_id: ItemId, texture: Arc<Texture>) {
        self.items.iter_mut().filter(|item| item.item_id == item_id).for_each(|item| {
            item.metadata.texture = Some(texture.clone());
        });
    }

    /// Like the exe's 0x850B40, an index the client does not hold is ignored (rAthena deletes mail attachments with a
    /// 0x07FA after the client already took them out on the 0x0B3F ack).
    pub fn remove_item(&mut self, index: InventoryIndex, remove_amount: u16) {
        let Some(position) = self.items.iter().position(|item| item.index == index) else {
            return;
        };

        if let InventoryItemDetails::Regular { amount, .. } = &mut self.items[position].details
            && *amount > remove_amount
        {
            *amount -= remove_amount;
            return;
        }

        self.items.remove(position);
    }

    /// Sets the amount of a stack (`ZC_USE_ITEM_ACK2`, merge ack); 0 removes the item.
    pub fn set_item_amount(&mut self, index: InventoryIndex, new_amount: u16) {
        let Some(position) = self.items.iter().position(|item| item.index == index) else {
            return;
        };
        if new_amount == 0 {
            self.items.remove(position);
            return;
        }
        if let InventoryItemDetails::Regular { amount, .. } = &mut self.items[position].details {
            *amount = new_amount;
        }
    }

    /// Marks an item identified (magnifier) and reloads its name and icon.
    pub fn set_identified(&mut self, async_loader: &AsyncLoader, index: InventoryIndex) {
        let Some(position) = self.items.iter().position(|item| item.index == index) else {
            return;
        };
        let item = &mut self.items[position];
        match &mut item.details {
            InventoryItemDetails::Regular { flags, .. } => flags.insert(RegularItemFlags::IDENTIFIED),
            InventoryItemDetails::Equippable { flags, .. } => flags.insert(EquippableItemFlags::IDENTIFIED),
        }
        let item = item.clone();
        self.items[position] = async_loader.request_inventory_item_metadata_load(InventoryItem {
            metadata: NoMetadata,
            index: item.index,
            item_id: item.item_id,
            item_type: item.item_type,
            slot: item.slot,
            hire_expiration_date: item.hire_expiration_date,
            details: item.details,
        });
    }

    /// A card was compounded (`ZC_ACK_ITEMCOMPOSITION` success): the server deletes the card without a
    /// packet (rAthena pc_insert_card), so the client takes one card and puts its id in the first free slot.
    pub fn insert_card(&mut self, equip_index: InventoryIndex, card_index: InventoryIndex) {
        let Some(card_id) = self.items.iter().find(|item| item.index == card_index).map(|item| item.item_id.0) else {
            return;
        };
        self.remove_item(card_index, 1);
        if let Some(slot) = self
            .items
            .iter_mut()
            .find(|item| item.index == equip_index)
            .and_then(|item| item.slot.iter_mut().find(|slot| **slot == 0))
        {
            *slot = card_id;
        }
    }

    /// Refine level and cards of an equipment changed (`ZC_CHANGE_ITEM_OPTION`).
    pub fn update_options(&mut self, index: InventoryIndex, new_refinement_level: u8, cards: [u32; 4]) {
        let Some(item) = self.items.iter_mut().find(|item| item.index == index) else {
            return;
        };
        item.slot = cards;
        if let InventoryItemDetails::Equippable { refinement_level, .. } = &mut item.details {
            *refinement_level = new_refinement_level;
        }
    }

    pub fn update_equipped_position(&mut self, index: InventoryIndex, new_equipped_position: EquipPosition) {
        let Some(item) = self.items.iter_mut().find(|item| item.index == index) else {
            return;
        };

        // Ammunition is a regular (stackable) item that is still equipped (0x013C plus the equip ack).
        let (InventoryItemDetails::Equippable { equipped_position, .. } | InventoryItemDetails::Regular { equipped_position, .. }) =
            &mut item.details;

        *equipped_position = new_equipped_position;
    }
}
