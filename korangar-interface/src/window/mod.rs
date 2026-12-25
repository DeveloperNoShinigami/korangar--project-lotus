mod anchor;
pub mod store;

use std::marker::PhantomData;

pub use anchor::{Anchor, AnchorPoint};
pub use interface_macros::StateWindow;
use rust_state::{Path, RustState, Selector, State};
use store::WindowStore;

use crate::MouseMode;
use crate::application::{Application, CornerDiameter, Position, ShadowPadding, Size};
use crate::element::Element;
use crate::element::id::ElementIdGenerator;
use crate::element::store::ElementStore;
use crate::event::{ClickHandler, Event};
use crate::layout::alignment::{HorizontalAlignment, VerticalAlignment};
use crate::layout::area::Area;
use crate::layout::{MouseButton, ResizeMode, Resolver, WindowLayout};
use crate::prelude::EventQueue;
use crate::theme::{ThemePathGetter, theme};

mod private {
    /// Sealed trait to avoid outside implementations of
    /// [`Window`](super::Window).
    pub trait Sealed {}
}

/// This trait is only used to abstract over [`WindowInternal`] and it's
/// generics and is not supposed to be implemented outised this crate.
pub trait Window<App: Application>: private::Sealed {
    /// Get the window class of the window (if any).
    fn get_class(&self) -> Option<App::WindowClass>;

    /// Get the window theme.
    fn get_theme_type(&self) -> App::ThemeType;

    /// Returns if the window is closable or not.
    fn is_closable(&self, state: &State<App>) -> bool;

    /// Create the layout info for the window.
    #[allow(private_interfaces)]
    fn create_layout_info(
        &mut self,
        state: &State<App>,
        store: &mut WindowStore,
        data: &mut WindowData<App>,
        generator: &mut ElementIdGenerator,
        text_layouter: &App::TextLayouter,
        window_size: App::Size,
        interface_scaling: f32,
    ) -> DisplayInformation;

    /// Lay out the window.
    #[allow(private_interfaces)]
    fn lay_out<'a>(&'a self, state: &'a State<App>, store: &'a WindowStore, data: &'a WindowData<App>, layout: &mut WindowLayout<'a, App>);
}

/// An application specific custom window.
///
/// Can be passed to [`open_window`](crate::Interface::open_window).
pub trait CustomWindow<App>
where
    App: Application,
{
    /// Return the window class of the window (if any).
    fn window_class() -> Option<App::WindowClass> {
        None
    }

    /// Convert to a real window.
    fn to_window<'a>(self) -> impl Window<App> + 'a;
}

/// A window for inspecting a part of the application state.
///
/// Can be passed to [`open_state_window`](crate::Interface::open_state_window).
///
/// Implementing this trait is generally discouraged, see [`CustomWindow`] for
/// custom windows.
pub trait StateWindow<App>
where
    App: Application,
{
    /// Return the window class of the window (if any).
    fn window_class() -> Option<App::WindowClass> {
        None
    }

    /// Create a new immutable inspector window of the state.
    fn to_window<'a>(self_path: impl Path<App, Self>) -> impl Window<App> + 'a;

    /// Create a new mutable inspector window of the state.
    fn to_window_mut<'a>(self_path: impl Path<App, Self>) -> impl Window<App> + 'a;
}

/// How the frame (background, title bar, buttons) of a window is drawn.
///
/// `Flat` is the default frame from the [`WindowTheme`]. `Custom` hands the frame to the application (see
/// [`Application::custom_frame_geometry`] and [`Application::draw_custom_frame`]); the number selects the application
/// defined frame recipe. A window without a custom frame behaves exactly as before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WindowFrame {
    #[default]
    Flat,
    Custom(u32),
}

/// The hit areas of a custom window frame, computed by the application. All areas are window space pixels.
#[derive(Clone, Copy, Debug)]
pub struct CustomFrameGeometry {
    /// Dragging the window by this area moves it.
    pub drag_area: Area,
    /// Clicking this area closes the window (only used when the window is closable).
    pub close_area: Option<Area>,
    /// Dragging this area resizes a resizable window (`None`: 13 x 13 pixels in the bottom right corner).
    pub resize_area: Option<Area>,
}

