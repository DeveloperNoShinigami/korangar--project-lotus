//! Pixel-exact layout: children are placed at (x, y, width, height) inside a fixed area.
//!
//! The original client windows are absolutely positioned art. `fixed_layout!` reserves a `width` x `height` area
//! (times `scale`, the integer skin scale) and every child wrapped in [`at`] is laid out in its own rectangle of that
//! area. The rectangles are given in design pixels (the pixels of the art), the scale is applied here.
//!
//! A `width` or `height` of `0.0` fills the available area instead (resizable windows), and [`at_relative`] places a
//! child relative to the right and bottom edges of the area.

use std::cell::Cell;

use rust_state::{Selector, State};

use crate::application::Application;
use crate::element::store::{ElementStore, ElementStoreMut};
use crate::element::Element;
use crate::layout::area::{Area, PartialArea};
use crate::layout::{Resolver, Resolvers, WindowLayout, with_single_resolver};

thread_local! {
    static FIXED_SCALE: Cell<f32> = const { Cell::new(1.0) };
}

/// The pixel scale of the innermost `fixed_layout!` that is being laid out (`1.0` outside of one). Components that
/// draw in design pixels read it, so the scale of a window is decided in one place (the `scale` of its layout).
pub fn current_fixed_scale() -> f32 {
    FIXED_SCALE.with(Cell::get)
}

/// Sets the current fixed scale and restores the previous one when dropped.
struct ScaleGuard(f32);

impl ScaleGuard {
    fn set(scale: f32) -> Self {
        Self(FIXED_SCALE.with(|cell| cell.replace(scale)))
    }
}

impl Drop for ScaleGuard {
    fn drop(&mut self) {
        FIXED_SCALE.with(|cell| cell.set(self.0));
    }
}

pub struct FixedLayout<A, B, C, Children> {
    width: A,
    height: B,
    scale: C,
    children: Children,
}

impl<A, B, C, Children> FixedLayout<A, B, C, Children> {
    /// This function is supposed to be called from a component macro and not
    /// intended to be called manually.
    #[inline(always)]
    pub fn component_new(width: A, height: B, scale: C, children: Children) -> Self {
        Self {
            width,
            height,
            scale,
            children,
        }
    }
}

impl<App, A, B, C, Children> Element<App> for FixedLayout<A, B, C, Children>
where
    App: Application,
    A: Selector<App, f32>,
    B: Selector<App, f32>,
    C: Selector<App, f32>,
    Children: Element<App>,
{
    type LayoutInfo = Children::LayoutInfo;

    fn create_layout_info(&mut self, state: &State<App>, store: ElementStoreMut, resolvers: &mut dyn Resolvers<App>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let scale = *state.get(&self.scale);
            let origin = resolver.push_available_area();
            let width = *state.get(&self.width);
            let width = if width == 0.0 { origin.width } else { width * scale };
            let height = *state.get(&self.height);
            let height = if height == 0.0 { origin.height.unwrap_or(0.0) } else { height * scale };
            let mut inner = Resolver::new(
                PartialArea {
                    left: origin.left,
                    top: origin.top,
                    width,
                    height: Some(height),
                },
                0.0,
                resolver.get_text_layouter(),
            )
            .with_fixed_scale(scale);

            let _guard = ScaleGuard::set(scale);
            let layout_info = self.children.create_layout_info(state, store, &mut inner as _);
            resolver.commit_used_height(height);

            layout_info
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<App>,
        store: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, App>,
    ) {
        let _guard = ScaleGuard::set(*state.get(&self.scale));
        self.children.lay_out(state, store, layout_info, layout);
    }
}

/// A child of a [`FixedLayout`] at design pixel (x, y) with the size (width, height).
pub struct At<E> {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    /// Factors of the layout width / height added to x, y, width and height (see [`at_relative`]).
    relative: [f32; 4],
    element: E,
}

/// Place `element` at design pixel (x, y) with the size (width, height) inside the enclosing `fixed_layout!`.
pub fn at<E>(x: f32, y: f32, width: f32, height: f32, element: E) -> At<E> {
    At {
        x,
        y,
        width,
        height,
        relative: [0.0; 4],
        element,
    }
}

/// Like [`at`], but `relative` adds multiples of the layout size (in design pixels) to x, width (layout width) and
/// y, height (layout height): `at_relative(3.0, -18.0, -30.0, 16.0, [0.0, 1.0, 1.0, 0.0], ..)` is the rectangle
/// (3, h - 18, w - 30, 16) of a `w` x `h` layout.
pub fn at_relative<E>(x: f32, y: f32, width: f32, height: f32, relative: [f32; 4], element: E) -> At<E> {
    At {
        x,
        y,
        width,
        height,
        relative,
        element,
    }
}

impl<App, E> Element<App> for At<E>
where
    App: Application,
    E: Element<App>,
{
    type LayoutInfo = E::LayoutInfo;

    fn create_layout_info(&mut self, state: &State<App>, store: ElementStoreMut, resolvers: &mut dyn Resolvers<App>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let scale = resolver.fixed_scale();
            let origin = resolver.push_available_area();
            let layout_width = origin.width / scale;
            let layout_height = origin.height.unwrap_or(0.0) / scale;
            let [relative_x, relative_y, relative_width, relative_height] = self.relative;
            let area = Area {
                left: origin.left + (self.x + relative_x * layout_width) * scale,
                top: origin.top + (self.y + relative_y * layout_height) * scale,
                width: (self.width + relative_width * layout_width) * scale,
                height: (self.height + relative_height * layout_height) * scale,
            };

            let mut inner = Resolver::new(area, 0.0, resolver.get_text_layouter()).with_fixed_scale(scale);

            self.element.create_layout_info(state, store, &mut inner as _)
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<App>,
        store: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, App>,
    ) {
        self.element.lay_out(state, store, layout_info, layout);
    }
}
