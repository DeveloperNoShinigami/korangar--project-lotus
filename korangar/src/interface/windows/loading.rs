use std::time::{Instant, SystemTime, UNIX_EPOCH};

use korangar_components::{skin_gauge, skin_image, skin_text};
use korangar_interface::window::{CustomWindow, Window};

use crate::graphics::Color;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, strings};
use crate::interface::windows::WindowClass;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

/// The loading screen covers the whole screen: the layout is designed at 1280x720 and scaled to cover (the
/// `loadingNN.jpg` picture is stretched over it, as the original client does).
const DESIGN: Design = (1280.0, 720.0);
/// Number of `loadingNN.jpg` pictures.
const PICTURES: usize = 7;

/// The loading screen shown while a map loads: one of the original loading pictures, the tip of the day and a
/// moving bar.
pub struct LoadingWindow {
    seed: usize,
}

impl LoadingWindow {
    pub fn new() -> Self {
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.subsec_nanos() as usize);
        Self { seed }
    }
}

impl Default for LoadingWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl CustomWindow<ClientState> for LoadingWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Loading)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let started = Instant::now();
        let picture = format!("loading_{}", (self.seed / 7) % PICTURES);

        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1,
            scale: selectors::cover_scale(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1, skin_image! { texture: picture, stretch: true }),
                at(540.0, 480.0, 200.0, 14.0, skin_text! {
                    text: strings::text("loading.text"),
                    color: Color::rgb_u8(60, 50, 80),
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    font_size: 11.0,
                }),
                at(540.0, 498.0, 200.0, 9.0, skin_gauge! {
                    value: ComputedSelector::new_default(move |_: &ClientState| (started.elapsed().as_secs_f32() * 0.4) % 1.0),
                    recipe: "loading",
                }),
                at(340.0, 640.0, 600.0, 16.0, skin_text! {
                    text: strings::tip(self.seed),
                    color: Color::rgb_u8(60, 50, 80),
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    font_size: 11.0,
                }),
            ),
        };

        window! {
            title: strings::text("loading.text"),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            closable: false,
            frame: selectors::frame(recipe::LOADING),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::screen_width(theme().window().minimum_width()),
            maximum_width: selectors::screen_width(theme().window().maximum_width()),
            minimum_height: selectors::screen_height(theme().window().minimum_height()),
            maximum_height: selectors::screen_height(theme().window().maximum_height()),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    text! { text: strings::text("loading.text") },
                ),
            },
        }
    }
}
