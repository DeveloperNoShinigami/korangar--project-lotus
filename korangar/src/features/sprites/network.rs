//! 0x01D7 sprite change: updates one part of the look of an entity and reloads its animation (R2).

use korangar_networking::SpritesEvent;
use ragnarok_packets::{AccountId, ClientTick, JobId, SpriteChangeType};

use crate::interface::windows::SkillTreeWindowStatePathExt;
use crate::state::skills::SkillTreePathExt;
use crate::state::{ClientStatePathExt, client_state};
use crate::{Client, Entity};

impl Client {
    /// Handles one `NetworkEvent::Sprites`.
    pub(crate) fn handle_sprites_event(&mut self, event: SpritesEvent, client_tick: ClientTick) {
        let (account_id, sprite_type, value, value2) = match event {
            // The push cart status (0x7E6530 -> actor message 0x6E, case EFST 673) keeps the cart type for as long as the
            // status lasts; the cart is a part, so the animation is rebuilt (only when the type changed).
            SpritesEvent::Cart { entity_id, cart_type } => {
                let Some(entity) = self
                    .client_state
                    .follow_mut(client_state().entities())
                    .iter_mut()
                    .find(|entity| entity.get_entity_id() == entity_id)
                else {
                    return;
                };
                let cart = u8::try_from(cart_type).unwrap_or(0);
                let look = &mut entity.get_common_mut().look;
                if look.cart == cart {
                    return;
                }
                look.cart = cart;
                if let Some(animation_data) = self.async_loader.request_animation_data_load(
                    entity.get_entity_id(),
                    entity.get_entity_type(),
                    entity.get_entity_part_files(&self.library),
                ) {
                    entity.set_animation_data(animation_data);
                }
                return;
            }
            SpritesEvent::Look {
                account_id,
                sprite_type,
                value,
                value2,
            } => (account_id, Some(sprite_type), value, value2),
            SpritesEvent::Options { entity_id, options } => (AccountId(entity_id.0), None, options, 0),
        };

        // A job change of our own character needs a new skill tree layout.
        let is_own_job_change = matches!(sprite_type, Some(SpriteChangeType::Base))
            && self
                .client_state
                .follow_mut(client_state().entities())
                .iter()
                .any(|entity| matches!(entity, Entity::Player(_)) && entity.get_entity_id().0 == account_id.0);

        if is_own_job_change {
            let layout = self.async_loader.request_skill_tree_layout_load(JobId(value as u16), client_tick);
            *self.client_state.follow_mut(client_state().skill_tree_window().selected_tab()) = layout.tabs.len().saturating_sub(1);
            *self.client_state.follow_mut(client_state().skill_tree().layout()) = layout;
            self.client_state
                .follow_mut(client_state().skill_tree_window().chosen_skill_level())
                .clear();
        }

        // The server also sends changes of entities we do not know (yet): that is not an error.
        let Some(entity) = self
            .client_state
            .follow_mut(client_state().entities())
            .iter_mut()
            .find(|entity| entity.get_entity_id().0 == account_id.0)
        else {
            return;
        };

        match sprite_type {
            // Option bits: mounts, cart and falcon change the parts, so the animation is rebuilt (only when they changed).
            None => {
                let look = &mut entity.get_common_mut().look;
                if look.options == value {
                    return;
                }
                look.options = value;
            }
            Some(SpriteChangeType::Base) => entity.set_job(&self.library, JobId(value as u16)),
            Some(SpriteChangeType::Hair) => entity.set_hair(value as usize),
            // 0x7D643A: type 2 carries the weapon and, in value2, the shield (the dual-wield jobs get the left-hand
            // weapon there instead; see the handoff).
            Some(SpriteChangeType::Weapon) => {
                let look = &mut entity.get_common_mut().look;
                look.weapon = value;
                look.shield = value2;
            }
            // 0x7D63A8 jump table: type 8 is ignored for actors (the shield comes with type 2).
            Some(SpriteChangeType::Shield) => return,
            Some(SpriteChangeType::HeadBottom) => entity.get_common_mut().look.head_bottom = value as u16,
            Some(SpriteChangeType::HeadTop) => entity.get_common_mut().look.head_top = value as u16,
            Some(SpriteChangeType::HeadMiddle) => entity.get_common_mut().look.head_middle = value as u16,
            Some(SpriteChangeType::HairCollor) => entity.get_common_mut().look.hair_color = value as u16,
            Some(SpriteChangeType::ClothesColor) => entity.get_common_mut().look.clothes_color = value as u16,
            Some(SpriteChangeType::Robe) => entity.get_common_mut().look.robe = value as u16,
            Some(SpriteChangeType::Body) | Some(SpriteChangeType::Body2) => entity.get_common_mut().look.body_style = value as u16,
            // Shoes are not drawn and costume resets only matter for costume sprites, which are not supported.
            Some(SpriteChangeType::Shoes) | Some(SpriteChangeType::ResetCostumes) => return,
        }

        if let Some(animation_data) = self.async_loader.request_animation_data_load(
            entity.get_entity_id(),
            entity.get_entity_type(),
            entity.get_entity_part_files(&self.library),
        ) {
            entity.set_animation_data(animation_data);
        }
    }
}
