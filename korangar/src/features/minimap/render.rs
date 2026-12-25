//! Drawing of the minimap outside the windows: the small minimap (CGameMode 0x76D120, markers 0x76E220 / 0x76C7A0),
//! the navigation ground arrows (0x686180 / 0x686350) and the map-name banner (0x929AB0). The frame order of
//! 0x7797C9 is minimap, windows, banner, so the minimap goes next to the status icons and the banner after the windows.

use std::cell::RefCell;
use std::sync::Arc;

use cgmath::Point3;
use korangar_interface::application::Clip;
use hashbrown::HashMap;
use image::{Rgba, RgbaImage};
use ragnarok_packets::TilePosition;

use super::geometry::{self, SIZE, TOP};
use super::state::{Banner, MinimapStatePathExt};
use crate::Client;
use crate::features::chat::bubble_now_ms;
use crate::features::guild::GuildStatePathExt;
use crate::features::bg_instance_gm::BgInstanceGmStatePathExt;
use crate::features::party::PartyStatePathExt;
use crate::features::search_store::SearchStoreStatePathExt;
use crate::features::status::StatusStatePathExt;
use crate::graphics::{Color, CornerDiameter, GroundQuadInstruction, ScreenClip, ScreenPosition, ScreenSize, ShadowPadding, Texture};
use crate::interface::windows::WindowClass;
use crate::loaders::{FontSize, GAT_TILE_SIZE, GameFileLoader, ImageType, OverflowBehavior, TextureLoader};
use crate::renderer::{GameInterfaceRenderer, InterfaceRenderer, SpriteRenderer};
use crate::state::{ClientStatePathExt, client_state};

/// "유저인터페이스\" (texture root of every minimap image).
const UI: &str = "유저인터페이스\\";
/// EFST_CASH_BOSS_ALARM: the status that sets the boss byte gm+0x5E8 (0x7E6530, MSI 1252).
const BOSS_ALARM: u16 = 253;

thread_local! {
    static LOADERS: RefCell<Option<(Arc<TextureLoader>, Arc<GameFileLoader>)>> = const { RefCell::new(None) };
    static TEXTURES: RefCell<HashMap<(String, i32), Option<Arc<Texture>>>> = RefCell::new(HashMap::new());
    /// The map bitmap of the current map, and the last square drawn from it (map, UV window bits).
    static MAP_IMAGE: RefCell<Option<(String, RgbaImage)>> = const { RefCell::new(None) };
    static SQUARE: RefCell<Option<((String, [u32; 4]), Arc<Texture>)>> = const { RefCell::new(None) };
    /// The textured lines drawn recently (a route line is the same texture every frame).
    static LINES: RefCell<HashMap<String, Option<(Arc<Texture>, f32, f32)>>> = RefCell::new(HashMap::new());
}

/// Gives the window elements of the minimap access to the texture loader (main thread only).
pub fn install(texture_loader: &Arc<TextureLoader>, game_file_loader: &Arc<GameFileLoader>) {
    // The client folder [0x113B820] is the working directory at startup.
    super::data::client_folder();
    super::exe_table::load(game_file_loader);
    LOADERS.with(|loaders| {
        let mut loaders = loaders.borrow_mut();
        if loaders.is_none() {
            *loaders = Some((texture_loader.clone(), game_file_loader.clone()));
        }
    });
}

/// A texture below `data\texture\유저인터페이스\` (None when the file is missing), turned clockwise by `angle` degrees.
pub fn ui_texture_rotated(path: &str, angle: i32) -> Option<Arc<Texture>> {
    let angle = angle.rem_euclid(360);
    processed_texture(&format!("{UI}{path}"), angle, move |image| rotate(image, angle))
}

/// A texture below `data\texture\` (an exe path, as in `data\korangar\exe\minimap.ron`), None when the file is missing.
pub fn texture(path: &str) -> Option<Arc<Texture>> {
    processed_texture(path, 0, RgbaImage::clone)
}

/// A texture below `유저인터페이스\` with `amount` taken off every colour channel of its visible pixels (surface slot
/// 0x38 0x4D2E30: clamped at 0, the 0xFF00FF key pixels skipped).
pub fn ui_texture_darkened(path: &str, amount: u8) -> Option<Arc<Texture>> {
    processed_texture(&format!("{UI}{path}"), -i32::from(amount), move |image| {
        let mut image = image.clone();
        for pixel in image.pixels_mut().filter(|pixel| pixel[3] != 0) {
            for channel in 0..3 {
                pixel[channel] = pixel[channel].saturating_sub(amount);
            }
        }
        image
    })
}

/// A cached texture below `data\texture\`: the file as is for `tag` 0, else `make` of its pixels.
fn processed_texture(path: &str, tag: i32, make: impl FnOnce(&RgbaImage) -> RgbaImage) -> Option<Arc<Texture>> {
    let key = (path.to_lowercase(), tag);
    if let Some(texture) = TEXTURES.with(|textures| textures.borrow().get(&key).cloned()) {
        return texture;
    }
    let texture = LOADERS.with(|loaders| {
        let loaders = loaders.borrow();
        let (texture_loader, game_file_loader) = loaders.as_ref()?;
        let full = &key.0;
        if !game_file_loader.file_exists(&format!("data\\texture\\{full}")) {
            return None;
        }
        match key.1 {
            0 => texture_loader.get_or_load(full, ImageType::Color).ok(),
            tag => {
                let (image, _) = texture_loader.load_texture_data(full, false).ok()?;
                Some(texture_loader.create_color(&format!("{full}@{tag}"), make(&image), true))
            }
        }
    });
    TEXTURES.with(|textures| textures.borrow_mut().insert(key, texture.clone()));
    texture
}

