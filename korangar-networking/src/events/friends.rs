//! Events of the friend list (`NetworkEvent::Friends`).

use ragnarok_packets::{AccountId, CharacterId, Friend};

#[derive(Debug)]
pub enum FriendsEvent {
    /// Another player asks to become friends.
    RequestReceived { requestee: Friend },
    /// The complete friend list, sent when the character enters the map.
    ListReceived { friend_list: Vec<Friend> },
    /// 0x0209: the answer to a friend request (kro_c1.exe 0x7B4BB0); result 0 adds the friend.
    RequestResult { result: u16, friend: Friend },
    /// A friend was removed from the list.
    Removed { account_id: AccountId, character_id: CharacterId },
    /// 0x0206: a friend logged in (`state` 0) or out (kro_c1.exe 0x7BE310).
    OnlineStatus {
        account_id: AccountId,
        character_id: CharacterId,
        state: u8,
        name: String,
    },
}
