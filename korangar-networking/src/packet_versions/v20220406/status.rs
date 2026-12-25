//! Status effect packets of the map server (R5): 0x0984 into `NetworkEvent::StatusChange`, 0x01B9 cast cancel, 0x028A NPC
//! options.
//! 0x0983/0x0196 are registered in `version_20220406.rs`, 0x0229 in `sprites.rs` (which also emits `StatusEvent::States`).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::{NetworkEvent, SpritesEvent, StatusEvent};
use crate::event::NetworkEventList;

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: StatusEnterPacket| {
        let mut events = vec![NetworkEvent::StatusChange {
            entity_id: packet.entity_id,
            index: packet.index,
            active: true,
            duration_in_milliseconds: packet.duration_in_milliseconds,
            remaining_in_milliseconds: packet.remaining_in_milliseconds,
        }];
        // w3-u4-pushcart: EFST_ON_PUSH_CART (673) val1 is the cart type of an entity that came into sight with a cart.
        if packet.index == 673 {
            events.push(NetworkEvent::Sprites(SpritesEvent::Cart {
                entity_id: packet.entity_id,
                cart_type: packet.value[0],
            }));
        }
        events
    })?;

    packet_handler.register(|packet: CastCancelledPacket| NetworkEvent::Status(StatusEvent::CastCancelled { entity_id: packet.entity_id }))?;

    packet_handler.register(|packet: NpcShowEfstUpdatePacket| {
        vec![
            NetworkEvent::Sprites(SpritesEvent::Options {
                entity_id: packet.entity_id,
                options: packet.effect_state,
            }),
            NetworkEvent::Status(StatusEvent::NpcOptions {
                entity_id: packet.entity_id,
                options: packet.effect_state,
            }),
        ]
    })?;

    Ok(())
}
