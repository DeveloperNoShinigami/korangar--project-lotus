//! Network events of the cash shop.

use korangar_networking::CashShopEvent;
use ragnarok_packets::ClientTick;

use super::state::CashShopStatePathExt;
use super::windows::CashShopWindow;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::loaders::ImageType;
use crate::world::{ItemName, ItemNameKey, ItemResource, ItemResourceKey};

impl Client {
    /// Starts the load of an item's inventory icon (`유저인터페이스\item\<resource>.bmp`, the picture the exe's 0xA4B750 draws for
    /// the roulette prizes and the attendance rewards); the texture lands in `CashShopState::icons`.
    pub(crate) fn request_item_icon(&mut self, item_id: u32) {
        let shop = client_state().cash_shop();
        if item_id == 0 || self.client_state.follow(shop.icons()).iter().any(|(id, _)| *id == item_id) {
            return;
        }
        let resource = self.library.get::<ItemResource>(ItemResourceKey { item_id: ragnarok_packets::ItemId(item_id), is_identified: true });
        let path = format!("유저인터페이스\\item\\{resource}.bmp");
        if let Some(texture) = self.async_loader.request_item_sprite_load(ragnarok_packets::ItemId(item_id), &path, ImageType::Color) {
            self.client_state.follow_mut(shop.icons()).push((item_id, texture));
        }
    }

    /// Stores the icon a finished item sprite load delivered (called by the load completion).
    pub(crate) fn store_item_icon(client_state: &mut rust_state::State<ClientState>, item_id: u32, texture: std::sync::Arc<crate::graphics::Texture>) {
        let icons = client_state.follow_mut(crate::state::client_state().cash_shop().icons());
        if !icons.iter().any(|(id, _)| *id == item_id) {
            icons.push((item_id, texture));
        }
    }

    /// Handles one `NetworkEvent::CashShop`.
    pub(crate) fn handle_cash_shop_event(&mut self, event: CashShopEvent, _client_tick: ClientTick) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("cash_shop_event", serde_json::json!({ "event": format!("{event:?}") }));
        }
        let shop = client_state().cash_shop();
        match event {
            CashShopEvent::Opened { cash_points, kafra_points, tab } => {
                let had_items = !self.client_state.follow(shop.items()).is_empty();
                let state = self.client_state.follow_mut(shop);
                state.open = true;
                state.cash_points = cash_points;
                state.kafra_points = kafra_points;
                state.tab = tab;
                if !self.interface.is_window_with_class_open(WindowClass::CashShop) {
                    let title = self.msg_text(0xCD8);
                    let texts = super::windows::TEXT_IDS.map(|id| self.msg_text(id)).to_vec();
                    self.interface.open_window(CashShopWindow { title, texts });
                }
                if !had_items {
                    let _ = self.networking_system.cash_shop_list();
                }
            }
            CashShopEvent::TabItems { tab, items } => {
                let state = self.client_state.follow_mut(shop);
                state.items.retain(|(existing, ..)| *existing != tab);
                state.items.extend(items.iter().map(|item| (tab, item.item_id, item.price)));
                let names: Vec<(u32, String)> = items
                    .iter()
                    .map(|item| (item.item_id, self.library.get::<ItemName>(ItemNameKey { item_id: ragnarok_packets::ItemId(item.item_id), is_identified: true }).to_string()))
                    .collect();
                self.client_state.follow_mut(shop).names.extend(names);
            }
            CashShopEvent::BuyResult { item_id, result, cash_points, kafra_points } => {
                let state = self.client_state.follow_mut(shop);
                state.last_buy = Some((item_id, result));
                state.cash_points = cash_points;
                state.kafra_points = kafra_points;
            }
            CashShopEvent::NpcList { cash_points, kafra_points, items } => {
                let state = self.client_state.follow_mut(shop);
                state.cash_points = cash_points;
                state.kafra_points = kafra_points;
                state.npc_items = items.iter().map(|item| (item.item_id, item.price, item.discount_price, item.item_type)).collect();
                let names: Vec<(u32, String)> = items
                    .iter()
                    .map(|item| (item.item_id, self.library.get::<ItemName>(ItemNameKey { item_id: ragnarok_packets::ItemId(item.item_id), is_identified: true }).to_string()))
                    .collect();
                let state = self.client_state.follow_mut(shop);
                state.names.extend(names);
                state.npc_open = true;
                state.tab = 0;
                if !self.interface.is_window_with_class_open(WindowClass::CashShop) {
                    let title = self.msg_text(0xCD8);
                    let texts = super::windows::TEXT_IDS.map(|id| self.msg_text(id)).to_vec();
                    self.interface.open_window(CashShopWindow { title, texts });
                }
            }
            CashShopEvent::NpcResult { cash_points, kafra_points, error } => {
                let state = self.client_state.follow_mut(shop);
                state.cash_points = cash_points;
                state.kafra_points = kafra_points;
                state.last_npc_result = Some(error);
            }
            CashShopEvent::SaleTool { open } => self.client_state.follow_mut(shop).sale_open = open,
            CashShopEvent::ItemTime { .. }
            | CashShopEvent::ItemExpired { .. }
            | CashShopEvent::SaleSearch { .. }
            | CashShopEvent::SaleAdd { .. }
            | CashShopEvent::SaleRemove { .. }
            | CashShopEvent::SaleStarted { .. }
            | CashShopEvent::SaleEnded { .. }
            | CashShopEvent::SaleAmount { .. } => {}
        }
    }
}
