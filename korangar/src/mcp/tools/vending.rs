//! MCP tools for vending (`kg_vending`) and the buying store (`kg_buying_store`). Every action drives the same input
//! events as the windows: `setup` fills the open setup window (drops, prices, name) and presses OK, `list` clicks the
//! shop sign, `buy_from` / `sell` fill the purchase list of the open shop and press Buy / Sell (and the deal
//! confirmation's Buy), `close` presses the own shop's close button.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::cart::CartStatePathExt;
use crate::features::vending::{VendingInput, VendingStatePathExt};
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// One row of a setup / buy / sell action: an item by id or by index (cart, inventory or shop row).
#[derive(Debug, Clone, Copy)]
pub struct OpRow {
    item_id: Option<u32>,
    index: Option<u32>,
    amount: u32,
    price: u32,
}

/// Operations of the vending tools that run on the main thread.
#[derive(Debug)]
pub enum VendingOp {
    State,
    /// A click on the sign of `account_id`.
    List { account_id: u32, buying: bool },
    /// `ok` false: the rows and prices are filled and every price goes through 0x5FF830 (as when its edit loses the
    /// focus), OK is not pressed. `price_check` sets the safe check box [0x113947D] first.
    Setup { name: String, limit: u32, rows: Vec<OpRow>, ok: bool, price_check: Option<bool> },
    /// Fills the purchase (sell) list of the open shop and presses Buy (Sell) and the confirmation's Buy.
    Trade { rows: Vec<OpRow>, confirm: bool },
    Input(VendingInput),
    /// Raw map server packets run through the packet handlers as if the server had sent them (processed next frame).
    Inject(Vec<u8>),
}

fn rows_schema() -> Value {
    json!({ "type": "array", "items": { "type": "object", "properties": {
        "item_id": { "type": "integer" },
        "index": { "type": "integer", "description": "cart / inventory index, or the shop row for buy_from" },
        "amount": { "type": "integer" },
        "price": { "type": "integer" }
    }}})
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_vending",
        title: "Vending",
        description: "Vending through the original windows. action: state (default) | setup (name, items [{item_id or cart \
                      index, amount, price}]: fills the open setup window (cast the Vending skill first) and presses OK; \
                      sends 0x01B2) | cancel (setup cancel) | list (account_id: the shop sign click, 0x0130) | buy_from \
                      (items [{item_id or row, amount}]: fills the purchase list of the open shop, presses Buy and the \
                      confirmation's Buy, 0x0801) | close (the own shop's close button, 0x012E, then the history) | \
                      log_close | shop_close (the shop and purchase windows) | ok (the setup OK) | confirm (the confirmation's Buy) | select (row, purchase) | import (0x228) | \
                      timed_close (button 0x1F2) | question (accept) | sign_right_click | location (x, y) | inject (hex: \
                      raw map server packets, handled next frame). Returns the vending state.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["state", "setup", "cancel", "list", "buy_from", "close", "log_close",
                    "shop_close", "ok", "confirm", "select", "import", "timed_close", "question", "sign_right_click", "location", "inject"] },
                "name": { "type": "string" },
                "account_id": { "type": "integer" },
                "confirm": { "type": "boolean", "description": "buy_from: press the confirmation's Buy (default true)." },
                "items": rows_schema(),
                "row": { "type": "integer" },
                "purchase": { "type": "boolean" },
                "accept": { "type": "boolean" },
                "x": { "type": "integer" },
                "y": { "type": "integer" },
                "hex": { "type": "string" },
                "ok": { "type": "boolean", "description": "setup: press OK (default true); false leaves the window open." },
                "price_check": { "type": "boolean", "description": "setup: the safe check box (MSI 2479)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_buying_store",
        title: "Buying store",
        description: "Buying store through the original windows. action: state (default) | setup (name, limit, items \
                      [{item_id or inventory index, amount, price}]: fills the open setup window (cast Open Buying Store \
                      first) and presses OK; 0x0811) | cancel | list (account_id: the sign click, 0x0817) | sell (items \
                      [{item_id or inventory index, amount}]: fills the sell list of the open store and presses Sell, \
                      0x0819) | close (0x0815). Returns the vending state.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["state", "setup", "cancel", "list", "sell", "close", "log_close"] },
                "name": { "type": "string" },
                "limit": { "type": "integer" },
                "account_id": { "type": "integer" },
                "items": rows_schema()
            }})
        },
    },
];

