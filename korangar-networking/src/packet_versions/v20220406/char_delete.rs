//! Timed character delete answers of the character server: 0x0828, 0x082C, 0x082A.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{CharDeleteEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: DeleteCharacterReservedPacket| {
        NetworkEvent::CharDelete(CharDeleteEvent::Reserved {
            character_id: packet.character_id,
            result: packet.result,
            seconds: packet.delete_date,
        })
    })?;
    packet_handler.register(|packet: DeleteCharacterCancelledPacket| {
        NetworkEvent::CharDelete(CharDeleteEvent::Cancelled {
            character_id: packet.character_id,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: DeleteCharacterConfirmedPacket| {
        NetworkEvent::CharDelete(CharDeleteEvent::Deleted {
            character_id: packet.character_id,
            result: packet.result,
        })
    })?;

    Ok(())
}
