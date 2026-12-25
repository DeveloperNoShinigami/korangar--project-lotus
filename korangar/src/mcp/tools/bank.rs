//! MCP tool for the bank (`kg_bank`) and the main-thread side of its operations.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::bank::BankInput;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Operations of `kg_bank` that run on the main thread.
#[derive(Debug)]
pub enum BankOp {
    State,
    Open,
    Deposit { amount: i64 },
    Withdraw { amount: i64 },
    Close,
}

pub const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_bank",
    title: "Bank",
    description: "Kafra bank (UIBank_NewWnd). op: state (default: window, vault balance, last result of 0x09A6 / 0x09A8 / 0x09AA), \
                  open (0x09B6; the window opens on 0x09B7), deposit {amount} (0x09A7), withdraw {amount} (0x09A9), close (0x09B8).",
    read_only: false,
    schema: || {
        json!({ "type": "object", "properties": {
            "op": { "type": "string", "enum": ["state", "open", "deposit", "withdraw", "close"] },
            "amount": { "type": "integer" }
        }})
    },
}];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    if name != "kg_bank" {
        return None;
    }
    let op = match args.string("op").as_deref().unwrap_or("state") {
        "state" => BankOp::State,
        "open" => BankOp::Open,
        "close" => BankOp::Close,
        "deposit" => match args.required_int("amount") {
            Ok(amount) => BankOp::Deposit { amount },
            Err(error) => return Some(Err(error)),
        },
        "withdraw" => match args.required_int("amount") {
            Ok(amount) => BankOp::Withdraw { amount },
            Err(error) => return Some(Err(error)),
        },
        other => return Some(Err(format!("unknown op {other}"))),
    };
    Some(call_json(context, Op::Bank(op)).map(ToolResult::json))
}

impl Client {
    pub(crate) fn mcp_bank_json(&self) -> Value {
        let bank = self.client_state.follow(client_state().bank());
        json!({
            "open": bank.open,
            "balance": bank.balance,
            "balance_known": bank.balance_known,
            "amount": bank.amount,
            "last_result": bank.last_result.map(|(kind, reason)| json!({ "kind": kind, "reason": reason })),
            "window_open": self.interface.is_window_with_class_open(WindowClass::Bank),
        })
    }

    pub(crate) fn mcp_bank_op(&mut self, op: BankOp) -> Result<Value, String> {
        match op {
            BankOp::State => Ok(self.mcp_bank_json()),
            BankOp::Open => {
                self.mcp_require_in_game()?;
                self.bank_request_open();
                Ok(json!({ "queued": "bank_open" }))
            }
            BankOp::Deposit { amount } => {
                self.mcp_require_in_game()?;
                self.bank_set_amount(amount);
                self.input_event_buffer.push(InputEvent::Bank(BankInput::Deposit));
                Ok(json!({ "queued": "bank_deposit", "amount": amount }))
            }
            BankOp::Withdraw { amount } => {
                self.mcp_require_in_game()?;
                self.bank_set_amount(amount);
                self.input_event_buffer.push(InputEvent::Bank(BankInput::Withdraw));
                Ok(json!({ "queued": "bank_withdraw", "amount": amount }))
            }
            BankOp::Close => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Bank(BankInput::Close));
                Ok(json!({ "queued": "bank_close" }))
            }
        }
    }
}
