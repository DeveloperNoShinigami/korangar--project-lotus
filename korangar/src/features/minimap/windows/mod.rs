//! The minimap windows in the original look: UIMinimapZoomWnd (0xE, 128x140), UIMiniMapWnd (0x111, 516x559, the big
//! minimap), the memo window (0x112, 250x42) and its delete question, UIChooseWarpWnd (0x27, 280x120),
//! UINavigationV4Wnd (0xCB, 272x338, `navigation.rs`) and the world map UIRoMapWnd (0x8C, `world_map.rs`). Each window draws itself
//! (title bar 0x57AF70 included); coordinates are the exe's window coordinates.

mod navigation;
mod world_map;

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use korangar_components::skin_button;
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, State};

pub use self::navigation::{
    NavigationCancelWindow, NavigationHelpWindow, NavigationIconWindow, NavigationRouteWindow, NavigationTexts, NavigationWindow,
};
#[cfg(feature = "mcp")]
pub use self::world_map::mark_icon;
#[cfg(feature = "mcp")]
pub use self::world_map::layout_json;
pub use self::world_map::{WorldMapWindow, WorldTexts, add_mark, world_map_position, world_of};
use super::input::MinimapInput;
use super::render::{game_files, texture, ui_texture, white_texture};
use super::state::{MinimapState, MinimapStatePathExt};
use crate::features::guild::GuildStatePathExt;
use crate::features::party::PartyStatePathExt;
use crate::graphics::{Color, ScreenPosition, Texture};
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, skin_text_box};
use crate::interface::windows::WindowClass;
use crate::loaders::GameFileLoader;
use crate::renderer::LayoutExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::Entity;

/// Exe font height 12 is bitmap height 9 (GDI -9).
pub(super) const FONT: u8 = 9;
const ZOOM_DESIGN: Design = (128.0, 140.0);
const BIG_DESIGN: Design = (516.0, 559.0);
const MEMO_DESIGN: Design = (250.0, 42.0);
const WARP_DESIGN: Design = (280.0, 120.0);
/// Strip frames of `original.ron` (drawn by the window, dragged by the 17 px title strip): big minimap, navigation,
/// memo.
const BIG_FRAME: u32 = 2501;
pub(super) const NAVIGATION_FRAME: u32 = 2502;
const MEMO_FRAME: u32 = 2503;
/// UIListBox 0x53E930: rows 16 px apart, the selected row (0, 16 i, w, 15) in 0xFBDFCA (BGR) = RGB(202, 223, 251).
pub(super) const WARP_ROW: f32 = 16.0;
pub(super) const WARP_CHOSEN: Color = Color::rgb_u8(202, 223, 251);

/// The width of `text` in the bitmap glyphs of em height `em`, None where the bitmap font has no such glyphs (em 8 / 9
/// in both weights, 11 bold only, 12 regular only).
pub(super) fn bitmap_width(text: &str, em: u8, bold: bool) -> Option<f32> {
    if !matches!((em, bold), (8 | 9, _) | (11, true) | (12, false)) {
        return None;
    }
    text.chars()
        .map(|ch| crate::interface::skin::bitmap_font::glyph(ch, em, bold).map(|glyph| f32::from(glyph.advance)))
        .sum()
}

pub(super) fn input(input: MinimapInput) -> InputEvent {
    InputEvent::Minimap(input)
}

/// The click of the control under the mouse, set while laying out the hovered control.
#[derive(Default)]
pub(super) struct Pending(RefCell<Option<InputEvent>>);

impl ClickHandler<ClientState> for Pending {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(event) = self.0.borrow().clone() {
            queue.queue(event);
        }
    }
}

/// An element that fills its area and draws in window coordinates.
pub(super) fn fill_area(resolvers: &mut dyn Resolvers<ClientState>) -> BaseLayoutInfo {
    with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
        area: crate::interface::skin::components::whole_area(resolver),
    })
}

/// Drawing helpers in window coordinates.
pub(super) struct Paint<'l, 'a> {
    pub layout: &'l mut WindowLayout<'a, ClientState>,
    pub origin: Area,
    pub scale: f32,
}

impl<'l, 'a> Paint<'l, 'a> {
    pub fn new(layout: &'l mut WindowLayout<'a, ClientState>, origin: Area) -> Self {
        Self {
            layout,
            origin,
            scale: current_fixed_scale(),
        }
    }

