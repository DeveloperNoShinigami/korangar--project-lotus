//! 0x01F3 and 0x0A3B of the effect registry (map server).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{EffectRegistryEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: DisplaySpecialEffectPacket| {
        NetworkEvent::EffectRegistry(EffectRegistryEvent::Launch {
            entity_id: packet.entity_id,
            effect_id: packet.effect_id,
        })
    })?;

    packet_handler.register(|packet: EquipmentEffectPacket| {
        NetworkEvent::EffectRegistry(EffectRegistryEvent::HatEffects {
            entity_id: packet.entity_id,
            enabled: packet.enabled != 0,
            entries: packet.effects,
        })
    })?;

    Ok(())
}
