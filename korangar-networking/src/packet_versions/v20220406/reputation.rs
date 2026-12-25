//! Reputation packets of the map server (w3-r18-friends-clan).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, ReputationEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: ReputationPacket| {
        NetworkEvent::Reputation(ReputationEvent::List {
            success: packet.success,
            entries: packet.entries,
        })
    })?;
    packet_handler.register(|packet: ReputationOpenPacket| NetworkEvent::Reputation(ReputationEvent::Open(packet)))?;

    Ok(())
}