pub fn ui_texture(path: &str) -> Option<Arc<Texture>> {
    ui_texture_rotated(path, 0)
}

/// The textured line of 0x4D7E70 (x1, y1, x2, y2, w, texture, colour): the quad P0 = A - p w, P1 = A + p w, P2 = B - p w,
/// P3 = B + p w with p = (-dy, dx) / length (acos of dx / length turned to 0..2 pi, plus pi / 2), UVs (0, 0), (1, 0), (0, 1),
/// (1, 1) (0x4D7890), so u runs across the line and v along it. Zero length draws nothing. The vertices are
/// pre-transformed (rhw 1.0) at the given coordinates with no half-pixel offset, so Direct3D 7 samples pixel (x, y) of
/// the quad at (x, y), as for the minimap square (0x76D120, [`sample_square`]); each covered pixel takes the bilinear
/// texel there (the texture's 0xFF00FF key pixels transparent) with the alpha of `color`. Returns the straight alpha
/// image and the screen position of its top left pixel.
pub fn line_image(texture: &RgbaImage, from: (f32, f32), to: (f32, f32), half_width: f32, alpha: u8) -> Option<(RgbaImage, i32, i32)> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = (dx * dx + dy * dy).sqrt();
    if length == 0.0 {
        return None;
    }
    let (along, across) = ((dx / length, dy / length), (-dy / length, dx / length));
    let (reach_x, reach_y) = (across.0.abs() * half_width, across.1.abs() * half_width);
    let left = (from.0.min(to.0) - reach_x).floor() as i32;
    let top = (from.1.min(to.1) - reach_y).floor() as i32;
    let right = (from.0.max(to.0) + reach_x).ceil() as i32;
    let bottom = (from.1.max(to.1) + reach_y).ceil() as i32;
    let (width, height) = (texture.width() as i64, texture.height() as i64);
    let texel = |x: i64, y: i64| texture.get_pixel(x.clamp(0, width - 1) as u32, y.clamp(0, height - 1) as u32).0;
    let image = RgbaImage::from_fn((right - left).max(1) as u32, (bottom - top).max(1) as u32, |i, j| {
        let (px, py) = ((left + i as i32) as f32 - from.0, (top + j as i32) as f32 - from.1);
        let (u, v) = ((px * across.0 + py * across.1) / (2.0 * half_width) + 0.5, (px * along.0 + py * along.1) / length);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return Rgba([0; 4]);
        }
        let (fu, fv) = (u * width as f32 - 0.5, v * height as f32 - 0.5);
        let (x, y) = (fu.floor(), fv.floor());
        let (ax, ay) = (fu - x, fv - y);
        let (x, y) = (x as i64, y as i64);
        let (a, b, c, d) = (texel(x, y), texel(x + 1, y), texel(x, y + 1), texel(x + 1, y + 1));
        let key = [a, b, c, d].iter().all(|pixel| pixel[3] == 0);
        let mix = |k: usize| {
            let top = f32::from(a[k]) * (1.0 - ax) + f32::from(b[k]) * ax;
            let bottom = f32::from(c[k]) * (1.0 - ax) + f32::from(d[k]) * ax;
            (top * (1.0 - ay) + bottom * ay).round() as u8
        };
        match key {
            true => Rgba([0; 4]),
            false => Rgba([mix(0), mix(1), mix(2), alpha]),
        }
    });
    Some((image, left, top))
}

/// [`line_image`] of a texture below `UI` as a cached texture; returns it with the screen position of its top left pixel.
pub fn ui_line(path: &str, from: (f32, f32), to: (f32, f32), half_width: f32, alpha: u8) -> Option<(Arc<Texture>, f32, f32)> {
    let key = format!("{}@line{:08x}{:08x}{:08x}{:08x}{alpha}", path.to_lowercase(), from.0.to_bits(), from.1.to_bits(), to.0.to_bits(), to.1.to_bits());
    if let Some(found) = LINES.with(|lines| lines.borrow().get(&key).cloned()) {
        return found;
    }
    let made = LOADERS.with(|loaders| {
        let loaders = loaders.borrow();
        let (texture_loader, game_file_loader) = loaders.as_ref()?;
        let full = format!("{UI}{}", path.to_lowercase());
        if !game_file_loader.file_exists(&format!("data\\texture\\{full}").to_lowercase()) {
            return None;
        }
        let (texture, _) = texture_loader.load_texture_data(&full, false).ok()?;
        let (mut image, left, top) = line_image(&texture, from, to, half_width, alpha)?;
        // The interface blends premultiplied alpha.
        crate::loaders::color::premultiply_alpha(&mut image);
        Some((texture_loader.create_color(&key, image, true), left as f32, top as f32))
    });
    LINES.with(|lines| {
        let mut lines = lines.borrow_mut();
        if lines.len() > 64 {
            lines.clear();
        }
        lines.insert(key, made.clone());
    });
    made
}
/// A 1 x 1 white texture, tinted for a solid fill that keeps its place among the sprites of its layer (rectangles of
/// a layer draw below all of its sprites).
pub fn white_texture() -> Option<Arc<Texture>> {
    let key = (String::from("<white>"), 0);
    if let Some(texture) = TEXTURES.with(|textures| textures.borrow().get(&key).cloned()) {
        return texture;
    }
    let texture = LOADERS.with(|loaders| {
        let loaders = loaders.borrow();
        let (texture_loader, _) = loaders.as_ref()?;
        Some(texture_loader.create_color("minimap white", RgbaImage::from_pixel(1, 1, Rgba([255; 4])), true))
    });
    TEXTURES.with(|textures| textures.borrow_mut().insert(key, texture.clone()));
    texture
}

