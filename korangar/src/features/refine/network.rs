//! Network events of refine, repair, crafting, grade enchant, enchant, item reform and Laphine. The texts are the
//! msgstringtable lines the exe prints (ids in the comments); packet layouts come from rathena_2026 `clif.cpp` /
//! `packets_struct.hpp`, the handlers of kro_c1.exe are named where they were found.

use korangar_networking::{MessageColor, RefineEvent};
use ragnarok_packets::{ClientTick, ItemId};

use super::state::{ListKind, ListRow, MaterialRow, RefineStatePathExt};
use crate::state::inventory::InventoryPathExt;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ChatMessage, ClientStatePathExt, client_state, this_entity};
use crate::world::{ItemName, ItemNameKey};

/// Pushes an MCP event (dev build only; the arguments are not evaluated in the player build).
macro_rules! refine_event {
    ($client:expr, $kind:expr, $($json:tt)+) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($kind, serde_json::json!($($json)+));
        }
    };
}

impl Client {
    pub(crate) fn refine_chat(&mut self, text: String, color: MessageColor) {
        *self.client_state.follow_mut(client_state().refine().last_result()) = text.clone();
        self.client_state.follow_mut(client_state().chat_messages()).push(ChatMessage::new(text, color));
    }

    /// Display name of an item id as the client shows it.
    pub(crate) fn refine_item_name(&self, item_id: ItemId) -> String {
        self.library
            .get::<ItemName>(ItemNameKey { item_id, is_identified: true })
            .to_string()
    }

