//! Combat windows and HUD pieces (owned by the UI builder of w2-r04-combat).

use std::time::Instant;

use crate::graphics::{ScreenPosition, ScreenSize};
use crate::renderer::GameInterfaceRenderer;
use crate::state::theme::WorldTheme;
use crate::world::Camera;
use crate::Entity;
use crate::features::combat::CombatState;

/// Cast gauge drawn above every casting entity: same navy frame and green fill as the original life bars.
// ponytail: fixed 90 px lift above the feet instead of the real sprite top; use the sprite bounds if tall sprites clip it.
pub fn render_cast_bars(
    combat: &CombatState,
    entities: &[Entity],
    renderer: &GameInterfaceRenderer,
    camera: &dyn Camera,
    theme: &WorldTheme,
    window_size: ScreenSize,
) {
    let now = Instant::now();
    let bar = &theme.status_bar;
    let size = ScreenSize {
        width: bar.enemy_bar_width,
        height: bar.enemy_health_height,
    };

    for cast in combat.casts.iter().filter(|cast| !cast.finished(now)) {
        let Some(entity) = entities.iter().find(|entity| entity.get_entity_id() == cast.entity_id) else {
            continue;
        };
        let clip = camera.view_projection_matrix() * entity.get_position().to_homogeneous();
        let screen = camera.clip_to_screen_space(clip);
        let position = ScreenPosition {
            left: screen.x * window_size.width,
            top: screen.y * window_size.height - 90.0,
        };

        renderer.render_rectangle(
            position - bar.border_size - ScreenSize::only_width(size.width / 2.0),
            size + bar.border_size * 2.0,
            bar.background_color,
        );
        renderer.render_bar(position, size, bar.player_health_color, 1.0, cast.progress(now));
    }
}
