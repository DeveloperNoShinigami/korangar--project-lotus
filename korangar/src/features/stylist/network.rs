//! Network events of the styling shop and the dress room.

use korangar_networking::StylistEvent;
use ragnarok_packets::ClientTick;

use super::state::StylistStatePathExt;
use crate::Client;
use crate::state::{ClientStatePathExt, client_state};

impl Client {
    /// Handles one `NetworkEvent::Stylist`.
    pub(crate) fn handle_stylist_event(&mut self, event: StylistEvent, _client_tick: ClientTick) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("stylist_event", serde_json::json!({ "event": format!("{event:?}") }));
        }
        match event {
            StylistEvent::Result { flag } => {
                *self.client_state.follow_mut(client_state().stylist().last_result()) = Some(flag);
            }
            StylistEvent::DressRoom { view } => {
                *self.client_state.follow_mut(client_state().stylist().dress_room()) = view != 0;
            }
        }
    }
}