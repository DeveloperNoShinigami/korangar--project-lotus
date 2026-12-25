use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use cgmath::{Point3, Vector3};
#[cfg(feature = "debug")]
use korangar_debug::logging::Colorize;
use korangar_interface::application::Clip;
use ragnarok_packets::{EntityId, QuestColor, QuestEffectPacket};
use rand_aes::tls::rand_f32;

use crate::graphics::{Color, ScreenClip, ScreenPosition, ScreenSize, Texture};
use crate::loaders::{FontSize, ImageType, Scaling, Sprite, SpriteLoader, TextureLoader};
use crate::renderer::{GameInterfaceRenderer, SpriteRenderer};
use crate::world::{Actions, Camera};
use crate::{Entity, Map};

pub trait Particle {
    fn update(&mut self, delta_time: f32) -> bool;

    fn render(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize);
}

fn random_velocity() -> f32 {
    rand_f32() * 40.0 - 20.0
}

/// Original damage bitmaps: `이팩트\숫자.spr` (frames 0-9 digits) and
/// `이팩트\msg.spr` (0 Miss, 1 Guard, 2 Critical, 3 critical burst, 4 bubble, 5 LUCKY!!).
static DAMAGE_SPRITES: OnceLock<(Arc<Sprite>, Arc<Sprite>)> = OnceLock::new();

const MSG_MISS: usize = 0;
const MSG_CRITICAL_BURST: usize = 3;
const MSG_LUCKY: usize = 5;

/// Loads the original digit/message sprites once; without them the particles
/// fall back to font text.
pub fn load_damage_sprites(sprite_loader: &SpriteLoader) {
    if let (Ok(numbers), Ok(messages)) = (
        sprite_loader.get_or_load("이팩트\\숫자.spr"),
        sprite_loader.get_or_load("이팩트\\msg.spr"),
    ) {
        let _ = DAMAGE_SPRITES.set((numbers, messages));
    }
}

fn project(position: Point3<f32>, camera: &dyn Camera, window_size: ScreenSize) -> ScreenPosition {
    let clip_space_position = camera.view_projection_matrix() * position.to_homogeneous();
    let screen_position = camera.clip_to_screen_space(clip_space_position);
    ScreenPosition {
        left: screen_position.x * window_size.width,
        top: screen_position.y * window_size.height,
    }
}

/// The last damage bitmaps drawn (`kg_combat.damage_bitmaps`, MCP only): sprite,
/// frame, screen rectangle, time. Lets the UI test assert digit advance and
/// which `msg.spr` frame a Miss / LUCKY / critical used.
#[cfg(feature = "mcp")]
pub static DRAWN_DAMAGE_BITMAPS: std::sync::Mutex<std::collections::VecDeque<serde_json::Value>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// Draws one sprite frame centred on `center`, scaled by `scale`.
fn draw_frame(renderer: &GameInterfaceRenderer, sprite: &Sprite, frame: usize, center: ScreenPosition, scale: f32, color: Color) {
    let Some(texture) = sprite.textures.get(frame) else {
        return;
    };
    let extent = texture.get_size();
    let size = ScreenSize {
        width: extent.width as f32 * scale,
        height: extent.height as f32 * scale,
    };
    let position = ScreenPosition {
        left: center.left - size.width / 2.0,
        top: center.top - size.height / 2.0,
    };
    #[cfg(feature = "mcp")]
    if let Ok(mut drawn) = DRAWN_DAMAGE_BITMAPS.lock() {
        let is_digits = DAMAGE_SPRITES.get().is_some_and(|(numbers, _)| std::ptr::eq(numbers.as_ref(), sprite));
        if drawn.len() >= 1024 {
            drawn.pop_front();
        }
        drawn.push_back(serde_json::json!({
            "sprite": if is_digits { "숫자.spr" } else { "msg.spr" },
            "frame": frame,
            "center_x": center.left,
            "center_y": center.top,
            "width": size.width,
            "height": size.height,
            "scale": scale,
            "color": [color.red, color.green, color.blue],
            "unix_ms": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        }));
    }
    renderer.render_sprite(texture.clone(), position, size, ScreenClip::unbound(), color, false);
}

