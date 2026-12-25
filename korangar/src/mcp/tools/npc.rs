//! MCP tools of the NPC script feature (w2-r07-npc): `kg_npc_input`, `kg_npc_market_buy`, `kg_npc_barter`,
//! `kg_npc_open_ui`, `kg_npc_state`, plus the `npc` part of `kg_get_state` and the new `dialog` fields.

use std::time::Duration;

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json, new_chat_lines, state, wait_for, wait_seconds};
use crate::Client;
use crate::features::npc::{NpcInput, NpcInputKind, NpcProgress, NpcStatePathExt};
use crate::input::InputEvent;
use crate::state::{ClientStatePathExt, client_state};

#[derive(Debug)]
pub enum NpcOp {
    Input { value: Option<i32>, text: Option<String>, cancel: bool },
    MarketBuy { items: Vec<(u32, u32)> },
    MarketClose,
    /// `items`: (shop index, item id, amount); either the index or the item id selects the offer.
    BarterBuy { items: Vec<(Option<u32>, Option<u32>, u32)> },
    BarterClose,
    OpenUi { ui_type: u8 },
    State,
}

fn items_schema(key: &str) -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                key: { "type": "integer" },
                "item_id": { "type": "integer" },
                "amount": { "type": "integer" }
            }
        }
    })
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_npc_input",
        title: "NPC input",
        description: "Answers an open NPC input box like the OK button: number (ZC_OPEN_EDITDLG 0x0142 -> CZ_INPUT_EDITDLG 0x0143) or \
                      text (0x01D4 -> 0x01D5); cancel=true presses Cancel (0x0146). Waits up to wait_seconds for the box to open \
                      first, then for the NPC's next dialog text. Returns the dialog before and after.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "value": { "type": "integer", "description": "Number for a number box." },
                "text": { "type": "string", "description": "Text for a text box." },
                "cancel": { "type": "boolean" },
                "wait_seconds": { "type": "integer", "description": "Default 5." }
            } })
        },
    },
    ToolSpec {
        name: "kg_npc_market_buy",
        title: "NPC market buy",
        description: "Buys from an open NPC market (ZC_NPC_MARKET_OPEN 0x0B7A) with CZ_NPC_MARKET_PURCHASE 0x09D6 and waits for \
                      ZC_NPC_MARKET_PURCHASE_RESULT 0x0B4E; close=true closes the market (0x09D8). Returns the market list, result \
                      and zeny before/after.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "items": items_schema("item_id"),
                "close": { "type": "boolean" },
                "wait_seconds": { "type": "integer", "description": "Default 5." }
            } })
        },
    },
    ToolSpec {
        name: "kg_npc_barter",
        title: "NPC barter",
        description: "Barter shop (ZC_NPC_BARTER_MARKET_ITEMINFO 0x0B78) or extended barter (0x0B79): action list (default), buy \
                      (items by shop_index or item_id; CZ_NPC_BARTER_MARKET_PURCHASE 0x0B0F / 0x0B57) or close (0x0B12 / 0x0B58). \
                      buy waits until the inventory changes.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["list", "buy", "close"] },
                "items": items_schema("shop_index"),
                "wait_seconds": { "type": "integer", "description": "Default 5." }
            } })
        },
    },
    ToolSpec {
        name: "kg_npc_open_ui",
        title: "Open UI",
        description: "Asks the server for a UI with CZ_OPEN_UI 0x0A68 (5 = attendance, 2 = macro register, 3 = macro detector) and \
                      waits for ZC_UI_OPEN 0x0AE2 / 0x0B9A. Returns npc.last_ui_open and the new chat lines.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "ui_type": { "type": "integer" },
                "wait_seconds": { "type": "integer", "description": "Default 4." }
            }, "required": ["ui_type"] })
        },
    },
    ToolSpec {
        name: "kg_npc_state",
        title: "NPC state",
        description: "NPC script state: input box, cutin, progress bars, market / barter lists, text align, showdigit, BGM, last \
                      open_ui, talkie box and showscript text.",
        read_only: true,
        schema: || json!({ "type": "object", "properties": {} }),
    },
];

fn u32_arg(args: &Args, name: &str) -> Result<Option<u32>, String> {
    args.int(name)?
        .map(|value| u32::try_from(value).map_err(|_| format!("{name} out of range")))
        .transpose()
}

