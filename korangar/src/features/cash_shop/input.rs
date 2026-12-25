//! Input events of the cash shop.

use super::state::CashShopStatePathExt;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// An event of the cash shop window (`InputEvent::CashShop`).
#[derive(Clone, Debug)]
pub enum CashShopInput {
    /// 0x0B6D: open on `tab`.
    Open { tab: u32 },
    /// 0x084A.
    Close,
    /// 0x0846: switch the tab.
    Tab(u16),
    /// 0x08C9: request every tab list.
    List,
    /// 0x0848: buy `(item id, amount, tab)` rows.
    Buy { items: Vec<(u32, u32, u16)> },
    /// 0x0288: buy `(item id, amount)` rows from the NPC cash shop.
    NpcBuy { items: Vec<(u32, u16)> },
    /// 0x09B4 / 0x09BC.
    Sale { open: bool },
    /// The add button of a cell: puts the item into the cart.
    CartAdd { item_id: u32, tab: u16, price: u32, name: String },
    /// A cart row.
    CartRemove(usize),
    /// The buy button: 0x0848 with the cart.
    BuyCart,
    /// The page arrows: first / previous / next / last.
    Page(PageMove),
}

#[derive(Clone, Copy, Debug)]
pub enum PageMove {
    First,
    Previous,
    Next,
    Last,
}

impl Client {
    pub(crate) fn cash_shop_account_id(&self) -> Option<u32> {
        self.client_state.try_follow(crate::state::this_entity()).map(|entity| entity.get_entity_id().0)
    }

    /// The typed "Use Free points" value to send as the points field of 0x0848 / 0x0288; `None` (after msg 0x744) when it is
    /// above the owned points (0xAA08C3..0xAA08F2).
    fn cash_shop_points_to_use(&mut self) -> Option<u32> {
        let typed = self.client_state.follow(client_state().cash_shop().use_points()).trim().parse::<u64>().unwrap_or(0);
        let owned = u64::from(*self.client_state.follow(client_state().cash_shop().kafra_points()));
        if typed > owned {
            let text = self.msg_text(0x744);
            self.client_state
                .follow_mut(client_state().chat_messages())
                .push(crate::state::ChatMessage::new(text, korangar_networking::MessageColor::Error));
            return None;
        }
        Some(typed as u32)
    }

    /// Handles one `InputEvent::CashShop`.
    pub(crate) fn handle_cash_shop_input(&mut self, event: CashShopInput) {
        let kafra = match event {
            CashShopInput::Buy { .. } | CashShopInput::NpcBuy { .. } | CashShopInput::BuyCart => match self.cash_shop_points_to_use() {
                Some(points) => points,
                None => return,
            },
            _ => 0,
        };
        match event {
            CashShopInput::Open { tab } => {
                let _ = self.networking_system.cash_shop_open(tab);
            }
            CashShopInput::Close => {
                *self.client_state.follow_mut(client_state().cash_shop().open()) = false;
                let _ = self.networking_system.cash_shop_close();
                self.interface.close_window_with_class(WindowClass::CashShop);
            }
            CashShopInput::Tab(tab) => {
                *self.client_state.follow_mut(client_state().cash_shop().tab()) = u32::from(tab);
                *self.client_state.follow_mut(client_state().cash_shop().page()) = 0;
                let _ = self.networking_system.cash_shop_tab(tab);
            }
            CashShopInput::List => {
                let _ = self.networking_system.cash_shop_list();
            }
            CashShopInput::Buy { items } => {
                let _ = self.networking_system.cash_shop_buy(kafra, items);
            }
            CashShopInput::NpcBuy { items } => {
                let _ = self.networking_system.npc_cash_shop_buy(kafra, items);
            }
            CashShopInput::Sale { open } => {
                if let Some(account_id) = self.cash_shop_account_id() {
                    let _ = if open { self.networking_system.sale_open(account_id) } else { self.networking_system.sale_close(account_id) };
                }
            }
            CashShopInput::CartAdd { item_id, tab, price, name } => {
                let cart = self.client_state.follow_mut(client_state().cash_shop().cart());
                if !cart.iter().any(|(id, ..)| *id == item_id) {
                    cart.push((item_id, tab, price, name));
                }
            }
            CashShopInput::CartRemove(index) => {
                let cart = self.client_state.follow_mut(client_state().cash_shop().cart());
                if index < cart.len() {
                    cart.remove(index);
                }
            }
            CashShopInput::BuyCart => {
                let cart = std::mem::take(self.client_state.follow_mut(client_state().cash_shop().cart()));
                if !cart.is_empty() {
                    let items = cart.iter().map(|(item_id, tab, ..)| (*item_id, 1, *tab)).collect();
                    let _ = self.networking_system.cash_shop_buy(kafra, items);
                }
            }
            CashShopInput::Page(movement) => {
                let shop = self.client_state.follow(client_state().cash_shop());
                let count = match shop.npc_open {
                    true => shop.npc_items.len(),
                    false => shop.items.iter().filter(|(tab, ..)| u32::from(*tab) == shop.tab).count(),
                };
                let last = (count.div_ceil(super::windows::CELLS) as u32).saturating_sub(1);
                let page = match movement {
                    PageMove::First => 0,
                    PageMove::Previous => shop.page.saturating_sub(1),
                    PageMove::Next => (shop.page + 1).min(last),
                    PageMove::Last => last,
                };
                *self.client_state.follow_mut(client_state().cash_shop().page()) = page;
            }        }
    }
}