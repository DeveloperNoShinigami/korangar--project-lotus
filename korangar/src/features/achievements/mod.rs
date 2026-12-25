//! Achievements, titles and rankings (w4-r24-achievements): UIAchievementWnd 0x10E (kro_c1.exe MakeWindow 0x63AB2D,
//! ctor 0xA25560, 750 x 468), the player-info achievement store (0x1133C50, 0x873B00), the title name card line and the
//! ranking chat output (0x908A40). Packets in `ragnarok-packets/src/feature_packets/achievements.rs` and `lib.rs`
//! (0x0A23, 0x0A24), MCP tools `kg_achievements`, `kg_title`, `kg_ranking`. Exe facts: `work\phase2\exe-facts\achievements.md`.

pub mod data;
mod input;
mod network;
pub mod state;
pub mod windows;

#[allow(unused_imports)]
pub use self::input::AchievementsInput;
#[allow(unused_imports)]
pub use self::state::{AchievementsState, AchievementsStatePathExt};
use crate::features::chat::bubble_now_ms;
use korangar_interface::application::Clip;
use crate::graphics::{Color, ScreenClip, ScreenPosition, ScreenSize};
use crate::loaders::{FontSize, OverflowBehavior};
use crate::renderer::InterfaceRenderer;

thread_local! {
    static CARD: std::cell::RefCell<Option<(String, u32)>> = const { std::cell::RefCell::new(None) };
}

/// The name card drew this title line (called from the draw site; read back by the MCP test).
pub fn card_drawn(title: &str) {
    CARD.with(|card| *card.borrow_mut() = Some((title.to_owned(), bubble_now_ms())));
}

/// The title line the name card drew in the last second.
#[cfg(feature = "mcp")]
pub fn card_title() -> Option<String> {
    CARD.with(|card| card.borrow().clone()).filter(|(_, at)| bubble_now_ms().wrapping_sub(*at) < 1000).map(|(text, _)| text)
}

/// 0x7F56F0: how long the completion notice stays (ponytail: the exe's notice timer is not read, 5 s like the map banner).
const NOTICE_MS: u32 = 5000;

/// The completion notice (msg 2681): the notice object [+0x614] is full screen wide and 50 high, moved to (0, 50), text size 20,
/// colour 0xFFFFFF; drawn centred in it. Gone after [`NOTICE_MS`].
pub fn draw_notice(renderer: &InterfaceRenderer, state: &mut AchievementsState, screen: ScreenSize, scale: f32) {
    let Some((text, start)) = state.notice.clone() else { return };
    if bubble_now_ms().wrapping_sub(start) > NOTICE_MS {
        state.notice = None;
        return;
    }
    let size = FontSize(20.0 * scale);
    let (text_size, _) = renderer.get_text_dimensions(&text, Color::WHITE, Color::WHITE, size, f32::MAX, OverflowBehavior::Shrink);
    let position = ScreenPosition {
        left: ((screen.width - text_size.width) * 0.5).trunc(),
        top: 50.0 * scale,
    };
    renderer.render_text(&text, position, f32::MAX, ScreenClip::unbound(), Color::WHITE, Color::WHITE, size);
}