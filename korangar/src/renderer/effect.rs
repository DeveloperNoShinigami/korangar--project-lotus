use std::sync::Arc;

use cgmath::{InnerSpace, Matrix2, Point3, Rad, Vector2};
use korangar_interface::application::Position;
use wgpu::BlendFactor;

use crate::graphics::{Color, EffectInstruction, GroundQuadInstruction, ScreenPosition, ScreenSize, Texture};
use crate::world::{Camera, WORLD_UNITS_PER_SPRITE_PIXEL};

/// The STR placement of kro_c1.exe (STR_PLAY 0x7023E0 / render 0x7031C0, new-system render 0x982AD0 / 0x983458): the owner
/// position is projected to the screen, the per-call offset is added in unscaled window pixels (default -80.0 at
/// 0xD2EE4C), and each layer vertex lands at `(rot * xy + layer position - (320, 240)) * s + anchor`, where `s`
/// (0x4EB130 = focal * oow / 7) is the screen size of one sprite pixel at the owner's depth. Returns window pixels.
pub fn exe_str_corners(
    camera: &dyn Camera,
    position: Point3<f32>,
    window: Vector2<f32>,
    corners: [Vector2<f32>; 4],
    rotation: Matrix2<f32>,
    layer_position: Vector2<f32>,
    screen_offset: Vector2<f32>,
) -> [Vector2<f32>; 4] {
    const ORIGIN: Vector2<f32> = Vector2::new(320.0, 240.0);

    let to_pixels = |point: Point3<f32>| {
        let uv = camera.clip_to_screen_space(camera.view_projection_matrix() * point.to_homogeneous());
        Vector2::new(uv.x * window.x, uv.y * window.y)
    };
    let right = camera.look_up_vector().cross(camera.view_direction()).normalize();
    let anchor = to_pixels(position);
    let scale = (to_pixels(position + right * WORLD_UNITS_PER_SPRITE_PIXEL) - anchor).magnitude();
    let scale = if scale.is_finite() { scale } else { 0.0 };
    corners.map(|corner| (rotation * corner + layer_position - ORIGIN) * scale + anchor + screen_offset)
}

/// The CEZ2STR whole-STR turn (render 0x9834EC..0x9836B9): every vertex is scaled by `[str+0x3FA8]` and turned by
/// `[str+0x3FA4]` degrees about the projected owner, x' = dx cos - dy sin, y' = dx sin + dy cos (window pixels, y down).
/// CCaneOfEvilEyeEffect 0x9C6BE0 sets them per light (0x9C6F22..0x9C6FC8): from the light point `light` to the effect
/// centre `center`, angle = acos(dx / len) in degrees, 360 - angle when the light is lower on the screen, scale = len * `per_pixel`.
pub fn exe_str_aim(light: Vector2<f32>, center: Vector2<f32>, per_pixel: f32) -> (f32, f32) {
    let delta = center - light;
    let length = delta.magnitude();
    let angle = (delta.x / length).acos().to_degrees();
    let angle = if light.y > center.y { 360.0 - angle } else { angle };
    // 0x9834EC turns only when the angle is > 0 (a NaN from a zero length is not)
    (if angle > 0.0 { angle } else { 0.0 }, length * per_pixel)
}

fn turn_about(corners: [Vector2<f32>; 4], anchor: Vector2<f32>, (angle, scale): (f32, f32)) -> [Vector2<f32>; 4] {
    let (sin, cos) = angle.to_radians().sin_cos();
    corners.map(|corner| {
        let delta = (corner - anchor) * scale;
        anchor + Vector2::new(delta.x * cos - delta.y * sin, delta.x * sin + delta.y * cos)
    })
}

pub struct EffectRenderer {
    instructions: Vec<EffectInstruction>,
    /// Quads that lie on the ground and are drawn in the forward pass before the sprites, so characters stand on top of them.
    ground_quads: Vec<GroundQuadInstruction>,
    window_size: ScreenSize,
}