/// Draws a number with the original digit bitmaps, centred. Returns false when
/// the sprites are missing.
fn draw_digits(renderer: &GameInterfaceRenderer, text: &str, center: ScreenPosition, scale: f32, color: Color) -> bool {
    let Some((numbers, _)) = DAMAGE_SPRITES.get() else {
        return false;
    };
    // Original 0x767010: every digit is its own 숫자.act object placed at a fixed
    // 8 px advance (offset 4n - 8i - 4 from the centre), not at the frame width.
    const DIGIT_ADVANCE: f32 = 8.0;
    let digits: Vec<usize> = text.chars().filter_map(|c| c.to_digit(10)).map(|d| d as usize).collect();
    let advance = DIGIT_ADVANCE * scale;
    let left = center.left - advance * digits.len() as f32 / 2.0;
    for (index, d) in digits.into_iter().enumerate() {
        let position = ScreenPosition {
            left: left + advance * (index as f32 + 0.5),
            top: center.top,
        };
        draw_frame(renderer, numbers, d, position, scale, color);
    }
    true
}

/// Draws a frame of `msg.spr`. Returns false when the sprites are missing.
fn draw_message(renderer: &GameInterfaceRenderer, frame: usize, center: ScreenPosition, scale: f32, color: Color) -> bool {
    let Some((_, messages)) = DAMAGE_SPRITES.get() else {
        return false;
    };
    draw_frame(renderer, messages, frame, center, scale, color);
    true
}

pub struct DamageNumber {
    position: Point3<f32>,
    damage_amount: String,
    velocity_y: f32,
    velocity_x: f32,
    velocity_z: f32,
    timer: f32,
    is_critical: bool,
    on_player: bool,
    combo: bool,
    /// A colour set by the caller (the actor message 0x58 of effect 0x0284 carries one); `None` keeps the damage colours.
    tint: Option<Color>,
    /// Digit scale; the combo total grows from 0.5 (exe 0x7672C0) to 3.0.
    scale: f32,
    /// 24 ms ticks of the combo growth already applied.
    combo_ticks: u32,
    elapsed: f32,
}

impl DamageNumber {
    pub fn new(position: Point3<f32>, damage_amount: String, is_critical: bool) -> Self {
        Self {
            position,
            damage_amount,
            velocity_y: 50.0,
            velocity_x: random_velocity(),
            velocity_z: random_velocity(),
            timer: 0.6,
            is_critical,
            on_player: false,
            combo: false,
            tint: None,
            scale: 2.0,
            combo_ticks: 0,
            elapsed: 0.0,
        }
    }

    /// Damage taken by the own character is drawn red like the original client.
    pub fn on_player(mut self, on_player: bool) -> Self {
        self.on_player = on_player;
        self
    }

    /// Draws the digits in `color` (the colour argument of actor message 0x58, exe 0x7F0210).
    pub fn tint(mut self, color: Color) -> Self {
        self.tint = Some(color);
        self
    }

    /// The multi-hit total of the original: larger yellow digits that rise
    /// straight up and stay longer (spawned after the per-hit numbers).
    pub fn combo(mut self, combo: bool) -> Self {
        if combo {
            self.velocity_x = 0.0;
            self.velocity_z = 0.0;
            self.velocity_y = 30.0;
            self.timer = 1.5;
            self.scale = 0.5;
        }
        self.combo = combo;
        self
    }
}

