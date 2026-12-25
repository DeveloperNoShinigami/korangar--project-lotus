//! Status events: 0x0983/0x0196/0x0984 (`NetworkEvent::StatusChange`) and 0x0229 (`StatusEvent::States`).

use std::time::Instant;

use korangar_networking::StatusEvent;
use ragnarok_packets::{ClientTick, EntityId};

use hashbrown::HashMap;

use super::state::{ActiveStatus, EntityStatus, StatusStatePathExt};
use cgmath::{InnerSpace, Point3, Vector3};
use korangar_interface::application::Clip;

use crate::graphics::{Color, EntityInstruction, ScreenClip, ScreenPosition, ScreenSize};
use crate::loaders::{ActionLoader, SpriteLoader};
use crate::renderer::GameInterfaceRenderer;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::Camera;
use crate::{Client, Entity};

impl Client {
    /// Handles one `NetworkEvent::Status`.
    pub(crate) fn handle_status_event(&mut self, event: StatusEvent, _client_tick: ClientTick) {
        match event {
            StatusEvent::States {
                entity_id,
                body_state,
                health_state,
                options,
            } => {
                let entities = self.client_state.follow_mut(client_state().status().entities());
                let status = entities.entry(entity_id.0).or_default();
                status.set_states(body_state, health_state);
                status.options = options;
            }
            StatusEvent::NpcOptions { entity_id, options } => self.set_status_options(entity_id, options),
            // The tree has no cast bar yet (combat package); the interrupt is counted for kg_status_effects.
            StatusEvent::CastCancelled { entity_id } => {
                let entities = self.client_state.follow_mut(client_state().status().entities());
                entities.entry(entity_id.0).or_default().casts_cancelled += 1;
                self.effect_holder.cancel_cast(entity_id);
            }
        }
    }

    /// Handles one `NetworkEvent::StatusChange` (a status icon started or ended on an entity).
    pub(crate) fn handle_status_change(
        &mut self,
        entity_id: EntityId,
        index: u16,
        active: bool,
        duration_ms: u32,
        remaining_ms: u32,
    ) {
        let entities = self.client_state.follow_mut(client_state().status().entities());
        let status = entities.entry(entity_id.0).or_default();
        status.effects.retain(|effect| effect.index != index);
        if active {
            status.effects.push(ActiveStatus {
                index,
                duration_ms,
                remaining_ms,
                received: Instant::now(),
            });
        }
    }

    /// Body/health state and option bits of an appear packet (0x09FD/0x09FE/0x09FF) of an entity that came into sight.
    pub(crate) fn set_appear_status(&mut self, entity_id: EntityId, body_state: u16, health_state: u16, options: u32) {
        let entities = self.client_state.follow_mut(client_state().status().entities());
        if body_state == 0 && health_state == 0 && options == 0 && !entities.contains_key(&entity_id.0) {
            return;
        }
        let status = entities.entry(entity_id.0).or_default();
        status.set_states(body_state, health_state);
        status.options = options;
    }

    /// 0x028A `ZC_NPC_SHOWEFST_UPDATE`: new option bits of an NPC.
    pub(crate) fn set_status_options(&mut self, entity_id: EntityId, options: u32) {
        let entities = self.client_state.follow_mut(client_state().status().entities());
        entities.entry(entity_id.0).or_default().options = options;
    }