/// What the application needs to draw a custom window frame.
pub struct CustomFrameDraw<'a> {
    /// The full area of the window (title bar included).
    pub area: Area,
    /// The window title.
    pub title: &'a str,
    pub geometry: CustomFrameGeometry,
    pub title_hovered: bool,
    pub close_hovered: bool,
    pub closable: bool,
    pub resizable: bool,
}

#[derive(RustState)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct WindowTheme<App>
where
    App: Application,
{
    pub title_color: App::Color,
    pub hovered_title_color: App::Color,
    pub background_color: App::Color,
    pub highlight_color: App::Color,
    pub shadow_color: App::Color,
    pub shadow_padding: App::ShadowPadding,
    pub gaps: f32,
    pub border: f32,
    pub corner_diameter: App::CornerDiameter,
    pub close_button_size: App::Size,
    pub close_button_corner_diameter: App::CornerDiameter,
    pub minimum_width: f32,
    pub maximum_width: f32,
    pub minimum_height: f32,
    pub maximum_height: f32,
    pub title_height: f32,
    pub title_gap: f32,
    pub font_size: App::FontSize,
    pub horizontal_alignment: HorizontalAlignment,
    pub vertical_alignment: VerticalAlignment,
    pub overflow_behavior: App::OverflowBehavior,
    pub anchor_color: App::Color,
    pub closest_anchor_color: App::Color,
}

pub struct WindowData<App>
where
    App: Application,
{
    pub id: u64,
    pub anchor: Anchor<App>,
    pub size: App::Size,
    /// Offset applied when the anchor is initialized (cascaded windows of one class).
    pub cascade: f32,
    /// Top left corner a new window is put at instead of its saved or default place (taken by the first layout).
    pub place: Option<App::Position>,
    /// Added to the position by the first move of a window opened with `Interface::open_window_dragged`.
    pub shift: Option<App::Position>,
    /// The anchor and size came from the window cache: the first layout asks
    /// [`Application::saved_window_valid`] whether to keep them.
    pub validate: bool,
    /// `size` is the one the caller asked for (`Interface::open_window_at_sized`): the first layout keeps it (clamped to the
    /// limits of the window) instead of the application's default size.
    pub keep_size: bool,
    /// The scaling and the screen size (screen pixels) a default placed window was initialized with. While it is set
    /// the window has not been moved: a change of the scaling places it again like a new window of that scaling would
    /// be (a window pinned to a screen edge or at a fraction of the screen keeps that place), on the screen it started on.
    pub default_placed: Option<(f32, App::Size)>,
}

pub(crate) struct DisplayInformation {
    pub real_area: Area,
    pub display_height: f32,
    /// The interface scaling of the layout `real_area` is from.
    pub scaling: f32,
}

pub struct WindowLayoutInfoSet<T> {
    area: Area,
    title_area: Area,
    children: T,
}

struct ResizeClickHandler {
    window_id: u64,
    resize_mode: ResizeMode,
}

impl ResizeClickHandler {
    fn new(resize_mode: ResizeMode) -> Self {
        Self { window_id: 0, resize_mode }
    }

    fn update(&mut self, window_id: u64) {
        self.window_id = window_id;
    }
}

impl<App: Application> ClickHandler<App> for ResizeClickHandler {
    fn handle_click(&self, _: &State<App>, queue: &mut EventQueue<App>) {
        let Self { window_id, resize_mode } = *self;

        queue.queue(Event::SetMouseMode {
            mouse_mode: MouseMode::ResizingWindow { resize_mode, window_id },
        });
    }
}

#[derive(Default)]
struct MoveClickHandler {
    window_id: u64,
}

impl MoveClickHandler {
    fn update(&mut self, window_id: u64) {
        self.window_id = window_id;
    }
}

impl<App: Application> ClickHandler<App> for MoveClickHandler {
    fn handle_click(&self, _: &State<App>, queue: &mut EventQueue<App>) {
        queue.queue(Event::SetMouseMode {
            mouse_mode: MouseMode::MovingWindow { window_id: self.window_id },
        });
    }
}

#[derive(Default)]
struct CloseClickHandler {
    window_id: u64,
}

impl CloseClickHandler {
    fn update(&mut self, window_id: u64) {
        self.window_id = window_id;
    }
}