/// The 128 x 128 square of 0x76D120 for the map bitmap and UV window, rebuilt when either changes (main thread only).
fn map_square(map: &str, uv: ((f32, f32), (f32, f32))) -> Option<Arc<Texture>> {
    let ((u0, u1), (v0, v1)) = uv;
    let key = (map.to_string(), [u0, u1, v0, v1].map(f32::to_bits));
    if let Some(texture) = SQUARE.with(|square| square.borrow().as_ref().filter(|(last, _)| *last == key).map(|(_, texture)| texture.clone())) {
        return Some(texture);
    }
    let texture = LOADERS.with(|loaders| {
        let loaders = loaders.borrow();
        let (texture_loader, game_file_loader) = loaders.as_ref()?;
        let full = format!("{UI}map\\{}.bmp", map.to_lowercase());
        let image = MAP_IMAGE.with(|cached| {
            let mut cached = cached.borrow_mut();
            if cached.as_ref().is_none_or(|(name, _)| *name != full) {
                // the loader would hand out its fallback image for a missing file
                if !game_file_loader.file_exists(&format!("data\\texture\\{full}")) {
                    return None;
                }
                *cached = Some((full.clone(), texture_loader.load_texture_data(&full, false).ok()?.0));
            }
            cached.as_ref().map(|(_, image)| sample_square(image, uv))
        })?;
        Some(texture_loader.create_color(&format!("minimap {map}"), image, true))
    })?;
    SQUARE.with(|square| *square.borrow_mut() = Some((key, texture.clone())));
    Some(texture)
}

/// 0x76D120 samples the map bitmap through the UV window bilinear, pixel (i, j) at its corner (u0 + i / 128 (u1 - u0),
/// v0 + j / 128 (v1 - v0)) as Direct3D maps texels, without mipmaps, in the bitmap's own colour values (magenta is
/// transparent black). Fitted against the captures gaps-16 / wo-minimap / wo-minimap2 (exe-facts minimap.md, test
/// w3-r25-minimap); done here on the CPU so the GPU sampler (mipmaps, sRGB linear filtering) cannot change it.
pub fn sample_square(image: &RgbaImage, ((u0, u1), (v0, v1)): ((f32, f32), (f32, f32))) -> RgbaImage {
    let (width, height) = (image.width() as i64, image.height() as i64);
    let texel = |x: i64, y: i64| image.get_pixel(x.clamp(0, width - 1) as u32, y.clamp(0, height - 1) as u32).0;
    RgbaImage::from_fn(SIZE as u32, SIZE as u32, |i, j| {
        let fu = (u0 + i as f32 / SIZE * (u1 - u0)) * width as f32 - 0.5;
        let fv = (v0 + j as f32 / SIZE * (v1 - v0)) * height as f32 - 0.5;
        let (x, y) = (fu.floor(), fv.floor());
        let (ax, ay) = (fu - x, fv - y);
        let (x, y) = (x as i64, y as i64);
        let (a, b, c, d) = (texel(x, y), texel(x + 1, y), texel(x, y + 1), texel(x + 1, y + 1));
        Rgba(std::array::from_fn(|k| {
            let top = f32::from(a[k]) * (1.0 - ax) + f32::from(b[k]) * ax;
            let bottom = f32::from(c[k]) * (1.0 - ax) + f32::from(d[k]) * ax;
            (top * (1.0 - ay) + bottom * ay).round() as u8
        }))
    })
}

/// The game file loader for the window elements (main thread only).
pub fn game_files() -> Option<Arc<GameFileLoader>> {
    LOADERS.with(|loaders| loaders.borrow().as_ref().map(|(_, game_file_loader)| game_file_loader.clone()))
}

/// Turns an image clockwise on screen about its centre (0x6613A0: x' = x cos - y sin, y' = x sin + y cos), nearest
/// sample, same size.
pub fn rotate(image: &RgbaImage, angle: i32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let (sin, cos) = (angle as f32).to_radians().sin_cos();
    let (centre_x, centre_y) = (width as f32 / 2.0, height as f32 / 2.0);
    RgbaImage::from_fn(width, height, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - centre_x, y as f32 + 0.5 - centre_y);
        let (sx, sy) = (dx * cos + dy * sin + centre_x, -dx * sin + dy * cos + centre_y);
        match sx >= 0.0 && sy >= 0.0 && (sx as u32) < width && (sy as u32) < height {
            true => *image.get_pixel(sx as u32, sy as u32),
            false => Rgba([0; 4]),
        }
    })
}

pub fn argb(value: u32) -> Color {
    let (red, green, blue, alpha) = geometry::argb_bytes(value);
    Color::rgba_u8(red, green, blue, alpha)
}

/// One instruction of the minimap overlay, in screen pixels.
pub enum Draw {
    Sprite {
        texture: Arc<Texture>,
        position: ScreenPosition,
        size: ScreenSize,
        clip: ScreenClip,
        color: Color,
    },
    Rect {
        position: ScreenPosition,
        size: ScreenSize,
        color: Color,
    },
}

/// Collects the overlay in exe units and scales it by the interface factor.
struct List {
    factor: f32,
    draws: Vec<Draw>,
}

impl List {
    fn sprite(&mut self, texture: Arc<Texture>, (left, top, width, height): (f32, f32, f32, f32), clip: Option<(f32, f32, f32, f32)>, color: Color) {
        let factor = self.factor;
        let clip = clip.map_or(ScreenClip::unbound(), |(left, top, right, bottom)| ScreenClip {
            left: left * factor,
            right: right * factor,
            top: top * factor,
            bottom: bottom * factor,
        });
        self.draws.push(Draw::Sprite {
            texture,
            position: ScreenPosition { left: left * factor, top: top * factor },
            size: ScreenSize { width: width * factor, height: height * factor },
            clip,
            color,
        });
    }