    /// Map change: the server re-sends the statuses of every entity in sight (0x0984); only the own ones are kept.
    pub(crate) fn clear_foreign_statuses(&mut self) {
        let own = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| matches!(entity, Entity::Player(_)))
            .map(|entity| entity.get_entity_id().0);
        let statuses = self.client_state.follow_mut(client_state().status().entities());
        statuses.retain(|id, _| Some(*id) == own);
        // The exe re-creates the actor (and its message effects) on the new map.
        statuses.values_mut().for_each(|status| status.created_at = None);
    }

    /// Stores the actor position of over-head effects created since the last frame and returns the entities whose
    /// motion is stopped: stone (0x0075DDFD) and freeze (0x0075DD74) set actor +0x9D/+0x9E, which skip the frame
    /// advance at 0x0074E39D.
    pub(crate) fn update_status_actors(&mut self) -> Vec<u32> {
        let positions: Vec<(u32, Point3<f32>)> = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .map(|entity| (entity.get_entity_id().0, entity.get_position()))
            .collect();
        let statuses = self.client_state.follow_mut(client_state().status().entities());
        for (id, position) in positions {
            if let Some(status) = statuses.get_mut(&id) {
                status.created_at.get_or_insert(position);
            }
        }
        statuses
            .iter()
            .filter(|(_, status)| matches!(status.body_state, 1 | 2))
            .map(|(id, _)| *id)
            .collect()
    }

    /// Drops statuses whose time ran out without an end packet (the server sends one, but not for entities that left
    /// sight in between).
    pub(crate) fn expire_statuses(&mut self) {
        let entities = self.client_state.follow_mut(client_state().status().entities());
        for status in entities.values_mut() {
            // The push cart status is sent with a fixed 9999 ms but lasts until the server ends it (upstream korangar #60).
            status
                .effects
                .retain(|effect| effect.index == crate::world::cart::EFST_ON_PUSH_CART || effect.remaining_now() != Some(0));
        }
    }

    /// Colour multiplier of an entity sprite for its body and health state, `None` = unchanged.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub(crate) fn status_tint(&self, entity_id: EntityId) -> Option<Color> {
        let status = self.client_state.follow(client_state().status().entities()).get(&entity_id.0)?;
        state_tint(status.body_state, status.health_state)
    }
}

/// Sprite colour of `CGameActor::SetState` (0x0075CF60; actor bytes +0x98 B, +0x99 G, +0x9A R): the body state colour
/// is set first (jump table 0x0075E4EC), the health colours after it win (0x0075DF4A deadly poison, 0x0075E100 poison,
/// 0x0075E054 curse), and the colour is reset to white when none of them applies (0x0075E40C).
/// Stone 0x0075DDFD: RGB 0x40 (its motion stop is `update_status_actors`); stone wait 0x0075DE22: RGB 0x80.
pub(crate) fn state_tint(body_state: u16, health_state: u16) -> Option<Color> {
    if health_state & 0x2 != 0 {
        return Some(Color::rgb_u8(0xC8, 0x32, 0x32));
    }
    if health_state & 0x80 != 0 {
        return Some(Color::rgb_u8(0xFF, 0x32, 0xFF));
    }
    if health_state & 0x1 != 0 {
        return Some(Color::rgb_u8(0xFF, 0x80, 0xFF));
    }
    match body_state {
        1 => Some(Color::rgb_u8(0x40, 0x40, 0x40)),
        2 => Some(Color::rgb_u8(0x00, 0x80, 0xFF)),
        6 => Some(Color::rgb_u8(0x80, 0x80, 0x80)),
        _ => None,
    }
}

/// Over-head message effects (`CMsgEffect`) that `CGameActor::SetState` attaches for a body/health state: sprite path
/// (without extension), action, alpha and height above the actor. Actor message -> `CGameActor::SendMsg` (0x00751C70)
/// -> effect type of 0x007752B0 (jump table 0x00775F3C): freeze 0x3A -> type 3 얼음땡 action 0; curse 0x43 -> type 6
/// Status-curse; sleep 0x45 -> type 7 Status-sleep, alpha 0x7F (message 0x16, 0x008A13C1); stun 0x47 -> type 8
/// Status-stun; silence 0x49 -> type 9 emotion action 10. Height (message 0x0E, table 0x008A18D0): types 3 and 6 sit
/// at the actor position, types 7..9 20 units above it (0x008A1767, 20.0 at 0x00D2A6E0).
/// Poison and blind add EF effects 0x14F / 0x14E on the own character only and confusion only plays a sound: no sprite.
pub(crate) fn state_overheads(body_state: u16, health_state: u16) -> Vec<(&'static str, usize, f32, f32, Place)> {
    let mut overheads = Vec::new();
    match body_state {
        2 => overheads.push(("이팩트\\얼음땡", 0, 1.0, 0.0, Place::Behind)),
        3 => overheads.push(("이팩트\\Status-stun", 0, 1.0, 20.0, Place::Created)),
        4 => overheads.push(("이팩트\\Status-sleep", 0, 127.0 / 255.0, 20.0, Place::Created)),
        _ => {}
    }
    if health_state & 0x2 != 0 {
        overheads.push(("이팩트\\Status-curse", 0, 1.0, 0.0, Place::Follow));
    }
    if health_state & 0x4 != 0 {
        overheads.push(("이팩트\\emotion", 10, 1.0, 20.0, Place::Created));
    }
    overheads
}

