//! Mercenary and elemental packets of the map server (w4-r21-merc-elemental).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{MercenaryEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: MercenaryInfoPacket| NetworkEvent::Mercenary(MercenaryEvent::Info(packet)))?;
    packet_handler.register(|packet: MercenaryUpdatePacket| NetworkEvent::Mercenary(MercenaryEvent::Update(packet)))?;
    packet_handler.register(|packet: MercenarySkillListPacket| NetworkEvent::Mercenary(MercenaryEvent::Skills(packet)))?;
    packet_handler.register(|packet: ElementalInfoPacket| NetworkEvent::Mercenary(MercenaryEvent::ElementalInfo(packet)))?;
    packet_handler.register(|packet: ElementalUpdatePacket| NetworkEvent::Mercenary(MercenaryEvent::ElementalUpdate(packet)))?;

    Ok(())
}
