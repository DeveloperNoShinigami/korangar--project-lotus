//! Player trade (R12/E-05, w3-r12-trade): deal request and answer, the trade window, items and zeny, lock (OK),
//! Trade and Cancel, after kro_c1.exe (`UIExchangeWnd` window 0x1F, `UIExchangeAcceptWnd` window 0x20).
//!
//! - `state.rs`: [`TradeState`] (`ClientState::trade`).
//! - `network.rs`: `Client::handle_trade_event` for `NetworkEvent::Trade` (0x01F4 0x01F5 0x00EA 0x00EC 0x00EE 0x00F0
//!   0x0B42; 0x00F1 is ignored as in the exe).
//! - `input.rs`: [`TradeInput`] and `Client::handle_trade_input` (0x00E4 0x00E6 0x00E8 0x00EB 0x00ED 0x00EF).
//! - `windows/`: the two windows and the amount box. MCP tools in `mcp/tools/trade.rs`.
//! - `screenshot.rs`: the stamped screenshot of "Screenshot Trade" (mode message 0x44).

mod input;
mod network;
mod screenshot;
mod state;
pub mod windows;

pub use self::input::TradeInput;
#[allow(unused_imports)]
pub use self::state::{TradeItem, TradeRequest, TradeState, TradeStatePathExt};
use self::windows::{TradeAcceptWindow, TradeWindow};
use crate::Client;

/// `UIExchangeWnd` shows at most 10 items per side.
pub const MAX_ITEMS: usize = 10;

impl Client {
    /// The flat themes use the same window (its `either!` falls back to plain elements).
    /// Title MSI 206 through "%s : ", check box label MSI 1831.
    fn trade_open_window(&mut self) {
        let title = format!("{} : ", self.msg_text(206));
        let label = self.msg_text(1831);
        self.interface.open_window(TradeWindow { title, label });
    }

    /// "(" name ")" + MSI 93.
    fn trade_open_accept(&mut self, request: TradeRequest) {
        let text = format!("({}){}", request.name, self.msg_text(93));
        self.interface.open_window(TradeAcceptWindow { request, text });
    }
}

#[cfg(test)]
mod tests {
    use super::input::zeny_value;
    use super::network::{add_item_message, request_result_message};

    #[test]
    fn messages_and_zeny() {
        assert_eq!(request_result_message(0), Some(70));
        assert_eq!(request_result_message(1), Some(71));
        assert_eq!(request_result_message(2), Some(72));
        assert_eq!(request_result_message(3), None);
        assert_eq!(request_result_message(4), Some(69));
        assert_eq!(request_result_message(5), Some(1708));
        assert_eq!(add_item_message(0), None);
        assert_eq!(add_item_message(1), Some(73));
        assert_eq!(add_item_message(2), None);
        assert_eq!(add_item_message(3), Some(1938));
        assert_eq!(add_item_message(4), Some(1939));
        assert_eq!(zeny_value("300", 1000), Some(300));
        assert_eq!(zeny_value("5000", 1000), Some(1000));
        assert_eq!(zeny_value("", 1000), Some(0));
        assert_eq!(zeny_value("12a", 1000), None);
        assert_eq!(zeny_value("99999999999", u32::MAX), Some(0x7FFF_FFFF));
    }
}