impl Particle for DamageNumber {
    fn update(&mut self, delta_time: f32) -> bool {
        if !self.combo {
            self.velocity_y -= 200.0 * delta_time;
        } else {
            // CMsgEffect type 0x16 update (exe 0x89CF46): t = elapsed ms / 24; each tick adds
            // t x 0.18 to the scale while it is below 3.0, then clamps it to 3.0.
            // ponytail: one update per 24 ms tick assumed (the original steps per game frame).
            self.elapsed += delta_time;
            let ticks = (self.elapsed * 1000.0 / 24.0) as u32;
            while self.combo_ticks < ticks {
                self.combo_ticks += 1;
                if self.scale < 3.0 {
                    self.scale += self.combo_ticks as f32 * 0.18;
                } else if self.scale > 3.0 {
                    self.scale = 3.0;
                }
            }
        }

        self.position.y += self.velocity_y * delta_time;
        self.position.x += self.velocity_x * delta_time;
        self.position.z += self.velocity_z * delta_time;

        self.timer -= delta_time;
        self.timer > 0.0
    }

    fn render(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize) {
        let clip_space_position = camera.view_projection_matrix() * self.position.to_homogeneous();
        let screen_position = camera.clip_to_screen_space(clip_space_position);
        let final_position = ScreenPosition {
            left: screen_position.x * window_size.width,
            top: screen_position.y * window_size.height,
        };

        let color = match (self.tint, self.on_player, self.is_critical || self.combo) {
            (Some(tint), ..) => tint,
            (None, true, _) => Color::rgb_u8(255, 40, 40),
            (None, false, true) => Color::rgb_u8(255, 230, 40),
            (None, false, false) => Color::WHITE,
        };
        let alpha = (self.timer * 4.0).min(1.0);
        let color = Color { alpha, ..color };
        let scale = self.scale;

        // Critical: the original red burst behind yellow digits.
        if self.is_critical {
            draw_message(renderer, MSG_CRITICAL_BURST, final_position, 1.0, Color { alpha, ..Color::WHITE });
        }
        if !draw_digits(renderer, &self.damage_amount, final_position, scale, color) {
            renderer.render_damage_text(&self.damage_amount, final_position, color, FontSize(16.0));
        }
    }
}

pub struct Miss {
    position: Point3<f32>,
    timer: f32,
}

impl Miss {
    pub fn new(position: Point3<f32>) -> Self {
        Self { position, timer: 0.6 }
    }
}

impl Particle for Miss {
    fn update(&mut self, delta_time: f32) -> bool {
        self.position.y += (self.timer - 0.1).max(0.0) * 70.0 * delta_time;

        self.timer -= delta_time;
        self.timer > 0.0
    }

    fn render(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize) {
        let clip_space_position = camera.view_projection_matrix() * self.position.to_homogeneous();
        let screen_position = camera.clip_to_screen_space(clip_space_position);
        let final_position = ScreenPosition {
            left: screen_position.x * window_size.width,
            top: screen_position.y * window_size.height,
        };
        let alpha = (self.timer * 10.0).min(1.0);

        // Original: the "Miss" bitmap of msg.spr (ss-31-c2).
        if draw_message(renderer, MSG_MISS, final_position, 1.0, Color::rgba(1.0, 1.0, 1.0, alpha)) {
            return;
        }
        renderer.render_damage_text("Miss", final_position, Color::rgba(0.86, 0.86, 0.86, alpha), FontSize(16.0));
    }
}

/// The original "LUCKY!!" label (msg.spr frame 5) for a lucky dodge.
pub struct LuckyDodge {
    position: Point3<f32>,
    timer: f32,
}

impl LuckyDodge {
    pub fn new(position: Point3<f32>) -> Self {
        Self { position, timer: 0.8 }
    }
}

impl Particle for LuckyDodge {
    fn update(&mut self, delta_time: f32) -> bool {
        self.position.y += (self.timer - 0.1).max(0.0) * 70.0 * delta_time;
        self.timer -= delta_time;
        self.timer > 0.0
    }

    fn render(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize) {
        let position = project(self.position, camera, window_size);
        let color = Color::rgba(1.0, 1.0, 1.0, (self.timer * 10.0).min(1.0));
        if !draw_message(renderer, MSG_LUCKY, position, 1.0, color) {
            renderer.render_damage_text("Lucky", position, color, FontSize(16.0));
        }
    }
}

pub struct HealNumber {
    position: Point3<f32>,
    heal_amount: String,
    velocity_y: f32,
    timer: f32,
}

