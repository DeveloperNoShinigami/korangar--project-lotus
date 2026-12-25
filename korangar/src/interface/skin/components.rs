//! Skin components: elements drawn from the original UI textures.
//!
//! They are meant to be placed with `at(x, y, width, height, element)` inside a `fixed_layout!` (design pixels, the
//! skin scale is applied by the layout), but each one simply fills the area it is given. The macros are in
//! `korangar/components` (`skin_button!`, `skin_image!`, `skin_text!`, `skin_gauge!`, `skin_tabs!`, `skin_scroll!`,
//! `skin_checkbox!`, `skin_slot_grid!`, `skin_item_slot!`).

use std::cell::{Cell, UnsafeCell};
use std::sync::Arc;

use korangar_interface::MouseMode;
use korangar_interface::application::Position;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, DropHandler, Event, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::layout::{MouseButton, Resolver, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, VerticalAlignment, current_fixed_scale};
use korangar_networking::{InventoryItem, InventoryItemDetails};
use rust_state::{Path, Selector, State};

use crate::graphics::{Color, CornerDiameter, ShadowPadding, Texture};
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::ItemSource;
use crate::loaders::{FontSize, OverflowBehavior};
use crate::renderer::{LayoutExt, TextureRegion};
use crate::state::ClientState;
use crate::world::ResourceMetadata;

pub(crate) const ORIGIN: TextureRegion = TextureRegion::Pixels {
    source_x: 0.0,
    source_y: 0.0,
};

/// Original-client UI bitmaps are integer-pixel blits. Fractional default window positions must not filter them.
pub(super) fn pixel_area(area: Area) -> Area {
    Area {
        left: area.left.round(),
        top: area.top.round(),
        width: area.width.round(),
        height: area.height.round(),
    }
}

/// Draws a texture loaded from a game file (not a skin entry) in `area` at the scale of the enclosing `fixed_layout!`.
pub(crate) fn draw_loaded<'a>(layout: &mut WindowLayout<'a, ClientState>, texture: &Arc<Texture>, area: Area) {
    layout.add_texture_region(pixel_area(area), texture.clone(), Color::WHITE, ORIGIN, current_fixed_scale());
}

/// The whole area the layout gives the component.
pub(crate) fn whole_area(resolver: &mut Resolver<'_, ClientState>) -> Area {
    let available = resolver.push_available_area();
    resolver.with_height(available.height.unwrap_or(0.0))
}

/// Draws the skin texture `name` (nothing for an unknown name) at the scale of the enclosing `fixed_layout!`.
pub(crate) fn draw<'a>(layout: &mut WindowLayout<'a, ClientState>, name: &str, mut area: Area, region: TextureRegion) {
    if let Some(assets) = super::assets() {
        let Some(texture) = assets.texture(name) else { return };
        if assets.descriptor.textures.get(name).is_some_and(|path| path.starts_with("make_character_ver2\\")) {
            area.left += current_fixed_scale();
            area.top += current_fixed_scale();
        }
        layout.add_texture_region(
            pixel_area(area),
            texture.texture.clone(),
            Color::WHITE,
            region,
            current_fixed_scale(),
        );
    }
}

/// The original vertical `UIScrollBar` (vtable 0xD18854, OnDraw 0x55C080, thumb length 0x550950), 13 px wide and
/// `height` high, `bar(y, height)` giving the area at `y` of the bar: scroll0up at y 1, scroll0mid every 13 px from 13
/// and once more at height - 26, scroll0down at height - 14, and a thumb of (height - 26) * visible / total px (at
/// least 8) at 13 + position * (height - 26 - length) / (total - visible) from scroll0bar_up, scroll0bar_mid every
/// 4 px and scroll0bar_down. Nothing is drawn when every row is visible (range 0).
pub(crate) fn scroll_bar<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    bar: impl Fn(f32, f32) -> Area,
    height: f32,
    total: usize,
    visible: usize,
    position: usize,
) {
    let range = total.saturating_sub(visible);
    if range == 0 {
        return;
    }
    let track = height - 26.0;
    draw(layout, "scroll0_up", bar(1.0, 13.0), ORIGIN);
    let tiles = ((height - 13.0 - 14.0) / 13.0).ceil().max(0.0) as usize;
    for index in 0..tiles {
        draw(layout, "scroll0_mid", bar(13.0 + 13.0 * index as f32, 13.0), ORIGIN);
    }
    draw(layout, "scroll0_mid", bar(height - 26.0, 13.0), ORIGIN);
    draw(layout, "scroll0_down", bar(height - 14.0, 13.0), ORIGIN);
    let length = thumb_length(track, total, visible);
    let top = thumb_top(track, total, visible, position);
    draw(layout, "scroll0_bar_up", bar(top, 4.0), ORIGIN);
    let mut y = top + 4.0;
    while y < top + length - 4.0 {
        draw(layout, "scroll0_bar_mid", bar(y, 4.0), ORIGIN);
        y += 4.0;
    }
    draw(layout, "scroll0_bar_down", bar(top + length - 4.0, 4.0), ORIGIN);
}

/// UIScrollBar 0x550950: the thumb length on a `track` px track (the bar less its two 13 px arrows) for `visible` of
/// `total` rows, at least 8.
pub(crate) fn thumb_length(track: f32, total: usize, visible: usize) -> f32 {
    ((track as usize * visible / total.max(1)) as f32).max(8.0)
}

