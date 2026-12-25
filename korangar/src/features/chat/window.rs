//! The whisper window of the original client (`UIWhisperWnd`, kro_c1.exe OnCreate 0x58E3A0, OnDraw 0x595FD0):
//! 280x120, a 17 px title strip "With  name", the conversation and an input field. Colours and tints measured on
//! `original-client/social/social-18-whisper-received.png` against social-17 (same scene without the window).
//!
//! The window is resized by its btn_resize (message 0xE of button 7, 0x5A9E56): the size is clamped to 280..=512 x
//! 120..=384 and snapped to 280 + 32 n x 120 + 32 n; the children follow the right and bottom edges (edit control
//! (3, h - 18, w - 30, 16), list box (1, 17, w - 2, h - 38), close (w - 14, 3), grip (w - 15, h - 15)).

use std::cell::Cell;

use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue, ScrollHandler};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, State};

use super::input::TalkInput;
use super::state::{WhisperConversation, WhisperConversationPathExt};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

const WIDTH: f32 = 280.0;
const HEIGHT: f32 = 120.0;
/// Upper size limits of the resize handler (0x5A9E56).
const MAXIMUM_WIDTH: f32 = 512.0;
const MAXIMUM_HEIGHT: f32 = 384.0;
/// Edit control limit of the original (0x58E3A0).
const MAXIMUM_LENGTH: usize = 482;
/// Line pitch and the first line of the list box (glyph origin).
const LINE_PITCH: f32 = 14.0;
const FIRST_LINE: f32 = 20.0;
/// Frame (0xC0C0C0 in the exe, 198 on the 16 bit capture surface), title strip and black body tints.
const FRAME: Color = Color::rgb_u8(198, 198, 198);
const TITLE: Color = Color::rgba_u8(75, 87, 109, 143);
const BODY: Color = Color::rgba_u8(0, 0, 0, 102);
const RECEIVED: Color = Color::rgb_u8(181, 222, 239);
const SENT: Color = Color::rgb_u8(255, 255, 0);

/// Closes the window and marks the conversation closed, so the next whisper opens it again.
struct CloseWhisper<O> {
    open: O,
    window_id: u64,
}

impl<O: Path<ClientState, bool>> ClickHandler<ClientState> for CloseWhisper<O> {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        state.update_value_with(self.open, |open| *open = false);
        queue.queue(korangar_interface::event::Event::CloseWindow { window_id: self.window_id });
    }
}

struct WhisperBody<P, O> {
    conversation: P,
    title: String,
    close: CloseWhisper<O>,
    /// Lines the list box shows at the current height (for the wheel).
    visible: Cell<usize>,
}

/// List box rows at window height `h`: the list box is h - 38 high, 14 px per row (0x557C70).
fn visible_lines(h: f32) -> usize {
    ((h - 38.0) / LINE_PITCH).floor().max(1.0) as usize
}

/// The wheel pages the list box by one row less than it shows (list box messages 9 / 10, 0x565C5B); the first line
/// stays within 0..=lines - rows. `scroll` counts the rows above the newest page.
impl<P, O> ScrollHandler<ClientState> for WhisperBody<P, O>
where
    P: Path<ClientState, WhisperConversation>,
    O: Path<ClientState, bool>,
{
    fn handle_scroll(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>, delta: f32) -> bool {
        let visible = self.visible.get();
        let page = visible.saturating_sub(1).max(1);
        let maximum = state.get(&self.conversation).lines.len().saturating_sub(visible);
        state.update_value_with(self.conversation.scroll(), move |scroll| {
            *scroll = match delta > 0.0 {
                true => (*scroll + page).min(maximum),
                false => scroll.saturating_sub(page),
            }
        });
        true
    }
}

