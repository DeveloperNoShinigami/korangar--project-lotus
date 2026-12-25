//! Sprite look packets of the map server (R2): 0x01D7 for every `SpriteChangeType`, 0x0229 option bits, 0x0132, 0x018C.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{MessageColor, NetworkEvent, SpritesEvent, StatusEvent, VendingEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: SpriteChangePacket| {
        NetworkEvent::Sprites(SpritesEvent::Look {
            account_id: packet.account_id,
            sprite_type: packet.sprite_type,
            value: packet.value,
            value2: packet.value2,
        })
    })?;

    // 0x0229 (the option bits). Body and health state of the same packet go to the status slice (R5).
    packet_handler.register(|packet: StateChangePacket| {
        vec![
            NetworkEvent::Sprites(SpritesEvent::Options {
                entity_id: packet.entity_id,
                options: packet.effect_state,
            }),
            NetworkEvent::Status(StatusEvent::States {
                entity_id: packet.entity_id,
                body_state: packet.body_state,
                health_state: packet.health_state,
                options: packet.effect_state,
            }),
        ]
    })?;

    // 0x0132 ZC_DISAPPEAR_ENTRY (0x7A6C69): only the vending shop sign of the actor goes (actor SendMsg 0x38).
    packet_handler.register(|packet: DisappearEntryPacket| {
        NetworkEvent::Vending(VendingEvent::SignRemoved {
            account_id: packet.entity_id.0,
            buying: false,
        })
    })?;

    packet_handler.register(|packet: MonsterInfoPacket| {
        // rAthena sends the element type only (def_ele, 0 to 9): the level is not part of 0x018C.
        const ELEMENTS: [&str; 10] = ["Neutral", "Water", "Earth", "Fire", "Wind", "Poison", "Holy", "Dark", "Ghost", "Undead"];
        let element = ELEMENTS.get(packet.element as usize).copied().unwrap_or("Unknown");
        NetworkEvent::ChatMessage {
            text: format!(
                "Monster {}: level {}, size {}, HP {}, defense {}, race {}, magic defense {}, element {}",
                packet.monster_id,
                packet.level,
                packet.size,
                packet.health_points,
                packet.defense,
                packet.race,
                packet.magic_defense,
                element
            ),
            color: MessageColor::Information,
        }
    })?;

    Ok(())
}