fn item_list(args: &Args, key: &str) -> Result<Vec<(Option<u32>, Option<u32>, u32)>, String> {
    let Some(Value::Array(items)) = args.0.get("items") else {
        return Ok(Vec::new());
    };
    items
        .iter()
        .map(|item| {
            let item = Args(item);
            let amount = u32_arg(&item, "amount")?.unwrap_or(1);
            Ok((u32_arg(&item, key)?, u32_arg(&item, "item_id")?, amount))
        })
        .collect()
}

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_npc_input" => input(args, context),
        "kg_npc_market_buy" => market_buy(args, context),
        "kg_npc_barter" => barter(args, context),
        "kg_npc_open_ui" => open_ui(args, context),
        "kg_npc_state" => call_json(context, Op::Npc(NpcOp::State)).map(ToolResult::json),
        _ => return None,
    })
}

fn input(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let wait = wait_seconds(args, 5)?;
    let value = args
        .int("value")?
        .map(|value| i32::try_from(value).map_err(|_| "value out of range".to_owned()))
        .transpose()?;
    let text = args.string("text");
    let cancel = args.bool("cancel", false);
    let (before, opened, _) = wait_for(context, wait, u64::MAX, |state| !state.pointer("/npc/input").is_none_or(Value::is_null))?;
    if !opened {
        return Err("No NPC input box is open.".to_owned());
    }
    let text_before = before.pointer("/dialog/text").cloned();
    let queued = call_json(context, Op::Npc(NpcOp::Input { value, text, cancel }))?;
    let (after, answered, _) = wait_for(context, wait, u64::MAX, |state| {
        state.pointer("/npc/input").is_none_or(Value::is_null) && state.pointer("/dialog/text").cloned() != text_before
    })?;
    Ok(ToolResult::json(json!({
        "queued": queued,
        "answered": answered,
        "input_before": before.pointer("/npc/input"),
        "dialog_before": before["dialog"],
        "dialog": after["dialog"],
    })))
}

fn market_buy(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let wait = wait_seconds(args, 5)?;
    if args.bool("close", false) {
        return call_json(context, Op::Npc(NpcOp::MarketClose)).map(ToolResult::json);
    }
    let items = item_list(args, "item_id")?
        .into_iter()
        .map(|(_, item_id, amount)| item_id.map(|item_id| (item_id, amount)).ok_or_else(|| "Every item needs item_id.".to_owned()))
        .collect::<Result<Vec<_>, String>>()?;
    let before = state(context, 0)?;
    let result_before = before.pointer("/npc/market_result_sequence").and_then(Value::as_u64).unwrap_or(0);
    let total_before = before["chat_total"].as_u64().unwrap_or(0);
    let queued = call_json(context, Op::Npc(NpcOp::MarketBuy { items }))?;
    let (after, done, _) = wait_for(context, wait, u64::MAX, |state| {
        state.pointer("/npc/market_result_sequence").and_then(Value::as_u64).unwrap_or(0) > result_before
    })?;
    // Zeny arrives in its own UpdateStat.
    std::thread::sleep(Duration::from_millis(400));
    let after = if done { state(context, 30)? } else { after };
    Ok(ToolResult::json(json!({
        "done": done,
        "queued": queued,
        "result": after.pointer("/npc/market_result"),
        "zeny_before": before["stats"]["zeny"],
        "zeny_after": after["stats"]["zeny"],
        "new_chat": new_chat_lines(&after, total_before),
    })))
}

fn barter(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let wait = wait_seconds(args, 5)?;
    match args.string("action").as_deref().unwrap_or("list") {
        "list" => call_json(context, Op::Npc(NpcOp::State)).map(ToolResult::json),
        "close" => call_json(context, Op::Npc(NpcOp::BarterClose)).map(ToolResult::json),
        "buy" => {
            let items = item_list(args, "shop_index")?;
            let before = state(context, 0)?;
            let total_before = before["chat_total"].as_u64().unwrap_or(0);
            let inventory_before = before["inventory"].clone();
            let queued = call_json(context, Op::Npc(NpcOp::BarterBuy { items }))?;
            let (after, done, _) = wait_for(context, wait, u64::MAX, |state| state["inventory"] != inventory_before)?;
            std::thread::sleep(Duration::from_millis(400));
            let after = if done { state(context, 30)? } else { after };
            Ok(ToolResult::json(json!({
                "done": done,
                "queued": queued,
                "zeny_before": before["stats"]["zeny"],
                "zeny_after": after["stats"]["zeny"],
                "new_chat": new_chat_lines(&after, total_before),
            })))
        }
        other => Err(format!("Unknown action '{other}' (list, buy, close).")),
    }
}

