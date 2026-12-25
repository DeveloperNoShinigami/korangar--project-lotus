#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use crate::application::{Application, Clip, CornerDiameter, Position, RenderLayer, Size};

macro_rules! anchor_color {
    ($anchor_point:expr, $anchor_color:expr, $closest_anchor_color:expr, $name:ident) => {
        match $anchor_point {
            AnchorPoint::$name => $closest_anchor_color,
            _ => $anchor_color,
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum AnchorPoint {
    Center,
    TopLeft,
    TopCenter,
    TopRight,
    CenterRight,
    BottomRight,
    BottomCenter,
    BottomLeft,
    CenterLeft,
}

#[derive(Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Anchor<App>
where
    App: Application,
{
    anchor_point: AnchorPoint,
    offset: App::Position,
    initializing: bool,
}

impl<App> Default for Anchor<App>
where
    App: Application,
{
    fn default() -> Self {
        Self {
            anchor_point: AnchorPoint::Center,
            offset: App::Position::new(0.0, 0.0),
            initializing: true,
        }
    }
}

impl<App> Clone for Anchor<App>
where
    App: Application,
{
    fn clone(&self) -> Self {
        *self
    }
}

impl<App> Copy for Anchor<App> where App: Application {}

impl<App> Anchor<App>
where
    App: Application,
{
    fn initialized(anchor_point: AnchorPoint, offset: App::Position) -> Self {
        Self {
            anchor_point,
            offset,
            initializing: false,
        }
    }

    pub fn is_initializing(&self) -> bool {
        self.initializing
    }

    /// `position` is the distance of the window's left edge (centered when `None`) and top edge from the top left of
    /// the screen; the window sits a quarter of the screen height above the center when `None`.
    ///
    /// Anchors store their offset in interface pixels (before the interface scaling), so a saved or centered place keeps
    /// its meaning when the scaling changes. `window_size` is the screen in screen pixels, `real_size` and `position`
    /// are in interface pixels (the screen divided by `scaling`).
    pub fn initialize(&mut self, window_size: App::Size, real_size: App::Size, position: Option<(Option<f32>, f32)>, scaling: f32) {
        // A window with a default position (the original skin) sits on whole pixels so that its pictures stay sharp.
        let left = match position {
            Some((Some(left), _)) => left.round() - window_size.width() / 2.0 / scaling,
            Some((None, _)) => (-real_size.width() / 2.0).floor(),
            None => -real_size.width() / 2.0,
        };
        let top = position.map_or(-window_size.height() / 4.0 / scaling, |(_, top)| {
            top.round() - window_size.height() / 2.0 / scaling
        });
        self.offset = App::Position::new(left, top);
        self.initializing = false;
    }

    /// Moves the window by `offset` (cascaded windows of one class).
    pub fn shift(&mut self, offset: f32) {
        self.offset = App::Position::new(self.offset.left() + offset, self.offset.top() + offset);
    }

    /// The top left corner of the window in screen pixels (`window_space` is the screen size in screen pixels).
    pub fn to_position(&self, window_space: App::Size, scaling: f32) -> App::Position {
        let half_width = window_space.width() / 2.0;
        let half_height = window_space.height() / 2.0;
        let left = self.offset.left() * scaling;
        let top = self.offset.top() * scaling;

        match self.anchor_point {
            AnchorPoint::Center => App::Position::new(half_width + left, half_height + top),
            AnchorPoint::TopLeft => App::Position::new(left, top),
            AnchorPoint::TopCenter => App::Position::new(half_width + left, top),
            AnchorPoint::TopRight => App::Position::new(window_space.width() + left, top),
            AnchorPoint::CenterRight => App::Position::new(window_space.width() + left, half_height + top),
            AnchorPoint::BottomRight => App::Position::new(window_space.width() + left, window_space.height() + top),
            AnchorPoint::BottomCenter => App::Position::new(half_width + left, window_space.height() + top),
            AnchorPoint::BottomLeft => App::Position::new(left, window_space.height() + top),
            AnchorPoint::CenterLeft => App::Position::new(left, half_height + top),
        }
    }

    /// Anchors the window at `position` (screen pixels); `window_size` is its size in screen pixels.
    pub fn update(&mut self, window_space: App::Size, position: App::Position, window_size: App::Size, scaling: f32) {
        let center = (
            Anchor::initialized(
                AnchorPoint::Center,
                App::Position::new(
                    position.left() - window_space.width() / 2.0,
                    position.top() - window_space.height() / 2.0,
                ),
            ),
            App::Position::new(
                position.left() - (window_space.width() - window_size.width()) / 2.0,
                position.top() - (window_space.height() - window_size.height()) / 2.0,
            ),
        );

        let top_left = (Anchor::initialized(AnchorPoint::TopLeft, position), position);

        let top_center = (
            Anchor::initialized(
                AnchorPoint::TopCenter,
                App::Position::new(position.left() - window_space.width() / 2.0, position.top()),
            ),
            App::Position::new(
                position.left() - (window_space.width() - window_size.width()) / 2.0,
                position.top(),
            ),
        );

        let top_right = (
            Anchor::initialized(
                AnchorPoint::TopRight,
                App::Position::new(position.left() - window_space.width(), position.top()),
            ),
            App::Position::new(position.left() - window_space.width() + window_size.width(), position.top()),
        );

        let center_right = (
            Anchor::initialized(
                AnchorPoint::CenterRight,
                App::Position::new(
                    position.left() - window_space.width(),
                    position.top() - window_space.height() / 2.0,
                ),
            ),
            App::Position::new(
                position.left() - window_space.width() + window_size.width(),
                position.top() - (window_space.height() - window_size.height()) / 2.0,
            ),
        );

        let bottom_right = (
            Anchor::initialized(
                AnchorPoint::BottomRight,
                App::Position::new(position.left() - window_space.width(), position.top() - window_space.height()),
            ),
            App::Position::new(
                position.left() - window_space.width() + window_size.width(),
                position.top() - window_space.height() + window_size.height(),
            ),
        );

        let bottom_center = (
            Anchor::initialized(
                AnchorPoint::BottomCenter,
                App::Position::new(
                    position.left() - window_space.width() / 2.0,
                    position.top() - window_space.height(),
                ),
            ),
            App::Position::new(
                position.left() - (window_space.width() - window_size.width()) / 2.0,
                position.top() - window_space.height() + window_size.height(),
            ),
        );

        let bottom_left = (
            Anchor::initialized(
                AnchorPoint::BottomLeft,
                App::Position::new(position.left(), position.top() - window_space.height()),
            ),
            App::Position::new(position.left(), position.top() - window_space.height() + window_size.height()),
        );

        let center_left = (
            Anchor::initialized(
                AnchorPoint::CenterLeft,
                App::Position::new(position.left(), position.top() - window_space.height() / 2.0),
            ),
            App::Position::new(
                position.left(),
                position.top() - (window_space.height() - window_size.height()) / 2.0,
            ),
        );

        *self = [
            center,
            top_left,
            top_center,
            top_right,
            center_right,
            bottom_right,
            bottom_center,
            bottom_left,
            center_left,
        ]
        .into_iter()
        .min_by_key(|(_, distance)| distance.left().abs() as usize + distance.top().abs() as usize)
        .map(|(anchor, _)| anchor)
        .unwrap();

        // The offsets above are in screen pixels, they are stored in interface pixels.
        self.offset = App::Position::new(self.offset.left() / scaling, self.offset.top() / scaling);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_window_anchors(
        &self,
        renderer: &App::Renderer,
        anchor_color: App::Color,
        closest_anchor_color: App::Color,
        shadow_color: App::Color,
        shadow_padding: App::ShadowPadding,
        window_position: App::Position,
        window_size: App::Size,
        interface_scaling: f32,
    ) {
        let dot_width = 10.0 * interface_scaling;
        let wide_dot_width = 40.0 * interface_scaling;
        let dot_size = App::Size::new(dot_width, dot_width);
        let screen_clip = App::Clip::unbound();

        renderer.render_rectangle(
            App::Position::new(
                window_position.left() + (window_size.width() - dot_width) / 2.0,
                window_position.top() + (window_size.height() - dot_width) / 2.0,
            ),
            dot_size,
            screen_clip,
            App::CornerDiameter::new(dot_width, dot_width, dot_width, dot_width),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, Center),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            window_position,
            dot_size,
            screen_clip,
            App::CornerDiameter::new(0.0, 0.0, dot_width, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, TopLeft),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(
                window_position.left() + (window_size.width() - wide_dot_width) / 2.0,
                window_position.top() + 0.0,
            ),
            App::Size::new(wide_dot_width, dot_width),
            screen_clip,
            App::CornerDiameter::new(0.0, 0.0, dot_width, dot_width),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, TopCenter),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(window_position.left() + window_size.width() - dot_width, window_position.top()),
            dot_size,
            screen_clip,
            App::CornerDiameter::new(0.0, 0.0, 0.0, dot_width),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, TopRight),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(
                window_position.left() + window_size.width() - dot_width,
                window_position.top() + (window_size.height() - wide_dot_width) / 2.0,
            ),
            App::Size::new(dot_width, wide_dot_width),
            screen_clip,
            App::CornerDiameter::new(dot_width, 0.0, 0.0, dot_width),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, CenterRight),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(
                window_position.left() + window_size.width() - dot_width,
                window_position.top() + window_size.height() - dot_width,
            ),
            dot_size,
            screen_clip,
            App::CornerDiameter::new(dot_width, 0.0, 0.0, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, BottomRight),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(
                window_position.left() + (window_size.width() - wide_dot_width) / 2.0,
                window_position.top() + window_size.height() - dot_width,
            ),
            App::Size::new(wide_dot_width, dot_width),
            screen_clip,
            App::CornerDiameter::new(dot_width, dot_width, 0.0, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, BottomCenter),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(window_position.left(), window_position.top() + window_size.height() - dot_width),
            dot_size,
            screen_clip,
            App::CornerDiameter::new(0.0, dot_width, 0.0, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, BottomLeft),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(
                window_position.left(),
                window_position.top() + (window_size.height() - wide_dot_width) / 2.0,
            ),
            App::Size::new(dot_width, wide_dot_width),
            screen_clip,
            App::CornerDiameter::new(0.0, dot_width, dot_width, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, CenterLeft),
            shadow_color,
            shadow_padding,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_screen_anchors(
        &self,
        renderer: &App::Renderer,
        anchor_color: App::Color,
        closest_anchor_color: App::Color,
        shadow_color: App::Color,
        shadow_padding: App::ShadowPadding,
        available_space: App::Size,
        interface_scaling: f32,
    ) {
        let dot_width = 10.0 * interface_scaling;
        let wide_dot_width = 60.0 * interface_scaling;
        let dot_size = App::Size::new(dot_width, dot_width);
        let screen_clip = App::Clip::unbound();

        renderer.render_rectangle(
            App::Position::new(
                (available_space.width() - dot_width) / 2.0,
                (available_space.height() - dot_width) / 2.0,
            ),
            dot_size,
            screen_clip,
            App::CornerDiameter::new(dot_width, dot_width, dot_width, dot_width),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, Center),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(0.0, 0.0),
            dot_size,
            screen_clip,
            App::CornerDiameter::new(0.0, 0.0, dot_width, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, TopLeft),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new((available_space.width() - wide_dot_width) / 2.0, 0.0),
            App::Size::new(wide_dot_width, dot_width),
            screen_clip,
            App::CornerDiameter::new(0.0, 0.0, dot_width, dot_width),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, TopCenter),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(available_space.width() - dot_width, 0.0),
            dot_size,
            screen_clip,
            App::CornerDiameter::new(0.0, 0.0, 0.0, dot_width),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, TopRight),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(
                available_space.width() - dot_width,
                (available_space.height() - wide_dot_width) / 2.0,
            ),
            App::Size::new(dot_width, wide_dot_width),
            screen_clip,
            App::CornerDiameter::new(dot_width, 0.0, 0.0, dot_width),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, CenterRight),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(available_space.width() - dot_width, available_space.height() - dot_width),
            dot_size,
            screen_clip,
            App::CornerDiameter::new(dot_width, 0.0, 0.0, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, BottomRight),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(
                (available_space.width() - wide_dot_width) / 2.0,
                available_space.height() - dot_width,
            ),
            App::Size::new(wide_dot_width, dot_width),
            screen_clip,
            App::CornerDiameter::new(dot_width, dot_width, 0.0, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, BottomCenter),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(0.0, available_space.height() - dot_width),
            dot_size,
            screen_clip,
            App::CornerDiameter::new(0.0, dot_width, 0.0, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, BottomLeft),
            shadow_color,
            shadow_padding,
        );
        renderer.render_rectangle(
            App::Position::new(0.0, (available_space.height() - wide_dot_width) / 2.0),
            App::Size::new(dot_width, wide_dot_width),
            screen_clip,
            App::CornerDiameter::new(0.0, dot_width, dot_width, 0.0),
            anchor_color!(self.anchor_point, anchor_color, closest_anchor_color, CenterLeft),
            shadow_color,
            shadow_padding,
        );
    }
}
