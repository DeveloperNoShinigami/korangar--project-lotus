//! Network events of the clan (kro_c1.exe handler addresses in the comments). None of them prints a line except the
//! clan chat.

use korangar_networking::{ClanEvent, MessageColor};
use ragnarok_packets::ClientTick;

use crate::Client;
use crate::features::chat::ChatChannel;
use crate::features::guild::manner;
use crate::state::{ClientStatePathExt, client_state};

/// 0x7F4E74: 0x642FB0(1, text, 0xB4B4FF, 0x14, 0).
const CLAN_CHAT: MessageColor = MessageColor::Rgb { red: 255, green: 180, blue: 180 };

impl Client {
    /// Handles one `NetworkEvent::Clan`.
    pub(crate) fn handle_clan_event(&mut self, event: ClanEvent, _client_tick: ClientTick) {
        match event {
            // 0x7F4560: the reset 0x924700 (level 0 too), then the record, allies first, joined = 1. The clan window
            // reloads its emblem (msg 0x3C).
            ClanEvent::Info(packet) => {
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("clan_info", serde_json::json!({ "id": packet.clan_id, "name": packet.clan_name }));
                }
                let clan = self.client_state.follow_mut(client_state().clan());
                *clan = Default::default();
                clan.joined = true;
                clan.id = packet.clan_id;
                clan.name = packet.clan_name;
                clan.master = packet.clan_master;
                clan.map = packet.clan_map;
                clan.allies = packet.aliances.into_iter().map(|ally| ally.name).collect();
                clan.hostiles = packet.antagonists.into_iter().map(|hostile| hostile.name).collect();
                self.clan_load_images();
            }
            // 0x7F4EA0: stores both counts, no redraw request.
            ClanEvent::OnlineCount { online, total } => {
                let clan = self.client_state.follow_mut(client_state().clan());
                clan.online = online;
                clan.total = total;
            }
            // 0x7F43D0: the reset 0x924700 and the own actor's clan flag cleared (0x75ECF0(0, 0)); an open clan window
            // stays open and shows the empty record.
            ClanEvent::Left => {
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("clan_left", serde_json::json!({}));
                }
                *self.client_state.follow_mut(client_state().clan()) = Default::default();
                self.clan_load_images();
            }
            // 0x7F4D60: text from +0x1C, dropped when longer than 0xDC; the manner.txt filter (0x66EBE0 / 0x66DED0);
            // hidden while /nm2 ([0x1138CAC]) is on. The name field is not used.
            ClanEvent::Chat { name: _, message } => {
                let text = message.trim_end_matches('\0').to_owned();
                if text.len() > 0xDC {
                    return;
                }
                let text = manner::filter_chat(&text, manner::words(&self.game_file_loader));
                let hidden = self.client_state.follow(client_state().game_settings()).command("/notalkmsg2");
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("clan_chat", serde_json::json!({ "text": text, "hidden": hidden }));
                }
                if !hidden {
                    self.talk_line(text, CLAN_CHAT, ChatChannel::Clan, 0x098E);
                }
            }
        }
    }
}
