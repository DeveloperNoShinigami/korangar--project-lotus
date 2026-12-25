//! MCP tools of the refine feature (w4-r22-refine-enchant): `kg_refine`, `kg_repair`, `kg_enchant`, `kg_laphine`, and the
//! main-thread side of their operations. Every operation queues the same `RefineInput` a click would.

use ragnarok_packets::{InventoryIndex, ItemId};
use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::refine::RefineInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of the refine tools that run on the main thread.
#[derive(Debug)]
pub enum RefineOp {
    /// The state of all refine windows.
    State,
    /// Queue one input event (needs a map session).
    Input(RefineInput),
    /// The rows of the list window.
    List,
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_refine",
        title: "Refine",
        description: "Refine window (UIRefiningWnd, opened by the server with 0x0AA0): op state (default), open (window state), add \
                      (index: equipment, 0x0AA1), material (slot), blessing, refine (0x0AA3), again, return, close (0x0AA4).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "op": { "type": "string", "enum": ["state", "open", "add", "material", "blessing", "refine", "again", "return", "close"] },
                "index": { "type": "integer", "description": "Inventory index (kg_get_state.inventory[].index)." },
                "slot": { "type": "integer" } } })
        },
    },
    ToolSpec {
        name: "kg_repair",
        title: "Repair and crafting lists",
        description: "The list window (repair 0x0B65, weapon refine 0x0221, Pharmacy 0x018D, arrows 0x01AD, other making lists \
                      0x025A, equipment pickers): op list (default, rows), repair or pick (row: the 0-based row, sends the \
                      matching request), close.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "op": { "type": "string", "enum": ["list", "repair", "pick", "close"] },
                "row": { "type": "integer" } } })
        },
    },
    ToolSpec {
        name: "kg_enchant",
        title: "Enchant, grade enchant, reform",
        description: "Grade enchant (0x0B59-0x0B5E), enchant UI (0x0B9B-0x0BA0) and item reform (0x0B8F-0x0B92) windows: op state \
                      (default), grade_select / grade_material / grade_blessing / grade_protect / grade_start / grade_close, \
                      enchant_select / random / perfect (item_id) / upgrade (slot) / reset / ui_tab / ui_slot / ui_option (slot = tab, socket or row of the window) / ui_go / enchant_close, reform_select / reform \
                      / reform_close.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "op": { "type": "string" },
                "index": { "type": "integer", "description": "Inventory index." },
                "slot": { "type": "integer" },
                "item_id": { "type": "integer" },
                "up": { "type": "boolean" } } })
        },
    },
    ToolSpec {
        name: "kg_laphine",
        title: "Laphine synthesis and upgrade",
        description: "Laphine synthesis (0x0A4E-0x0A70) and upgrade (0x0AB4-0x0AB7): op state (default), add (index, amount), clear, \
                      make, close, upgrade_select (index), upgrade, upgrade_close.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "op": { "type": "string", "enum": ["state", "add", "clear", "picker", "make", "close", "upgrade_select", "upgrade", "upgrade_close"] },
                "index": { "type": "integer" }, "amount": { "type": "integer" } } })
        },
    },
];

fn index(args: &Args) -> Result<InventoryIndex, String> {
    let value = args.required_int("index")?;
    u16::try_from(value).map(InventoryIndex).map_err(|_| "index out of range".to_owned())
}