/// Where a message effect is drawn every frame (`CMsgEffect` message 0x32, 0x008A1270).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Place {
    /// Type 3 (ice, 0x008A1299): actor x/z minus sin/cos(actor rotation +0x4C) * 5.0, i.e. 5 units behind the facing;
    /// the height stays the one of creation.
    Behind,
    /// Type 6 (curse, 0x008A12FC): the actor position.
    Follow,
    /// Types 7..9 (sleep, stun, silence): no per-frame update, the effect stays where it was created.
    Created,
}

/// World position of a message effect: `created` = actor position at creation, `behind` = unit vector opposite the
/// actor facing.
pub(crate) fn overhead_position(place: Place, height: f32, created: Point3<f32>, current: Point3<f32>, behind: Vector3<f32>) -> Point3<f32> {
    let base = match place {
        Place::Created => created,
        Place::Follow => current,
        Place::Behind => Point3::new(current.x, created.y, current.z) + behind * 5.0,
    };
    base + Vector3::new(0.0, height, 0.0)
}

/// Renders the over-head message effects of every visible entity. `CMsgEffect` (types 5, 7..10, 0x0089D57C) loops its
/// action with frame = elapsed ms / 24 / action delay.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_status_overheads(
    statuses: &HashMap<u32, EntityStatus>,
    entities: &[Entity],
    own: Option<u32>,
    renderer: &GameInterfaceRenderer,
    sprite_loader: &SpriteLoader,
    action_loader: &ActionLoader,
    camera: &dyn Camera,
    window_size: ScreenSize,
) {
    for entity in entities {
        let id = entity.get_entity_id().0;
        let Some(status) = statuses.get(&id) else { continue };
        if status.options & HIDDEN_OPTIONS != 0 && Some(id) != own {
            continue;
        }
        let overheads = state_overheads(status.body_state, status.health_state);
        if overheads.is_empty() {
            continue;
        }
        let elapsed_ms = status.states_since.map_or(0.0, |since| since.elapsed().as_secs_f32() * 1000.0);
        let current = entity.get_position();
        let created = status.created_at.unwrap_or(current);
        let screen_x = |point: Point3<f32>| camera.clip_to_screen_space(camera.view_projection_matrix() * point.to_homogeneous()).x;
        // Sprite direction s = camera + actor direction (as the body is drawn): 0 faces the camera, 2 screen left, 4 away.
        let view = camera.view_direction();
        let toward_view = Vector3::new(view.x, 0.0, view.z).normalize();
        let side = Vector3::new(toward_view.z, 0.0, -toward_view.x);
        let left = if screen_x(current + side) < screen_x(current) { side } else { -side };
        let s = entity.get_sprite_direction(camera);
        let angle = (s as f32 * 45.0).to_radians();
        let behind = toward_view * angle.cos() - left * angle.sin();
        for (path, action, alpha, height, place) in overheads {
            let position = overhead_position(place, height, created, current, behind);
            let clip = camera.view_projection_matrix() * position.to_homogeneous();
            let screen = camera.clip_to_screen_space(clip);
            let screen = ScreenPosition {
                left: screen.x * window_size.width,
                top: screen.y * window_size.height,
            };
            let (Ok(sprite), Ok(actions)) = (
                sprite_loader.get_or_load(&format!("{path}.spr")),
                action_loader.get_or_load(&format!("{path}.act")),
            ) else {
                continue;
            };
            let delay = actions.delays.get(action).copied().unwrap_or(4.0).max(f32::EPSILON);
            let frame = (elapsed_ms / 24.0 / delay) as usize;
            actions.render_sprite_frame(
                renderer,
                &sprite,
                action,
                frame,
                screen,
                ScreenClip::unbound(),
                Color::rgba(1.0, 1.0, 1.0, alpha),
                1.0,
            );
        }
    }
}

/// Option bits that make an entity invisible to other players (hide, cloak, GM invisible, chase walk).
pub const HIDDEN_OPTIONS: u32 = 0x2 | 0x4 | 0x40 | 0x4000;

