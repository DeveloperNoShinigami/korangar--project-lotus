//! Homunculus packets of the map server (w4-r20-homunculus).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{HomunculusEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: HomunculusPropertyPacket| NetworkEvent::Homunculus(HomunculusEvent::Property(packet)))?;
    packet_handler.register(|packet: HomunculusParameterChangePacket| NetworkEvent::Homunculus(HomunculusEvent::ParameterChange(packet)))?;
    packet_handler.register(|packet: HomunculusStatePacket| NetworkEvent::Homunculus(HomunculusEvent::State(packet)))?;
    packet_handler.register(|packet: HomunculusFeedResultPacket| NetworkEvent::Homunculus(HomunculusEvent::Feed(packet)))?;
    packet_handler.register(|packet: HomunculusSkillListPacket| NetworkEvent::Homunculus(HomunculusEvent::SkillList(packet)))?;
    packet_handler.register(|packet: HomunculusSkillUpdatePacket| NetworkEvent::Homunculus(HomunculusEvent::SkillUpdate(packet)))?;

    Ok(())
}
