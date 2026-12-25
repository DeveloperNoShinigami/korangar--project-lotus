//! Friend list packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{FriendsEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: FriendListPacket| {
        NetworkEvent::Friends(FriendsEvent::ListReceived {
            friend_list: packet.friend_list,
        })
    })?;
    packet_handler.register(|packet: FriendRequestPacket| {
        NetworkEvent::Friends(FriendsEvent::RequestReceived {
            requestee: packet.requestee,
        })
    })?;
    // The chat lines are the client's (msgstringtable rows, w3-r18-friends-clan).
    packet_handler.register(|packet: FriendRequestResultPacket| {
        NetworkEvent::Friends(FriendsEvent::RequestResult {
            result: packet.result,
            friend: packet.friend,
        })
    })?;
    packet_handler.register(|packet: NotifyFriendRemovedPacket| {
        NetworkEvent::Friends(FriendsEvent::Removed {
            account_id: packet.account_id,
            character_id: packet.character_id,
        })
    })?;
    packet_handler.register(|packet: FriendOnlineStatusPacket| {
        NetworkEvent::Friends(FriendsEvent::OnlineStatus {
            account_id: packet.account_id,
            character_id: packet.character_id,
            state: packet.state,
            name: packet.name,
        })
    })?;

    Ok(())
}