impl<App: Application> ClickHandler<App> for CloseClickHandler {
    fn handle_click(&self, _: &State<App>, queue: &mut EventQueue<App>) {
        queue.queue(Event::CloseWindow { window_id: self.window_id });
    }
}

pub struct WindowInternal<App, Title, A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, Elements>
where
    App: Application,
    Elements: Element<App>,
{
    title_marker: PhantomData<Title>,
    title: A,
    title_color: B,
    hovered_title_color: C,
    background_color: D,
    highlight_color: E,
    shadow_color: F,
    shadow_padding: G,
    title_height: H,
    title_gap: I,
    font_size: J,
    gaps: K,
    border: L,
    corner_diameter: M,
    closable: N,
    resizable: O,
    close_button_size: P,
    close_button_corner_diameter: Q,
    minimum_width: R,
    maximum_width: S,
    minimum_height: T,
    maximum_height: U,
    theme: App::ThemeType,
    class: Option<App::WindowClass>,
    frame: V,
    elements: Elements,
    // HACK: This is a bit ugly since all of these store the window_id. Ideally, we would be able
    // to inject some data into the click action instead.
    close_click_action: CloseClickHandler,
    move_click_action: MoveClickHandler,
    horizontal_resize_click_action: ResizeClickHandler,
    vertical_resize_click_action: ResizeClickHandler,
    resize_click_action: ResizeClickHandler,
    layout_info: Option<WindowLayoutInfoSet<<Elements as Element<App>>::LayoutInfo>>,
}

impl<App, Title, A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, Elements>
    WindowInternal<App, Title, A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, Elements>
where
    App: Application,
    Elements: Element<App>,
{
    #[allow(clippy::too_many_arguments)]
    pub fn component_new(
        title: A,
        title_color: B,
        hovered_title_color: C,
        background_color: D,
        highlight_color: E,
        shadow_color: F,
        shadow_padding: G,
        title_height: H,
        title_gap: I,
        font_size: J,
        gaps: K,
        border: L,
        corner_diameter: M,
        closable: N,
        resizable: O,
        close_button_size: P,
        close_button_corner_diameter: Q,
        minimum_width: R,
        maximum_width: S,
        minimum_height: T,
        maximum_height: U,
        theme: App::ThemeType,
        class: Option<App::WindowClass>,
        frame: V,
        elements: Elements,
    ) -> Self {
        Self {
            title_marker: PhantomData,
            title,
            title_color,
            hovered_title_color,
            background_color,
            highlight_color,
            shadow_color,
            shadow_padding,
            title_height,
            title_gap,
            font_size,
            gaps,
            border,
            corner_diameter,
            closable,
            resizable,
            close_button_size,
            close_button_corner_diameter,
            minimum_width,
            maximum_width,
            minimum_height,
            maximum_height,
            theme,
            class,
            frame,
            elements,
            close_click_action: CloseClickHandler::default(),
            move_click_action: MoveClickHandler::default(),
            horizontal_resize_click_action: ResizeClickHandler::new(ResizeMode::Horizontal),
            vertical_resize_click_action: ResizeClickHandler::new(ResizeMode::Vertical),
            resize_click_action: ResizeClickHandler::new(ResizeMode::Both),
            layout_info: None,
        }
    }
}

impl<App, Title, A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, Elements> private::Sealed
    for WindowInternal<App, Title, A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, Elements>
where
    App: Application,
    Elements: Element<App>,
{
}

impl<App, Title, A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, Elements> Window<App>
    for WindowInternal<App, Title, A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, Elements>
