//! Network events of the item feature. Chat texts are the original client's msgstringtable lines.

use korangar_networking::{ItemsEvent, MessageColor};
use ragnarok_packets::{ClientTick, InventoryIndex, StatType};

use super::state::ItemUse;
use super::windows::ItemPickKind;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ChatMessage, ClientStatePathExt, client_state, this_entity};
use crate::world::{ItemName, ItemNameKey};

/// Pushes an MCP event (dev build only; the arguments are not evaluated in the player build).
macro_rules! items_event {
    ($client:expr, $kind:expr, $($json:tt)+) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($kind, serde_json::json!($($json)+));
        }
    };
}

impl Client {
    fn items_chat(&mut self, text: String, color: MessageColor) {
        self.client_state
            .follow_mut(client_state().chat_messages())
            .push(ChatMessage::new(text, color));
    }

    /// Name of the inventory item at `index` as the client shows it.
    fn items_name(&self, index: InventoryIndex) -> String {
        self.client_state
            .follow(client_state().inventory().items())
            .iter()
            .find(|item| item.index == index)
            .map(|item| {
                self.library
                    .get::<ItemName>(ItemNameKey {
                        item_id: item.item_id,
                        is_identified: item.is_identified(),
                    })
                    .to_string()
            })
            .unwrap_or_default()
    }

    /// msgstringtable 3562-3565 for the failed expansion results (0x0B15 / 0x0B17: 1 failed, 2 busy, 3 missing item,
    /// 4 maximum reached).
    fn items_expansion_chat(&mut self, result: u8) {
        let text = match result {
            2 => "To expand the possession limit, please close other windows.",
            3 => "Failed to expand the maximum possession limit, insufficient required item.",
            4 => "You can no longer expand the maximum possession limit.",
            _ => "Failed to expand the maximum possession limit.",
        };
        self.items_chat(text.to_owned(), MessageColor::Error);
    }

    /// Weight updates (called for every `UpdateStat`): stores weight and maximum and prints the original over-50% /
    /// over-90% lines once when the weight crosses them.
    pub(crate) fn items_on_stat(&mut self, stat_type: &StatType) {
        let state = self.client_state.follow_mut(client_state().items());
        match stat_type {
            StatType::Weight(value) => state.weight = *value,
            StatType::MaximumWeight(value) => state.maximum_weight = *value,
            _ => return,
        }
        if state.maximum_weight == 0 {
            return;
        }

        let percent = state.weight_percent();
        let limit = state.weight_limit_percent;
        let over_limit = percent >= limit;
        let over_ninety = percent >= 90;
        let newly_over_limit = over_limit && !state.over_limit;
        let newly_over_ninety = over_ninety && !state.over_ninety;
        state.over_limit = over_limit;
        state.over_ninety = over_ninety;

        if newly_over_limit {
            let text = format!("HP and SP natural regeneration are disabled because your Weight is over {limit}% of the Weight Limit.");
            self.items_chat(text, MessageColor::Error);
            items_event!(self, "weight_limit", { "percent": percent, "limit": limit });
        }
        if newly_over_ninety {
            self.items_chat(
                "Attacks and skills cannot be used when your Weight is over 90%.".to_owned(),
                MessageColor::Error,
            );
            items_event!(self, "weight_limit", { "percent": percent, "limit": 90 });
        }
    }