    pub fn area(&self, x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            left: self.origin.left + x * self.scale,
            top: self.origin.top + y * self.scale,
            width: width * self.scale,
            height: height * self.scale,
        }
    }

    /// A texture of the skin (`original.ron` name).
    pub fn skin(&mut self, name: &str, x: f32, y: f32, width: f32, height: f32) {
        let area = self.area(x, y, width, height);
        draw(self.layout, name, area, ORIGIN);
    }

    /// An image below `유저인터페이스\` at its own size; returns that size.
    pub fn image(&mut self, path: &str, x: f32, y: f32) -> Option<(f32, f32)> {
        let texture = ui_texture(path)?;
        let size = texture.get_size();
        let (width, height) = (size.width as f32, size.height as f32);
        let area = self.area(x, y, width, height);
        self.layout.add_texture(area, texture, Color::WHITE, false);
        Some((width, height))
    }

    pub fn image_sized(&mut self, path: &str, x: f32, y: f32, width: f32, height: f32) -> bool {
        self.texture_sized(ui_texture(path), x, y, width, height)
    }

    /// A texture stretched over (x, y, width, height); false without one.
    pub fn texture_sized(&mut self, texture: Option<Arc<Texture>>, x: f32, y: f32, width: f32, height: f32) -> bool {
        let Some(texture) = texture else { return false };
        let area = self.area(x, y, width, height);
        self.layout.add_texture(area, texture, Color::WHITE, false);
        true
    }

    /// A solid fill drawn as a sprite: it keeps the call order like the exe surfaces (rectangles of a layer would all go
    /// below its sprites, under the title bars, frames and backgrounds drawn before them).
    pub fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        let Some(texture) = white_texture() else { return };
        let area = self.area(x, y, width, height);
        self.layout.add_texture(area, texture, color, false);
    }

    pub fn text(&mut self, text: &str, x: f32, y: f32, width: f32, color: Color) {
        let area = self.area(x, y, width, 12.0);
        let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
        self.layout.add_bitmap_text(area, text, color, left, FONT, false, self.scale);
    }

    /// Text of the exe size `size` (0x4D9A70: lfHeight = size, the cell height, so size 12 is the em 9 bitmap font).
    /// With `centre` the text sits at trunc((2 x + width - text width) / 2) like the exe's centred labels.
    #[allow(clippy::too_many_arguments)]
    pub fn text_sized(&mut self, text: &'a str, x: f32, y: f32, width: f32, color: Color, size: u8, bold: bool, centre: bool) {
        let em = size * 3 / 4;
        let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
        match bitmap_width(text, em, bold) {
            Some(text_width) => {
                let x = match centre {
                    true => ((2.0 * x + width - text_width) * 0.5).trunc(),
                    false => x,
                };
                let area = self.area(x, y, text_width + 1.0, 12.0);
                self.layout.add_bitmap_text(area, text, color, left, em, bold, self.scale);
            }
            // ponytail: no bitmap glyphs of this em height (GDI Gulim cell `size`); the fallback font draws at the em
            // height. Generate the glyph table (gen_gulim*.py) when a capture shows these labels.
            None => {
                use korangar_interface::prelude::VerticalAlignment;

                let (x, width, alignment) = match centre {
                    true => (x + width / 2.0 - 500.0, 1000.0, HorizontalAlignment::Center { offset: 0.0, border: 0.0 }),
                    false => (x, width.max(1000.0), left),
                };
                let area = self.area(x, y, width, f32::from(size) + 4.0);
                let font_size = crate::loaders::FontSize(f32::from(em));
                let top = VerticalAlignment::Top { offset: 0.0 };
                let overflow = crate::loaders::OverflowBehavior::Shrink;
                self.layout.add_text(area, text, font_size, color, color, alignment, top, overflow);
            }
        }
    }

    /// The outlined text 0xA96890: `outline` at (x ± 1, y) and (x, y ± 1), then `color` at (x, y).
    #[allow(clippy::too_many_arguments)]
    pub fn outlined(&mut self, text: &'a str, x: f32, y: f32, width: f32, color: Color, outline: Color, size: u8, bold: bool, centre: bool) {
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            self.text_sized(text, x + dx, y + dy, width, outline, size, bold, centre);
        }
        self.text_sized(text, x, y, width, color, size, bold, centre);
    }

    pub fn hovered(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let area = self.area(x, y, width, height);
        area.check().run(self.layout)
    }

    /// The UIBitmapButton tooltip (0x52FA40) of a hovered control at (x, y): shown at its origin + (0, -20).
    pub fn tooltip(&mut self, x: f32, y: f32, width: f32, height: f32, tooltip: &str) -> bool {
        let hovered = self.hovered(x, y, width, height);
        if hovered && !tooltip.is_empty() {
            let area = self.area(x, y, width, height);
            super::render::show_tooltip(tooltip, area.left, area.top);
        }
        hovered
    }

    /// Registers `event` for a click on the area; true while the mouse is over it.
    #[allow(clippy::too_many_arguments)]
    pub fn click(&mut self, pending: &'a Pending, x: f32, y: f32, width: f32, height: f32, event: InputEvent, tooltip: Option<&'a str>) -> bool {
        if !self.hovered(x, y, width, height) {
            return false;
        }
        *pending.0.borrow_mut() = Some(event);
        self.layout.register_click_handler(MouseButton::Left, pending);
        self.tooltip(x, y, width, height, tooltip.unwrap_or_default());
        true
    }

    /// A UIBitmapButton of `<base>_1.bmp` (normal) / `<base>_2.bmp` (hover) at its own size.
    pub fn button(&mut self, pending: &'a Pending, base: &str, x: f32, y: f32, event: InputEvent, tooltip: Option<&'a str>) {
        let [normal, over] = ["1", "2"].map(|state| format!("{base}_{state}.bmp"));
        self.button_art(pending, [&normal, &over, &over], x, y, event, tooltip);
    }

    /// A button of `<base>_normal.bmp` / `_over.bmp` / `_press.bmp` (0x535480 states 0 / 1 / 2) at its own size.
    pub fn button_states(&mut self, pending: &'a Pending, base: &str, x: f32, y: f32, event: InputEvent, tooltip: Option<&'a str>) {
        let [normal, over, press] = ["normal", "over", "press"].map(|state| format!("{base}_{state}.bmp"));
        self.button_art(pending, [&normal, &over, &press], x, y, event, tooltip);
    }

    /// A UIBitmapButton of the art [normal, hover, pressed] at the normal art's size.
    fn button_art(&mut self, pending: &'a Pending, [normal, over, press]: [&str; 3], x: f32, y: f32, event: InputEvent, tooltip: Option<&'a str>) {
        let Some(texture) = ui_texture(normal) else { return };
        let size = texture.get_size();
        let (width, height) = (size.width as f32, size.height as f32);
        let texture = match self.click(pending, x, y, width, height, event, tooltip) {
            true if crate::interface::skin::mouse_down() => ui_texture(press).unwrap_or(texture),
            true => ui_texture(over).unwrap_or(texture),
            false => texture,
        };
        let area = self.area(x, y, width, height);
        self.layout.add_texture(area, texture, Color::WHITE, false);
    }

    /// The title bar 0x57AF70 (as the party agency windows): titlebar_left, 12 px titlebar_mid tiles, titlebar_right,
    /// sys_base at (3, 3), the title white at (19, 4) then black at (18, 3); close sys_close at (w - 14, 3).
    pub fn title_bar(&mut self, pending: &'a Pending, width: f32, title: &str, close: Option<(InputEvent, &'a str)>) {
        self.skin("titlebar_left", 0.0, 0.0, 12.0, 17.0);
        let mut x = 12.0;
        while x < width - 12.0 {
            self.skin("titlebar_mid", x, 0.0, 12.0, 17.0);
            x += 12.0;
        }
        self.skin("titlebar_right", width - 12.0, 0.0, 12.0, 17.0);
        self.skin("sys_base", 3.0, 3.0, 11.0, 11.0);
        self.text(title, 19.0, 4.0, width - 40.0, Color::WHITE);
        self.text(title, 18.0, 3.0, width - 40.0, Color::BLACK);
        if let Some((event, tooltip)) = close {
            let hovered = self.click(pending, width - 14.0, 3.0, 11.0, 11.0, event, Some(tooltip));
            self.skin(if hovered { "sys_close_hover" } else { "sys_close" }, width - 14.0, 3.0, 11.0, 11.0);
        }
    }

    /// The rounded 1 px outline 0xA8E0A0: edges inset by 3, the corner steps (1, 1), (2, 1), (1, 2) mirrored.
    pub fn outline(&mut self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        self.rect(x + 3.0, y, width - 6.0, 1.0, color);
        self.rect(x + 3.0, y + height - 1.0, width - 6.0, 1.0, color);
        self.rect(x, y + 3.0, 1.0, height - 6.0, color);
        self.rect(x + width - 1.0, y + 3.0, 1.0, height - 6.0, color);
        for (dx, dy) in [(1.0, 1.0), (2.0, 1.0), (1.0, 2.0)] {
            self.rect(x + dx, y + dy, 1.0, 1.0, color);
            self.rect(x + width - 1.0 - dx, y + dy, 1.0, 1.0, color);
            self.rect(x + dx, y + height - 1.0 - dy, 1.0, 1.0, color);
            self.rect(x + width - 1.0 - dx, y + height - 1.0 - dy, 1.0, 1.0, color);
        }
    }

    /// The window body 0x5793C0(top, w, ""): the outline (0, top, w, h - top) and (0, top, w, 5) in colorchip (14, 6)
    /// RGB(200, 200, 200), then (1, top, w - 2, h - top - 2) and (2, h - 2, w - 4, 1) in colorchip (2, 2) white.
    pub fn body(&mut self, top: f32, width: f32, height: f32) {
        let grey = Color::rgb_u8(200, 200, 200);
        self.outline(0.0, top, width, height - top, grey);
        self.rect(0.0, top, width, 5.0, grey);
        self.rect(1.0, top, width - 2.0, height - top - 2.0, Color::WHITE);
        self.rect(2.0, height - 2.0, width - 4.0, 1.0, Color::WHITE);
    }

    /// The bottom bar 0x579790(variant, w, 1): btnbar_left<v> at (0, h - 26), btnbar_right<v> at (w - 21, h - 26), then
    /// ceil((w - 42) / 21) btnbar_mid<v> tiles from x 21 (drawn last, over the right cap). All parts are 21 x 26.
    pub fn footer(&mut self, variant: u8, width: f32, height: f32) {
        let part = |name: &str| format!("basic_interface\\btnbar_{name}{variant}.bmp");
        self.image(&part("left"), 0.0, height - 26.0);
        self.image(&part("right"), width - 21.0, height - 26.0);
        let tiles = ((width - 42.0) / 21.0).ceil().max(0.0) as usize;
        for tile in 0..tiles {
            self.image(&part("mid"), 21.0 + 21.0 * tile as f32, height - 26.0);
        }
    }

    /// A check box of 0x578F50 (100 x 12): checkbox_0 / checkbox_1 and the label.
    #[allow(clippy::too_many_arguments)]
    pub fn checkbox(&mut self, pending: &'a Pending, x: f32, y: f32, checked: bool, label: &str, event: InputEvent, tooltip: &'a str) {
        self.click(pending, x, y, 100.0, 12.0, event, Some(tooltip));
        self.skin(if checked { "checkbox_1" } else { "checkbox_0" }, x, y + 1.0, 10.0, 10.0);
        self.text(label, x + 13.0, y, 87.0, Color::BLACK);
    }
}