    fn rect(&mut self, (left, top, right, bottom): (i32, i32, i32, i32), color: Color) {
        let factor = self.factor;
        self.draws.push(Draw::Rect {
            position: ScreenPosition { left: left as f32 * factor, top: top as f32 * factor },
            size: ScreenSize { width: (right - left) as f32 * factor, height: (bottom - top) as f32 * factor },
            color,
        });
    }

    fn image(&mut self, path: &str, (left, top, right, bottom): (i32, i32, i32, i32), color: Color) {
        if let Some(texture) = ui_texture(path) {
            let area = (left as f32, top as f32, (right - left) as f32, (bottom - top) as f32);
            self.sprite(texture, area, None, color);
        }
    }

    /// Type 1 (0x76D720): the triangle of radius `size + 1` in 0xAAFFFFFF, then radius `size` in the colour.
    fn triangle(&mut self, centre: (f32, f32), size: f32, color: Color) {
        for (radius, color) in [(size + 1.0, argb(0xAAFF_FFFF)), (size, color)] {
            for (row, first, last) in geometry::triangle_spans(geometry::triangle(centre.0, centre.1, radius)) {
                self.rect((first, row, last, row + 1), color);
            }
        }
    }
}

/// Draws the overlay collected by [`Client::minimap_frame`].
pub fn draw(renderer: &InterfaceRenderer, draws: &[Draw]) {
    for draw in draws {
        match draw {
            Draw::Sprite { texture, position, size, clip, color } => {
                renderer.render_sprite(texture.clone(), *position, *size, *clip, *color, false);
            }
            Draw::Rect { position, size, color } => fill(renderer, *position, *size, *color),
        }
    }
}

thread_local! {
    /// The UIBitmapButton tooltip of this frame: text and the button origin in interface units.
    static TOOLTIP: RefCell<Option<(String, f32, f32)>> = const { RefCell::new(None) };
}

/// UIBitmapButton hover 0x52FA40 (vtable 0xD1734C +0x64): a button with a tooltip string shows the tooltip window
/// 0x661830 at its origin + (0, -20) (0xA8FD30 maps the local point to the screen), not at the mouse.
pub fn show_tooltip(text: &str, left: f32, top: f32) {
    TOOLTIP.with(|tooltip| *tooltip.borrow_mut() = Some((text.to_owned(), left, top - 20.0)));
}

/// The tooltip window 0x661830 above everything: text wrapped at 35 bytes, w = widest + 12, h = 4 + 16 * lines, kept
/// within (-3 .. W - w + 3, -3 .. H - h + 3), drawn by the UITransBalloonText OnDraw 0x52E9F0 (class 0x522B40).
pub fn draw_tooltip(renderer: &GameInterfaceRenderer, screen: ScreenSize, factor: f32) {
    let Some((text, left, top)) = TOOLTIP.with(|tooltip| tooltip.borrow_mut().take()) else {
        return;
    };
    let (width, height) = crate::renderer::balloon_size(&text, 0);
    let left = left.min(screen.width / factor - width + 3.0).max(-3.0);
    let top = top.min(screen.height / factor - height + 3.0).max(-3.0);
    crate::renderer::balloon_rects(&text, 0, |x, y, w, h, color| {
        let position = ScreenPosition { left: (left + x) * factor, top: (top + y) * factor };
        renderer.render_rectangle(position, ScreenSize { width: w * factor, height: h * factor }, color);
    });
}

fn fill(renderer: &InterfaceRenderer, position: ScreenPosition, size: ScreenSize, color: Color) {
    renderer.render_rectangle(position, size, ScreenClip::unbound(), CornerDiameter::default(), color, Color::TRANSPARENT, ShadowPadding::default());
}

impl Client {
    /// The own cell and direction (entity 0).
    pub(crate) fn minimap_player(&self) -> Option<(TilePosition, u8, u32)> {
        let player = self.client_state.follow(client_state().entities()).first()?;
        Some((player.get_tile_position(), crate::facing::server_direction(player.get_common().rotation), player.get_entity_id().0))
    }

