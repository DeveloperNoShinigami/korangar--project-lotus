//! Selectors that switch windows between the original skin and the flat look, and apply the skin scale.
//!
//! A window written for both looks uses these in its `window!` parameters and in `either!` elements, so toggling
//! `interface_settings.skin` (or the scale) takes effect on the next frame without reopening anything.
//!
//! The scale of a window is `fit(design size)`: the requested integer scale, clamped to the largest scale at which the
//! window still fits the screen. The `fixed_layout!` of the window gets the same value, and the components inside read
//! it back through `current_fixed_scale()`.

use std::cell::UnsafeCell;

use korangar_interface::prelude::{ComputedSelector, current_fixed_scale};
use korangar_interface::window::WindowFrame;
use rust_state::{PathExt, Selector, State};

use crate::loaders::FontSize;
use crate::interface::skin::FrontEndState;
use crate::settings::{InterfaceSettingsPathExt, SkinMode};
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// A window design size in design pixels (width, height).
pub type Design = (f32, f32);

/// Settings windows in the original skin: 280 wide (the title strip art), the height follows the controls.
pub const SETTINGS_DESIGN: Design = (280.0, 200.0);

/// `true` when menus are drawn with the original art (and the skin assets loaded).
pub fn original(state: &ClientState) -> bool {
    *client_state().interface_settings().skin().follow_safe(state) == SkinMode::Original && super::assets().is_some()
}

/// [`original`] for code that holds the `State` wrapper.
pub fn original_in(state: &State<ClientState>) -> bool {
    *state.get(&client_state().interface_settings().skin()) == SkinMode::Original && super::assets().is_some()
}

/// Largest integer scale not above the requested one (1.0, 2.0 or 3.0) at which a window of `design` pixels fits
/// the screen; never below 1.
pub fn fit(state: &ClientState, design: Design) -> f32 {
    let requested = client_state().interface_settings().skin_scale().follow_safe(state).factor();
    let screen = client_state().window_size().follow_safe(state);
    let scaling = client_state().interface_settings().scaling().follow_safe(state).get_factor();
    let fraction = ((screen.width / scaling) / design.0).min((screen.height / scaling) / design.1);
    // ponytail: at an interface scaling other than 1 a design larger than the screen (a 997 x 626 window at 200 % on 720p)
    // shrinks to fit so that all of it can be reached; at 1 it keeps its size (and is cut on a small screen) like before.
    if scaling != 1.0 && fraction < 1.0 {
        return fraction;
    }
    requested.min(fraction.floor()).max(1.0)
}

/// The size of the screen in interface pixels.
fn screen(state: &ClientState) -> (f32, f32) {
    let size = client_state().window_size().follow_safe(state);
    let scaling = client_state().interface_settings().scaling().follow_safe(state).get_factor();
    (size.width / scaling, size.height / scaling)
}

/// The width of the screen in the original skin, `flat` otherwise (a full-screen window).
pub fn screen_width<S>(flat: S) -> impl Selector<ClientState, f32>
where
    S: Selector<ClientState, f32> + 'static,
{
    ComputedSelector::new_default(move |state: &ClientState| match original(state) {
        true => screen(state).0,
        false => flat.select(state).copied().unwrap_or(0.0),
    })
}

/// The height of the screen in the original skin, `flat` otherwise (a full-screen window).
pub fn screen_height<S>(flat: S) -> impl Selector<ClientState, f32>
where
    S: Selector<ClientState, f32> + 'static,
{
    ComputedSelector::new_default(move |state: &ClientState| match original(state) {
        true => screen(state).1,
        false => flat.select(state).copied().unwrap_or(0.0),
    })
}

/// The scale at which a `design` sized layout covers the whole screen (not an integer: backdrops are stretched).
pub fn cover_scale(design: Design) -> impl Selector<ClientState, f32> {
    ComputedSelector::new_default(move |state: &ClientState| {
        let (width, height) = screen(state);
        (width / design.0).max(height / design.1)
    })
}

/// `true` while the original skin is active, for `either!`.
pub fn is_original() -> impl Selector<ClientState, bool> {
    ComputedSelector::new_default(original)
}

/// The window frame: the custom recipe in the original skin, the flat frame otherwise.
pub fn frame(recipe: u32) -> impl Selector<ClientState, WindowFrame> {
    ComputedSelector::new_default(move |state: &ClientState| match original(state) {
        true => WindowFrame::Custom(recipe),
        false => WindowFrame::Flat,
    })
}

/// Like [`frame`], but the frameless recipe (nothing is drawn; the caller also skips the elements) while `hidden` is true: the
/// original hides the login window behind message boxes and the select window behind the creation window.
pub fn frame_unless(recipe: u32, hidden: fn(&FrontEndState) -> bool) -> impl Selector<ClientState, WindowFrame> {
    ComputedSelector::new_default(move |state: &ClientState| match original(state) {
        true if hidden(client_state().front_end().follow_safe(state)) => WindowFrame::Custom(super::recipe::LOADING),
        true => WindowFrame::Custom(recipe),
        false => WindowFrame::Flat,
    })
}

/// `true` while the window drawn with [`frame_unless`] is hidden (for the `either!` of its elements).
pub fn hidden(hidden: fn(&FrontEndState) -> bool) -> impl Selector<ClientState, bool> {
    ComputedSelector::new_default(move |state: &ClientState| original(state) && hidden(client_state().front_end().follow_safe(state)))
}

/// `design_pixels` times the scale of a window of `window` design size in the original skin, the `flat` value
/// otherwise.
pub fn sized<S>(flat: S, design_pixels: f32, window: Design) -> impl Selector<ClientState, f32>
where
    S: Selector<ClientState, f32> + 'static,
{
    ComputedSelector::new_default(move |state: &ClientState| match original(state) {
        true => design_pixels * fit(state, window),
        false => flat.select(state).copied().unwrap_or(0.0),
    })
}

/// The scale of a window of `window` design size (for `fixed_layout!`).
pub fn scale_selector(window: Design) -> impl Selector<ClientState, f32> {
    ComputedSelector::new_default(move |state: &ClientState| fit(state, window))
}

/// `design` pixels times the scale of the `fixed_layout!` the element is in.
pub fn scaled(design: f32) -> impl Selector<ClientState, f32> {
    ComputedSelector::new_default(move |_: &ClientState| design * current_fixed_scale())
}

/// A font size of `design` pixels times the scale of the `fixed_layout!` the element is in.
pub struct ScaledFontSize {
    design: f32,
    latest: UnsafeCell<FontSize>,
}

pub fn scaled_font(design: f32) -> ScaledFontSize {
    ScaledFontSize {
        design,
        latest: UnsafeCell::new(FontSize(design)),
    }
}

impl Selector<ClientState, FontSize> for ScaledFontSize {
    fn select<'a>(&'a self, _: &'a ClientState) -> Option<&'a FontSize> {
        // Same pattern as `ComputedSelector`: the value is recomputed on every read.
        unsafe {
            *self.latest.get() = FontSize(self.design * current_fixed_scale());
            Some(&*self.latest.get())
        }
    }
}