/// The big minimap transform (0xA76464): scale = 512 / max(W, H), offx 2, offy 531, the shorter axis centred.
pub fn big_map_transform(width: u16, height: u16) -> (f32, f32, f32) {
    let (width, height) = (f32::from(width.max(1)), f32::from(height.max(1)));
    let scale = 512.0 / width.max(height);
    let centring = (width - height).abs() * 0.5 * scale;
    match width >= height {
        true => (scale, 2.0, 531.0 - centring),
        false => (scale, 2.0 + centring, 531.0),
    }
}

/// UIChooseWarpWnd position: Exe640(200, 300) = ((W - 640) / 2 + 200, H * 300 / 480) (0x644540 / 0x5AC530).
pub fn choose_warp_position((width, height): (f32, f32)) -> ScreenPosition {
    ScreenPosition {
        left: (width - 640.0) / 2.0 + 200.0,
        top: height * 300.0 / 480.0,
    }
}

/// The warp list row text (0x59BF27): "cancel*" -> MSI 218, "Random*" -> MSI 212, else the map name of <name>.rsw.
pub fn warp_row_text(loader: &GameFileLoader, name: &str, msg_text: impl Fn(u32) -> String) -> String {
    if name.starts_with("cancel") {
        msg_text(218)
    } else if name.starts_with("Random") {
        msg_text(212)
    } else {
        super::data::display_name(loader, name.trim_end_matches(".gat"))
    }
}

