//! Events of the sprite look (`NetworkEvent::Sprites`), R2.

use ragnarok_packets::{AccountId, EntityId, SpriteChangeType};

#[derive(Debug)]
pub enum SpritesEvent {
    /// 0x01D7: one part of an entity's look changed (`value2` is the shield when `sprite_type` is `Weapon`).
    Look {
        account_id: AccountId,
        sprite_type: SpriteChangeType,
        value: u32,
        value2: u32,
    },
    /// 0x0229: the option bits (mounts, cart, falcon, ...) of an entity changed.
    Options { entity_id: EntityId, options: u32 },
    /// 0x0983 / 0x0984: the push cart status (EFST 673) started with a cart type (val1) or ended (`cart_type` 0).
    Cart { entity_id: EntityId, cart_type: u32 },
}