    /// Handles one `NetworkEvent::Items`.
    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    pub(crate) fn handle_items_event(&mut self, event: ItemsEvent, _client_tick: ClientTick) {
        match event {
            ItemsEvent::ItemUsed {
                index,
                item_id,
                account_id,
                amount,
                success,
            } => {
                let own = self
                    .client_state
                    .try_follow(this_entity())
                    .is_some_and(|entity| entity.get_entity_id().0 == account_id.0);
                if !own {
                    return;
                }
                #[cfg(feature = "mcp")]
                let name = self.items_name(index);
                if success {
                    self.client_state
                        .follow_mut(client_state().inventory())
                        .set_item_amount(index, amount);
                }
                let state = self.client_state.follow_mut(client_state().items());
                state.use_count += 1;
                state.last_use = Some(ItemUse {
                    index,
                    item_id,
                    amount_left: amount,
                    success,
                });
                items_event!(self, "item_used", { "index": index.0, "item_id": item_id.0, "name": name, "amount_left": amount, "success": success });
            }
            ItemsEvent::IdentifyList { indices } => {
                items_event!(self, "identify_list", { "indices": indices.iter().map(|index| index.0).collect::<Vec<_>>() });
                self.items_open_pick_window(ItemPickKind::Identify, &indices);
                self.client_state.follow_mut(client_state().items()).identify_list = indices;
            }
            ItemsEvent::Identified { index, success } => {
                self.interface.close_window_with_class(WindowClass::ItemPick);
                self.client_state.follow_mut(client_state().items()).identify_list.clear();
                if success {
                    self.client_state.follow_mut(client_state().inventory()).set_identified(&self.async_loader, index);
                }
                #[cfg(feature = "mcp")]
                let name = self.items_name(index);
                match success {
                    true => self.items_chat("Item Appraisal has completed successfully.".to_owned(), MessageColor::Information),
                    false => self.items_chat("Item Appraisal has failed.".to_owned(), MessageColor::Error),
                }
                items_event!(self, "item_identified", { "index": index.0, "name": name, "success": success });
            }
            ItemsEvent::CompositionList { indices } => {
                items_event!(self, "composition_list", { "indices": indices.iter().map(|index| index.0).collect::<Vec<_>>() });
                if let Some(card) = self.client_state.follow(client_state().items()).composition_card {
                    self.items_open_pick_window(ItemPickKind::Card(card), &indices);
                }
                self.client_state.follow_mut(client_state().items()).composition_list = indices;
            }
            ItemsEvent::Composed {
                equip_index,
                card_index,
                success,
            } => {
                self.interface.close_window_with_class(WindowClass::ItemPick);
                let state = self.client_state.follow_mut(client_state().items());
                state.composition_list.clear();
                state.composition_card = None;
                match success {
                    true => {
                        self.client_state.follow_mut(client_state().inventory()).insert_card(equip_index, card_index);
                        self.items_chat("Compounding has completed successfully.".to_owned(), MessageColor::Information)
                    }
                    false => self.items_chat("Compounding has failed.".to_owned(), MessageColor::Error),
                }
                items_event!(self, "card_compounded", { "equip_index": equip_index.0, "card_index": card_index.0, "success": success });
            }
            ItemsEvent::ReadBook { book_id, page } => {
                self.client_state.follow_mut(client_state().items()).book = Some((book_id, page));
                items_event!(self, "read_book", { "book_id": book_id, "page": page });
            }
            ItemsEvent::BoundOnEquip { index } => {
                let name = self.items_name(index);
                self.client_state.follow_mut(client_state().items()).bound.push(index);
                self.items_chat(format!("{name} is now permanently bound to this character."), MessageColor::Information);
            }
            ItemsEvent::ItemListWindow { window_type } => {
                // ponytail: lists every unequipped item; the original filters by the skill (change material,
                // elemental converter), add the per-type filter when a skill test needs it.
                let candidates: Vec<InventoryIndex> = self
                    .client_state
                    .follow(client_state().inventory().items())
                    .iter()
                    .filter(|item| match &item.details {
                        korangar_networking::InventoryItemDetails::Regular { equipped_position, .. }
                        | korangar_networking::InventoryItemDetails::Equippable { equipped_position, .. } => equipped_position.is_empty(),
                    })
                    .map(|item| item.index)
                    .collect();
                self.items_open_pick_window(ItemPickKind::ItemList, &candidates);
                self.client_state.follow_mut(client_state().items()).item_list_window = Some(window_type);
                items_event!(self, "item_list_window", { "window_type": window_type });
            }
            ItemsEvent::FavoriteChanged { index, favorite } => {
                let favorites = &mut self.client_state.follow_mut(client_state().items()).favorites;
                favorites.retain(|entry| *entry != index);
                if favorite {
                    favorites.push(index);
                }
            }
            ItemsEvent::MergeList { indices } => {
                items_event!(self, "merge_list", { "indices": indices.iter().map(|index| index.0).collect::<Vec<_>>() });
                self.items_open_pick_window(ItemPickKind::Merge, &indices);
                self.client_state.follow_mut(client_state().items()).merge_list = indices;
            }
            ItemsEvent::Merged { index, amount, reason } => {
                self.interface.close_window_with_class(WindowClass::ItemPick);
                self.client_state.follow_mut(client_state().items()).merge_list.clear();
                match reason {
                    0 => self.items_chat("Item merge is successful.".to_owned(), MessageColor::Information),
                    2 => self.items_chat("You cannot have more than 30,000 stacked items.".to_owned(), MessageColor::Error),
                    _ => self.items_chat("Merge items available does not exist.".to_owned(), MessageColor::Error),
                }
                if let Some(index) = index {
                    self.client_state.follow_mut(client_state().inventory()).set_item_amount(index, amount);
                }
                items_event!(self, "items_merged", { "index": index.map(|index| index.0), "amount": amount, "reason": reason });
            }
            ItemsEvent::EquipSwitchList { items } => {
                self.client_state.follow_mut(client_state().items()).equip_switch = items;
            }
            ItemsEvent::EquipSwitchAdded { index, position, success } => {
                if success {
                    let list = &mut self.client_state.follow_mut(client_state().items()).equip_switch;
                    list.retain(|(entry, _)| *entry != index);
                    list.push((index, position.bits()));
                } else {
                    self.items_chat("Unable to swap equipment.".to_owned(), MessageColor::Error);
                }
                items_event!(self, "equip_switch", { "action": "add", "index": index.0, "success": success });
            }
            ItemsEvent::EquipSwitchRemoved { index, success, .. } => {
                if success {
                    self.client_state
                        .follow_mut(client_state().items())
                        .equip_switch
                        .retain(|(entry, _)| *entry != index);
                }
                items_event!(self, "equip_switch", { "action": "remove", "index": index.0, "success": success });
            }
            ItemsEvent::EquipSwitchDone { success } => {
                if !success {
                    self.items_chat("Unable to swap equipment.".to_owned(), MessageColor::Error);
                }
                items_event!(self, "equip_switch", { "action": "switch", "success": success });
            }
            ItemsEvent::ExtendInventoryAsk { result, item_id } => {
                self.client_state.follow_mut(client_state().items()).expansion_offer = (result == 0).then_some(item_id);
                match result {
                    0 => self.items_open_expansion_confirm(item_id),
                    _ => self.items_expansion_chat(result),
                }
                items_event!(self, "inventory_expansion", { "stage": "ask", "result": result, "item_id": item_id.0 });
            }
            ItemsEvent::ExtendInventoryResult { result } => {
                self.client_state.follow_mut(client_state().items()).expansion_offer = None;
                self.interface.close_window_with_class(WindowClass::ItemConfirm);
                match result {
                    0 => self.items_chat("You have successfully expanded the possession limit.".to_owned(), MessageColor::Information), // 3566
                    _ => self.items_expansion_chat(result),
                }
                items_event!(self, "inventory_expansion", { "stage": "result", "result": result });
            }
            ItemsEvent::InventoryExpansion { size } => {
                self.client_state.follow_mut(client_state().items()).inventory_expansion = size;
            }
            ItemsEvent::TakeOffAllDone { success } => {
                items_event!(self, "take_off_all", { "success": success });
            }
            ItemsEvent::ItemOptionChanged {
                index,
                refinement_level,
                cards,
                ..
            } => {
                self.client_state
                    .follow_mut(client_state().inventory())
                    .update_options(index, refinement_level, cards);
            }
            ItemsEvent::AttackRange { range } => {
                self.client_state.follow_mut(client_state().items()).attack_range = range.0;
            }
            ItemsEvent::AmmunitionEquipped { index } => {
                self.client_state.follow_mut(client_state().items()).ammunition = Some(index);
                // The arrow is a regular item: 0x013C is its only worn state (no 0x0999 equip ack for ammunition).
                for item in self.client_state.follow_mut(client_state().inventory().items()).iter_mut() {
                    if let korangar_networking::InventoryItemDetails::Regular { equipped_position, .. } = &mut item.details {
                        *equipped_position = match item.index == index {
                            true => ragnarok_packets::EquipPosition::AMMO,
                            false => equipped_position.difference(ragnarok_packets::EquipPosition::AMMO),
                        };
                    }
                }
                items_event!(self, "ammunition_equipped", { "index": index.0 });
            }
            ItemsEvent::WeightLimit { percent } => {
                self.client_state.follow_mut(client_state().items()).weight_limit_percent = percent;
            }
            ItemsEvent::Configuration { config_type, value } => {
                if config_type == 0 {
                    self.client_state.follow_mut(client_state().items()).show_equip = value != 0;
                } else if config_type == 3 {
                    // 0x7FAC4A -> 0x899510: CONFIG_HOMUNCULUS_AUTOFEED (w4-r20-homunculus).
                    self.homunculus_auto_feed_answer(value != 0);
                }
            }
            ItemsEvent::ShowEquip { open } => {
                self.client_state.follow_mut(client_state().items()).show_equip = open;
            }
        }
    }
}
