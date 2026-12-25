//! Clan packets of the map server (w3-r18-friends-clan).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{ClanEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: ClanInfoPacket| NetworkEvent::Clan(ClanEvent::Info(packet)))?;
    packet_handler.register(|packet: ClanOnlineCountPacket| {
        NetworkEvent::Clan(ClanEvent::OnlineCount {
            online: packet.online_members,
            total: packet.maximum_members,
        })
    })?;
    packet_handler.register(|_: ClanLeavePacket| NetworkEvent::Clan(ClanEvent::Left))?;
    packet_handler.register(|packet: ClanChatMessagePacket| {
        NetworkEvent::Clan(ClanEvent::Chat {
            name: packet.name,
            message: packet.message,
        })
    })?;

    Ok(())
}
