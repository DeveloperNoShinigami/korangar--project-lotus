//! Pushcart (R14/F-08, w3-r14-cart-vending): the cart window, moving items between the inventory, the storage and the
//! cart, the Alt+W toggle and the select cart window, after kro_c1.exe (`UIMerchantItemWnd` window 0x28, vtable
//! 0xD2678C; `UISelectCartWnd` window 0x5F).
//!
//! - `state.rs`: [`CartState`] (`ClientState::cart`).
//! - `network.rs`: `Client::handle_cart_event` for `NetworkEvent::Cart` (0x0121 0x0125 0x012B 0x012C 0x0B45 0x097F and
//!   the cart item lists 0x0B08..0x0B0B type 1).
//! - `input.rs`: [`CartInput`] and `Client::handle_cart_input` (0x0126 0x0127 0x0128 0x0129 0x01AF 0x0980).
//! - `windows/`: the cart window and the select cart window. MCP tools in `mcp/tools/cart.rs`.

mod input;
mod network;
mod state;
pub mod windows;

pub use self::input::CartInput;
#[allow(unused_imports)]
pub use self::state::{CartMove, CartState, CartStatePathExt};
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

impl Client {
    /// 0x097F (0x7F5190): MakeWindow 0x5F, then SendMsg 0x22 with the looks and the identity (a second 0x097F
    /// rebuilds the open window).
    pub(crate) fn cart_open_select(&mut self, identity: u32, carts: Vec<u8>) {
        let cart = self.client_state.follow_mut(client_state().cart());
        cart.select_identity = identity;
        cart.select_carts = carts.clone();
        self.interface.close_window_with_class(WindowClass::SelectCart);
        let title = self.msg_text(659);
        self.interface.open_window(windows::SelectCartWindow { title, carts });
    }
}