impl HealNumber {
    pub fn new(position: Point3<f32>, heal_amount: String) -> Self {
        Self {
            position,
            heal_amount,
            velocity_y: 50.0,
            timer: 1.0,
        }
    }
}

impl Particle for HealNumber {
    fn update(&mut self, delta_time: f32) -> bool {
        self.velocity_y -= 50.0 * delta_time;

        self.position.y += self.velocity_y * delta_time;

        self.timer -= delta_time;
        self.timer > 0.0
    }

    fn render(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize) {
        let clip_space_position = camera.view_projection_matrix() * self.position.to_homogeneous();
        let screen_position = camera.clip_to_screen_space(clip_space_position);
        let final_position = ScreenPosition {
            left: screen_position.x * window_size.width,
            top: screen_position.y * window_size.height,
        };

        renderer.render_damage_text(&self.heal_amount, final_position, Color::rgb_u8(30, 255, 30), FontSize(16.0));
    }
}

/// An emotion played above an entity, rendered from the animation frames of
/// `emotion.act`. Despawns after playing through the animation once.
pub struct Emote {
    position: Point3<f32>,
    sprite: Arc<Sprite>,
    actions: Arc<Actions>,
    emotion_id: usize,
    timer: f32,
}

impl Emote {
    /// Offset above the entity position so the emote hovers over the head.
    const POSITION_OFFSET: Vector3<f32> = Vector3::new(0.0, 30.0, 0.0);

    pub fn new(entity_position: Point3<f32>, sprite: Arc<Sprite>, actions: Arc<Actions>, emotion_id: usize) -> Self {
        Self {
            position: entity_position + Self::POSITION_OFFSET,
            sprite,
            actions,
            emotion_id,
            timer: 0.0,
        }
    }

    /// Milliseconds each animation frame is displayed for, scaled by the
    /// per-action delay of the loaded actions.
    fn frame_time(&self) -> f32 {
        let delay = self.actions.delays[self.emotion_id % self.actions.delays.len()];
        delay * 50.0
    }

    fn frame_count(&self) -> usize {
        let action = &self.actions.actions[self.emotion_id % self.actions.actions.len()];
        action.motions.len()
    }
}

impl Particle for Emote {
    fn update(&mut self, delta_time: f32) -> bool {
        self.timer += delta_time * 1000.0;
        self.timer < self.frame_count() as f32 * self.frame_time()
    }

    fn render(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize) {
        let clip_space_position = camera.view_projection_matrix() * self.position.to_homogeneous();
        let screen_position = camera.clip_to_screen_space(clip_space_position);
        let final_position = ScreenPosition {
            left: screen_position.x * window_size.width,
            top: screen_position.y * window_size.height,
        };

        let frame = (self.timer / self.frame_time()) as usize;

        self.actions.render_sprite_frame(
            renderer,
            &self.sprite,
            self.emotion_id,
            frame,
            final_position,
            ScreenClip::unbound(),
            Color::WHITE,
            1.0,
        );
    }
}

pub struct QuestIcon {
    position: Point3<f32>,
    texture: Arc<Texture>,
    color: Color,
}

impl QuestIcon {
    pub fn new(texture_loader: &TextureLoader, map: &Map, quest_effect: QuestEffectPacket) -> Option<Self> {
        // TODO: Use the height of the entity as offset.
        let icon_offset = Vector3::new(0.0, 25.0, 0.0);
        let Some(entity_position) = map.get_world_position(quest_effect.position) else {
            #[cfg(feature = "debug")]
            korangar_debug::logging::print_debug!("[{}] quest icon is out of map bounds", "error".red());
            return None;
        };

        let position = entity_position + icon_offset;
        let effect_id = quest_effect.effect as usize;
        let texture = texture_loader
            .get_or_load(
                &format!("유저인터페이스\\minimap\\quest_{}_{}.bmp", effect_id, 1), /* 1 - 3 */
                ImageType::Color,
            )
            // A missing icon has no placeholder (it is reported by the texture loader): no quest mark.
            .ok()?;
        let color = match quest_effect.color {
            QuestColor::Yellow => Color::rgb_u8(200, 200, 30),
            QuestColor::Orange => Color::rgb_u8(200, 100, 30),
            QuestColor::Green => Color::rgb_u8(30, 200, 30),
            QuestColor::Purple => Color::rgb_u8(200, 30, 200),
        };

        Some(Self { position, texture, color })
    }