/// Applies the body state tints to the entity instructions of this frame and drops other entities that are hidden,
/// including their directional and point shadow instructions.
pub(crate) fn apply_status_tints(
    entities: &HashMap<u32, EntityStatus>,
    own: Option<u32>,
    instructions: &mut Vec<EntityInstruction>,
    shadow_instructions: &mut [&mut Vec<EntityInstruction>],
) {
    if entities
        .iter()
        .all(|(id, status)| state_tint(status.body_state, status.health_state).is_none() && (status.options & HIDDEN_OPTIONS == 0 || Some(*id) == own))
    {
        return;
    }
    let visible = |instruction: &EntityInstruction| {
        Some(instruction.entity_id.0) == own || entities.get(&instruction.entity_id.0).is_none_or(|s| s.options & HIDDEN_OPTIONS == 0)
    };
    instructions.retain(visible);
    for shadows in shadow_instructions.iter_mut() {
        shadows.retain(visible);
    }
    for instruction in instructions {
        if let Some(tint) = entities.get(&instruction.entity_id.0).and_then(|s| state_tint(s.body_state, s.health_state)) {
            instruction.color = Color::rgba(
                instruction.color.red * tint.red,
                instruction.color.green * tint.green,
                instruction.color.blue * tint.blue,
                instruction.color.alpha,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use cgmath::{Point3, Vector3};

    use super::{Place, overhead_position, state_overheads, state_tint};
    use crate::graphics::Color;

    fn rgb(color: Option<Color>) -> Option<[f32; 3]> {
        color.map(|c| [c.red, c.green, c.blue])
    }

    #[test]
    fn health_colours_win_over_body_colours() {
        // Curse is applied after poison in CGameActor::SetState, so it wins; poison wins over freeze.
        assert_eq!(rgb(state_tint(2, 0x1 | 0x2)), rgb(Some(Color::rgb_u8(0xC8, 0x32, 0x32))));
        assert_eq!(rgb(state_tint(2, 0x1)), rgb(Some(Color::rgb_u8(0xFF, 0x80, 0xFF))));
        assert_eq!(rgb(state_tint(0, 0x81)), rgb(Some(Color::rgb_u8(0xFF, 0x32, 0xFF))));
        assert_eq!(rgb(state_tint(2, 0)), rgb(Some(Color::rgb_u8(0x00, 0x80, 0xFF))));
        assert_eq!(rgb(state_tint(3, 0x4 | 0x8 | 0x10)), None);
        // Stone 0x0075DDFD darkens to RGB 0x40, stone wait to 0x80.
        assert_eq!(rgb(state_tint(1, 0)), rgb(Some(Color::rgb_u8(0x40, 0x40, 0x40))));
        assert_eq!(rgb(state_tint(6, 0)), rgb(Some(Color::rgb_u8(0x80, 0x80, 0x80))));
    }

    #[test]
    fn overhead_positions_follow_the_message_effect_types() {
        let created = Point3::new(10.0, 1.0, 20.0);
        let current = Point3::new(15.0, 2.0, 30.0);
        let behind = Vector3::new(0.0, 0.0, -1.0);
        assert_eq!(overhead_position(Place::Created, 20.0, created, current, behind), Point3::new(10.0, 21.0, 20.0));
        assert_eq!(overhead_position(Place::Follow, 0.0, created, current, behind), current);
        assert_eq!(overhead_position(Place::Behind, 0.0, created, current, behind), Point3::new(15.0, 1.0, 25.0));
    }

    #[test]
    fn overheads_follow_the_message_effect_types() {
        let sprites: Vec<_> = state_overheads(3, 0x2 | 0x4).into_iter().map(|(sprite, action, ..)| (sprite, action)).collect();
        assert_eq!(sprites, [("이팩트\\Status-stun", 0), ("이팩트\\Status-curse", 0), ("이팩트\\emotion", 10)]);
        assert!(state_overheads(0, 0x1 | 0x8 | 0x10).is_empty());
        // Sleep is the half transparent one; ice and curse sit at the actor, the others 20 units above it.
        assert_eq!(state_overheads(4, 0x2), [
            ("이팩트\\Status-sleep", 0, 127.0 / 255.0, 20.0, Place::Created),
            ("이팩트\\Status-curse", 0, 1.0, 0.0, Place::Follow)
        ]);
        assert_eq!(state_overheads(2, 0)[0].4, Place::Behind);
        assert_eq!(state_overheads(2, 0)[0].3, 0.0);
    }
}