fn parse(name: &str, args: &Args) -> Result<RefineOp, String> {
    let op = args.string("op").unwrap_or_default();
    let input = match (name, op.as_str()) {
        (_, "" | "state") => return Ok(RefineOp::State),
        ("kg_refine", "open") => return Ok(RefineOp::State),
        ("kg_refine", "add") => RefineInput::RefiningSelect(index(args)?),
        ("kg_refine", "material") => RefineInput::RefiningMaterial(args.required_int("slot")?.max(0) as usize),
        ("kg_refine", "blessing") => RefineInput::RefiningBlessing,
        ("kg_refine", "refine") => RefineInput::RefiningStart,
        ("kg_refine", "again") => RefineInput::RefiningAgain,
        ("kg_refine", "return") => RefineInput::RefiningReturn,
        ("kg_refine", "close") => RefineInput::RefiningClose,
        ("kg_repair", "list") => return Ok(RefineOp::List),
        ("kg_repair", "repair" | "pick") => RefineInput::ListPick(args.required_int("row")?.max(0) as usize),
        ("kg_repair", "close") => RefineInput::ListClose,
        ("kg_enchant", "grade_select") => RefineInput::GradeSelect(index(args)?),
        ("kg_enchant", "grade_material") => RefineInput::GradeMaterial(args.required_int("slot")?.max(0) as usize),
        ("kg_enchant", "grade_blessing") => RefineInput::GradeBlessing { up: args.bool("up", true) },
        ("kg_enchant", "grade_protect") => RefineInput::GradeProtect,
        ("kg_enchant", "grade_start") => RefineInput::GradeStart,
        ("kg_enchant", "grade_close") => RefineInput::GradeClose,
        ("kg_enchant", "enchant_select") => RefineInput::EnchantSelect(index(args)?),
        ("kg_enchant", "random") => RefineInput::EnchantRandom,
        ("kg_enchant", "perfect") => RefineInput::EnchantPerfect { item_id: ItemId(args.required_int("item_id")? as u32) },
        ("kg_enchant", "upgrade") => RefineInput::EnchantUpgrade { slot: args.required_int("slot")? as i16 },
        ("kg_enchant", "reset") => RefineInput::EnchantReset,
        ("kg_enchant", "ui_tab") => RefineInput::EnchantTab(args.required_int("slot")?.clamp(0, 3) as u8),
        ("kg_enchant", "ui_slot") => RefineInput::EnchantPickSlot(args.required_int("slot")?.clamp(0, 3) as u8),
        ("kg_enchant", "ui_option") => RefineInput::EnchantPickOption(args.required_int("slot")?.max(0) as usize),
        ("kg_enchant", "ui_go") => RefineInput::EnchantGo,
        ("kg_enchant", "enchant_close") => RefineInput::EnchantClose,
        ("kg_enchant", "reform_select") => RefineInput::ReformSelect(index(args)?),
        ("kg_enchant", "reform") => RefineInput::ReformStart,
        ("kg_enchant", "reform_close") => RefineInput::ReformClose,
        ("kg_laphine", "add") => RefineInput::LaphineAdd {
            index: index(args)?,
            amount: u16::try_from(args.int("amount")?.unwrap_or(1)).map_err(|_| "amount out of range".to_owned())?,
        },
        ("kg_laphine", "clear") => RefineInput::LaphineClear,
        ("kg_laphine", "picker") => RefineInput::LaphinePicker,
        ("kg_laphine", "make") => RefineInput::LaphineMake,
        ("kg_laphine", "close") => RefineInput::LaphineClose,
        ("kg_laphine", "upgrade_select") => RefineInput::UpgradeSelect(index(args)?),
        ("kg_laphine", "upgrade") => RefineInput::UpgradeStart,
        ("kg_laphine", "upgrade_close") => RefineInput::UpgradeClose,
        (_, other) => return Err(format!("unknown op {other}")),
    };
    Ok(RefineOp::Input(input))
}

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if !matches!(name, "kg_refine" | "kg_repair" | "kg_enchant" | "kg_laphine") {
        return None;
    }
    let op = match parse(name, args) {
        Ok(op) => op,
        Err(error) => return Some(Err(error)),
    };
    Some(call_json(context, Op::Refine(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_refine_op(&mut self, op: RefineOp) -> Result<Value, String> {
        match op {
            RefineOp::Input(input) => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Refine(input.clone()));
                Ok(json!({ "queued": format!("{input:?}") }))
            }
            RefineOp::State | RefineOp::List => {
                let refine = self.client_state.follow(client_state().refine());
                let rows = |items: &[crate::features::refine::state::MaterialRow]| -> Vec<Value> {
                    items
                        .iter()
                        .map(|row| json!({ "item_id": row.item_id.0, "name": row.name, "chance": row.chance, "zeny": row.zeny, "amount": row.amount, "breakable": row.breakable }))
                        .collect()
                };
                Ok(json!({
                    "refining": {
                        "open": self.interface.is_window_with_class_open(WindowClass::Refining),
                        "stage": refine.refining_stage,
                        "index": refine.refining_index.map(|index| index.0),
                        "name": refine.refining_name,
                        "blessing_owned": refine.refining_blessing_owned,
                        "use_blessing": refine.refining_use_blessing,
                        "choice": refine.refining_choice,
                        "materials": rows(&refine.refining_rows),
                        "result": refine.refining_result.map(|(result, level)| json!({ "result": result, "refine": level })),
                    },
                    "grade": {
                        "open": self.interface.is_window_with_class_open(WindowClass::GradeEnchant),
                        "index": refine.grade_index.map(|index| index.0),
                        "name": refine.grade_name,
                        "chance": refine.grade_chance,
                        "blessing": { "item_id": refine.grade_blessing_item, "owned": refine.grade_blessing_owned, "max": refine.grade_blessing_max, "use": refine.grade_blessing_use },
                        "protect": { "item_id": refine.grade_protect_item, "amount": refine.grade_protect_amount, "use": refine.grade_protect_use },
                        "choice": refine.grade_choice,
                        "materials": rows(&refine.grade_rows),
                        "result": refine.grade_result.map(|(grade, result)| json!({ "grade": grade, "result": result })),
                    },
                    "enchant": {
                        "open": self.interface.is_window_with_class_open(WindowClass::Enchant),
                        "group": refine.enchant_group,
                        "index": refine.enchant_index.map(|index| index.0),
                        "response": refine.enchant_response.map(|(message, item)| json!({ "message": message, "item_id": item })),
                        "message": refine.enchant_message,
                        "tab": refine.enchant_tab,
                        "slot": refine.enchant_pick_slot,
                        "option": refine.enchant_pick_option,
                        "cards": refine.enchant_cards,
                        "candidates": refine.enchant_candidates.iter().map(|row| json!({ "index": row.index.0, "name": row.name, "refine": row.refine, "cards": row.cards })).collect::<Vec<_>>(),
                        "data": refine.enchant_data.as_ref().map(|data| json!({ "order": data.order, "targets": data.targets, "min_refine": data.min_refine, "slots": data.slots.iter().map(|(slot, row)| json!({ "slot": slot, "enchants": row.enchants.len(), "perfect": row.perfect.len(), "upgrade": row.upgrade.len() })).collect::<Vec<_>>() })),
                    },
                    "reform": {
                        "open": self.interface.is_window_with_class_open(WindowClass::ItemReform),
                        "item_id": refine.reform_item,
                        "index": refine.reform_index.map(|index| index.0),
                        "result": refine.reform_result.map(|(index, result)| json!({ "index": index, "result": result })),
                    },
                    "laphine": {
                        "open": self.interface.is_window_with_class_open(WindowClass::Laphine),
                        "item_id": refine.laphine_item,
                        "names": refine.laphine_names,
                        "picked": refine.laphine_picked.iter().map(|(index, amount)| json!({ "index": index.0, "amount": amount })).collect::<Vec<_>>(),
                        "upgrade_open": self.interface.is_window_with_class_open(WindowClass::LaphineUpgrade),
                        "upgrade_index": refine.laphine_upgrade_index.map(|index| index.0),
                        "result": refine.laphine_result,
                    },
                    "list": {
                        "open": self.interface.is_window_with_class_open(WindowClass::RefineList),
                        "kind": refine.list_kind.map(|kind| format!("{kind:?}")),
                        "scroll": refine.list_scroll, "rows": refine.list_rows.iter().map(|row| row.name.clone()).collect::<Vec<_>>(),
                    },
                    "last_result": refine.last_result,
                }))
            }
        }
    }
}