/// The thumb's y in the bar: 13 + position * (track - length) / range (0 without a range).
pub(crate) fn thumb_top(track: f32, total: usize, visible: usize, position: usize) -> f32 {
    let range = total.saturating_sub(visible);
    match range {
        0 => 13.0,
        _ => 13.0 + (position.min(range) * (track - thumb_length(track, total, visible)).max(0.0) as usize / range) as f32,
    }
}

/// UIScrollBar mouse move 0x55FAB0 with the thumb held `moved` px from where it was pressed: the row change
/// moved * (range + 1) / travel, truncated like idiv; the travel 0x5507D0 is the track less the thumb. None without a
/// range or travel.
pub(crate) fn thumb_target(moved: i32, track: f32, total: usize, visible: usize) -> Option<isize> {
    let range = total.saturating_sub(visible) as i32;
    let travel = (track - thumb_length(track, total, visible)) as i32;
    (range != 0 && travel != 0).then(|| (moved * (range + 1) / travel) as isize)
}

/// A white box with the sysboxs corners (UIMenuWnd OnDraw 0x592470, UIComboBox 0x5580B0): the surface cleared and
/// filled white (colorchip (6, 6) / (2, 2), 0xA8D880 / 0xA8DE00), then the four 7 x 7 corners (0xA8DC00). The corners'
/// 0xFF00FF pixels show the world (social-57: the menu's top right (w - 2, 0), (w - 1, 0), (w - 1, 1)), so the white
/// leaves the corner squares to the bitmaps. `height` >= 14.
pub(crate) fn white_box<'a>(layout: &mut WindowLayout<'a, ClientState>, at: impl Fn(f32, f32, f32, f32) -> Area, (width, height): (f32, f32)) {
    let fill = |layout: &mut WindowLayout<'a, ClientState>, area: Area| {
        layout.add_rectangle(area, CornerDiameter::uniform(0.0), Color::WHITE, Color::TRANSPARENT, ShadowPadding::default());
    };
    fill(layout, at(7.0, 0.0, width - 14.0, height));
    fill(layout, at(0.0, 7.0, 7.0, height - 14.0));
    fill(layout, at(width - 7.0, 7.0, 7.0, height - 14.0));
    draw(layout, "sysboxs_lu", at(0.0, 0.0, 7.0, 7.0), ORIGIN);
    draw(layout, "sysboxs_ld", at(0.0, height - 7.0, 7.0, 7.0), ORIGIN);
    draw(layout, "sysboxs_ru", at(width - 7.0, 0.0, 7.0, 7.0), ORIGIN);
    draw(layout, "sysboxs_rd", at(width - 7.0, height - 7.0, 7.0, 7.0), ORIGIN);
}

/// UIComboBox OnDraw 0x5580B0 (the list of window 0x1A), `width` x `height` with `at(x, y, w, h)` from its top left:
/// cleared and filled white (colorchip (6, 6) / (2, 2)), the sysboxs corners, `height / 16` of `rows` from `first`
/// with the highlighted one ([+0x94]) in colorchip (6, 2) at (3, 16 i + 1), (w - 6) x 14 and the text black at
/// (3, 16 i + 2) (0xA95920), then with a scroll range a 16 px strip over the right edge in colorchip (2, 2) like the
/// body (0x558311; white in this skin), after the corners. The
/// caller draws the scroll bar (13 px at w - 13) over it. The one copy for every such list (chat window, chat room).
pub(crate) fn combo_rows<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    at: impl Fn(f32, f32, f32, f32) -> Area,
    (width, height): (f32, f32),
    rows: &[String],
    first: usize,
    highlighted: impl Fn(usize) -> bool,
    font: u8,
) {
    let fill = |layout: &mut WindowLayout<'a, ClientState>, area: Area, color: Color| {
        layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
    };
    white_box(layout, &at, (width, height));
    let visible = (height / 16.0) as usize;
    for (index, row) in rows.iter().enumerate().skip(first).take(visible) {
        let y = 16.0 * (index - first) as f32;
        if highlighted(index) {
            fill(layout, at(3.0, y + 1.0, width - 6.0, 14.0), Color::rgb_u8(112, 159, 237));
        }
        let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
        layout.add_bitmap_text(at(3.0, y + 2.0, width - 6.0, 12.0), row, Color::BLACK, left, font, false, current_fixed_scale());
    }
    if rows.len() > visible {
        fill(layout, at(width - 16.0, 0.0, 16.0, height), Color::WHITE);
    }
}

/// The original radio button (class 0x522400, vtable 0xD17B10, OnDraw 0x52DDD0 at +0x44): radiobtn_on / radiobtn_off
/// (12x12) at `button` and the black label in bitmap font `font` at `label` (0xA95920); a left click in `click` runs
/// `handler`. The one copy for every window (party setup, chat room).
pub(crate) fn radio<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    (click, button, label): (Area, Area, Area),
    checked: bool,
    text: &str,
    font: u8,
    handler: &'a dyn ClickHandler<ClientState>,
) {
    if click.check().run(layout) {
        layout.register_click_handler(MouseButton::Left, handler);
    }
    draw(layout, if checked { "radiobtn_on" } else { "radiobtn_off" }, button, ORIGIN);
    layout.add_bitmap_text(
        label,
        text,
        Color::BLACK,
        HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
        font,
        false,
        current_fixed_scale(),
    );
}