    /// CGameMode minimap draw 0x76D120 for this frame (gated by the zoom window 0xE). `screen` is in pixels, `factor`
    /// the interface scaling.
    pub(crate) fn minimap_frame(&self, screen: ScreenSize, factor: f32, mouse: ScreenPosition) -> Vec<Draw> {
        let mut list = List { factor, draws: Vec::new() };
        let Some((mut cell, mut direction, own_id)) = self.minimap_player() else {
            return list.draws;
        };
        if !self.interface.is_window_with_class_open(WindowClass::MinimapZoom) {
            return list.draws;
        }
        let now = bubble_now_ms();
        let mut map = self.client_state.follow(client_state().minimap().map()).clone();
        let draw_override = self.client_state.follow(client_state().minimap()).draw_override.clone();
        if let Some(over) = &draw_override {
            (map, cell, direction) = (over.map.clone(), TilePosition { x: over.x, y: over.y }, over.direction);
        }
        let boss_alarm = self
            .client_state
            .follow(client_state().status().entities())
            .get(&own_id)
            .is_some_and(|status| status.effects.iter().any(|effect| effect.index == BOSS_ALARM));

        let minimap = self.client_state.follow(client_state().minimap());
        let (width, height) = draw_override
            .as_ref()
            .map_or((minimap.width, minimap.height), |over| (over.width, over.height));
        let (width, height) = (f32::from(width), f32::from(height));
        if width == 0.0 || height == 0.0 {
            return list.draws;
        }
        let left = geometry::left(screen.width / factor);
        let uv = geometry::uv_window(f32::from(cell.x), f32::from(cell.y), width, height, minimap.zoom);
        let centre = |x: f32, y: f32| geometry::marker_centre(x, y, width, height, uv, left);
        let square = |x: f32, y: f32, size: f32, clamp: bool| geometry::marker_square(centre(x, y), size, left, clamp);

        // The bitmap in M_MINIMAPARGB: the UV window over the 128 square (map_square), drawn 1:1; no bitmap, no minimap.
        let Some(bitmap) = map_square(&map, uv) else {
            return list.draws;
        };
        list.sprite(bitmap, (left, TOP, SIZE, SIZE), None, argb(minimap.argb));

        // Own arrow 0x76D39B: size 5, type 4 (drawn outside too), shadow 0x77333333 at (l - 2, t - 2, r + 2, b + 4),
        // angle (int)(180 - roty) (0x76E7FD) with the world yaw of the own actor.
        let (x, y) = centre(f32::from(cell.x), f32::from(cell.y));
        let (l, t, r, b) = ((x - 5.0) as i32, (y - 5.0) as i32, (x + 5.0) as i32, (y + 5.0) as i32);
        if let Some(arrow) = ui_texture_rotated("map\\map_arrow.bmp", geometry::arrow_angle(geometry::roty(direction))) {
            let shadow = ((l - 2) as f32, (t - 2) as f32, (r - l + 4) as f32, (b - t + 6) as f32);
            list.sprite(arrow.clone(), shadow, None, argb(0x7733_3333));
            list.sprite(arrow, (l as f32, t as f32, (r - l) as f32, (b - t) as f32), None, Color::WHITE);
        }

        // 0x09C1 markers: type 2, size 2, 0xFFFF0000, no clamp.
        for marker in minimap.markers.values() {
            if let Some((rect, _)) = square(f32::from(marker.x), f32::from(marker.y), 2.0, false) {
                list.rect((rect.0 - 1, rect.1 - 1, rect.2 + 1, rect.3 + 1), argb(0x99FF_FFFF));
                list.rect(rect, argb(geometry::MARKER_COLOR));
            }
        }

        // Boss: bossmonster.bmp, size 6, type 5 (the image stays at the clamped edge).
        if boss_alarm && let Some((x, y)) = minimap.boss && let Some((rect, _)) = square(x as f32, y as f32, 6.0, true) {
            list.image("map\\bossmonster.bmp", rect, Color::WHITE);
        }

        // Towninfo buttons 0x76D4AF: size 6, type 6 (shown only while the square is inside); the loop breaks at the first
        // invalid, type 8 or type 9 entry.
        if minimap.show_info {
            let towns = super::data::town_info(&self.game_file_loader);
            let icons = &super::exe_table::table().town_icons;
            for entry in towns.get(&map.to_lowercase()).into_iter().flatten().take_while(|entry| entry.kind < 8) {
                let Some((rect, 0)) = square(entry.x as f32, entry.y as f32, 6.0, true) else { continue };
                let Some(icon) = icons.get(entry.kind as usize).and_then(|path| texture(path)) else { continue };
                let size = icon.get_size();
                let area = (rect.0 as f32, rect.1 as f32, size.width as f32, size.height as f32);
                list.sprite(icon, area, None, Color::WHITE);
                let (mx, my) = (mouse.left / factor, mouse.top / factor);
                if (area.0..area.0 + area.2).contains(&mx) && (area.1..area.1 + area.3).contains(&my) {
                    show_tooltip(&entry.name, area.0, area.1);
                }
            }
        }

        // 0x76C7A0: party dots (type 2, size 2, member colour), guild members not in the party (type 1), quest marks
        // (quest_<colour>.bmp, size 4, clamp 1), the store search mark.
        let party = self.client_state.follow(client_state().party().members());
        let same_map = |name: &str| name.is_empty() || name.trim_end_matches(".gat").eq_ignore_ascii_case(&map);
        for (index, member) in party.iter().enumerate() {
            if member.account_id == own_id || !member.online || !same_map(&member.map_name) {
                continue;
            }
            if let Some((x, y)) = member.position
                && let Some((rect, _)) = square(f32::from(x), f32::from(y), 2.0, false)
            {
                list.rect((rect.0 - 1, rect.1 - 1, rect.2 + 1, rect.3 + 1), argb(0x99FF_FFFF));
                list.rect(rect, argb(super::exe_table::table().party_color(index)));
            }
        }
        // 0x02DF battleground team positions (CGameMode SendMsg 0x3F, the party position path): a dot in the default member colour.
        for (account_id, mate) in self.client_state.follow(client_state().bg_instance_gm().team()) {
            if *account_id == own_id || party.iter().any(|other| other.account_id == *account_id) {
                continue;
            }
            if let Some((rect, _)) = square(f32::from(mate.x), f32::from(mate.y), 2.0, false) {
                list.rect((rect.0 - 1, rect.1 - 1, rect.2 + 1, rect.3 + 1), argb(0x99FF_FFFF));
                list.rect(rect, argb(super::exe_table::table().party_color(usize::MAX)));
            }
        }
        for member in self.client_state.follow(client_state().guild().members()) {
            if member.account_id == own_id || !member.online || party.iter().any(|other| other.account_id == member.account_id) {
                continue;
            }
            if let Some((x, y)) = member.map_position
                && square(f32::from(x), f32::from(y), 2.0, false).is_some()
            {
                list.triangle(centre(f32::from(x), f32::from(y)), 2.0, argb(geometry::GUILD_COLOR));
            }
        }
        let clamped = |list: &mut List, image: String, x: f32, y: f32| {
            if let Some((rect, edge)) = square(x, y, 4.0, true) {
                let image = match edge {
                    0 => image,
                    edge => format!("basic_interface\\quest_arrow{edge}.bmp"),
                };
                list.image(&image, rect, Color::WHITE);
            }
        };
        for mark in minimap.quest_marks.values().filter(|mark| mark.color != 0) {
            clamped(&mut list, format!("basic_interface\\quest_{}.bmp", mark.color), mark.x as f32, mark.y as f32);
        }
        // [0x1139464] / [0x1139468]: the 0x083D position of w3-r14-cart-vending's store search (wired at staging).
        let search_store = *self.client_state.follow(client_state().search_store().position());
        if let Some((x, y)) = search_store.filter(|(x, y)| *x > -1 && *y > -1) {
            clamped(&mut list, "basic_interface\\search_store.bmp".to_owned(), x as f32, y as f32);
        }

        // 0x0144 compass entries: blinking plus of size 1 (type 3), no clamp.
        for mark in minimap.compass.values() {
            if !geometry::compass_visible(now, mark.start_ms) {
                continue;
            }
            if square(mark.x as f32, mark.y as f32, 1.0, false).is_some() {
                let (x, y) = centre(mark.x as f32, mark.y as f32);
                let color = argb(mark.argb);
                list.rect(((x - 4.0) as i32, (y - 1.0) as i32, (x + 4.0) as i32, (y + 1.0) as i32), color);
                list.rect(((x - 1.0) as i32, (y - 4.0) as i32, (x + 1.0) as i32, (y + 4.0) as i32), color);
            }
        }

        list.draws
    }

