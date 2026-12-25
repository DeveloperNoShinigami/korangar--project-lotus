//! Network events of the friend list (kro_c1.exe handler addresses in the comments).

use korangar_networking::{FriendsEvent, MessageColor};
use ragnarok_packets::ClientTick;

use super::state::FriendsStatePathExt;
use super::windows::FriendRequestWindow;
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::interface::windows::{LoginWindowStatePathExt, WindowClass};
use crate::loaders::ClientInfoPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// 0xFFFF00 and 0x0000FF.
const CYAN: MessageColor = MessageColor::Rgb { red: 0, green: 255, blue: 255 };
const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 };

/// The failure lines of 0x0209 (table 0x7B4D84): results 1 to 8; 5 prints nothing.
const FAILURES: [Option<u32>; 8] = [Some(822), Some(819), Some(820), Some(2737), None, Some(3448), Some(3449), Some(3450)];

impl Client {
    /// Handles one `NetworkEvent::Friends`.
    pub(crate) fn handle_friends_event(&mut self, event: FriendsEvent, _client_tick: ClientTick) {
        match event {
            // 0x7D11E0: own account in the clientinfo GM list or /notrade on -> 0x0208 reject at once; else the request
            // box (MSI 818) replaces an open one.
            FriendsEvent::RequestReceived { requestee } => {
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("friend_request", serde_json::json!({ "name": requestee.name }));
                }
                if self.own_account_is_game_master() || self.client_state.follow(client_state().game_settings()).command("/notrade") {
                    let _ = self.networking_system.reject_friend_request(requestee.account_id, requestee.character_id);
                    return;
                }
                let text = self.msg_text(818).replacen("%s", &requestee.name, 1);
                *self.client_state.follow_mut(client_state().friends().pending()) = Some(requestee);
                self.interface.close_window_with_class(WindowClass::FriendRequest);
                self.interface.open_window(FriendRequestWindow { text });
            }
            // 0x7BDFB0: the list starts offline; every record goes through 0x84DE80 (a same-name record overwrites the node and is appended too).
            FriendsEvent::ListReceived { friend_list } => {
                let friends = self.client_state.follow_mut(client_state().friends());
                friends.list.clear();
                friends.online.clear();
                friends.colors.clear();
                for friend in friend_list {
                    friends.insert(friend, false);
                }
                self.refresh_friend_title(false);
            }
            // 0x7B4BB0: 0 adds the friend online with MSI 821 (cyan); 1 to 8 print the failure in red, category 0.
            FriendsEvent::RequestResult { result, friend } => {
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("friend_result", serde_json::json!({ "result": result, "name": friend.name }));
                }
                let (message, color) = match result {
                    0 => (Some(821), CYAN),
                    result => (FAILURES.get(usize::from(result) - 1).copied().flatten(), RED),
                };
                if let Some(message) = message {
                    let text = self.msg_text(message).replacen("%s", &friend.name, 1);
                    self.talk_line(text, color, ChatChannel::System, 0x0209);
                }
                if result == 0 {
                    self.client_state.follow_mut(client_state().friends()).insert(friend, true);
                    self.refresh_friend_title(false);
                }
            }
            // 0x7D0DD0: removes the node of the character id, prints nothing.
            FriendsEvent::Removed { account_id, character_id } => {
                #[cfg(not(feature = "mcp"))]
                let _ = account_id;
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event(
                        "friend_removed",
                        serde_json::json!({ "account_id": account_id.0, "character_id": character_id.0 }),
                    );
                }
                if self.client_state.follow_mut(client_state().friends()).remove(character_id.0) {
                    self.refresh_friend_title(false);
                }
            }
            // 0x7BE310 / 0x86CBB0: the node of (account, character) takes the name and state (0 online); with /loginout on,
            // MSI 1041 / 1042 in cyan, category 0. Unknown friends change nothing.
            FriendsEvent::OnlineStatus {
                account_id,
                character_id,
                state,
                name,
            } => {
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("friend_status", serde_json::json!({ "name": name, "online": state == 0 }));
                }
                let friends = self.client_state.follow_mut(client_state().friends());
                let Some(friend) = friends
                    .list
                    .iter_mut()
                    .find(|friend| friend.account_id == account_id && friend.character_id == character_id)
                else {
                    return;
                };
                if !name.is_empty() {
                    friend.name = name;
                }
                let name = friend.name.clone();
                friends.online.retain(|online| *online != character_id.0);
                if state == 0 {
                    friends.online.push(character_id.0);
                }
                // 0x7BE347: a found node runs the 0x86C2B0 refresh (msg 0x17).
                self.refresh_friend_title(false);
                if self.client_state.follow(client_state().game_settings()).command("/loginout") {
                    let text = self.msg_text(if state == 0 { 1041 } else { 1042 }).replacen("%s", &name, 1);
                    self.talk_line(text, CYAN, ChatChannel::System, 0x0206);
                }
            }
        }
    }

    /// 0xB05DE0: the own account id is in the `yellow` GM list of the selected clientinfo service.
    fn own_account_is_game_master(&self) -> bool {
        let own = self.own_account_id() as i32;
        let selected = *self.client_state.follow(client_state().login_window().selected_service());
        self.client_state
            .follow(client_state().client_info().services())
            .iter()
            .find(|service| service.service_id() == selected)
            .is_some_and(|service| service.game_master_yellow_ids.iter().any(|account| account.account_id == Some(own)))
    }
}