fn open_ui(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let wait = wait_seconds(args, 4)?;
    let ui_type = u8::try_from(args.required_int("ui_type")?).map_err(|_| "ui_type out of range".to_owned())?;
    let before = state(context, 0)?;
    let total_before = before["chat_total"].as_u64().unwrap_or(0);
    let sequence_before = before.pointer("/npc/ui_open_sequence").and_then(Value::as_u64).unwrap_or(0);
    let queued = call_json(context, Op::Npc(NpcOp::OpenUi { ui_type }))?;
    let (after, done, _) = wait_for(context, wait, u64::MAX, |state| {
        state.pointer("/npc/ui_open_sequence").and_then(Value::as_u64).unwrap_or(0) > sequence_before
            || state["chat_total"].as_u64().unwrap_or(0) > total_before
    })?;
    Ok(ToolResult::json(json!({
        "done": done,
        "queued": queued,
        "last_ui_open": after.pointer("/npc/last_ui_open"),
        "new_chat": new_chat_lines(&after, total_before),
    })))
}

fn progress_json(progress: &NpcProgress) -> Value {
    json!({
        "entity_id": progress.entity_id.map(|id| id.0),
        "color": format!("#{:06X}", progress.color & 0xFF_FFFF),
        "seconds": progress.seconds,
        "fraction": (progress.fraction() * 100.0).round() / 100.0,
    })
}