/// Size in design pixels of a skin texture.
fn size_of(name: &str) -> (f32, f32) {
    super::assets()
        .and_then(|assets| assets.texture(name))
        .map_or((0.0, 0.0), |texture| (texture.width, texture.height))
}

/// Defines `create_layout_info` for components that fill their whole area.
macro_rules! whole_area_layout {
    () => {
        type LayoutInfo = BaseLayoutInfo;

        fn create_layout_info(
            &mut self,
            _: &State<ClientState>,
            _: ElementStoreMut,
            resolvers: &mut dyn Resolvers<ClientState>,
        ) -> Self::LayoutInfo {
            with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
                area: whole_area(resolver),
            })
        }
    };
}

// ---------------------------------------------------------------------------------------------------------------
// skin_image

/// A texture drawn 1:1 (times the scale of the layout) from its top left pixel. An unknown name draws nothing.
pub struct SkinImage<A> {
    texture: A,
    /// Stretch the texture over the whole area (backdrops) instead of drawing it 1:1.
    stretch: bool,
}

impl<A> SkinImage<A> {
    #[inline(always)]
    pub fn component_new(texture: A, stretch: bool) -> Self {
        Self { texture, stretch }
    }
}

impl<A> Element<ClientState> for SkinImage<A>
where
    A: Selector<ClientState, String>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        match self.stretch {
            false => draw(layout, state.get(&self.texture), layout_info.area, ORIGIN),
            true => {
                if let Some(texture) = super::assets().and_then(|assets| assets.texture(state.get(&self.texture))) {
                    layout.add_texture(layout_info.area, texture.texture.clone(), Color::WHITE, true);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_text

/// A line of text in the area, in the original UI font size.
pub struct SkinText<A, B, C, D> {
    text: A,
    color: B,
    horizontal_alignment: C,
    font_size: D,
}

impl<A, B, C, D> SkinText<A, B, C, D> {
    #[inline(always)]
    pub fn component_new(text: A, color: B, horizontal_alignment: C, font_size: D) -> Self {
        Self {
            text,
            color,
            horizontal_alignment,
            font_size,
        }
    }
}

impl<A, B, C, D> Element<ClientState> for SkinText<A, B, C, D>
where
    A: Selector<ClientState, String>,
    B: Selector<ClientState, Color>,
    C: Selector<ClientState, HorizontalAlignment>,
    D: Selector<ClientState, f32>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let color = *state.get(&self.color);
        let font_size = *state.get(&self.font_size);
        layout.add_bitmap_text(
            layout_info.area,
            state.get(&self.text).as_str(),
            color,
            *state.get(&self.horizontal_alignment),
            match font_size {
                size if size <= 8.0 => 8,
                // GDI -12 normal (Basic Info labels).
                size if size >= 11.5 => 12,
                _ => 9,
            },
            font_size < 8.0 || (8.5..10.0).contains(&font_size),
            current_fixed_scale(),
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_button

/// A button of the descriptor recipe `recipe` (`buttons` in `original.ron`): the normal texture, the hover texture
/// under the mouse, the pressed texture while the left mouse button is down, the `selected` texture while `selected`
/// is set. An `icon` (a skin texture name) is drawn centered on top and an optional text over everything.
/// The default (absent) right click of a [`SkinButton`].
pub struct NoClick;

/// What a [`SkinButton`] does on a right click.
pub trait SecondaryClick {
    fn register<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>);
}

impl SecondaryClick for NoClick {
    fn register<'a>(&'a self, _: &mut WindowLayout<'a, ClientState>) {}
}

impl<H: ClickHandler<ClientState> + 'static> SecondaryClick for H {
    fn register<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>) {
        layout.register_click_handler(MouseButton::Right, self);
    }
}

pub struct SkinButton<A, B, C, D, E, F, G = NoClick, H = f32> {
    recipe: A,
    text: B,
    event: C,
    disabled: D,
    selected: E,
    icon: F,
    secondary: G,
    text_size: H,
}

impl<A, B, C, D, E, F, G, H> SkinButton<A, B, C, D, E, F, G, H> {
    #[inline(always)]
    pub fn component_new(recipe: A, text: B, event: C, disabled: D, selected: E, icon: F, secondary: G, text_size: H) -> Self {
        Self {
            text_size,
            secondary,
            recipe,
            text,
            event,
            disabled,
            selected,
            icon,
        }
    }
}

impl<A, B, C, D, E, F, G, H> Element<ClientState> for SkinButton<A, B, C, D, E, F, G, H>
where
    A: Selector<ClientState, &'static str>,
    B: Selector<ClientState, String>,
    C: ClickHandler<ClientState> + 'static,
    D: Selector<ClientState, bool>,
    E: Selector<ClientState, bool>,
    F: Selector<ClientState, String>,
    G: SecondaryClick,
    H: Selector<ClientState, f32>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let area = layout_info.area;
        let disabled = *state.get(&self.disabled);
        let hovered = area.check().run(layout);
        if hovered && !disabled {
            layout.register_click_handler(MouseButton::Left, &self.event);
            self.secondary.register(layout);
        }

        if let Some(recipe) = super::assets().and_then(|assets| assets.button(state.get(&self.recipe))) {
            let name = match (hovered && !disabled, super::mouse_down(), *state.get(&self.selected)) {
                (true, true, _) if recipe.press.is_some() => recipe.press.as_deref(),
                (_, _, true) if recipe.selected.is_some() => recipe.selected.as_deref(),
                (true, ..) if recipe.hover.is_some() => recipe.hover.as_deref(),
                _ => Some(recipe.normal.as_str()),
            };
            draw(layout, name.unwrap_or(&recipe.normal), area, ORIGIN);
        }

        let icon = state.get(&self.icon);
        if !icon.is_empty() {
            let (width, height) = size_of(icon);
            let scale = current_fixed_scale();
            let target = Area {
                left: area.left + (area.width - width * scale) / 2.0,
                top: area.top + (area.height - height * scale) / 2.0,
                width: width * scale,
                height: height * scale,
            };
            draw(layout, icon, target, ORIGIN);
        }

        let text = state.get(&self.text).as_str();
        if !text.is_empty() {
            let color = match disabled {
                true => Color::rgb_u8(128, 128, 128),
                false => Color::BLACK,
            };
            // Original labels are opaque GDI glyph pixels. The creation recipe uses the
            // larger bold face; the login links use 9 px bold. Ordinary
            // controls keep the 9 px regular face.
            let font_size = *state.get(&self.text_size);
            let recipe = *state.get(&self.recipe);
            let scale = current_fixed_scale();
            let large_creation_label = matches!(recipe, "make" | "make_return");
            let mut text_area = area;
            if recipe == "make" {
                // make_character_ver2 blits its control one pixel inside the supplied
                // rectangle.
                text_area.left += scale;
            }
            if recipe == "info" {
                // The original reservation labels use integer centring, left + (131 - w) / 2
                // truncated (login-char-26 "Delete reservation" and login-char-28 "Cancel
                // reservation" both start at x 860): one pixel less width makes the rounded
                // centre of the renderer equal to it for odd and even text widths.
                text_area.width -= scale;
            }
            // The original GDI label shadow is another solid bitmap, one pixel down and
            // right.
            if !disabled {
                let shadow_area = Area {
                    left: text_area.left + scale,
                    top: text_area.top + scale,
                    ..text_area
                };
                layout.add_bitmap_text(
                    shadow_area,
                    text,
                    Color::rgb_u8(214, 214, 214),
                    HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    if large_creation_label { 11 } else { 9 },
                    (8.5..10.0).contains(&font_size) || large_creation_label,
                    scale,
                );
            }
            layout.add_bitmap_text(
                text_area,
                text,
                if disabled { color } else { Color::rgb_u8(49, 49, 49) },
                HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                if large_creation_label { 11 } else { 9 },
                (8.5..10.0).contains(&font_size) || large_creation_label,
                scale,
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_gauge

/// A horizontal gauge of the recipe `recipe`: `<background>_left/_mid/_right` with `<fill>_left/_mid/_right` clipped
/// to `value` (0 to 1) inside it.
pub struct SkinGauge<A, B> {
    value: A,
    recipe: B,
}

impl<A, B> SkinGauge<A, B> {
    #[inline(always)]
    pub fn component_new(value: A, recipe: B) -> Self {
        Self { value, recipe }
    }
}

fn draw_three<'a>(layout: &mut WindowLayout<'a, ClientState>, prefix: &str, area: Area, clip_width: f32) {
    let scale = current_fixed_scale();
    let left_width = size_of(&format!("{prefix}_left")).0 * scale;
    let right_width = size_of(&format!("{prefix}_right")).0 * scale;
    let clipped = |left: f32, width: f32| {
        let right = (left + width).min(area.left + clip_width);
        Area {
            left,
            top: area.top,
            width: (right - left).max(0.0),
            height: area.height,
        }
    };

    draw(layout, &format!("{prefix}_left"), clipped(area.left, left_width), ORIGIN);
    let mid_width = (area.width - left_width - right_width).max(0.0);
    draw(
        layout,
        &format!("{prefix}_mid"),
        clipped(area.left + left_width, mid_width),
        TextureRegion::Repeat,
    );
    draw(
        layout,
        &format!("{prefix}_right"),
        clipped(area.left + area.width - right_width, right_width),
        ORIGIN,
    );
}

impl<A, B> Element<ClientState> for SkinGauge<A, B>
where
    A: Selector<ClientState, f32>,
    B: Selector<ClientState, &'static str>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let Some(recipe) = super::assets().and_then(|assets| assets.gauge(state.get(&self.recipe))) else {
            return;
        };
        let inset = recipe.inset * current_fixed_scale();
        let area = layout_info.area;
        let value = state.get(&self.value).clamp(0.0, 1.0);

        draw_three(layout, &recipe.background, area, area.width);
        let inner = Area {
            left: area.left + inset,
            top: area.top + inset,
            width: (area.width - 2.0 * inset).max(0.0),
            height: (area.height - 2.0 * inset).max(0.0),
        };
        draw_three(layout, &recipe.fill, inner, inner.width * value);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_checkbox

struct ToggleHandler<P> {
    path: P,
}

impl<P> ClickHandler<ClientState> for ToggleHandler<P>
where
    P: Path<ClientState, bool>,
{
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let value = *state.get(&self.path);
        state.update_value(self.path, !value);
    }
}