macro_rules! minimap_window {
    ($title:expr, $class:expr, $frame:expr, $design:expr, $elements:expr) => {
        window! {
            title: $title,
            class: $class,
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame($frame),
            title_height: selectors::sized(theme().window().title_height(), 0.0, $design),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, $design),
            gaps: selectors::sized(theme().window().gaps(), 0.0, $design),
            border: selectors::sized(theme().window().border(), 0.0, $design),
            minimum_width: selectors::sized(theme().window().minimum_width(), $design.0, $design),
            maximum_width: selectors::sized(theme().window().maximum_width(), $design.0, $design),
            minimum_height: selectors::sized(theme().window().minimum_height(), $design.1, $design),
            maximum_height: selectors::sized(theme().window().maximum_height(), $design.1, $design),
            elements: $elements,
        }
    };
}
pub(super) use minimap_window;

/// UIMinimapZoomWnd OnDraw 0x5927E0 and its buttons (OnCreate 0x587EE0). The minimap itself is drawn under the windows
/// (render.rs), so the window draws only the cell text and the buttons.
struct ZoomView {
    pending: Pending,
    /// MSI 2855 .. 2859.
    tooltips: [String; 5],
}

impl Element<ClientState> for ZoomView {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        fill_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let mut paint = Paint::new(layout, layout_info.area);
        // " %d  %d" (0xD2193C) of the player cell, black at (19, 128) then white at (20, 128).
        if let Some(player) = state.get(&client_state().entities()).first() {
            let cell = player.get_tile_position();
            let path = client_state().minimap();
            let minimap = state.get(&path);
            let (x, y) = minimap.draw_override.as_ref().map_or((cell.x, cell.y), |over| (over.x, over.y));
            let text = format!(" {x}  {y}");
            paint.text(&text, 19.0, 128.0, 100.0, Color::BLACK);
            paint.text(&text, 20.0, 128.0, 100.0, Color::WHITE);
        }
        // [0x11399F0]: the Command List setting "/minimap" (0x781030).
        if !state.get(&client_state().game_settings()).command("/minimap") {
            return;
        }
        let buttons = [
            ("minimap\\i_object", 1.0, MinimapInput::ToggleInfo),
            ("minimap\\i_plus", 128.0 - 55.0, MinimapInput::ZoomIn),
            ("minimap\\i_minus", 128.0 - 41.0, MinimapInput::ZoomOut),
            ("minimap\\i_mini", 128.0 - 27.0, MinimapInput::ToggleBigMap),
            ("minimap\\i_viewon", 128.0 - 13.0, MinimapInput::ToggleWorldMap),
        ];
        for ((base, x, event), tooltip) in buttons.into_iter().zip(&self.tooltips) {
            paint.button(&self.pending, base, x, 128.0, input(event), Some(tooltip));
        }
    }
}

