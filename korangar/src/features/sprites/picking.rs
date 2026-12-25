//! Minimum hit box picking (R9): the pixel picker only hits opaque sprite pixels, so thin or transparent parts of an
//! entity could not be hovered. Inside the minimum hit box of an entity the entity is picked as well.

use korangar_interface::layout::MouseButton;
use ragnarok_packets::TilePosition;

use crate::graphics::{PickerTarget, ScreenSize};
use crate::input::InputReport;
use crate::state::{ClientStatePathExt, client_state, this_entity};
use crate::world::Camera;
use crate::world::exe_table::SummonContext;
use crate::{Client, Entity};

impl Client {
    pub(crate) fn picking_camera(&self) -> &dyn Camera {
        match self.client_state.try_follow(this_entity()).is_some() {
            true => &self.player_camera,
            false => &self.start_camera,
        }
    }

    pub(crate) fn picking_window_size(&self) -> ScreenSize {
        self.graphics_engine.get_window_size().into()
    }

    /// Entity hit box on screen as `[left, top, right, bottom]` in window pixels.
    #[cfg(feature = "mcp")]
    pub(crate) fn entity_hit_box(&self, entity: &Entity) -> Option<[f32; 4]> {
        entity.minimum_hit_box(self.picking_camera(), self.picking_window_size())
    }

    /// Sets the mouse target to the nearest entity whose minimum hit box contains the mouse, unless the pixel
    /// picker already found something more specific than the ground.
    pub(crate) fn apply_minimum_hit_box(&self, report: &mut InputReport) {
        if !matches!(report.mouse_target, PickerTarget::Nothing | PickerTarget::Tile { .. }) {
            return;
        }

        let camera = self.picking_camera();
        let window_size = self.picking_window_size();
        let (mouse_x, mouse_y) = (report.mouse_position.left, report.mouse_position.top);

        let nearest = self
            .client_state
            .follow(client_state().entities())
            .iter()
            // Our own character is not a target.
            .filter(|entity| !matches!(entity, Entity::Player(_)))
            .filter_map(|entity| {
                let [left, top, right, bottom] = entity.minimum_hit_box(camera, window_size)?;
                (left <= mouse_x && mouse_x <= right && top <= mouse_y && mouse_y <= bottom)
                    .then(|| (camera.distance_to(entity.get_position()), entity.get_entity_id()))
            })
            .min_by(|(first, _), (second, _)| first.total_cmp(second));

        if let Some((_, entity_id)) = nearest {
            report.mouse_target = PickerTarget::Entity(entity_id);
        }
    }

    /// For a left click that the mouse handler 0x77BE70 answers with 0 or 2 (warp: 2; pet 0x77CF12..0x77CF1D: 0;
    /// class 4 without an attack: 0 at 0x77D0C8 or the pass-through at 0x77D0C5): `Some` of the ground cell under the
    /// mouse, which the click walks to (0x77AF59 -> 0x77A380, walk check 0x77AA7B..0x77AA85, cell from 0x76ECD0,
    /// message 0x11), or `Some(None)` when no walkable cell is there. `None` for every other click.
    pub(crate) fn warp_walk(&self, report: &InputReport) -> Option<Option<TilePosition>> {
        /// Tiles around the warp's cell searched for the cell under the mouse (the sprite stands a few cells tall).
        const RADIUS: u16 = 12;

        let PickerTarget::Entity(entity_id) = report.mouse_target else {
            return None;
        };
        if report.mouse_click != Some(MouseButton::Left) {
            return None;
        }
        let context = SummonContext::new(self.client_state.follow(client_state().guild()), self.input_system.shift_down());
        let warp = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id() == entity_id && entity.pick().click_walks(entity.pk_mode(), context))?;
        let size = self.picking_window_size();
        let point = (report.mouse_position.left / size.width, report.mouse_position.top / size.height);
        Some(
            self.map
                .as_ref()
                .and_then(|map| map.tile_under_screen_point(self.picking_camera(), point, warp.get_tile_position(), RADIUS)),
        )
    }
}