impl EffectRenderer {
    pub fn new(window_size: ScreenSize) -> Self {
        Self {
            instructions: Vec::default(),
            ground_quads: Vec::default(),
            window_size,
        }
    }

    pub fn clear(&mut self) {
        self.instructions.clear();
        self.ground_quads.clear();
    }

    pub fn get_ground_quads(&self) -> &[GroundQuadInstruction] {
        &self.ground_quads
    }

    /// A ground layer quad (corners top left, top right, bottom left, bottom right; the whole texture, alpha blended): drawn in the forward
    /// pass under the sprites (the effect pass only discards against the scene depth, it cannot draw beneath the sprites).
    pub fn render_ground_quad(&mut self, corners: [Point3<f32>; 4], texture: &Arc<Texture>, color: Color) {
        self.ground_quads.push(GroundQuadInstruction { corners, color, texture: texture.clone(), depth_offset: 0.0 });
    }

    pub fn get_instructions(&self) -> &[EffectInstruction] {
        self.instructions.as_ref()
    }

    pub fn update_window_size(&mut self, window_size: ScreenSize) {
        self.window_size = window_size;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_effect(
        &mut self,
        camera: &dyn Camera,
        position: Point3<f32>,
        texture: Arc<Texture>,
        corner_screen_position: [Vector2<f32>; 4],
        texture_coordinates: [Vector2<f32>; 4],
        offset: Vector2<f32>,
        angle: Rad<f32>,
        color: Color,
        source_blend_factor: BlendFactor,
        destination_blend_factor: BlendFactor,
        screen_offset: Option<Vector2<f32>>,
        aim: Option<(Point3<f32>, f32)>,
    ) {
        const EFFECT_ORIGIN: Vector2<f32> = Vector2::new(319.0, 291.0);

        let clip_space_position = camera.view_projection_matrix() * position.to_homogeneous();
        let screen_space_position = camera.clip_to_screen_space(clip_space_position);
        let rotation_matrix = Matrix2::from_angle(angle);

        if let Some(screen_offset) = screen_offset {
            if clip_space_position.w <= 0.01 {
                return;
            }
            let window = Vector2::new(self.window_size.width, self.window_size.height);
            let mut corners = exe_str_corners(camera, position, window, corner_screen_position, rotation_matrix, offset, screen_offset);
            // `aim` (effect centre, scale per pixel): the CEZ2STR turn of the Cane of Evil Eye lights
            if let Some((center, per_pixel)) = aim {
                let to_pixels = |point: Point3<f32>| {
                    let uv = camera.clip_to_screen_space(camera.view_projection_matrix() * point.to_homogeneous());
                    Vector2::new(uv.x * window.x, uv.y * window.y)
                };
                let anchor = to_pixels(position);
                corners = turn_about(corners, anchor, exe_str_aim(anchor, to_pixels(center), per_pixel));
            }
            let clip_space_positions = corners.map(|pixels| {
                let clip = camera.screen_to_clip_space(Vector2::new(pixels.x / window.x, pixels.y / window.y));
                ScreenPosition::new(clip.x, clip.y)
            });
            self.instructions.push(EffectInstruction {
                top_left: clip_space_positions[0],
                bottom_left: clip_space_positions[2],
                top_right: clip_space_positions[1],
                bottom_right: clip_space_positions[3],
                texture_top_left: texture_coordinates[2],
                texture_bottom_left: texture_coordinates[3],
                texture_top_right: texture_coordinates[1],
                texture_bottom_right: texture_coordinates[0],
                color,
                source_blend_factor,
                destination_blend_factor,
                texture,
                depth: None,
            });
            return;
        }

        // Legacy upstream mapping (skill unit STRs whose exe placement is not decoded yet): unscaled layer pixels around
        // (319, 291).
        let half_screen = Vector2::new(self.window_size.width / 2.0, self.window_size.height / 2.0);

        let corner_screen_position =
            corner_screen_position.map(|position| (rotation_matrix * position) + offset - EFFECT_ORIGIN - half_screen);

        let clip_space_positions = corner_screen_position.map(|position| {
            let normalized_screen_position = Vector2::new(
                (position.x / half_screen.x) * 0.5 + 0.5 + screen_space_position.x,
                (position.y / half_screen.y) * 0.5 + 0.5 + screen_space_position.y,
            );
            let clip_space_position = camera.screen_to_clip_space(normalized_screen_position);
            ScreenPosition::new(clip_space_position.x, clip_space_position.y)
        });

        self.instructions.push(EffectInstruction {
            top_left: clip_space_positions[0],
            bottom_left: clip_space_positions[2],
            top_right: clip_space_positions[1],
            bottom_right: clip_space_positions[3],
            texture_top_left: texture_coordinates[2],
            texture_bottom_left: texture_coordinates[3],
            texture_top_right: texture_coordinates[1],
            texture_bottom_right: texture_coordinates[0],
            color,
            source_blend_factor,
            destination_blend_factor,
            texture,
            depth: None,
        });
    }

    /// Draws a quad given in window pixels (x right, y down, top left, top right, bottom left, bottom right) around the screen
    /// position of `anchor`, like the pre-transformed vertices of the client's screen space particles.
    #[allow(clippy::too_many_arguments)]
    pub fn render_screen_quad(
        &mut self,
        camera: &dyn Camera,
        anchor: Point3<f32>,
        corners: [Vector2<f32>; 4],
        texture_coordinates: [Vector2<f32>; 4],
        texture: &Arc<Texture>,
        color: Color,
        source_blend_factor: BlendFactor,
        destination_blend_factor: BlendFactor,
    ) {
        let clip = camera.view_projection_matrix() * anchor.to_homogeneous();
        if clip.w <= 0.01 {
            return;
        }
        let center = camera.clip_to_screen_space(clip);
        let project = |corner: Vector2<f32>| {
            let normalized = Vector2::new(center.x + corner.x / self.window_size.width, center.y + corner.y / self.window_size.height);
            let clip = camera.screen_to_clip_space(normalized);
            ScreenPosition::new(clip.x, clip.y)
        };
        let [top_left, top_right, bottom_left, bottom_right] = corners.map(project);
        self.instructions.push(EffectInstruction {
            top_left,
            bottom_left,
            top_right,
            bottom_right,
            texture_top_left: texture_coordinates[0],
            texture_bottom_left: texture_coordinates[2],
            texture_top_right: texture_coordinates[1],
            texture_bottom_right: texture_coordinates[3],
            color,
            source_blend_factor,
            destination_blend_factor,
            texture: texture.clone(),
            depth: None,
        });
    }

    /// Draws a quad given by four world corners (top left, top right, bottom left, bottom right) with its texture
    /// coordinates in the same order (the cast effect rings, lock-on and ground scope). The quad is split into
    /// `subdivisions` x `subdivisions` pieces so the texture stays right under perspective; pieces that reach behind the
    /// camera are dropped.
    #[allow(clippy::too_many_arguments)]
    pub fn render_world_quad(
        &mut self,
        camera: &dyn Camera,
        corners: [Point3<f32>; 4],
        texture_coordinates: [Vector2<f32>; 4],
        texture: &Arc<Texture>,
        color: Color,
        source_blend_factor: BlendFactor,
        destination_blend_factor: BlendFactor,
        subdivisions: u32,
    ) {
        self.push_world_quad(
            camera,
            corners,
            texture_coordinates,
            texture,
            color,
            source_blend_factor,
            destination_blend_factor,
            subdivisions,
            false,
        );
    }

    /// [`Self::render_world_quad`] with a depth test against the scene (the client's particle lists drawn with ZENABLE on,
    /// e.g. the type 13 cones and type 53 thrown items, flush 0x4E9B80): the quad is hidden where the scene is in front of it.
    #[allow(clippy::too_many_arguments)]
    pub fn render_world_quad_depth_tested(
        &mut self,
        camera: &dyn Camera,
        corners: [Point3<f32>; 4],
        texture_coordinates: [Vector2<f32>; 4],
        texture: &Arc<Texture>,
        color: Color,
        source_blend_factor: BlendFactor,
        destination_blend_factor: BlendFactor,
        subdivisions: u32,
    ) {
        self.push_world_quad(
            camera,
            corners,
            texture_coordinates,
            texture,
            color,
            source_blend_factor,
            destination_blend_factor,
            subdivisions,
            true,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_world_quad(
        &mut self,
        camera: &dyn Camera,
        corners: [Point3<f32>; 4],
        texture_coordinates: [Vector2<f32>; 4],
        texture: &Arc<Texture>,
        color: Color,
        source_blend_factor: BlendFactor,
        destination_blend_factor: BlendFactor,
        subdivisions: u32,
        depth_tested: bool,
    ) {
        const NEAR_W: f32 = 0.01;

        // The effect sampler repeats: a quad whose texture coordinates end exactly on the texture edge (u or v = 0 / 1) blends in the texels
        // of the opposite edge there (stray pieces of the image's other side on the rim of a circle texture that touches its edges).
        // Coordinates inside 0..1 are pulled in by half a texel; quads that deliberately go past 0..1 (a spinning scope) are left alone.
        let size = texture.get_size();
        let texture_coordinates = if size.width > 0 && size.height > 0 && texture_coordinates.iter().all(|uv| (0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y)) {
            let (hx, hy) = (0.5 / size.width as f32, 0.5 / size.height as f32);
            texture_coordinates.map(|uv| Vector2::new(uv.x.clamp(hx, 1.0 - hx), uv.y.clamp(hy, 1.0 - hy)))
        } else {
            texture_coordinates
        };

        let n = subdivisions.max(1);
        let view_projection = camera.view_projection_matrix();
        let lerp = |a: Point3<f32>, b: Point3<f32>, t: f32| a + (b - a) * t;
        let lerp_uv = |a: Vector2<f32>, b: Vector2<f32>, t: f32| a + (b - a) * t;
        let point = |u: f32, v: f32| {
            let top = lerp(corners[0], corners[1], u);
            let bottom = lerp(corners[2], corners[3], u);
            lerp(top, bottom, v)
        };
        let uv = |u: f32, v: f32| lerp_uv(lerp_uv(texture_coordinates[0], texture_coordinates[1], u), lerp_uv(texture_coordinates[2], texture_coordinates[3], u), v);
        let project = |u: f32, v: f32| {
            let clip = view_projection * point(u, v).to_homogeneous();
            (clip.w > NEAR_W).then(|| (ScreenPosition::new(clip.x / clip.w, clip.y / clip.w), clip.z / clip.w))
        };

        for row in 0..n {
            for column in 0..n {
                let (u0, u1) = (column as f32 / n as f32, (column + 1) as f32 / n as f32);
                let (v0, v1) = (row as f32 / n as f32, (row + 1) as f32 / n as f32);
                let (Some((top_left, z0)), Some((top_right, z2)), Some((bottom_left, z1)), Some((bottom_right, z3))) =
                    (project(u0, v0), project(u1, v0), project(u0, v1), project(u1, v1))
                else {
                    continue;
                };
                self.instructions.push(EffectInstruction {
                    top_left,
                    bottom_left,
                    top_right,
                    bottom_right,
                    texture_top_left: uv(u0, v0),
                    texture_bottom_left: uv(u0, v1),
                    texture_top_right: uv(u1, v0),
                    texture_bottom_right: uv(u1, v1),
                    color,
                    source_blend_factor,
                    destination_blend_factor,
                    texture: texture.clone(),
                    depth: depth_tested.then_some([z0, z1, z2, z3]),
                });
            }
        }
    }
}
