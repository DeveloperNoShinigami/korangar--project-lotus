//! Attendance and private airship packets of the map server (w4-r23-cash-bank-misc).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::NetworkEvent;

use crate::AttendanceEvent;

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: AttendanceClaimedPacket| {
        NetworkEvent::Attendance(AttendanceEvent::Claimed { counter: packet.data })
    })?;
    packet_handler.register(|packet: PrivateAirshipResponsePacket| {
        NetworkEvent::Attendance(AttendanceEvent::Airship { response: packet.response })
    })?;

    Ok(())
}