impl<P, O> Element<ClientState> for WhisperBody<P, O>
where
    P: Path<ClientState, WhisperConversation>,
    O: Path<ClientState, bool>,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, store: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        self.close.window_id = store.get_window_id();
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};

        use crate::graphics::{CornerDiameter, ShadowPadding};
        use crate::interface::skin::components::{ORIGIN, draw};
        use crate::renderer::LayoutExt;

        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: info.area.left + x * scale,
            top: info.area.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        let fill = |layout: &mut WindowLayout<'a, ClientState>, area: Area, color: Color| {
            layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
        };
        let (w, h) = (info.area.width / scale, info.area.height / scale);

        // Tints: title strip rows 1..=17, body down to the separator at h - 20, input area below it.
        fill(layout, at(1.0, 1.0, w - 2.0, 17.0), TITLE);
        fill(layout, at(1.0, 18.0, w - 2.0, h - 38.0), BODY);
        fill(layout, at(1.0, h - 19.0, w - 2.0, 18.0), BODY);

        // Rounded frame and the separator line (1, h - 20, w - 2, 1).
        fill(layout, at(3.0, 0.0, w - 6.0, 1.0), FRAME);
        fill(layout, at(3.0, h - 1.0, w - 6.0, 1.0), FRAME);
        fill(layout, at(0.0, 3.0, 1.0, h - 6.0), FRAME);
        fill(layout, at(w - 1.0, 3.0, 1.0, h - 6.0), FRAME);
        fill(layout, at(1.0, h - 20.0, w - 2.0, 1.0), FRAME);
        for (x, y) in [(1.0, 1.0), (2.0, 1.0), (1.0, 2.0)] {
            fill(layout, at(x, y, 1.0, 1.0), FRAME);
            fill(layout, at(w - 1.0 - x, y, 1.0, 1.0), FRAME);
            fill(layout, at(x, h - 1.0 - y, 1.0, 1.0), FRAME);
            fill(layout, at(w - 1.0 - x, h - 1.0 - y, 1.0, 1.0), FRAME);
        }

        let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
        layout.add_bitmap_text(at(10.0, 3.0, 250.0, 12.0), &self.title, Color::WHITE, left, 9, false, scale);

        // Conversation: one page of lines, top down; a new line scrolls to the end (0x563053).
        let conversation = state.get(&self.conversation);
        let visible = visible_lines(h);
        self.visible.set(visible);
        let end = conversation.lines.len().saturating_sub(conversation.scroll.min(conversation.lines.len().saturating_sub(visible)));
        let first = end.saturating_sub(visible);
        for (row, line) in conversation.lines[first..end].iter().enumerate() {
            let color = if line.own { SENT } else { RECEIVED };
            let y = FIRST_LINE + LINE_PITCH * row as f32;
            layout.add_bitmap_text(at(3.0, y, w - 6.0, 12.0), &line.text, color, left, 9, false, scale);
        }

        if at(1.0, 17.0, w - 2.0, h - 38.0).check().dont_mark().run(layout) {
            layout.register_scroll_handler(self);
        }

        // sys_close (w - 14, 3) and the resize grip (w - 15, h - 15), matched against the capture.
        let close_area = at(w - 14.0, 3.0, 11.0, 11.0);
        if close_area.check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &self.close);
        }
        draw(layout, "sys_close", close_area, ORIGIN);
        draw(layout, "grip", at(w - 15.0, h - 15.0, 13.0, 13.0), ORIGIN);
    }
}

/// One whisper window, showing the conversation at `conversation`.
pub struct WhisperWindow<P> {
    conversation: P,
    title: String,
}

impl<P> WhisperWindow<P> {
    pub fn new(conversation: P, title: String) -> Self {
        Self { conversation, title }
    }
}

impl<P> CustomWindow<ClientState> for WhisperWindow<P>
where
    P: Path<ClientState, WhisperConversation>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Whisper)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let design = (WIDTH, HEIGHT);
        let conversation = self.conversation;
        let input_path = conversation.input();
        let send = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let text = state.get(&input_path).clone();
            if text.is_empty() {
                return;
            }
            state.update_value_with(input_path, |input| input.clear());
            let name = state.get(&conversation).name.clone();
            queue.queue(InputEvent::Talk(TalkInput::Whisper { name, text }));
        };

        struct WhisperInput;

        // Width and height 0: the layout fills the (resized) window.
        let body = fixed_layout! {
            width: 0.0,
            height: 0.0,
            scale: selectors::scale_selector(design),
            children: (
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], WhisperBody {
                    conversation,
                    title: self.title.clone(),
                    close: CloseWhisper { open: conversation.open(), window_id: 0 },
                    visible: Cell::new(visible_lines(HEIGHT)),
                }),
                // Edit control (3, h - 18), (w - 30) x 16, white text.
                at_relative(3.0, -18.0, -30.0, 16.0, [0.0, 1.0, 1.0, 0.0], text_box! {
                    ghost_text: "",
                    state: input_path,
                    input_handler: DefaultHandler::<_, _, MAXIMUM_LENGTH>::new(input_path, send),
                    focus_id: WhisperInput,
                    hidable: false,
                    foreground_color: Color::WHITE,
                    hovered_foreground_color: Color::WHITE,
                    focused_foreground_color: Color::WHITE,
                    background_color: Color::TRANSPARENT,
                    hovered_background_color: Color::TRANSPARENT,
                    focused_background_color: Color::TRANSPARENT,
                    hide_icon_color: Color::TRANSPARENT,
                    hovered_hide_icon_color: Color::TRANSPARENT,
                    shadow_color: Color::TRANSPARENT,
                    shadow_padding: crate::graphics::ShadowPadding::default(),
                    height: selectors::scaled(16.0),
                    font_size: selectors::scaled_font(12.0),
                    corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
                    horizontal_alignment: HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
                    overflow_behavior: OverflowBehavior::Shrink,
                }),
            ),
        };

        window! {
            title: self.title,
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            frame: selectors::frame(recipe::WHISPER),
            title_height: selectors::sized(theme().window().title_height(), 0.0, design),
            title_gap: 0.0,
            gaps: selectors::sized(theme().window().gaps(), 0.0, design),
            border: selectors::sized(theme().window().border(), 0.0, design),
            minimum_width: selectors::sized(theme().window().minimum_width(), WIDTH, design),
            maximum_width: selectors::sized(theme().window().maximum_width(), MAXIMUM_WIDTH, design),
            minimum_height: selectors::sized(theme().window().minimum_height(), HEIGHT, design),
            maximum_height: selectors::sized(theme().window().maximum_height(), MAXIMUM_HEIGHT, design),
            resizable: true,
            elements: body,
        }
    }
}