pub struct ZoomWindow {
    pub tooltips: [String; 5],
}

impl CustomWindow<ClientState> for ZoomWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::MinimapZoom)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let view = ZoomView {
            pending: Pending::default(),
            tooltips: self.tooltips,
        };
        let elements = fixed_layout! {
            width: ZOOM_DESIGN.0,
            height: ZOOM_DESIGN.1,
            scale: selectors::scale_selector(ZOOM_DESIGN),
            children: (at(0.0, 0.0, ZOOM_DESIGN.0, ZOOM_DESIGN.1, view),),
        };
        minimap_window!("Minimap", Self::window_class(), recipe::LOADING, ZOOM_DESIGN, (elements,))
    }
}

/// A click on the map area in memo mode (0xA76B40): the window point minus 6 and the screen mouse.
#[derive(Default)]
struct MemoClickHandler(Cell<(i32, i32, f32, f32)>);

impl ClickHandler<ClientState> for MemoClickHandler {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let (x, y, left, top) = self.0.get();
        queue.queue(input(MinimapInput::MemoClick { x, y, left, top }));
    }
}

/// The texts of the big minimap.
pub struct BigMapTexts {
    /// Display name of the map (mapNameTable via 0x8540D0).
    pub display: String,
    /// MSI 2741.
    pub close: String,
    /// MSI 2742 / 2744 / 2746.
    pub labels: [String; 3],
    /// MSI 2743 / 2745 / 2747.
    pub label_tips: [String; 3],
    /// MSI 2748 / 2749 / 2750 / 2752.
    pub memo: String,
    pub boss: String,
    pub player: String,
    pub quest: String,
}

/// UIMiniMapWnd OnDraw 0xA76890 and its controls (OnCreate 0xA76400).
struct BigMapView<M, E> {
    pending: Pending,
    memo_click: MemoClickHandler,
    texts: BigMapTexts,
    minimap: M,
    entities: E,
}

impl<M: Path<ClientState, MinimapState>, E: Path<ClientState, Vec<Entity>>> Element<ClientState> for BigMapView<M, E> {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        fill_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let (w, h) = BIG_DESIGN;
        let minimap: &'a MinimapState = state.get(&self.minimap);
        let player = state.get(&self.entities).first();
        let own_id = player.map_or(0, |player| player.get_entity_id().0);
        let cell = player.map_or((0, 0), |player| {
            let cell = player.get_tile_position();
            (cell.x, cell.y)
        });
        let mut paint = Paint::new(layout, layout_info.area);

        // OnDraw 0xA76890: title bar (17 high), body 0x5793C0(17, w), bottom bar 0x579790(1, w, 1), the map area
        // (2, 19, 512, 512) 0xFFAAAAAA, map\<map>.bmp at (2, 19) and, only when it loaded, every channel of the area
        // lowered by 50 (surface slot 0x38 0x4D2E30).
        let title = format!("{} ( {} ) {} {}", self.texts.display, minimap.map, cell.0, cell.1);
        paint.title_bar(&self.pending, w, &title, Some((input(MinimapInput::ToggleBigMap), &self.texts.close)));
        paint.body(17.0, w, h);
        paint.footer(1, w, h);
        paint.rect(2.0, 19.0, 512.0, 512.0, Color::rgb_u8(0xAA, 0xAA, 0xAA));
        if let Some(texture) = super::render::ui_texture_darkened(&format!("map\\{}.bmp", minimap.map), 50) {
            let size = texture.get_size();
            let area = paint.area(2.0, 19.0, size.width as f32, size.height as f32);
            paint.layout.add_texture(area, texture, Color::WHITE, false);
        }

