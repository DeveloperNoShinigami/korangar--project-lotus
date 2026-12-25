//! Creator name packets of the shared item name slice (map server).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{ItemNameEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: CharacterNamePacket| {
        NetworkEvent::ItemName(ItemNameEvent::CharacterName {
            character_id: packet.character_id.0,
            name: packet.name,
        })
    })?;

    Ok(())
}