/// A check box bound to a `bool`, drawn with the `on` / `off` textures of the recipe `recipe`.
pub struct SkinCheckbox<P, A> {
    handler: ToggleHandler<P>,
    recipe: A,
}

impl<P: Copy, A> SkinCheckbox<P, A> {
    #[inline(always)]
    pub fn component_new(checked: P, recipe: A) -> Self {
        Self {
            handler: ToggleHandler { path: checked },
            recipe,
        }
    }
}

impl<P, A> Element<ClientState> for SkinCheckbox<P, A>
where
    P: Path<ClientState, bool>,
    A: Selector<ClientState, &'static str>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        if layout_info.area.check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &self.handler);
        }

        if let Some(recipe) = super::assets().and_then(|assets| assets.checkbox(state.get(&self.recipe))) {
            let name = match *state.get(&self.handler.path) {
                true => &recipe.on,
                false => &recipe.off,
            };
            draw(layout, name, layout_info.area, ORIGIN);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_tabs

/// A window-local page / tab index shared between the components of one window (the tab strip and the slots it
/// filters). The interface runs on one thread and the value is only written by click handlers, never while a layout
/// holds a reference. // ponytail: UnsafeCell instead of a state path, a window with real state should use a path.
#[derive(Clone, Copy)]
pub struct PageState(&'static UnsafeCell<usize>);

impl Default for PageState {
    /// // ponytail: leaks one `usize` per window instance so the handle is `Copy` (closures capture it freely).
    fn default() -> Self {
        Self(Box::leak(Box::new(UnsafeCell::new(0))))
    }
}

impl PageState {
    pub fn get(&self) -> usize {
        unsafe { *self.0.get() }
    }

    pub fn set(&self, value: usize) {
        unsafe { *self.0.get() = value }
    }
}

impl Selector<ClientState, usize> for PageState {
    fn select<'a>(&'a self, _: &'a ClientState) -> Option<&'a usize> {
        Some(unsafe { &*self.0.get() })
    }
}

struct TabHandler {
    page: PageState,
    target: Cell<usize>,
}

impl ClickHandler<ClientState> for TabHandler {
    fn handle_click(&self, _: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        self.page.set(self.target.get());
    }
}

/// A strip of tabs of the recipe `recipe`: the strip texture `textures[selected]` is drawn and the area is split
/// evenly into `textures.len()` click zones (vertically when the recipe says so).
pub struct SkinTabs<A> {
    handler: TabHandler,
    recipe: A,
}

impl<A> SkinTabs<A> {
    #[inline(always)]
    pub fn component_new(selected: PageState, recipe: A) -> Self {
        Self {
            handler: TabHandler {
                page: selected,
                target: Cell::new(0),
            },
            recipe,
        }
    }
}

impl<A> Element<ClientState> for SkinTabs<A>
where
    A: Selector<ClientState, &'static str>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let Some(recipe) = super::assets().and_then(|assets| assets.tabs(state.get(&self.recipe))) else {
            return;
        };
        let area = layout_info.area;
        let count = recipe.textures.len().max(1);

        if area.check().run(layout) {
            let mouse = layout.get_mouse_position();
            let fraction = match recipe.vertical {
                true => (mouse.top() - area.top) / area.height.max(1.0),
                false => (mouse.left() - area.left) / area.width.max(1.0),
            };
            self.handler.target.set(((fraction * count as f32) as usize).min(count - 1));
            layout.register_click_handler(MouseButton::Left, &self.handler);
        }

        let selected = self.handler.page.get().min(count - 1);
        draw(layout, &recipe.textures[selected], area, ORIGIN);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_scroll

struct ScrollHandler {
    offset: PageState,
    target: Cell<usize>,
}

impl ClickHandler<ClientState> for ScrollHandler {
    fn handle_click(&self, _: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        self.offset.set(self.target.get());
    }
}

/// A vertical scroll bar of the recipe `recipe` over a list of `rows` rows of which `visible` are shown; `offset` is
/// the first visible row. The arrows move one row, a click on the track jumps there.
pub struct SkinScroll<A, B, V = usize> {
    handler: ScrollHandler,
    rows: A,
    /// The number of visible rows (a value, or a selector for windows whose height changes).
    visible: V,
    recipe: B,
}

impl<A, B, V> SkinScroll<A, B, V> {
    #[inline(always)]
    pub fn component_new(offset: PageState, rows: A, visible: V, recipe: B) -> Self {
        Self {
            handler: ScrollHandler {
                offset,
                target: Cell::new(0),
            },
            rows,
            visible,
            recipe,
        }
    }
}

impl<A, B, V> Element<ClientState> for SkinScroll<A, B, V>
where
    A: Selector<ClientState, usize>,
    B: Selector<ClientState, &'static str>,
    V: Selector<ClientState, usize>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let Some(recipe) = super::assets().and_then(|assets| assets.scroll(state.get(&self.recipe))) else {
            return;
        };
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let arrow_height = size_of(&recipe.up).1 * scale;
        let thumb_height = size_of(&recipe.bar).1 * scale;
        let track = Area {
            left: area.left,
            top: area.top + arrow_height,
            width: area.width,
            height: (area.height - 2.0 * arrow_height).max(0.0),
        };
        // Nothing to scroll: the original windows show no scroll bar.
        let visible = *state.get(&self.visible);
        if *state.get(&self.rows) <= visible {
            return;
        }
        let last = state.get(&self.rows).saturating_sub(visible);
        let offset = self.handler.offset.get().min(last);
        let travel = (track.height - thumb_height).max(0.0);

        if area.check().run(layout) {
            let mouse_top = layout.get_mouse_position().top();
            let target = if mouse_top < track.top {
                offset.saturating_sub(1)
            } else if mouse_top > track.top + track.height {
                offset + 1
            } else {
                (((mouse_top - track.top - thumb_height / 2.0) / travel.max(1.0)) * last as f32).round().max(0.0) as usize
            };
            self.handler.target.set(target.min(last));
            layout.register_click_handler(MouseButton::Left, &self.handler);
        }

        let fraction = if last == 0 { 0.0 } else { offset as f32 / last as f32 };
        draw(
            layout,
            &recipe.up,
            Area {
                height: arrow_height,
                ..area
            },
            ORIGIN,
        );
        draw(layout, &recipe.background, track, TextureRegion::Repeat);
        draw(
            layout,
            &recipe.down,
            Area {
                top: area.top + area.height - arrow_height,
                height: arrow_height,
                ..area
            },
            ORIGIN,
        );
        draw(
            layout,
            &recipe.bar,
            Area {
                top: track.top + fraction * travel,
                height: thumb_height,
                ..track
            },
            ORIGIN,
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_slot_grid

/// A grid of item slots: `tile` repeated over the area (one instruction), the cells are `skin_item_slot!`s placed
/// on top with `at`.
pub struct SkinSlotGrid<A> {
    tile: A,
}

impl<A> SkinSlotGrid<A> {
    #[inline(always)]
    pub fn component_new(tile: A) -> Self {
        Self { tile }
    }
}

impl<A> Element<ClientState> for SkinSlotGrid<A>
where
    A: Selector<ClientState, &'static str>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        draw(layout, state.get(&self.tile), layout_info.area, TextureRegion::Repeat);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_item_slot

struct SlotHandler<P> {
    items: P,
    /// Index into the item list of the item shown in this slot (set while laying out).
    item_index: usize,
}

impl<P> ClickHandler<ClientState> for SlotHandler<P>
where
    P: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
{
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(item) = state.get(&self.items).get(self.item_index).cloned() {
            // 0x6114B0: after the drag start, a shift-click links the item into the focused RODEX body.
            queue.queue(InputEvent::Rodex(crate::features::rodex::RodexInput::LinkItem { index: item.index }));
            queue.queue(Event::SetMouseMode {
                mouse_mode: MouseMode::Custom {
                    mode: MouseInputMode::MoveItem {
                        item,
                        source: ItemSource::Inventory,
                    },
                },
            });
        }
    }
}

impl<P> DropHandler<ClientState> for SlotHandler<P>
where
    P: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
{
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        if let MouseMode::Custom {
            mode: MouseInputMode::MoveItem { source, item },
        } = mouse_mode
        {
            queue.queue(InputEvent::MoveItem {
                source: *source,
                destination: ItemSource::Inventory,
                item: item.clone(),
            });
        }
    }
}