        let (scale, offset_x, offset_y) = big_map_transform(minimap.width, minimap.height);
        let point = |x: f32, y: f32, half: f32| (x * scale - half + offset_x, offset_y - (y * scale + half));

        // Memo mode: a click inside (2 .. w - 2, 19 .. h - 19) places a point (0xA76B40); controls on top win.
        if minimap.memo_mode && paint.hovered(2.0, 19.0, w - 4.0, h - 38.0) {
            let mouse = paint.layout.get_mouse_position();
            let (x, y) = ((mouse.left - paint.origin.left) / paint.scale, (mouse.top - paint.origin.top) / paint.scale);
            let memo = paint.layout.to_interface_position(mouse);
            self.memo_click.0.set((((x - 6.0) as i32).max(0), (y - 6.0) as i32, memo.left, memo.top));
            paint.layout.register_click_handler(MouseButton::Left, &self.memo_click);
        }

        let entries: &'a [super::data::TownEntry] = game_files()
            .and_then(|loader| super::data::town_info(&loader).get(&minimap.map.to_lowercase()))
            .map_or(&[], |entries| entries.as_slice());
        // Warp points (towninfo type 8): minimap\warp.bmp 16x16 at the point - 8.
        for entry in entries.iter().filter(|entry| entry.kind == 8) {
            let (x, y) = point(entry.x as f32, entry.y as f32, 8.0);
            paint.image_sized("minimap\\warp.bmp", x, y, 16.0, 16.0);
        }
        // Guild / party points (check box 0x16D): guild.bmp and party.bmp 12x12 at the point - 6.
        if minimap.show_member {
            for member in state.get(&client_state().guild().members()) {
                if let Some((x, y)) = member.map_position.filter(|_| member.online && member.account_id != own_id) {
                    let (x, y) = point(f32::from(x), f32::from(y), 6.0);
                    paint.image_sized("minimap\\guild.bmp", x, y, 12.0, 12.0);
                }
            }
            for member in state.get(&client_state().party().members()) {
                if let Some((x, y)) = member.position.filter(|_| member.online && member.account_id != own_id) {
                    let (x, y) = point(f32::from(x), f32::from(y), 6.0);
                    paint.image_sized("minimap\\party.bmp", x, y, 12.0, 12.0);
                }
            }
        }
        // Towninfo buttons (check box 0xBA, 0xA75960): the type image at the point - 6, tooltip = name, a click
        // navigates there (0xA77507).
        if minimap.show_npc {
            let icons = &super::exe_table::table().town_icons;
            for entry in entries.iter().filter(|entry| entry.kind < 8) {
                let Some(texture) = icons.get(entry.kind as usize).and_then(|path| texture(path)) else { continue };
                let (x, y) = point(entry.x as f32, entry.y as f32, 6.0);
                let size = texture.get_size();
                let event = input(MinimapInput::NavigateTo { x: entry.x as u16, y: entry.y as u16 });
                paint.click(&self.pending, x, y, size.width as f32, size.height as f32, event, Some(entry.name.as_str()));
                let area = paint.area(x, y, size.width as f32, size.height as f32);
                paint.layout.add_texture(area, texture, Color::WHITE, false);
            }
        }
        // Quest buttons (check box 0x161, 0xA77602): minimap\Quest_<effect>_<n>.bmp, MSI 2752.
        if minimap.show_quest {
            for mark in minimap.quest_marks.values().filter(|mark| mark.x >= 0 && mark.color != 0) {
                let (x, y) = point(mark.x as f32, mark.y as f32, 6.0);
                let event = input(MinimapInput::NavigateTo { x: mark.x as u16, y: mark.y as u16 });
                paint.button(&self.pending, &format!("minimap\\quest_{}", mark.effect), x, y, event, Some(&self.texts.quest));
            }
        }
        // Player 0xA76663: a sprite button (0x522180, id 0xC0, tooltip MSI 2750) of the own head act / spr
        // ("\머리통\..." 0xB1BB60), action 0 frame 0, sized to the first spr image, moved by 0x1D9 to the point - 13;
        // its OnDraw 0x52E020 centres layer 0 in the control. Without a head sprite it is 2 x 2 at (-100, -100).
        if let Some(head) = player.and_then(|player| {
            let data = player.get_common().animation_data.as_ref()?;
            let index = data.loaded_parts.iter().position(|part| part.starts_with("Head|"))?;
            data.animation_pair.get(index)
        }) && let Some(first) = head.sprites.textures.first()
        {
            let (x, y) = point(f32::from(cell.0), f32::from(cell.1), 13.0);
            let size = first.get_size();
            let (width, height) = (size.width as f32, size.height as f32);
            paint.tooltip(x, y, width, height, &self.texts.player);
            let area = paint.area(x, y, width, height);
            let scale = paint.scale;
            paint.layout.add_sprite_cell_frame(area, &head.actions, &head.sprites, 0, 0, Color::WHITE, scale);
        }
        // Boss: minimap\boss at the point - 12, tooltip MSI 2749.
        if let Some((x, y)) = minimap.boss {
            let (x, y) = point(x as f32, y as f32, 12.0);
            if let Some((width, height)) = paint.image("minimap\\boss_1.bmp", x, y) {
                paint.tooltip(x, y, width, height, &self.texts.boss);
            }
        }
        // Memo points: minimap\memopoint at the stored window point, tooltip = text; a click asks MSI 2751.
        for (index, memo) in minimap.memo_points.iter().enumerate() {
            let event = input(MinimapInput::MemoPointClick { index });
            paint.button(&self.pending, "minimap\\memopoint", memo.x as f32, memo.y as f32, event, Some(memo.text.as_str()));
        }

