//! Pet packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, PetsEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|_: PetCaptureStartPacket| NetworkEvent::Pets(PetsEvent::CaptureStart))?;
    packet_handler.register(|packet: PetCaptureResultPacket| {
        NetworkEvent::Pets(PetsEvent::CaptureResult {
            success: packet.result != 0,
        })
    })?;
    packet_handler.register(|packet: PetPropertyPacket| {
        NetworkEvent::Pets(PetsEvent::Property {
            name: packet.name,
            renamed: packet.renamed != 0,
            level: packet.level,
            hunger: packet.hunger,
            intimacy: packet.intimacy,
            accessory: packet.accessory,
            job: packet.job,
        })
    })?;
    packet_handler.register(|packet: PetFeedResultPacket| {
        NetworkEvent::Pets(PetsEvent::FeedResult {
            success: packet.result != 0,
            item_id: packet.item_id,
        })
    })?;
    packet_handler.register(|packet: PetStatePacket| {
        NetworkEvent::Pets(PetsEvent::State {
            state: packet.state,
            entity_id: packet.entity_id,
            data: packet.data,
        })
    })?;
    packet_handler.register(|packet: PetEggListPacket| NetworkEvent::Pets(PetsEvent::EggList { eggs: packet.eggs }))?;
    packet_handler.register(|packet: PetActNotifyPacket| {
        NetworkEvent::Pets(PetsEvent::Act {
            entity_id: packet.entity_id,
            data: packet.data,
        })
    })?;
    packet_handler.register(|packet: PetEvolutionResultPacket| NetworkEvent::Pets(PetsEvent::EvolutionResult { result: packet.result }))?;

    Ok(())
}