/// The tab (0 use, 1 equipment, 2 etc) an item of the client item type `item_type` is listed under.
pub fn tab_of(item_type: u8) -> usize {
    match item_type {
        0 | 2 | 11 | 18 => 0,
        // Same rule as features::items::InventoryTab::of (kg_inventory).
        4 | 5 | 8 | 10 | 12 => 1,
        _ => 2,
    }
}

/// Whether `item` is listed under the inventory tab `tab` (0 Use, 1 Eqp, 2 Etc, 3 Fav). As in the 2022 client a
/// favorite (0x0908) is only listed under Fav.
pub fn in_tab(favorites: &[ragnarok_packets::InventoryIndex], item: &InventoryItem<ResourceMetadata>, tab: usize) -> bool {
    // Worn items are only shown in the Equipment window (ie-08: the worn Knife and Cotton Shirt are not listed).
    let equipped = match &item.details {
        InventoryItemDetails::Regular { equipped_position, .. } | InventoryItemDetails::Equippable { equipped_position, .. } => {
            !equipped_position.is_empty()
        }
    };
    if equipped {
        return false;
    }
    let favorite = favorites.contains(&item.index);
    match tab {
        3 => favorite,
        _ => !favorite && tab_of(item.item_type) == tab,
    }
}

/// The item number `skip + index` of the tab `tab`, drawn over its slot art.
pub struct SkinItemSlot<P, B, C> {
    handler: SlotHandler<P>,
    info: ItemInfoHandler<P>,
    index: usize,
    tab: B,
    skip: C,
    amount: String,
    tooltip: String,
}