where
    App: Application,
    Title: AsRef<str>,
    A: Selector<App, Title>,
    B: Selector<App, App::Color>,
    C: Selector<App, App::Color>,
    D: Selector<App, App::Color>,
    E: Selector<App, App::Color>,
    F: Selector<App, App::Color>,
    G: Selector<App, App::ShadowPadding>,
    H: Selector<App, f32>,
    I: Selector<App, f32>,
    J: Selector<App, App::FontSize>,
    K: Selector<App, f32>,
    L: Selector<App, f32>,
    M: Selector<App, App::CornerDiameter>,
    N: Selector<App, bool>,
    O: Selector<App, bool>,
    P: Selector<App, App::Size>,
    Q: Selector<App, App::CornerDiameter>,
    R: Selector<App, f32>,
    S: Selector<App, f32>,
    T: Selector<App, f32>,
    U: Selector<App, f32>,
    V: Selector<App, WindowFrame>,
    Elements: Element<App>,
    <Elements as Element<App>>::LayoutInfo: 'static,
{
    fn get_class(&self) -> Option<App::WindowClass> {
        self.class
    }

    fn get_theme_type(&self) -> <App as Application>::ThemeType {
        self.theme
    }

    fn is_closable(&self, state: &State<App>) -> bool {
        *state.get(&self.closable)
    }

    #[allow(private_interfaces)]
    fn create_layout_info(
        &mut self,
        state: &State<App>,
        store: &mut WindowStore,
        data: &mut WindowData<App>,
        generator: &mut ElementIdGenerator,
        text_layouter: &App::TextLayouter,
        window_size: App::Size,
        interface_scaling: f32,
    ) -> DisplayInformation {
        self.close_click_action.update(data.id);
        self.move_click_action.update(data.id);
        self.horizontal_resize_click_action.update(data.id);
        self.vertical_resize_click_action.update(data.id);
        self.resize_click_action.update(data.id);

        let store = store.get_or_create_from_window_id(data.id, generator);

        App::set_current_theme_type(self.theme);

        let title_height = *state.get(&self.title_height);
        let title_gap = *state.get(&self.title_gap);

        let minimum_width = *state.get(&self.minimum_width);
        let maximum_width = *state.get(&self.maximum_width);
        let minimum_height = *state.get(&self.minimum_height);
        let maximum_height = *state.get(&self.maximum_height);

        let default_size = self.class.and_then(|class| App::default_window_size(state, class));
        // A further window of an open class starts with the cache's never-resized size (0 wide): it opens at the default too.
        // A cached size is kept even when the window was never moved (its cached anchor is still initializing).
        if !data.keep_size
            && ((data.anchor.is_initializing() && !data.validate) || data.place.is_some() || data.size.width() == 0.0)
            && let Some((width, height)) = default_size
        {
            data.size = App::Size::new(width, height);
        }

        let mut adjusted_size = App::Size::new(
            data.size.width().min(maximum_width).max(minimum_width),
            data.size.height().min(maximum_height).max(minimum_height),
        );

        let unresized = default_size.is_some_and(|(width, height)| adjusted_size.width() == width && adjusted_size.height() == height);
        if let Some(step) = self.class.and_then(|class| App::window_size_step(state, class)).filter(|step| *step > 0.0 && !unresized) {
            let snap = |size: f32, minimum: f32| minimum + ((size - minimum) / step + 1e-3).floor() * step;
            adjusted_size = App::Size::new(
                snap(adjusted_size.width(), minimum_width),
                snap(adjusted_size.height(), minimum_height),
            );
        }

        // Placement works in interface pixels: the screen of the interface is the screen divided by the interface scaling,
        // window sizes are in interface pixels and positions (the window's top left) in screen pixels.
        let interface_screen = App::Size::new(window_size.width() / interface_scaling, window_size.height() / interface_scaling);

        // A saved place the application rejects opens at the defaults. The original saves the size the window shows, so
        // the check sees the clamped and snapped size, not the raw size a resize drag accumulated in the cache.
        if std::mem::take(&mut data.validate)
            && !data.anchor.is_initializing()
            && let Some(class) = self.class
            && !{
                let saved = data.anchor.to_position(window_size, interface_scaling);
                let saved = App::Position::new(saved.left() / interface_scaling, saved.top() / interface_scaling);
                App::saved_window_valid(state, class, saved, adjusted_size, interface_screen)
            }
        {
            data.anchor = Anchor::default();
            data.size = match default_size {
                Some((width, height)) => App::Size::new(width, height),
                None => App::Size::new(0.0, f32::MAX),
            };
            adjusted_size = App::Size::new(
                data.size.width().min(maximum_width).max(minimum_width),
                data.size.height().min(maximum_height).max(minimum_height),
            );
        }

        // A default placed window that was not moved is placed again when the scaling changes, on the screen it was
        // first placed on (a resolution change keeps its offset from the center like before).
        let mut placed_on = window_size;
        if let Some((scaling, screen)) = data.default_placed
            && scaling != interface_scaling
            && data.place.is_none()
        {
            data.anchor = Anchor::default();
            placed_on = screen;
        }
        if data.anchor.is_initializing() {
            let screen = App::Size::new(placed_on.width() / interface_scaling, placed_on.height() / interface_scaling);
            let top = self.class.and_then(|class| App::default_window_top(state, class, screen, adjusted_size));
            let left = self.class.and_then(|class| App::default_window_left(state, class, screen, adjusted_size));
            let position = top.map(|(position_left, top)| (position_left.or(left), top));
            data.anchor.initialize(placed_on, adjusted_size, position, interface_scaling);
            data.anchor.shift(data.cascade);
            data.default_placed = Some((interface_scaling, placed_on));
        }
        if let Some(position) = data.place.take() {
            // `position` is in interface pixels like the areas of `Interface::windows_info`.
            let position = App::Position::new(position.left() * interface_scaling, position.top() * interface_scaling);
            let scaled_size = App::Size::new(adjusted_size.width() * interface_scaling, adjusted_size.height() * interface_scaling);
            data.anchor.update(window_size, position, scaled_size, interface_scaling);
            data.default_placed = None;
        }

        // Adjust position (a window pinned to the bottom edge keeps its bottom there when its height changes).
        let pinned_left = self.class.and_then(|class| App::pinned_window_left(state, class));
        let real_position = if let Some(left) = pinned_left {
            App::Position::new(left * interface_scaling, window_size.height() - adjusted_size.height() * interface_scaling)
        } else {
            let anchor_position = data.anchor.to_position(window_size, interface_scaling);
            let width = adjusted_size.width() * interface_scaling;
            let half_width = width / 2.0;

            let mut left = anchor_position.left().max(-half_width).min(window_size.width() - half_width);
            let mut top = anchor_position.top().max(0.0).min(window_size.height() - title_height * interface_scaling);

            // ponytail: at a scaling other than 1 a window that fits the screen is kept fully on it (saved places from
            // another scaling), at 1 the original clamp above stays. The height is the one of the last layout.
            if interface_scaling != 1.0 {
                if width <= window_size.width() {
                    left = left.max(0.0).min(window_size.width() - width);
                }
                if let Some(info) = &self.layout_info {
                    let height = info.area.height * interface_scaling;
                    if height <= window_size.height() {
                        top = top.max(0.0).min(window_size.height() - height);
                    }
                }
            }

            App::Position::new(left, top)
        };

        let available_area = Area {
            left: real_position.left(),
            top: real_position.top(),
            width: adjusted_size.width(),
            height: adjusted_size.height(),
        };

        let mut resolver = Resolver::new(available_area, 0.0, text_layouter);

        let title_area = resolver.with_height(title_height);

        let (area, children) = resolver.with_derived_borderless(*state.get(&self.gaps), *state.get(&self.border), title_gap, |resolver| {
            self.elements.create_layout_info(state, store, resolver)
        });

        let area = Area {
            left: title_area.left,
            top: title_area.top,
            width: title_area.width,
            height: (title_area.height + area.height).min(maximum_height).max(minimum_height),
        };

        self.layout_info = Some(WindowLayoutInfoSet {
            area,
            title_area,
            children,
        });

        let display_height = area.height;

        DisplayInformation {
            real_area: area,
            display_height,
            scaling: interface_scaling,
        }
    }

    #[cfg_attr(feature = "debug", korangar_debug::profile)]
    #[allow(private_interfaces)]
    fn lay_out<'a>(&'a self, state: &'a State<App>, store: &'a WindowStore, data: &'a WindowData<App>, layout: &mut WindowLayout<'a, App>) {
        let store = store.get_from_window_id(data.id);
        let layout_info = self.layout_info.as_ref().expect("no layout present");

        App::set_current_theme_type(self.theme);

        if layout_info.area.check().dont_mark().run(layout) {
            layout.set_hovered();
        }

        // Custom frame: the application provides the hit areas and draws the frame. Anything else is the flat frame below.
        if let WindowFrame::Custom(recipe) = *state.get(&self.frame) {
            let closable = *state.get(&self.closable);

            if let Some(geometry) = App::custom_frame_geometry(state, recipe, layout_info.area, closable) {
                let close_hovered = match (closable, geometry.close_area) {
                    (true, Some(close_area)) => {
                        let hovered = close_area.check().run(layout);

                        if hovered {
                            layout.register_click_handler(MouseButton::Left, &self.close_click_action);
                        }

                        hovered
                    }
                    _ => false,
                };

                // Only windows that can actually be resized get the (bottom right) resize area.
                let horizontal_resize_available = *state.get(&self.minimum_width) != *state.get(&self.maximum_width);
                let vertical_resize_available = *state.get(&self.resizable);
                if horizontal_resize_available || vertical_resize_available {
                    let resize_area = geometry.resize_area.unwrap_or(Area {
                        left: layout_info.area.left + layout_info.area.width - 13.0,
                        top: layout_info.area.top + layout_info.area.height - 13.0,
                        width: 13.0,
                        height: 13.0,
                    });

                    if resize_area.check().run(layout) {
                        match (horizontal_resize_available, vertical_resize_available) {
                            (true, true) => layout.register_click_handler(MouseButton::Left, &self.resize_click_action),
                            (true, false) => layout.register_click_handler(MouseButton::Left, &self.horizontal_resize_click_action),
                            _ => layout.register_click_handler(MouseButton::Left, &self.vertical_resize_click_action),
                        }
                        layout.set_hovered();
                    }
                }

                layout.with_clip(layout_info.area, |layout| {
                    layout.with_layer(|layout| {
                        self.elements
                            .lay_out(state, ElementStore::new(store, data.id), &layout_info.children, layout);
                    });
                });

                // The drag area is checked after the elements so that it can cover the whole window (baked
                // front end windows) without taking the clicks of the elements on it.
                let title_hovered = geometry.drag_area.check().run(layout);

                if title_hovered {
                    layout.register_click_handler(MouseButton::Left, &self.move_click_action);
                }

                App::draw_custom_frame(state, recipe, layout, &CustomFrameDraw {
                    area: layout_info.area,
                    title: state.get(&self.title).as_ref(),
                    geometry,
                    title_hovered,
                    close_hovered,
                    closable,
                    resizable: vertical_resize_available || horizontal_resize_available,
                });

                return;
            }
        }

        let close_button = if *state.get(&self.closable) {
            let close_button_size = *state.get(&self.close_button_size);
            let offset = layout_info.title_area.height - close_button_size.height();

            let close_button_area = Area {
                left: layout_info.title_area.left + layout_info.title_area.width - close_button_size.width() - *state.get(&self.border),
                top: layout_info.title_area.top + offset / 2.0,
                width: close_button_size.width(),
                height: layout_info.title_area.height - offset,
            };

            let close_button_color = match close_button_area.check().run(layout) {
                true => {
                    layout.register_click_handler(MouseButton::Left, &self.close_click_action);

                    *state.get(&self.hovered_title_color)
                }
                false => *state.get(&self.title_color),
            };

            Some((close_button_area, close_button_color))
        } else {
            None
        };

        let is_title_hovered = layout_info.title_area.check().run(layout);

        if is_title_hovered {
            layout.register_click_handler(MouseButton::Left, &self.move_click_action);
        }

        let corner_diameter = *state.get(&self.corner_diameter);

        let horizontal_resize_area = Area {
            left: layout_info.area.left + layout_info.area.width - 3.0,
            top: layout_info.area.top + 20.0,
            width: 6.0,
            height: layout_info.area.height - 40.0,
        };
        let vertical_resize_area = Area {
            left: layout_info.area.left + 20.0,
            top: layout_info.area.top + layout_info.area.height - 3.0,
            width: layout_info.area.width - 40.0,
            height: 6.0,
        };

        let radius = corner_diameter.bottom_right() / 2.0;
        let corner_offset = radius - (radius.powi(2) / 2.0).sqrt();
        let resize_area = Area {
            left: layout_info.area.left + layout_info.area.width - corner_offset - 6.0,
            top: layout_info.area.top + layout_info.area.height - corner_offset - 6.0,
            width: 12.0,
            height: 12.0,
        };
        let horizontal_resize_hovered = horizontal_resize_area.check().run(layout);
        let vertical_resize_hovered = vertical_resize_area.check().run(layout);
        let resize_hovered = resize_area.check().run(layout);

        let horizontal_resize_available = *state.get(&self.minimum_width) != *state.get(&self.maximum_width);
        let vertical_resize_availabe = *state.get(&self.resizable);

        if horizontal_resize_hovered && horizontal_resize_available {
            layout.register_click_handler(MouseButton::Left, &self.horizontal_resize_click_action);
            layout.set_hovered();
        } else if vertical_resize_hovered && vertical_resize_availabe {
            layout.register_click_handler(MouseButton::Left, &self.vertical_resize_click_action);
            layout.set_hovered();
        } else if resize_hovered && horizontal_resize_available && vertical_resize_availabe {
            layout.register_click_handler(MouseButton::Left, &self.resize_click_action);
            layout.set_hovered();
        }

        layout.with_clip(layout_info.area, |layout| {
            layout.with_layer(|layout| {
                self.elements
                    .lay_out(state, ElementStore::new(store, data.id), &layout_info.children, layout);
            });
        });

        let title_color = match is_title_hovered {
            true => *state.get(&self.hovered_title_color),
            false => *state.get(&self.title_color),
        };

        layout.add_text(
            layout_info.title_area,
            state.get(&self.title).as_ref(),
            *state.get(&self.font_size),
            title_color,
            *state.get(&self.highlight_color),
            // TODO: Make this configurable in the window.
            *state.get(&theme().window().horizontal_alignment()),
            *state.get(&theme().window().vertical_alignment()),
            *state.get(&theme().window().overflow_behavior()),
        );

        layout.add_rectangle(
            layout_info.area,
            *state.get(&self.corner_diameter),
            *state.get(&self.background_color),
            *state.get(&self.shadow_color),
            *state.get(&self.shadow_padding),
        );

        if horizontal_resize_hovered && horizontal_resize_available
            || matches!(layout.get_mouse_mode(), MouseMode::ResizingWindow {
                resize_mode: ResizeMode::Horizontal,
                window_id,
            } if *window_id == data.id)
        {
            layout.add_rectangle(
                horizontal_resize_area,
                App::CornerDiameter::new(6.0, 6.0, 6.0, 6.0),
                *state.get(&theme().window().closest_anchor_color()),
                // TODO: Properly theme
                *state.get(&theme().window().closest_anchor_color()),
                App::ShadowPadding::none(),
            );
        } else if vertical_resize_hovered && vertical_resize_availabe
            || matches!(layout.get_mouse_mode(), MouseMode::ResizingWindow {
                resize_mode: ResizeMode::Vertical,
                window_id,
            } if *window_id == data.id)
        {
            layout.add_rectangle(
                vertical_resize_area,
                App::CornerDiameter::new(6.0, 6.0, 6.0, 6.0),
                *state.get(&theme().window().closest_anchor_color()),
                // TODO: Properly theme
                *state.get(&theme().window().closest_anchor_color()),
                App::ShadowPadding::none(),
            );
        } else if resize_hovered && horizontal_resize_available && vertical_resize_availabe
            || matches!(layout.get_mouse_mode(), MouseMode::ResizingWindow {
                resize_mode: ResizeMode::Both,
                window_id,
            } if *window_id == data.id)
        {
            layout.add_rectangle(
                resize_area,
                App::CornerDiameter::new(12.0, 12.0, 12.0, 12.0),
                *state.get(&theme().window().closest_anchor_color()),
                // TODO: Properly theme
                *state.get(&theme().window().closest_anchor_color()),
                App::ShadowPadding::none(),
            );
        }

        if let Some((close_button_area, close_button_color)) = close_button {
            layout.add_rectangle(
                close_button_area,
                *state.get(&self.close_button_corner_diameter),
                close_button_color,
                // TODO: Properly theme
                close_button_color,
                App::ShadowPadding::none(),
            );

            // TODO: Use own values
            layout.add_text(
                close_button_area,
                "X",
                *state.get(&self.font_size),
                *state.get(&self.background_color),
                *state.get(&self.highlight_color),
                HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                VerticalAlignment::Center { offset: 0.0 },
                // TODO: This shouldn't matter at all.
                *state.get(&theme().window().overflow_behavior()),
            );
        }
    }
}