    /// After the frame: the countdowns (0x09C1 entries lose one per minimap draw and go at 0, type 0 compass entries
    /// go after 15000 ms) and the re-path of 0x686180 when no ground arrow was in range.
    pub(crate) fn minimap_after_frame(&mut self) {
        let Some((cell, ..)) = self.minimap_player() else { return };
        let now = bubble_now_ms();
        let drawn = self.interface.is_window_with_class_open(WindowClass::MinimapZoom);
        let minimap = self.client_state.follow_mut(client_state().minimap());
        if drawn {
            minimap.markers.retain(|_, marker| {
                marker.countdown = marker.countdown.saturating_sub(1);
                marker.countdown > 0
            });
        }
        minimap
            .compass
            .retain(|_, mark| mark.kind != 0 || now.wrapping_sub(mark.start_ms) < geometry::COMPASS_LIFETIME_MS);
        let route = &minimap.route;
        let in_range = |&(x, y, _): &(u16, u16, u8)| x.abs_diff(cell.x) <= 10 && y.abs_diff(cell.y) <= 10;
        if route.arrows && route.nodes.len() >= 3 && !(1..route.nodes.len() - 1).step_by(2).any(|index| in_range(&route.nodes[index])) {
            self.navigation_repath(cell);
        }
    }

    /// The ground quads of the scene render 0x667EC0 (before the ground and the objects): the arrows 0x686180 (nodes 1,
    /// 3, 5 .. < n - 1 within 10 cells of the player, "navi_grid<k>_<dir>.tga" (k = the road icon set G1C4, 0x68B490) in 0xEEFFFFFF for the node of this 100 ms
    /// step (timeGetTime() % 1000 / 100 == i % 10), else 0x99FFFFFF; quad 0x658C20 = the node's gat cell with its
    /// corner heights, z bias -0.1000061) and the destination marker 0x686350 ("location<1..4>.tga", a 10 x 10 quad
    /// 0x658EB0 centred on the cell, white, no bias). With +0x117C and fewer than 3 nodes nothing is drawn.
    pub(crate) fn minimap_ground_quads(&self) -> Vec<GroundQuadInstruction> {
        self.minimap_ground_quad_list().into_iter().map(|(_, quad)| quad).collect()
    }