/// Tooltip id of the inventory item label.
struct ItemSlotTooltip;

/// Right click on an inventory item: the item info window (`UIItemCollectionWnd`).
struct ItemInfoHandler<P> {
    items: P,
    item_index: usize,
}

impl<P> ClickHandler<ClientState> for ItemInfoHandler<P>
where
    P: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
{
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(item) = state.get(&self.items).get(self.item_index) {
            queue.queue(InputEvent::Items(crate::features::items::ItemsInput::ShowInfo {
                item_id: item.item_id,
                identified: item.is_identified(),
            }));
        }
    }
}

impl<P: Copy, B, C> SkinItemSlot<P, B, C> {
    #[inline(always)]
    pub fn component_new(items: P, index: usize, tab: B, skip: C) -> Self {
        Self {
            handler: SlotHandler {
                items,
                item_index: usize::MAX,
            },
            info: ItemInfoHandler {
                items,
                item_index: usize::MAX,
            },
            index,
            tab,
            skip,
            amount: String::new(),
            tooltip: String::new(),
        }
    }
}

impl<P, B, C> Element<ClientState> for SkinItemSlot<P, B, C>
where
    P: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
    B: Selector<ClientState, usize>,
    C: Selector<ClientState, usize>,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        use crate::features::items::ItemsStatePathExt;
        use crate::state::{ClientStatePathExt, client_state};

        let tab = *state.get(&self.tab);
        let favorites_path = client_state().items().favorites();
        let favorites = state.get(&favorites_path);
        self.handler.item_index = state
            .get(&self.handler.items)
            .iter()
            .enumerate()
            .filter(|(_, item)| in_tab(favorites, item, tab))
            .nth(self.index + *state.get(&self.skip))
            .map_or(usize::MAX, |(index, _)| index);
        self.info.item_index = self.handler.item_index;

        self.amount.clear();
        self.tooltip.clear();
        if let Some(item) = state.get(&self.handler.items).get(self.handler.item_index) {
            let amount = match &item.details {
                InventoryItemDetails::Regular { amount, .. } => {
                    self.amount.push_str(&amount.to_string());
                    *amount
                }
                InventoryItemDetails::Equippable { .. } => 1,
            };
            // msgstringtable 183 "%s: %d ea." over the display name ("Knife [3]: 1 ea.", ie-10).
            let name = match item.metadata.slot_count {
                slots if slots > 0 && item.is_identified() => format!("{} [{slots}]", item.metadata.name),
                _ => item.metadata.name.clone(),
            };
            self.tooltip = format!("{name}: {amount} ea.");
        }

        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: whole_area(resolver),
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let scale = current_fixed_scale();
        let area = layout_info.area;

        let moving_item = matches!(
            layout.get_mouse_mode(),
            MouseMode::Custom {
                mode: MouseInputMode::MoveItem { .. }
            }
        );
        let hovered = match moving_item {
            true => area.check().any_mouse_mode().run(layout),
            false => area.check().run(layout),
        };

        if hovered {
            if moving_item {
                // Not in the default mouse mode, so the window has to be marked as hovered by hand.
                layout.set_hovered();
            }
            layout.register_drop_handler(&self.handler);
        }

        let Some(item) = state.get(&self.handler.items).get(self.handler.item_index) else {
            return;
        };
        let Some(texture) = item.metadata.texture.as_ref() else {
            return;
        };

        // Item icons are 24x24 in the original, centred in the 32x32 slot.
        let size = 24.0 * scale;
        let icon = Area {
            left: area.left + (area.width - size) / 2.0,
            top: area.top + (area.height - size) / 2.0,
            width: size,
            height: size,
        };
        layout.add_texture(icon, texture.clone(), Color::WHITE, false);

        if hovered && !moving_item {
            layout.register_click_handler(MouseButton::Left, &self.handler);
            layout.register_click_handler(MouseButton::Right, &self.info);
            layout.add_tooltip(&self.tooltip, ItemSlotTooltip.tooltip_id());
        }

        if !self.amount.is_empty() {
            layout.add_text(
                area,
                &self.amount,
                FontSize(11.0 * scale),
                Color::BLACK,
                Color::WHITE,
                HorizontalAlignment::Right { offset: 1.0, border: 1.0 },
                VerticalAlignment::Bottom { offset: 1.0 },
                OverflowBehavior::Shrink,
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// SkinFill (no macro: `SkinFill::new(color)`)

/// A plain rectangle of `color` over the whole area (panels and selection rows the original draws with GDI fills).
/// A transparent colour draws nothing.
pub struct SkinFill<A> {
    color: A,
}

impl<A> SkinFill<A> {
    pub fn new(color: A) -> Self {
        Self { color }
    }
}

impl<A> Element<ClientState> for SkinFill<A>
where
    A: Selector<ClientState, Color>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let color = *state.get(&self.color);
        if color.alpha > 0.0 {
            layout.add_rectangle(
                pixel_area(layout_info.area),
                crate::graphics::CornerDiameter::uniform(0.0),
                color,
                Color::TRANSPARENT,
                crate::graphics::ShadowPadding::uniform(0.0),
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// SkinPicture (no macro)

/// A texture outside the skin descriptor (NPC cutins), drawn 1:1 times the layout scale, bottom aligned at the left,
/// centre or right of the area (`align` 0, 1, 2).
pub struct SkinPicture {
    pub texture: std::sync::Arc<crate::graphics::Texture>,
    pub align: u8,
}

impl Element<ClientState> for SkinPicture {
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        _: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let scale = current_fixed_scale();
        let size = self.texture.get_size();
        let (width, height) = (size.width as f32 * scale, size.height as f32 * scale);
        let area = layout_info.area;
        let left = match self.align {
            0 => area.left,
            2 => area.left + area.width - width,
            _ => area.left + (area.width - width) / 2.0,
        };
        let target = Area {
            left,
            top: area.top + area.height - height,
            width,
            height,
        };
        layout.add_texture_region(pixel_area(target), self.texture.clone(), Color::WHITE, ORIGIN, scale);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_equip_slot

struct EquipSlotHandler<P> {
    item_path: P,
    source: ItemSource,
}

impl<P> ClickHandler<ClientState> for EquipSlotHandler<P>
where
    P: Path<ClientState, InventoryItem<ResourceMetadata>, false>,
{
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(item) = state.try_get(&self.item_path).cloned() {
            // UIEquipWnd 0x596E4F: the same shift-click link as the inventory.
            queue.queue(InputEvent::Rodex(crate::features::rodex::RodexInput::LinkItem { index: item.index }));
            queue.queue(Event::SetMouseMode {
                mouse_mode: MouseMode::Custom {
                    mode: MouseInputMode::MoveItem { item, source: self.source },
                },
            });
        }
    }
}

impl<P> DropHandler<ClientState> for EquipSlotHandler<P>
where
    P: Path<ClientState, InventoryItem<ResourceMetadata>, false>,
{
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        if let MouseMode::Custom {
            mode: MouseInputMode::MoveItem { source, item },
        } = mouse_mode
        {
            queue.queue(InputEvent::MoveItem {
                source: *source,
                destination: self.source,
                item: item.clone(),
            });
        }
    }
}

/// One slot row of the original Equipment window (`equipwin_bg2`): the equipped item icon (24x24) over the oval of
/// the background art and its name beside it, towards the paper doll. `right` mirrors the row (right column).
/// `passive`: draw only, no click / drop (the viewed equipment window 0x8B: its mouse handlers 0x596CD0 / 0x5966D0 /
/// 0x579010 skip the slots when +0x94 is set).
pub struct SkinEquipSlot<P> {
    handler: EquipSlotHandler<P>,
    right: bool,
    passive: bool,
}

impl<P> SkinEquipSlot<P> {
    #[inline(always)]
    pub fn component_new(item_path: P, source: ItemSource, right: bool, passive: bool) -> Self {
        Self {
            handler: EquipSlotHandler { item_path, source },
            right,
            passive,
        }
    }
}

impl<P> Element<ClientState> for SkinEquipSlot<P>
where
    P: Path<ClientState, InventoryItem<ResourceMetadata>, false>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let moving_item = matches!(
            layout.get_mouse_mode(),
            MouseMode::Custom {
                mode: MouseInputMode::MoveItem { .. }
            }
        );
        let hovered = !self.passive
            && match moving_item {
                true => area.check().any_mouse_mode().run(layout),
                false => area.check().run(layout),
            };
        if hovered {
            if moving_item {
                layout.set_hovered();
            }
            layout.register_drop_handler(&self.handler);
        }

        let Some(item) = state.try_get(&self.handler.item_path) else {
            return;
        };
        if hovered && !moving_item {
            layout.register_click_handler(MouseButton::Left, &self.handler);
        }

        let size = 24.0 * scale;
        let icon = Area {
            left: match self.right {
                true => area.left + area.width - size,
                false => area.left,
            },
            top: area.top,
            width: size,
            height: size,
        };
        if let Some(texture) = item.metadata.texture.as_ref() {
            layout.add_texture(icon, texture.clone(), Color::WHITE, false);
        }

        // The name sits beside the icon on the slot line, over the baked slot label like the original.
        let text_area = Area {
            left: match self.right {
                true => area.left,
                false => area.left + 28.0 * scale,
            },
            top: area.top + 7.0 * scale,
            width: (area.width - 28.0 * scale).max(0.0),
            height: 12.0 * scale,
        };
        // A slot without room for a label (the ammo slot under the doll) shows the icon only.
        if area.width < 30.0 * scale {
            return;
        }
        let alignment = match self.right {
            true => HorizontalAlignment::Right { offset: 0.0, border: 0.0 },
            false => HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
        };
        layout.add_bitmap_text(text_area, &item.metadata.name, Color::BLACK, alignment, 9, false, scale);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// skin_track

/// The EXP track of the Basic Info window: a white bar with a `#afafaf` border and a `#4262a5` fill clipped to `value`
/// (0 to 1). The original draws it without art.
pub struct SkinTrack<A> {
    value: A,
}

impl<A> SkinTrack<A> {
    #[inline(always)]
    pub fn component_new(value: A) -> Self {
        Self { value }
    }
}

impl<A> Element<ClientState> for SkinTrack<A>
where
    A: Selector<ClientState, f32>,
{
    whole_area_layout!();

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        use crate::graphics::{CornerDiameter, ShadowPadding};

        let scale = current_fixed_scale();
        let area = pixel_area(layout_info.area);
        let inner = Area {
            left: area.left + scale,
            top: area.top + scale,
            width: (area.width - 2.0 * scale).max(0.0),
            height: (area.height - 2.0 * scale).max(0.0),
        };
        let fill = Area {
            width: (inner.width * state.get(&self.value).clamp(0.0, 1.0)).round(),
            ..inner
        };
        // Rectangles of a layer are drawn before its textures: a layer of their own keeps the track over the window art.
        layout.with_layer(|layout| {
            let mut rectangle = |area: Area, color: Color| {
                layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::uniform(0.0))
            };
            rectangle(area, Color::rgb_u8(0xaf, 0xaf, 0xaf));
            rectangle(inner, Color::WHITE);
            rectangle(fill, Color::rgb_u8(0x42, 0x62, 0xa5));
        });
    }
}