    /// The name of the inventory item at `index`.
    pub(crate) fn refine_inventory_name(&self, index: ragnarok_packets::InventoryIndex) -> String {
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

    /// Handles one `NetworkEvent::Refine`.
    pub(crate) fn handle_refine_event(&mut self, event: RefineEvent, _client_tick: ClientTick) {
        if self.client_state.try_follow(this_entity()).is_none() {
            return;
        }
        match event {
            // ZC_OPEN_REFINING_UI 0x0AA0 -> UIRefiningWnd (MakeWindow), waiting stage.
            RefineEvent::RefiningOpen => {
                refine_event!(self, "refining_open", { "open": true });
                self.open_refining_window();
            }
            // ZC_REFINING_MATERIAL_LIST 0x0AA2: stage 1 (ready) with the materials; the window keeps `[+0xBC]` rows.
            RefineEvent::RefiningMaterials(packet) => {
                let rows: Vec<MaterialRow> = packet
                    .materials
                    .iter()
                    .map(|material| MaterialRow {
                        item_id: material.item_id,
                        name: self.refine_item_name(material.item_id),
                        chance: material.chance,
                        zeny: i64::from(material.zeny),
                        amount: 0,
                        breakable: false,
                    })
                    .collect();
                refine_event!(self, "refining_materials", {
                    "index": packet.index.0, "blessing": packet.blessing,
                    "materials": rows.iter().map(|row| serde_json::json!({ "item_id": row.item_id.0, "chance": row.chance, "zeny": row.zeny })).collect::<Vec<_>>(),
                });
                let name = self.refine_inventory_name(packet.index);
                let refine = self.client_state.follow_mut(client_state().refine());
                refine.refining_index = Some(packet.index);
                refine.refining_name = name;
                refine.refining_blessing_owned = packet.blessing;
                refine.refining_rows = rows;
                refine.refining_choice = 0;
                // The server sends 0x0AA2 right after a result (clif_refineui_info): keep result stage 3 / 4 showing until Return / Again.
                if !matches!(refine.refining_stage, 3 | 4) {
                    refine.refining_stage = 1;
                    refine.refining_result = None;
                }
            }
            // 0x0188: result 0 success (stage 3, 2971 "Upgrade success!"), else failure (stage 4, 2972).
            RefineEvent::RefineResult(packet) => {
                refine_event!(self, "refine_result", { "result": packet.result, "index": packet.index.0, "refine": packet.refine });
                let refine = self.client_state.follow_mut(client_state().refine());
                refine.refining_result = Some((packet.result, packet.refine));
                refine.refining_stage = if packet.result == 0 { 3 } else { 4 };
                // The exe only calls the open window (0xAC41A0) and prints no chat line; without the window (NPC refiner:
                // successrefitem / failedrefitem / downrefitem) it prints 498 / 499 / 1537 in 0xFFFF00.
                if !self.interface.is_window_with_class_open(WindowClass::Refining) {
                    let message = match packet.result {
                        0 => 498,
                        1 => 499,
                        _ => 1537,
                    };
                    let text = self.msg_text(message);
                    self.refine_chat(text, MessageColor::Rgb { red: 255, green: 255, blue: 0 });
                }
            }
            // 0x0ADA broadcast: 3271 success "[%s] successfully upgrades an equipment, [+%d %s] obtained.", 3272 failure.
            RefineEvent::RefineAnnounce(packet) => {
                let item = self.refine_item_name(packet.item_id);
                let template = self.msg_text(if packet.success != 0 { 3271 } else { 3272 });
                let text = template
                    .replacen("%s", &packet.name, 1)
                    .replacen("%d", &packet.refine.to_string(), 1)
                    .replacen("%s", &item, 1);
                refine_event!(self, "refine_announce", { "name": packet.name, "item_id": packet.item_id.0, "refine": packet.refine, "success": packet.success });
                self.refine_chat(text, MessageColor::Broadcast);
            }
            // 0x0221 list of weapons for Upgrade Weapon: UIWeaponRefineWnd (class 0x6F, title 910).
            RefineEvent::WeaponList(entries) => {
                let rows: Vec<ListRow> = entries
                    .iter()
                    .map(|entry| ListRow {
                        name: format!("+{} {}", entry.refine, self.refine_item_name(entry.item_id)),
                        detail: String::new(),
                    })
                    .collect();
                refine_event!(self, "weapon_list", { "count": entries.len() });
                let refine = self.client_state.follow_mut(client_state().refine());
                refine.weapon_entries = entries;
                self.open_refine_list(ListKind::Weapon, rows, Vec::new());
            }
            // 0x0223: 0 success, 1 failure, 2 weapon level too high / not refinable, 3 missing material (911-914).
            RefineEvent::WeaponResult(packet) => {
                refine_event!(self, "weapon_result", { "result": packet.result, "item_id": packet.item_id.0 });
                // 911 / 912 / 913 / 914 hold one `%s` (the item name); results 0 and 1 are printed in 0xCDCD00.
                let (message, color) = match packet.result {
                    0 => (911, MessageColor::Rgb { red: 205, green: 205, blue: 0 }),
                    1 => (912, MessageColor::Rgb { red: 205, green: 205, blue: 0 }),
                    2 => (913, MessageColor::Error),
                    _ => (914, MessageColor::Error),
                };
                let name = self.refine_item_name(packet.item_id);
                let text = self.msg_text(message).replacen("%s", &name, 1);
                self.refine_chat(text, color);
                self.interface.close_window_with_class(WindowClass::RefineList);
            }
            // 0x0B65 repairable items (REPAIRITEM_INFO2): UIItemRepairWnd (class 0x6B, title 812).
            RefineEvent::RepairList(entries) => {
                let rows: Vec<ListRow> = entries
                    .iter()
                    .map(|entry| ListRow {
                        name: format!("+{} {}", entry.refine, self.refine_item_name(entry.item_id)),
                        detail: String::new(),
                    })
                    .collect();
                refine_event!(self, "repair_list", { "count": entries.len() });
                let refine = self.client_state.follow_mut(client_state().refine());
                refine.repair_entries = entries;
                self.open_refine_list(ListKind::Repair, rows, Vec::new());
            }
            // 0x01FE: failed 0 -> 813 "Item has been repaired", else 814.
            RefineEvent::RepairResult { index, failed } => {
                let _ = index; // only read by the MCP event log
                refine_event!(self, "repair_result", { "index": index, "failed": failed });
                let (text, color) = match failed {
                    0 => (self.msg_text(813), MessageColor::Information),
                    _ => (self.msg_text(814), MessageColor::Error),
                };
                self.refine_chat(text, color);
                self.interface.close_window_with_class(WindowClass::RefineList);
            }
            // 0x018D Pharmacy list, 0x01AD arrows, 0x025A other making lists: the list window.
            RefineEvent::MakableList(entries) => {
                let rows: Vec<ListRow> = entries
                    .iter()
                    .map(|entry| ListRow {
                        name: self.refine_item_name(entry.item_id),
                        detail: String::new(),
                    })
                    .collect();
                refine_event!(self, "makable_list", { "count": entries.len() });
                self.client_state.follow_mut(client_state().refine()).makable_entries = entries;
                self.open_refine_list(ListKind::Makable, rows, Vec::new());
            }
            RefineEvent::MakingArrowList(ids) => {
                let rows: Vec<ListRow> = ids.iter().map(|id| ListRow { name: self.refine_item_name(*id), detail: String::new() }).collect();
                refine_event!(self, "making_arrow_list", { "count": ids.len() });
                self.client_state.follow_mut(client_state().refine()).making_ids = ids;
                self.open_refine_list(ListKind::Arrow, rows, Vec::new());
            }
            RefineEvent::MakingItemList { kind, item_ids } => {
                let rows: Vec<ListRow> = item_ids
                    .iter()
                    .map(|id| ListRow { name: self.refine_item_name(*id), detail: String::new() })
                    .collect();
                refine_event!(self, "making_item_list", { "kind": kind, "count": item_ids.len() });
                let refine = self.client_state.follow_mut(client_state().refine());
                refine.making_ids = item_ids;
                refine.making_kind = kind;
                self.open_refine_list(ListKind::Making, rows, Vec::new());
            }
            // 0x018F: result 0 success, 1 failure.
            RefineEvent::MakeItemResult(packet) => {
                refine_event!(self, "make_item_result", { "result": packet.result, "item_id": packet.item_id.0 });
                let name = self.refine_item_name(packet.item_id);
                // 431 "Successfully created %s." / 430 "Failed to create %s."
                let (text, color) = match packet.result {
                    0 => (self.msg_text(431).replacen("%s", &name, 1), MessageColor::Information),
                    _ => (self.msg_text(430).replacen("%s", &name, 1), MessageColor::Error),
                };
                self.refine_chat(text, color);
                self.interface.close_window_with_class(WindowClass::RefineList);
            }
            // 0x0B5A: UIGradeEnchantWnd (0xAB2D00) material list, chance, blessing and protection data.
            RefineEvent::GradeMaterials(packet) => {
                let rows: Vec<MaterialRow> = packet
                    .materials
                    .iter()
                    .map(|material| MaterialRow {
                        item_id: ItemId(material.item_id as u32),
                        name: self.refine_item_name(ItemId(material.item_id as u32)),
                        chance: 0,
                        zeny: i64::from(material.price),
                        amount: i64::from(material.amount),
                        breakable: material.breakable != 0,
                    })
                    .collect();
                refine_event!(self, "grade_materials", {
                    "index": packet.index, "chance": packet.success_chance, "materials": rows.len(),
                });
                if packet.index < 0 {
                    // Selection refused (rAthena sends -1): the window stays on its empty state.
                    self.open_grade_window();
                    return;
                }
                let blessing = packet.blessing.clone();
                let name = self.refine_inventory_name(ragnarok_packets::InventoryIndex(packet.index as u16));
                let grade = self.client_state.follow_mut(client_state().refine());
                grade.grade_index = Some(ragnarok_packets::InventoryIndex(packet.index as u16));
                grade.grade_name = name;
                grade.grade_chance = packet.success_chance;
                grade.grade_rows = rows;
                grade.grade_choice = 0;
                grade.grade_blessing_use = 0;
                grade.grade_protect_item = packet.protect_item_id;
                grade.grade_protect_amount = packet.protect_amount;
                grade.grade_protect_use = false;
                grade.grade_result = None;
                grade.grade_blessing_item = blessing.item_id;
                grade.grade_blessing_owned = blessing.amount;
                grade.grade_blessing_max = blessing.maximum;
                self.open_grade_window();
            }
            // 0x0B5D: 3702 upgraded, 3703 failed, 3704 level decreased, 3705 destroyed, 3706 protected.
            RefineEvent::GradeResult(packet) => {
                refine_event!(self, "grade_result", { "index": packet.index.0, "grade": packet.grade, "result": packet.result });
                // The exe drives the grade window (0xAB4C40) and the effects 0x647-0x649, no chat line.
                self.client_state.follow_mut(client_state().refine()).grade_result = Some((packet.grade, packet.result));
            }
            // 0x0B5E broadcast: 3718 success, 3719 failure.
            RefineEvent::GradeAnnounce(packet) => {
                let item = self.refine_item_name(packet.item_id);
                let template = self.msg_text(if packet.success != 0 { 3718 } else { 3719 });
                // 3718 / 3719 hold three `%s`: the name, the grade letter and the item.
                let grade = ["", "D", "C", "B", "A"].get(packet.grade.max(0) as usize).copied().unwrap_or("").to_owned();
                let text = template
                    .replacen("%s", &packet.name, 1)
                    .replacen("%s", &grade, 1)
                    .replacen("%s", &item, 1);
                refine_event!(self, "grade_announce", { "name": packet.name, "grade": packet.grade, "success": packet.success });
                self.refine_chat(text, MessageColor::Broadcast);
            }
            // 0x0B8F: UIItemReformWnd (0x8E3AE0).
            RefineEvent::ReformOpen(item_id) => {
                refine_event!(self, "reform_open", { "item_id": item_id.0 });
                self.open_reform_window(item_id);
            }
            // 0x0B92: result 0 success; other values are the server's failure reasons.
            RefineEvent::ReformResult { index, result } => {
                refine_event!(self, "reform_result", { "index": index.0, "result": result });
                self.client_state.follow_mut(client_state().refine()).reform_result = Some((index.0, result));
                let (text, color) = match result {
                    0 => (self.msg_text(3847), MessageColor::Information),
                    _ => (self.msg_text(2972), MessageColor::Error),
                };
                self.refine_chat(text, color);
            }
            // 0x0B9F: the message id is a msgstringtable id (3857 success, 3858 failure, 3837 over weight).
            RefineEvent::EnchantResponse(packet) => {
                refine_event!(self, "enchant_response", { "message": packet.message_id, "item_id": packet.item_id.0 });
                let text = self.msg_text(packet.message_id.max(0) as u32);
                let refine = self.client_state.follow_mut(client_state().refine());
                refine.enchant_response = Some((packet.message_id, packet.item_id.0));
                refine.enchant_message = text.clone();
                refine.last_result = text;
            }
            // 0x0A4E: UILapineBoxWnd (0x8E68F0).
            RefineEvent::LaphineSynthesisOpen(item_id) => {
                refine_event!(self, "laphine_open", { "item_id": item_id.0 });
                self.open_laphine_window(item_id);
            }
            // 0x0A50: 0 success, otherwise the failure reason (2971 / 2972).
            RefineEvent::LaphineSynthesisResult(packet) => {
                refine_event!(self, "laphine_result", { "result": packet.result });
                self.client_state.follow_mut(client_state().refine()).laphine_result = Some(i32::from(packet.result));
                // The exe forwards the result to window 0x122 and prints 2897 only when that window is not open.
                if !self.interface.is_window_with_class_open(WindowClass::Laphine) {
                    let text = self.msg_text(2897);
                    self.refine_chat(text, MessageColor::Error);
                }
            }
            // 0x0AB4: UILapineUpgradeBoxWnd (0x8EAFA0).
            RefineEvent::LaphineUpgradeOpen(item_id) => {
                refine_event!(self, "laphine_upgrade_open", { "item_id": item_id.0 });
                self.open_laphine_upgrade_window(item_id);
            }
            // 0x0AB7.
            RefineEvent::LaphineUpgradeResult(result) => {
                refine_event!(self, "laphine_upgrade_result", { "result": result });
                self.client_state.follow_mut(client_state().refine()).laphine_result = Some(i32::from(result));
                let (text, color) = match result {
                    0 => (self.msg_text(2971), MessageColor::Information),
                    _ => (self.msg_text(2972), MessageColor::Error),
                };
                self.refine_chat(text, color);
            }
        }
    }
}