    /// [`Self::minimap_ground_quads`] with the art each quad draws ("navi_grid1_3.tga", "location2.tga").
    pub(crate) fn minimap_ground_quad_list(&self) -> Vec<(String, GroundQuadInstruction)> {
        let mut quads = Vec::new();
        let (Some(map), Some((cell, ..))) = (self.map.as_ref(), self.minimap_player()) else {
            return quads;
        };
        let minimap = self.client_state.follow(client_state().minimap());
        let route = &minimap.route;
        let count = route.nodes.len();
        if route.arrows && count < 3 {
            return quads;
        }
        let now = bubble_now_ms();
        // the corner heights h1..h4 (gat cell) at (x0, z0), (x1, z0), (x0, z1), (x1, z1)
        let heights = |x: u16, y: u16| {
            map.get_tile(TilePosition { x, y }).map(|tile| {
                [
                    tile.southwest_corner_height,
                    tile.southeast_corner_height,
                    tile.northwest_corner_height,
                    tile.northeast_corner_height,
                ]
            })
        };
        if route.arrows {
            for index in (1..count - 1).step_by(2) {
                let (x, y, direction) = route.nodes[index];
                if x.abs_diff(cell.x) > 10 || y.abs_diff(cell.y) > 10 {
                    continue;
                }
                let (Some(h), Some(texture)) = (heights(x, y), ui_texture(&format!("navigation_interface3\\navi_grid{}_{direction}.tga", minimap.navi.icon)))
                else {
                    continue;
                };
                let (x0, z0) = (f32::from(x) * GAT_TILE_SIZE, f32::from(y) * GAT_TILE_SIZE);
                let (x1, z1) = (x0 + GAT_TILE_SIZE, z0 + GAT_TILE_SIZE);
                let color = match (now % 1000) / 100 == (index % 10) as u32 {
                    true => argb(0xEEFF_FFFF),
                    false => argb(0x99FF_FFFF),
                };
                quads.push((format!("navi_grid{}_{direction}.tga", minimap.navi.icon), GroundQuadInstruction {
                    corners: [Point3::new(x0, h[0], z0), Point3::new(x1, h[1], z0), Point3::new(x0, h[2], z1), Point3::new(x1, h[3], z1)],
                    color,
                    texture,
                    depth_offset: f32::from_bits(0x3DCC_DCCD),
                }));
            }
        }
        #[cfg(feature = "mcp")]
        let probe = GROUND_PROBE.load(std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(feature = "mcp"))]
        let probe = 0;
        if route.marker && route.destination_map == minimap.map {
            let (x, y) = route.destination;
            let frame = if probe > 0 { 1 } else { location_frame(now) };
            if let (Some(h), Some(texture)) = (heights(x, y), ui_texture(&format!("navigation_interface3\\location{frame}.tga"))) {
                // X - 2.5 .. X + 7.5 around the cell's low corner X: the cell centre +- 5 (two gat cells)
                let (cx, cz) = (f32::from(x) * GAT_TILE_SIZE + 2.5, f32::from(y) * GAT_TILE_SIZE + 2.5);
                quads.push((format!("location{frame}.tga"), GroundQuadInstruction {
                    corners: [
                        Point3::new(cx - 5.0, h[0], cz - 5.0),
                        Point3::new(cx + 5.0, h[1], cz - 5.0),
                        Point3::new(cx - 5.0, h[2], cz + 5.0),
                        Point3::new(cx + 5.0, h[3], cz + 5.0),
                    ],
                    color: Color::WHITE,
                    texture,
                    depth_offset: if probe > 0 { 2.0 } else { 0.0 },
                }));
                // The probe: the marker's plane carried 20 units further south (toward the camera, so it sorts after the
                // marker), 1 unit under the lifted marker, green at alpha 0x80.
                if probe == 2
                    && let Some(white) = white_texture()
                {
                    quads.push(("probe".to_owned(), GroundQuadInstruction {
                        corners: [
                            Point3::new(cx - 5.0, h[0] - (h[2] - h[0]) * 2.0, cz - 25.0),
                            Point3::new(cx + 5.0, h[1] - (h[3] - h[1]) * 2.0, cz - 25.0),
                            Point3::new(cx - 5.0, h[2], cz + 5.0),
                            Point3::new(cx + 5.0, h[3], cz + 5.0),
                        ],
                        color: Color::rgba_u8(0, 255, 0, 0x80),
                        texture: white,
                        depth_offset: 1.0,
                    }));
                }
            }
        }
        quads
    }
}

/// MCP test hook of the marker depth write (0x4EA5CF): 1 pins the destination marker at frame 1 and lifts it 2 units
/// toward the camera; 2 also draws a probe quad under it that sorts after it (`kg_minimap ground_probe`).
#[cfg(feature = "mcp")]
pub static GROUND_PROBE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// 0x686350: the marker frame [0xE900DC] steps by one when 150 ms passed since the last step ([0x111F248]), 1 .. 4.
fn location_frame(now: u32) -> u32 {
    thread_local! {
        static FRAME: std::cell::Cell<(u32, u32)> = const { std::cell::Cell::new((1, 0)) };
    }
    FRAME.with(|state| {
        let (mut frame, last) = state.get();
        if now.wrapping_sub(last) >= 150 {
            frame = if frame >= 4 { 1 } else { frame + 1 };
            state.set((frame, now));
        }
        frame
    })
}

/// The map-name banner (0x929AB0): png "display_mapname\<bmp>.png" of height (int)(H * 0.2) centred at (int)(H * 0.12),
/// sub title height (int)(scale * 16) at y + (int)(scale * 72), main title height (int)(scale * 44) at
/// y + (int)(scale * 95), white; alpha 255 until 5000 ms, then 5255 - elapsed. Returns false once it is gone.
/// The titles are the GDI surface of [`banner_text::title_surface`] (SCDream6 bold of the client folder, 0x928700);
/// without that font file the interface font draws them.
pub fn draw_banner(renderer: &InterfaceRenderer, banner: &Banner, screen: ScreenSize) -> bool {
    let alpha = banner_alpha(bubble_now_ms().wrapping_sub(banner.start_ms) as i64);
    if alpha <= 0 {
        return false;
    }
    let Some(texture) = ui_texture(&format!("display_mapname\\{}.png", banner.background)) else {
        return false;
    };
    let size = texture.get_size();
    let banner_height = (screen.height * 0.2) as i32 as f32;
    let scale = banner_height / size.height as f32;
    let width = (banner_height / size.height as f32 * size.width as f32) as i32 as f32;
    let top = (screen.height * 0.12) as i32 as f32;
    let color = Color::rgba_u8(255, 255, 255, alpha as u8);
    renderer.render_sprite(
        texture,
        ScreenPosition { left: ((screen.width - width) * 0.5) as i32 as f32, top },
        ScreenSize { width, height: banner_height },
        ScreenClip::unbound(),
        color,
        true,
    );
    let titles = [(&banner.sub_title, 16.0, 72.0), (&banner.main_title, 44.0, 95.0)];
    if let Some(surface) = banner_surface(banner, screen.width as u32, banner_height as u32, scale) {
        let size = ScreenSize { width: screen.width as u32 as f32, height: banner_height };
        renderer.render_sprite(surface, ScreenPosition { left: 0.0, top }, size, ScreenClip::unbound(), color, false);
        return true;
    }
    for (text, font, offset) in titles {
        let font_size = FontSize((scale * font) as i32 as f32);
        if text.is_empty() || font_size.0 <= 0.0 {
            continue;
        }
        let (text_size, _) = renderer.get_text_dimensions(text, color, color, font_size, f32::MAX, OverflowBehavior::Shrink);
        let position = ScreenPosition {
            left: ((screen.width - text_size.width) * 0.5) as i32 as f32,
            top: top + (scale * offset) as i32 as f32,
        };
        renderer.render_text(text, position, f32::MAX, ScreenClip::unbound(), color, color, font_size);
    }
    true
}