    fn render(&self, renderer: &GameInterfaceRenderer, camera: &dyn Camera, window_size: ScreenSize, scaling_factor: f32) {
        let clip_space_position = camera.view_projection_matrix() * self.position.to_homogeneous();
        let screen_position = camera.clip_to_screen_space(clip_space_position);
        let final_position = ScreenPosition {
            left: screen_position.x * window_size.width,
            top: screen_position.y * window_size.height,
        };

        renderer.render_sprite(
            self.texture.clone(),
            final_position - ScreenSize::uniform(15.0 * scaling_factor),
            ScreenSize::uniform(30.0 * scaling_factor),
            ScreenClip::unbound(),
            self.color,
            true,
        );
    }
}

#[derive(Default)]
pub struct ParticleHolder {
    particles: Vec<Box<dyn Particle + Send + Sync>>,
    quest_icons: HashMap<EntityId, QuestIcon>,
}

impl ParticleHolder {
    pub fn spawn_particle(&mut self, particle: Box<dyn Particle + Send + Sync>) {
        self.particles.push(particle);
    }

    pub fn add_quest_icon(&mut self, texture_loader: &TextureLoader, map: &Map, quest_effect: QuestEffectPacket) {
        let entity_id = quest_effect.entity_id;

        if let Some(quest_icon) = QuestIcon::new(texture_loader, map, quest_effect) {
            self.quest_icons.insert(entity_id, quest_icon);
        }
    }

    pub fn remove_quest_icon(&mut self, entity_id: EntityId) {
        self.quest_icons.remove(&entity_id);
    }

    pub fn clear(&mut self) {
        self.particles.clear();
        self.quest_icons.clear();
    }

    #[cfg_attr(feature = "debug", korangar_debug::profile("update particles"))]
    pub fn update(&mut self, delta_time: f32) {
        self.particles.retain_mut(|particle| particle.update(delta_time));
    }

    #[cfg_attr(feature = "debug", korangar_debug::profile("render particles"))]
    pub fn render(
        &self,
        renderer: &GameInterfaceRenderer,
        camera: &dyn Camera,
        window_size: ScreenSize,
        scaling: Scaling,
        entities: &[Entity],
    ) {
        self.particles
            .iter()
            .for_each(|particle| particle.render(renderer, camera, window_size));

        entities
            .iter()
            .filter_map(|entity| self.quest_icons.get(&entity.get_entity_id()))
            .for_each(|quest_icon| quest_icon.render(renderer, camera, window_size, scaling.get_factor()));
    }
}

#[cfg(test)]
mod tests {
    use cgmath::Point3;

    use super::{DamageNumber, Particle};

    /// The combo total starts at scale 0.5 (exe 0x7672C0) and grows by t x 0.18 per 24 ms tick until 3.0 (0x89CF46).
    #[test]
    fn combo_total_grows_from_half_scale_to_three() {
        let mut number = DamageNumber::new(Point3::new(0.0, 0.0, 0.0), "123".to_owned(), false).combo(true);
        assert_eq!(number.scale, 0.5);
        let mut seen = vec![number.scale];
        for _ in 0..10 {
            number.update(0.025); // one 24 ms tick each
            seen.push(number.scale);
        }
        let expected = [0.5, 0.68, 1.04, 1.58, 2.3, 3.2, 3.0, 3.0, 3.0, 3.0, 3.0];
        for (got, want) in seen.iter().zip(expected) {
            assert!((got - want).abs() < 1e-4, "{seen:?}");
        }
        assert_eq!(DamageNumber::new(Point3::new(0.0, 0.0, 0.0), "1".to_owned(), false).scale, 2.0);
    }
}