impl Client {
    /// The `npc` part of `kg_get_state`.
    pub(crate) fn mcp_npc_json(&self) -> Value {
        let npc = self.client_state.follow(client_state().npc());
        let (market_result_sequence, market_result) = self
            .mcp
            .as_ref()
            .and_then(|mcp| mcp.shop_result.clone())
            .map_or((0, None), |(sequence, text)| (sequence, Some(text)));
        json!({
            "input": npc.input.as_ref().map(|input| json!({
                "npc_id": input.npc_id.0,
                "kind": match input.kind { NpcInputKind::Number => "number", NpcInputKind::Text => "text" },
            })),
            "cutin": npc.cutin.as_ref().map(|cutin| json!({ "image": cutin.image_name, "location": cutin.location })),
            "progress": npc.progress.as_ref().map(progress_json),
            "unit_progress": npc.unit_progress.iter().map(progress_json).collect::<Vec<_>>(),
            "progress_done_count": npc.progress_done_count,
            "market_open": npc.market_open,
            "market": npc.market.iter().map(|item| json!({
                "item_id": item.name_id, "item_type": item.item_type, "price": item.price.0, "quantity": item.quantity,
                "weight": item.weight, "location": item.location,
            })).collect::<Vec<_>>(),
            "market_result_sequence": market_result_sequence,
            "market_result": market_result,
            "barter_open": npc.barter_open,
            "barter": npc.barter.iter().map(|item| json!({
                "shop_index": item.shop_index, "item_id": item.item_id.0, "item_type": item.item_type, "amount": item.amount,
                "currency_item_id": item.currency_item_id.0, "currency_amount": item.currency_amount, "weight": item.weight,
            })).collect::<Vec<_>>(),
            "expanded_barter_open": npc.expanded_barter_open,
            "expanded_barter": npc.expanded_barter.iter().map(|item| json!({
                "shop_index": item.shop_index, "item_id": item.item_id.0, "item_type": item.item_type, "amount": item.amount,
                "weight": item.weight, "zeny": item.zeny,
                "currencies": item.currencies.iter().map(|currency| json!({
                    "item_id": currency.item_id.0, "amount": currency.amount, "refine_level": currency.refine_level,
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "text_align": npc.text_align,
            "digit": npc.digit.map(|(kind, value)| json!({ "type": kind, "value": value })),
            "bgm": npc.bgm,
            "last_ui_open": npc.last_ui_open.map(|(ui_type, data)| json!({ "ui_type": ui_type, "data": data })),
            "ui_open_sequence": npc.ui_open_count,
            "dynamic_npc_result": npc.dynamic_npc_result,
            "talkbox": npc.talkbox.as_ref().map(|(id, text)| json!({ "entity_id": id.0, "text": text })),
            "show_script": npc.show_script.as_ref().map(|(id, text)| json!({ "entity_id": id.0, "text": text })),
        })
    }

    /// Extra fields of `kg_get_state.dialog` (plan.md 3.3: `cutin`, `progress`, `input_kind`).
    pub(crate) fn mcp_npc_dialog_fields(&self, dialog: &mut Value) {
        let npc = self.client_state.follow(client_state().npc());
        dialog["input_kind"] = json!(npc.input.as_ref().map(|input| match input.kind {
            NpcInputKind::Number => "number",
            NpcInputKind::Text => "text",
        }));
        dialog["cutin"] = json!(npc.cutin.as_ref().map(|cutin| json!({ "image": cutin.image_name, "location": cutin.location })));
        dialog["progress"] = json!(npc.progress.as_ref().map(progress_json));
    }

    /// Whether the NPC feature has something the dialog part of `kg_get_state` should show without a dialog window.
    pub(crate) fn mcp_npc_dialog_active(&self) -> bool {
        let npc = self.client_state.follow(client_state().npc());
        npc.input.is_some() || npc.cutin.is_some() || npc.progress.is_some()
    }

    fn mcp_npc_queue(&mut self, input: NpcInput) {
        self.input_event_buffer.push(InputEvent::Npc(input));
    }

    pub(crate) fn mcp_npc_op(&mut self, op: NpcOp) -> Result<Value, String> {
        match op {
            NpcOp::State => Ok(self.mcp_npc_json()),
            NpcOp::Input { value, text, cancel } => {
                self.mcp_require_in_game()?;
                let input = self
                    .client_state
                    .follow(client_state().npc().input())
                    .clone()
                    .ok_or_else(|| "No NPC input box is open.".to_owned())?;
                let event = match (cancel, input.kind, value, text) {
                    (true, ..) => NpcInput::CancelInput,
                    (false, NpcInputKind::Number, Some(value), _) => NpcInput::SubmitNumber { value },
                    (false, NpcInputKind::Number, None, Some(text)) => NpcInput::SubmitNumber {
                        value: text.trim().parse().map_err(|_| format!("'{text}' is not a number."))?,
                    },
                    (false, NpcInputKind::Text, _, Some(text)) => NpcInput::SubmitText { text },
                    (false, NpcInputKind::Text, Some(value), None) => NpcInput::SubmitText { text: value.to_string() },
                    (false, kind, ..) => return Err(format!("The {kind:?} box needs a value (value or text).")),
                };
                self.mcp_npc_queue(event);
                Ok(json!({ "queued": "npc_input", "npc_id": input.npc_id.0 }))
            }
            NpcOp::MarketBuy { items } => {
                self.mcp_require_in_game()?;
                let npc = self.client_state.follow(client_state().npc());
                if !npc.market_open {
                    return Err("No NPC market is open.".to_owned());
                }
                for (item_id, amount) in &items {
                    let offer = npc
                        .market
                        .iter()
                        .find(|offer| offer.name_id == *item_id)
                        .ok_or_else(|| format!("Item {item_id} is not offered."))?;
                    if *amount > offer.quantity {
                        return Err(format!("Only {} of item {item_id} left.", offer.quantity));
                    }
                }
                if items.is_empty() {
                    return Err("Give items.".to_owned());
                }
                self.mcp_npc_queue(NpcInput::MarketBuy { items: items.clone() });
                Ok(json!({ "queued": "market_buy", "items": items }))
            }
            NpcOp::MarketClose => {
                self.mcp_npc_queue(NpcInput::CloseMarket);
                Ok(json!({ "queued": "market_close" }))
            }
            NpcOp::BarterBuy { items } => {
                self.mcp_require_in_game()?;
                let npc = self.client_state.follow(client_state().npc());
                let offers: Vec<(u32, u32)> = if npc.expanded_barter_open {
                    npc.expanded_barter.iter().map(|offer| (offer.shop_index, offer.item_id.0)).collect()
                } else if npc.barter_open {
                    npc.barter.iter().map(|offer| (offer.shop_index, offer.item_id.0)).collect()
                } else {
                    return Err("No barter shop is open.".to_owned());
                };
                let picked = items
                    .iter()
                    .map(|(shop_index, item_id, amount)| {
                        offers
                            .iter()
                            .find(|(index, id)| Some(*index) == *shop_index || (shop_index.is_none() && Some(*id) == *item_id))
                            .map(|(index, _)| (*index, *amount))
                            .ok_or_else(|| format!("No offer for shop_index {shop_index:?} / item_id {item_id:?}."))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                if picked.is_empty() {
                    return Err("Give items.".to_owned());
                }
                let extended = npc.expanded_barter_open;
                self.mcp_npc_queue(match extended {
                    true => NpcInput::ExpandedBarterBuy { items: picked.clone() },
                    false => NpcInput::BarterBuy { items: picked.clone() },
                });
                Ok(json!({ "queued": "barter_buy", "extended": extended, "items": picked }))
            }
            NpcOp::BarterClose => {
                let npc = self.client_state.follow(client_state().npc());
                let event = match (npc.expanded_barter_open, npc.barter_open) {
                    (true, _) => NpcInput::CloseExpandedBarter,
                    (false, true) => NpcInput::CloseBarter,
                    _ => return Err("No barter shop is open.".to_owned()),
                };
                self.mcp_npc_queue(event);
                Ok(json!({ "queued": "barter_close" }))
            }
            NpcOp::OpenUi { ui_type } => {
                self.mcp_require_in_game()?;
                self.mcp_npc_queue(NpcInput::OpenUi { ui_type });
                Ok(json!({ "queued": "open_ui", "ui_type": ui_type }))
            }
        }
    }
}
