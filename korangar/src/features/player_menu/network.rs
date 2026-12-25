//! Network events of the player menu: the viewed equipment (0x0B37, handler 0x7BCA00).

use korangar_networking::{EntityLookData, InventoryItemDetails, PlayerMenuEvent};
use ragnarok_packets::ClientTick;

use super::doll::doll_slots;
use super::windows::ViewEquipmentWindow;
use crate::Client;
use crate::interface::skin::preview::PreviewKey;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

impl Client {
    /// Handles one `NetworkEvent::PlayerMenu`.
    pub(crate) fn handle_player_menu_event(&mut self, event: PlayerMenuEvent, _client_tick: ClientTick) {
        match event {
            PlayerMenuEvent::EquipmentView {
                name,
                job,
                head,
                hair_color,
                body_palette,
                body,
                sex,
                items,
            } => {
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event(
                        "equipment_view",
                        serde_json::json!({ "name": name, "job": job, "items": items.iter().map(|item| item.item_id.0).collect::<Vec<_>>() }),
                    );
                }

                let items: Vec<_> = items
                    .into_iter()
                    .map(|item| self.async_loader.request_inventory_item_metadata_load(item))
                    .collect();
                // 0x5AB940 / 0xAAF4C0: the doll takes job, sex, head style, hair colour (head palette), clothes colour
                // (body palette) and body style from the packet and headgear / robe from the item records of the tab
                // (see doll.rs). No weapon, no shield.
                let records: Vec<(u32, u16)> = items
                    .iter()
                    .filter_map(|item| match &item.details {
                        InventoryItemDetails::Equippable {
                            equipped_position,
                            w_item_sprite_number,
                            ..
                        } => Some((equipped_position.bits(), *w_item_sprite_number)),
                        _ => None,
                    })
                    .collect();
                let key = |tab: usize| {
                    let doll = doll_slots(&records, tab);
                    Some(PreviewKey {
                        job,
                        female: sex == 0,
                        look: EntityLookData {
                            hair_style: head,
                            head_bottom: doll.lower,
                            head_top: doll.top,
                            head_middle: doll.middle,
                            hair_color,
                            clothes_color: body_palette,
                            robe: doll.robe,
                            body_style: body,
                            ..Default::default()
                        },
                        direction: 0,
                        motion: 0,
                        card: false,
                    })
                };

                // 0x7BCEA5: the tail calls 0x62B6C0(0x8B) first, which destroys the window when it is open and returns
                // whether it did; MakeWindow(0x8B) (0x7BCEB8) runs only when it was not open. So a second reply closes the
                // window and the next one opens it again.
                let was_open = self.interface.is_window_with_class_open(WindowClass::ViewEquipment);
                let title = self.msg_text(1361).replacen("%s", &name, 1);
                let state = self.client_state.follow_mut(client_state().player_menu());
                state.viewed_name = name;
                state.viewed_items = items;
                state.viewed_keys = [key(0), key(1)];
                state.viewed_tab = 0;
                state.viewed_key = state.viewed_keys[0];
                match was_open {
                    true => self.interface.close_window_with_class(WindowClass::ViewEquipment),
                    false => {
                        let labels = (self.msg_text(1805), self.msg_text(2419));
                        self.interface.open_window(ViewEquipmentWindow { title, labels });
                    }
                }
            }
        }
    }
}