fn rows(args: &Args) -> Vec<OpRow> {
    let number = |row: &Value, key: &str| row.get(key).and_then(Value::as_u64).map(|value| value as u32);
    args.0
        .get("items")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .map(|row| OpRow {
                    item_id: number(row, "item_id"),
                    index: number(row, "index"),
                    amount: number(row, "amount").unwrap_or(1).max(1),
                    price: number(row, "price").unwrap_or(0),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    let buying = match name {
        "kg_vending" => false,
        "kg_buying_store" => true,
        _ => return None,
    };
    Some((|| {
        let op = match args.string("action").as_deref().unwrap_or("state") {
            "state" => VendingOp::State,
            "setup" => VendingOp::Setup {
                name: args.string("name").ok_or("setup needs name")?,
                limit: args.int("limit")?.unwrap_or(0).clamp(0, i64::from(i32::MAX)) as u32,
                rows: rows(args),
                ok: args.0.get("ok").and_then(Value::as_bool).unwrap_or(true),
                price_check: args.0.get("price_check").and_then(Value::as_bool),
            },
            "ok" => VendingOp::Input(VendingInput::MakeOk { zero_ok: false, billion_ok: false }),
            "cancel" => VendingOp::Input(VendingInput::MakeCancel),
            "list" => VendingOp::List {
                account_id: args.int("account_id")?.ok_or("list needs account_id")? as u32,
                buying,
            },
            "buy_from" if !buying => VendingOp::Trade {
                rows: rows(args),
                confirm: args.0.get("confirm").and_then(Value::as_bool).unwrap_or(true),
            },
            "sell" if buying => VendingOp::Trade { rows: rows(args), confirm: false },
            "close" => VendingOp::Input(VendingInput::MyShopClose),
            "log_close" => VendingOp::Input(VendingInput::LogClose),
            "shop_close" => VendingOp::Input(VendingInput::PurchaseCancel),
            "confirm" => VendingOp::Input(VendingInput::ConfirmBuy),
            "select" => VendingOp::Input(VendingInput::Select {
                purchase: args.0.get("purchase").and_then(Value::as_bool).unwrap_or(false),
                row: args.int("row")?.unwrap_or(0).max(0) as usize,
            }),
            "import" => VendingOp::Input(VendingInput::Import),
            "timed_close" => VendingOp::Input(VendingInput::TimedClose),
            "question" => VendingOp::Input(VendingInput::Question {
                accept: args.0.get("accept").and_then(Value::as_bool).unwrap_or(false),
            }),
            "sign_right_click" => VendingOp::Input(VendingInput::SignRightClick),
            "location" => VendingOp::Input(VendingInput::LocationPick {
                x: args.int("x")?.ok_or("location needs x")?.clamp(0, 0xFFFF) as u16,
                y: args.int("y")?.ok_or("location needs y")?.clamp(0, 0xFFFF) as u16,
            }),
            "inject" => {
                let hex: String = args.string("hex").ok_or("inject needs hex")?.chars().filter(|c| !c.is_whitespace()).collect();
                let bytes = (0..hex.len())
                    .step_by(2)
                    .map(|at| hex.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok()))
                    .collect::<Option<Vec<u8>>>()
                    .ok_or("hex must be pairs of hex digits")?;
                VendingOp::Inject(bytes)
            }
            other => return Err(format!("Unknown action '{other}'.")),
        };
        call_json(context, Op::Vending(op)).map(ToolResult::json)
    })())
}

fn row_json(row: &crate::features::vending::VendRow) -> Value {
    json!({
        "index": row.item.index.0,
        "item_id": row.item.item_id.0,
        "name": row.item.metadata.name,
        "amount": row.amount,
        "price": row.price,
    })
}

impl Client {
    /// The vending state as the windows show it.
    pub(crate) fn mcp_vending_json(&self) -> Value {
        let vending = self.client_state.follow(client_state().vending());
        let open = |class| self.interface.is_window_with_class_open(class);
        json!({
            "windows": {
                "make": open(WindowClass::VendShopMake),
                "mirror": open(WindowClass::VendMirror),
                "shop": open(WindowClass::VendShop),
                "purchase": open(WindowClass::VendPurchase),
                "my_shop": open(WindowClass::VendMyShop),
                "confirm": open(WindowClass::VendConfirm),
                "log": open(WindowClass::VendLog),
                "quantity": open(WindowClass::VendQuantity),
                "question": open(WindowClass::VendQuestion),
            },
            "signs": vending.signs.iter().map(|sign| json!({
                "account_id": sign.account_id, "text": sign.text, "buying": sign.buying
            })).collect::<Vec<_>>(),
            "make": {
                "buying": vending.make_buying, "slots": vending.make_slots, "name": vending.make_name,
                "rows": vending.make_rows.iter().map(row_json).collect::<Vec<_>>(),
                "prices": vending.make_prices, "amounts": vending.make_amounts, "limit": vending.make_limit,
            },
            "shop": {
                "buying": vending.shop_buying, "account_id": vending.shop_account, "id": vending.shop_id,
                "owner": vending.shop_owner, "limit": vending.shop_limit,
                "rows": vending.shop_rows.iter().map(row_json).collect::<Vec<_>>(),
                "purchase": vending.purchase.iter().map(row_json).collect::<Vec<_>>(),
                "total": vending.purchase_total(),
            },
            "my_shop": {
                "open": vending.my_open, "buying": vending.my_buying, "name": vending.my_name, "limit": vending.my_limit,
                "rows": vending.my_rows.iter().map(row_json).collect::<Vec<_>>(),
                "timed": vending.my_timed, "expire_ms": vending.my_expire.map(|(_, milliseconds)| milliseconds),
                "store_id": vending.my_store_id, "notify": vending.notify,
            },
            "shop_selected": vending.shop_selected, "purchase_selected": vending.purchase_selected,
            "shop_expire_ms": vending.shop_expire.map(|(_, milliseconds)| milliseconds),
            "make_state": {
                "colors": vending.make_colors, "focus": vending.make_focus, "import": vending.make_import,
                "import_busy": vending.import_busy, "reopen": vending.make_reopen, "location": vending.make_location,
                "cell": vending.make_cell,
            },
            "hide_signs": vending.hide_signs,
            "search_selected": vending.search_selected,
            // The sign rectangles of the last frame (screen pixels: left, top, width, height).
            "sign_rects": vending.sign_hits.borrow().iter().map(|(account_id, buying, rect, [x, y, head, pixels_per_unit, size_scale, window_height, scale])| json!({
                "account_id": account_id, "buying": buying, "rect": rect, "x": x, "y": y, "head": head,
                "pixels_per_unit": pixels_per_unit, "size_scale": size_scale, "window_height": window_height, "scale": scale,
            })).collect::<Vec<_>>(),
            "log": vending.log.iter().map(|entry| json!({
                "item_id": entry.item.item_id.0, "name": entry.item.metadata.name, "amount": entry.amount,
                "zeny": entry.zeny, "date": entry.date,
            })).collect::<Vec<_>>(),
        })
    }

    pub(crate) fn mcp_vending_op(&mut self, op: VendingOp) -> Result<Value, String> {
        match op {
            VendingOp::State => {}
            VendingOp::Input(input) => self.handle_vending_input(input),
            VendingOp::Inject(bytes) => {
                for event in korangar_networking::NetworkingSystem::<ragnarok_packets::handler::NoPacketCallback>::parse_map_server_packets(&bytes)? {
                    self.network_event_buffer.push(event);
                }
            }
            VendingOp::List { account_id, buying } => {
                // The one second guard of the sign click applies to the tool too.
                self.handle_vending_input(VendingInput::SignClick { account_id, buying, double: true });
            }
            VendingOp::Setup { name, limit, rows, ok, price_check } => {
                if !self.interface.is_window_with_class_open(WindowClass::VendShopMake) {
                    return Err("The setup window is not open (cast the skill first).".to_owned());
                }
                let buying = *self.client_state.follow(client_state().vending().make_buying());
                for row in &rows {
                    let source = match buying {
                        true => self.client_state.follow(client_state().inventory().items()),
                        false => self.client_state.follow(client_state().cart().items()),
                    };
                    let index = source
                        .iter()
                        .find(|item| row.index.is_some_and(|index| u32::from(item.index.0) == index) || row.item_id.is_some_and(|id| item.item_id.0 == id))
                        .map(|item| item.index.0)
                        .ok_or("No such item in the source list (give item_id or index).")?;
                    match buying {
                        true => self.handle_vending_input(VendingInput::MakeDrop { index }),
                        false => self.handle_vending_input(VendingInput::MakeAdd { index, amount: row.amount }),
                    }
                    let vending = self.client_state.follow_mut(client_state().vending());
                    if let Some(slot) = vending.make_rows.iter().position(|made| made.item.index.0 == index) {
                        vending.make_prices[slot] = row.price.to_string();
                        vending.make_amounts[slot] = row.amount.to_string();
                    }
                }
                let vending = self.client_state.follow_mut(client_state().vending());
                vending.make_name = name;
                vending.make_limit = limit.to_string();
                if let Some(check) = price_check {
                    vending.price_check = check;
                }
                match ok {
                    true => self.handle_vending_input(VendingInput::MakeOk { zero_ok: false, billion_ok: false }),
                    false => {
                        for slot in 0..rows.len() {
                            self.client_state.follow_mut(client_state().vending()).make_focus = Some(slot);
                            self.vending_check_price(None, false);
                        }
                    }
                }
            }
            VendingOp::Trade { rows, confirm } => {
                let vending = self.client_state.follow(client_state().vending());
                if !self.interface.is_window_with_class_open(WindowClass::VendShop) {
                    return Err("No shop is open (use list first).".to_owned());
                }
                let buying = vending.shop_buying;
                for row in &rows {
                    let input = match buying {
                        false => {
                            let shop_row = self
                                .client_state
                                .follow(client_state().vending().shop_rows())
                                .iter()
                                .position(|shop| row.item_id.is_some_and(|id| shop.item.item_id.0 == id))
                                .or(row.index.map(|index| index as usize))
                                .ok_or("No such shop row (give item_id or index).")?;
                            VendingInput::PurchaseAdd { row: shop_row, amount: row.amount }
                        }
                        true => {
                            let index = self
                                .client_state
                                .follow(client_state().inventory().items())
                                .iter()
                                .find(|item| row.index.is_some_and(|index| u32::from(item.index.0) == index) || row.item_id.is_some_and(|id| item.item_id.0 == id))
                                .map(|item| item.index.0)
                                .ok_or("No such inventory item (give item_id or index).")?;
                            VendingInput::SellAdd { index, amount: row.amount }
                        }
                    };
                    self.handle_vending_input(input);
                }
                self.handle_vending_input(VendingInput::PurchaseOk);
                if confirm && !buying {
                    self.handle_vending_input(VendingInput::ConfirmBuy);
                }
            }
        }
        Ok(self.mcp_vending_json())
    }
}
