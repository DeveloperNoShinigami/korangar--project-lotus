//! Network events of the reputation manager (kro_c1.exe handler addresses in the comments). Neither prints a line.

use korangar_networking::ReputationEvent;
use ragnarok_packets::ClientTick;

use super::data;
use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

impl Client {
    /// Handles one `NetworkEvent::Reputation`.
    pub(crate) fn handle_reputation_event(&mut self, event: ReputationEvent, _client_tick: ClientTick) {
        let data = data::data(&self.game_file_loader);
        match event {
            // 0x804D70: each (id, points) to 0x8FD8E0 (known ids only), then 0x8FDB00(success): the loading flag
            // becomes success XOR 1 and success 1 refreshes an open window (SendMsg 0x88).
            ReputationEvent::List { success, entries } => {
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("reputation_list", serde_json::json!({ "success": success, "count": entries.len() }));
                }
                let open = self.interface.is_window_with_class_open(WindowClass::Reputation);
                let reputation = self.client_state.follow_mut(client_state().reputation());
                reputation.receive(data, success, entries.iter().map(|entry| (entry.reputation_type, entry.points)));
                if success == 1 && open {
                    reputation.refresh(data);
                }
            }
            // 0x806780 -> 0x8FD7F0: opens UIReputeWnd 0x15A on the group and highlights the entry.
            ReputationEvent::Open(packet) => {
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event(
                        "reputation_open",
                        serde_json::json!({ "group": packet.group_id, "id": packet.reputation_id }),
                    );
                }
                self.open_reputation_window(Some((packet.group_id, packet.reputation_id)));
            }
        }
    }
}
