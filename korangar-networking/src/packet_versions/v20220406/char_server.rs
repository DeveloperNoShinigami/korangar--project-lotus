//! Character server extras: 0x08FD, 0x028E, 0x020D, 0x08B9 and 0x0074 (w4-r26-charserver).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{CharServerEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: CheckCharacterNameResponsePacket| {
        NetworkEvent::CharServer(CharServerEvent::NameChecked { accepted: packet.result != 0 })
    })?;
    packet_handler.register(|packet: RenameCharacterResponsePacket| {
        NetworkEvent::CharServer(CharServerEvent::Renamed { result: packet.result })
    })?;
    packet_handler.register(|packet: CharacterBanListPacket| {
        NetworkEvent::CharServer(CharServerEvent::Blocked {
            characters: packet
                .character_information
                .into_iter()
                .map(|information| (information.character_id, information.ban_time))
                .collect(),
        })
    })?;
    packet_handler.register(|packet: LoginPincodePacket| {
        NetworkEvent::CharServer(CharServerEvent::Pincode {
            seed: packet.pincode_seed,
            state: packet.state,
        })
    })?;
    // 0x0840 (receive handler 0x00821945): only the usable entries (status 0) are kept, with their place in the packet; a size
    // that is no multiple of 20 gives the box of 0x00821962.
    packet_handler.register(|packet: MapServerUnavailablePacket| {
        NetworkEvent::CharServer(match packet.usable_maps() {
            Ok(maps) => CharServerEvent::AccessibleMaps { maps },
            Err(size) => CharServerEvent::AccessibleMapsMismatch { size },
        })
    })?;    packet_handler.register(|packet: RefuseEnterPacket| NetworkEvent::CharServer(CharServerEvent::EnterRefused { error: packet.error }))?;

    Ok(())
}
