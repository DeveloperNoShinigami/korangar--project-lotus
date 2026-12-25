//! Roulette packets of the map server (w4-r23-cash-bank-misc).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::NetworkEvent;

use crate::RouletteEvent;

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: RouletteOpenedPacket| {
        NetworkEvent::Roulette(RouletteEvent::Opened {
            result: packet.result,
            serial: packet.serial,
            step: packet.step,
            index: packet.index,
            bonus_item_id: packet.bonus_item_id,
            gold: packet.gold_points,
            silver: packet.silver_points,
            bronze: packet.bronze_points,
        })
    })?;
    packet_handler.register(|packet: RouletteInfoPacket| {
        NetworkEvent::Roulette(RouletteEvent::Info {
            serial: packet.serial,
            prizes: packet.prizes,
        })
    })?;
    packet_handler.register(|packet: RouletteSpinResultPacket| {
        NetworkEvent::Roulette(RouletteEvent::Spin {
            result: packet.result,
            step: packet.step,
            index: packet.index,
            bonus_item_id: packet.bonus_item_id,
            gold: packet.gold_points,
            silver: packet.silver_points,
            bronze: packet.bronze_points,
        })
    })?;
    packet_handler.register(|packet: RouletteClaimResultPacket| {
        NetworkEvent::Roulette(RouletteEvent::Claim {
            result: packet.result,
            bonus_item_id: packet.bonus_item_id,
        })
    })?;

    Ok(())
}
