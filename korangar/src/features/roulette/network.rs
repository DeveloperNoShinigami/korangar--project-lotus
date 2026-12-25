//! Network events of the roulette.

use korangar_networking::RouletteEvent;
use ragnarok_packets::ClientTick;

use super::windows::RouletteWindow;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

impl Client {
    /// Handles one `NetworkEvent::Roulette`.
    pub(crate) fn handle_roulette_event(&mut self, event: RouletteEvent, _client_tick: ClientTick) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("roulette_event", serde_json::json!({ "event": format!("{event:?}") }));
        }
        match event {
            RouletteEvent::Opened { result, serial, step, index, bonus_item_id, gold, silver, bronze } => {
                let roulette = self.client_state.follow_mut(client_state().roulette());
                roulette.serial = serial;
                roulette.step = u16::from(step);
                roulette.index = u16::from(index);
                roulette.bonus_item_id = bonus_item_id;
                roulette.gold = gold;
                roulette.silver = silver;
                roulette.bronze = bronze;
                roulette.open = result == 0;
                self.request_item_icon(bonus_item_id);
                if result == 0 {
                    if !self.interface.is_window_with_class_open(WindowClass::Roulette) {
                        let title = self.msg_text(0xA51);
                self.interface.open_window(RouletteWindow { title });
                    }
                    let _ = self.networking_system.roulette_info();
                }
            }
            RouletteEvent::Info { serial, prizes } => {
                let roulette = self.client_state.follow_mut(client_state().roulette());
                roulette.serial = serial;
                roulette.prizes = prizes.iter().map(|prize| (prize.row, prize.position, prize.item_id, prize.count)).collect();
                for prize in &prizes {
                    self.request_item_icon(prize.item_id);
                }
            }
            RouletteEvent::Spin { result, step, index, bonus_item_id, gold, silver, bronze } => {
                let roulette = self.client_state.follow_mut(client_state().roulette());
                roulette.last_spin = Some(result);
                if result == 0 || result == 3 {
                    roulette.last_claim = None;
                    roulette.step = step;
                    roulette.index = index;
                    roulette.bonus_item_id = bonus_item_id;
                }
                roulette.gold = gold;
                roulette.silver = silver;
                roulette.bronze = bronze;
                self.request_item_icon(bonus_item_id);
            }
            RouletteEvent::Claim { result, bonus_item_id } => {
                let roulette = self.client_state.follow_mut(client_state().roulette());
                roulette.last_claim = Some(result);
                if result == 0 {
                    roulette.bonus_item_id = 0;
                }
                let _ = bonus_item_id;
            }
        }
    }
}