        // Check boxes at y h - 19 and the memo button (w - 120, h - 23).
        let checks = [
            (20.0, minimap.show_quest, MinimapInput::ToggleQuest),
            (120.0, minimap.show_npc, MinimapInput::ToggleNpc),
            (220.0, minimap.show_member, MinimapInput::ToggleMember),
        ];
        for (index, (x, checked, event)) in checks.into_iter().enumerate() {
            paint.checkbox(&self.pending, x, h - 19.0, checked, &self.texts.labels[index], input(event), &self.texts.label_tips[index]);
        }
        paint.button(&self.pending, "minimap\\memo_ready", w - 120.0, h - 23.0, input(MinimapInput::MemoMode), Some(&self.texts.memo));
    }
}

pub struct BigMapWindow {
    pub texts: BigMapTexts,
}

impl CustomWindow<ClientState> for BigMapWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::MinimapBig)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let view = BigMapView {
            pending: Pending::default(),
            memo_click: MemoClickHandler::default(),
            texts: self.texts,
            minimap: client_state().minimap(),
            entities: client_state().entities(),
        };
        let elements = fixed_layout! {
            width: BIG_DESIGN.0,
            height: BIG_DESIGN.1,
            scale: selectors::scale_selector(BIG_DESIGN),
            children: (at(0.0, 0.0, BIG_DESIGN.0, BIG_DESIGN.1, view),),
        };
        minimap_window!("Minimap", Self::window_class(), BIG_FRAME, BIG_DESIGN, (elements,))
    }
}

/// Focus id of the memo edit box.
pub struct MemoField;

/// The memo window body: title bar (MSI 2755), white body, the edit colours and OK minimap\memo_ok at (205, 19)
/// (id 0xB0, MSI 2754).
struct MemoView {
    pending: Pending,
    title: String,
    ok: String,
}

impl Element<ClientState> for MemoView {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        fill_area(resolvers)
    }

    fn lay_out<'a>(&'a self, _: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let (w, h) = MEMO_DESIGN;
        let mut paint = Paint::new(layout, layout_info.area);
        // OnDraw 0xA76860: the whole window cleared white (0xA8D880(-1)), then the title bar (MSI 2755); no frame. The
        // edit 0x521EA0 (OnCreate 0xA76290, OnDraw 0x52D670): (0, 0, 200, 18) in the border RGB(200, 100, 100), then
        // (1, 1, 198, 16) in the fill RGB(232, 232, 232).
        paint.rect(0.0, 0.0, w, h, Color::WHITE);
        paint.title_bar(&self.pending, w, &self.title, None);
        paint.rect(5.0, 19.0, 200.0, 18.0, Color::rgb_u8(200, 100, 100));
        paint.rect(6.0, 20.0, 198.0, 16.0, Color::rgb_u8(232, 232, 232));
        paint.button(&self.pending, "minimap\\memo_ok", 205.0, 19.0, input(MinimapInput::MemoOk), Some(&self.ok));
    }
}

/// Memo window 0x112 (0x63AD59): edit 200x18 at (5, 19) (max 20, starts with MSI 2753), OK / Enter stores the point.
pub struct MemoWindow {
    pub title: String,
    pub ok: String,
}

