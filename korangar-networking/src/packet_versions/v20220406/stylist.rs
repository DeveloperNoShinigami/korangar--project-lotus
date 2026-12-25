//! Styling shop and dress room packets of the map server (w4-r23-cash-bank-misc).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::NetworkEvent;

use crate::StylistEvent;

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: StyleChangeResultPacket| NetworkEvent::Stylist(StylistEvent::Result { flag: packet.flag }))?;
    packet_handler.register(|packet: DressRoomOpenPacket| NetworkEvent::Stylist(StylistEvent::DressRoom { view: packet.view }))?;

    Ok(())
}
