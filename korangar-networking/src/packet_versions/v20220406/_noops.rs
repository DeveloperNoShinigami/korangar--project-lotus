//! Packets the client receives, parses and ignores (no behaviour yet).
//!
//! One line per packet type, alphabetical. A feature that gives a packet real handling deletes its line here and
//! lists the type in `takes_over_noops` of its `FEATURE.toml`; `regen-registrations.ps1 -Check` fails when a
//! type is both registered here and handled elsewhere (plan.md section 2.3).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;

/// Ignored packets of the character server.
pub(crate) fn register_character_server<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register_noop::<CharacterListPacket>()?;
    packet_handler.register_noop::<CharacterSlotPagePacket>()?;

    Ok(())
}

/// Ignored packets of the map server.
pub(crate) fn register_map_server<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register_noop::<ActorInitNoticePacket>()?;
    packet_handler.register_noop::<ConnectionRefusedPacket>()?;
    packet_handler.register_noop::<Packet8302>()?;

    Ok(())
}