impl CustomWindow<ClientState> for MemoWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::MinimapMemo)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let text = client_state().minimap().memo_text();
        let enter = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(input(MinimapInput::MemoOk));
        let view = MemoView {
            pending: Pending::default(),
            title: self.title,
            ok: self.ok,
        };
        let elements = fixed_layout! {
            width: MEMO_DESIGN.0,
            height: MEMO_DESIGN.1,
            scale: selectors::scale_selector(MEMO_DESIGN),
            children: (
                at(0.0, 0.0, MEMO_DESIGN.0, MEMO_DESIGN.1, view),
                at(5.0, 19.0, 200.0, 18.0, skin_text_box!(text, DefaultHandler::<_, _, 20>::new(text, enter), MemoField, false, "")),
            ),
        };
        minimap_window!("Memo", Self::window_class(), MEMO_FRAME, MEMO_DESIGN, (elements,))
    }
}

/// The delete question of a memo point: the shared type 2 yes / no box 0x62E260 (MSI 2751, "Message", 280x120, yes 0xB3
/// / cancel 0xB4), the same box as the party and vending questions; no win_msgbox art.
pub struct MemoDeleteWindow {
    pub text: String,
}

impl CustomWindow<ClientState> for MemoDeleteWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::MinimapMemoDelete)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        crate::features::party::windows::message_box(
            self.text,
            Self::window_class(),
            "Message",
            input(MinimapInput::MemoDelete { confirm: true }),
            input(MinimapInput::MemoDelete { confirm: false }),
        )
    }
}

/// UIChooseWarpWnd (0x582ED0): title MSI 213 at (12, 9), list (12, 26) 256x65 in F0F0F0.
struct WarpView {
    pending: Pending,
    title: String,
    rows: Vec<String>,
}

impl Element<ClientState> for WarpView {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        fill_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let selected = state.get(&client_state().minimap()).warp_list.as_ref().and_then(|list| list.selected);
        let (w, h) = WARP_DESIGN;
        let mut paint = Paint::new(layout, layout_info.area);
        // 0xA4B8E0: inside the sysbox frame (14, 14, w - 28, h - 28) in colorchip (2, 2) white (0x51D7E0, 0xA8DE00).
        paint.rect(14.0, 14.0, w - 28.0, h - 28.0, Color::WHITE);
        paint.text(&self.title, 12.0, 9.0, 250.0, Color::BLACK);
        // 0x582ED0: the list box (12, 26) 256x65 in RGB(240, 240, 240); row i text black size 12 at (3, 16 i).
        paint.rect(12.0, 26.0, 256.0, 65.0, Color::rgb_u8(240, 240, 240));
        for (row, text) in self.rows.iter().enumerate().take((65.0 / WARP_ROW) as usize) {
            let top = 26.0 + row as f32 * WARP_ROW;
            if selected == Some(row) {
                paint.rect(12.0, top, 256.0, WARP_ROW - 1.0, WARP_CHOSEN);
            }
            paint.click(&self.pending, 12.0, top, 256.0, WARP_ROW, input(MinimapInput::WarpSelect { row }), None);
            paint.text(text, 15.0, top, 250.0, Color::BLACK);
        }
    }
}

pub struct ChooseWarpWindow {
    pub title: String,
    pub rows: Vec<String>,
}

impl CustomWindow<ClientState> for ChooseWarpWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ChooseWarp)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let ok = input(MinimapInput::WarpOk);
        let cancel = input(MinimapInput::WarpCancel);
        let view = WarpView {
            pending: Pending::default(),
            title: self.title,
            rows: self.rows,
        };
        // OK (w - 92, h - 24), Cancel (w - 46, h - 24).
        let elements = fixed_layout! {
            width: WARP_DESIGN.0,
            height: WARP_DESIGN.1,
            scale: selectors::scale_selector(WARP_DESIGN),
            children: (
                at(0.0, 0.0, 280.0, 120.0, view),
                at(188.0, 96.0, 42.0, 20.0, skin_button! { recipe: "ok", event: ok }),
                at(234.0, 96.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel }),
            ),
        };
        // OnDraw 0x5902A0 draws the sysbox frame 0xA4B8E0 (sysbox_lu / mu / ru / lm / rm / ld / md / rd), main's INPUT recipe.
        minimap_window!("Warp", Self::window_class(), recipe::INPUT, WARP_DESIGN, (elements,))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placements() {
        assert_eq!(choose_warp_position((1024.0, 768.0)), ScreenPosition { left: 392.0, top: 480.0 });
        // 0xA76464: a wide map is centred vertically.
        assert_eq!(big_map_transform(400, 200), (1.28, 2.0, 531.0 - 128.0));
        assert_eq!(big_map_transform(200, 400), (1.28, 2.0 + 128.0, 531.0));
    }
}
