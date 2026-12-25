//! HP bars under the other party members in view (captures social-11 / social-12: the original draws the members'
//! green bar under their feet like the own HP bar). The own bar stays `Player::render_status`.

use crate::Entity;
use crate::features::party::PartyState;
use crate::graphics::{ScreenPosition, ScreenSize};
use crate::renderer::GameInterfaceRenderer;
use crate::state::theme::WorldTheme;
use crate::world::Camera;

pub fn render_party_bars(
    party: &PartyState,
    entities: &[Entity],
    renderer: &GameInterfaceRenderer,
    camera: &dyn Camera,
    theme: &WorldTheme,
    window_size: ScreenSize,
) {
    let bar = &theme.status_bar;
    let size = ScreenSize {
        width: bar.player_bar_width,
        height: bar.health_height,
    };
    // The first entity is the own player.
    for entity in entities.iter().skip(1) {
        let Some(member) = party.member(entity.get_entity_id().0) else {
            continue;
        };
        let common = entity.get_common();
        let (hp, max_hp) = match common.maximum_health_points {
            0 => (member.hp as f32, member.max_hp as f32),
            maximum => (common.health_points as f32, maximum as f32),
        };
        if max_hp <= 0.0 {
            continue;
        }
        let clip = camera.view_projection_matrix() * entity.get_position().to_homogeneous();
        let screen = camera.clip_to_screen_space(clip);
        let position = ScreenPosition {
            left: screen.x * window_size.width,
            top: screen.y * window_size.height + 5.0,
        };
        renderer.render_rectangle(
            position - bar.border_size - ScreenSize::only_width(size.width / 2.0),
            size + bar.border_size * 2.0,
            bar.background_color,
        );
        renderer.render_bar(position, size, bar.player_health_color, max_hp, hp);
    }
}