/// 0x929AD3: alpha 255 while elapsed <= 5000 ms, then 5255 - elapsed (gone at <= 0).
pub fn banner_alpha(elapsed: i64) -> i64 {
    match elapsed {
        ..=5000 => 255,
        elapsed => 5255 - elapsed,
    }
}

/// The text surface W x Hs of the banner (built once per banner and screen size, main thread only).
fn banner_surface(banner: &Banner, width: u32, height: u32, scale: f32) -> Option<Arc<Texture>> {
    thread_local! {
        static SURFACE: RefCell<Option<((String, String, u32, u32), Option<Arc<Texture>>)>> = const { RefCell::new(None) };
    }
    let key =(banner.sub_title.clone(), banner.main_title.clone(), width, height);
    if let Some(texture) = SURFACE.with(|surface| surface.borrow().as_ref().filter(|(last, _)| *last == key).map(|(_, texture)| texture.clone())) {
        return texture;
    }
    let titles = [
        (banner.sub_title.as_str(), (scale * 16.0) as i32, (scale * 72.0) as i32),
        (banner.main_title.as_str(), (scale * 44.0) as i32, (scale * 95.0) as i32),
    ];
    let texture = super::banner_text::title_surface(width, height, &titles).and_then(|mut image| {
        // The interface blends premultiplied alpha; the surface is white with the text alpha (0x4D28D0).
        crate::loaders::color::premultiply_alpha(&mut image);
        LOADERS.with(|loaders| {
            let loaders = loaders.borrow();
            let (texture_loader, _) = loaders.as_ref()?;
            Some(texture_loader.create_color("map name banner", image, true))
        })
    });
    SURFACE.with(|surface| *surface.borrow_mut() = Some((key, texture.clone())));
    texture
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_turns_clockwise() {
        let mut image = RgbaImage::new(3, 3);
        image.put_pixel(1, 0, Rgba([255; 4]));
        let turned = rotate(&image, 90);
        assert_eq!(turned.get_pixel(2, 1).0, [255; 4]);
        assert_eq!(turned.get_pixel(1, 0).0, [0; 4]);
        assert_eq!(rotate(&image, 0), image);
        assert_eq!(argb(0x7733_3333), Color::rgba_u8(0x33, 0x33, 0x33, 0x77));
    }

    #[test]
    fn route_line_covers_the_quad_of_0x4d7e70() {
        // a 2 x 2 texture, red = 100 left / 200 right (u), green = 0 top / 100 bottom (v)
        let mut texture = RgbaImage::new(2, 2);
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            texture.put_pixel(x, y, Rgba([100 + 100 * x as u8, 100 * y as u8, 0, 255]));
        }
        // a line down the screen: p = (-dy, dx) / length = (-1, 0), so u = 0 is the right side (+x ... A - p w) and v grows downward
        let (image, left, top) = line_image(&texture, (20.0, 10.0), (20.0, 40.0), 5.0, 0x99).unwrap();
        assert_eq!((left, top, image.width(), image.height()), (15, 10, 10, 30));
        assert_eq!(image.get_pixel(0, 0)[3], 0x99);
        // v: 0 at the start, 1 at the end
        assert!(image.get_pixel(5, 1)[1] < image.get_pixel(5, 28)[1]);
        // u = 0 at A - p w = (25, y): the right edge has the left texel column
        assert!(image.get_pixel(9, 15)[0] < image.get_pixel(0, 15)[0]);
        // pixel (20, 25) samples the centre line (u 0.5, halfway between the texel columns); the pixel centre would give
        // u 0.45 (red 140)
        assert_eq!(image.get_pixel(5, 15)[0], 150);
        assert!(line_image(&texture, (3.0, 3.0), (3.0, 3.0), 5.0, 0x99).is_none());
    }

    #[test]
    fn banner_fades_after_five_seconds() {
        // 0x929AD3
        assert_eq!(banner_alpha(0), 255);
        assert_eq!(banner_alpha(5000), 255);
        assert_eq!(banner_alpha(5001), 254);
        assert_eq!(banner_alpha(5128), 127);
        assert_eq!(banner_alpha(5255), 0);
    }

    #[test]
    fn square_samples_bilinear_at_the_pixel_corner() {
        // a 256 wide ramp, red = x: pixel i of the full UV window samples halfway between texels 2i - 1 and 2i (the
        // left edge clamps); a pixel-centre sampler would give 2i + 0.5
        let ramp = RgbaImage::from_fn(256, 4, |x, _| Rgba([x as u8, 0, 0, 255]));
        let square = sample_square(&ramp, ((0.0, 1.0), (0.0, 1.0)));
        assert_eq!(square.dimensions(), (128, 128));
        assert_eq!(square.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(square.get_pixel(10, 64).0[0], 20); // 19.5
        assert_eq!(square.get_pixel(11, 64).0[0], 22); // 21.5
        // the right half at zoom 2: pixel i samples halfway between texels 127 + i and 128 + i
        let half = sample_square(&ramp, ((0.5, 1.0), (0.0, 1.0)));
        assert_eq!(half.get_pixel(0, 0).0[0], 128); // 127.5
        assert_eq!(half.get_pixel(127, 0).0[0], 255); // 254.5
    }
}
