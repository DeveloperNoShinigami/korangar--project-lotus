//! The Emoji List (Alt+L, exe UIEmotionListWnd: create 0x6389CF 246x330, OnCreate 0xA451A0, layout 0xA45A00, OnDraw
//! 0xA454B0, click 0xA455F0 ReqEmotionByIndex -> 0x00BF). 40x40 cells 47 px apart from (11,28), five per row, 30 per
//! page; "%d / %d" centred at H-20; "Prev" / "Next" (msg 0x41D / 0x41E, colour 0x9A9AFF) 10 px left / right of it at
//! H-22, shown only when there is a page before / after.

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::components::PageState;
use crate::interface::skin::preview::{emotion_list, emotion_sprite};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::renderer::LayoutExt;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

/// Window size of the exe (0xF6 x 0x14A); the title strip is 17 of it.
const DESIGN: Design = (246.0, 330.0);
const TITLE: f32 = 17.0;
const CELL: f32 = 40.0;
const PITCH: f32 = 47.0;
const COLUMNS: usize = 5;
const CELL_FRAME: usize = 5;
pub const PER_PAGE: usize = 30;
const PREV: &str = "Prev";
const NEXT: &str = "Next";

fn text_width(text: &str) -> f32 {
    text.chars().filter_map(|ch| glyph(ch, 12, false)).map(|g| f32::from(g.advance)).sum()
}

fn page_count() -> usize {
    emotion_list().len().div_ceil(PER_PAGE).max(1)
}

enum Action {
    Emote(usize),
    Page(isize),
}

struct Handler {
    page: PageState,
    action: Action,
}

impl ClickHandler<ClientState> for Handler {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        match self.action {
            Action::Emote(cell) => {
                if let Some(entry) = emotion_list().get(self.page.get() * PER_PAGE + cell) {
                    queue.queue(InputEvent::SendEmotion { emotion: entry.emotion });
                }
            }
            Action::Page(step) => {
                let page = self.page.get().saturating_add_signed(step).min(page_count() - 1);
                self.page.set(page);
            }
        }
    }
}

struct EmotionGrid {
    page: PageState,
    cells: Vec<Handler>,
    previous: Handler,
    next: Handler,
}


impl EmotionGrid {
    fn new() -> Self {
        let page = PageState::default();
        Self {
            page,
            cells: (0..PER_PAGE).map(|cell| Handler { page, action: Action::Emote(cell) }).collect(),
            previous: Handler { page, action: Action::Page(-1) },
            next: Handler { page, action: Action::Page(1) },
        }
    }
}

impl Element<ClientState> for EmotionGrid {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, _: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let origin = layout_info.area;
        // Window coordinates (the exe's) to screen: the element starts below the title strip.
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: origin.left + x * scale,
            top: origin.top + (y - TITLE) * scale,
            width: width * scale,
            height: height * scale,
        };

        let list = emotion_list();
        let pages = page_count();
        let page = self.page.get().min(pages - 1);
        for cell in 0..PER_PAGE {
            let Some(entry) = list.get(page * PER_PAGE + cell) else { break };
            let area = at(
                11.0 + PITCH * (cell % COLUMNS) as f32,
                28.0 + PITCH * (cell / COLUMNS) as f32,
                CELL,
                CELL,
            );
            if area.check().run(layout) {
                // ponytail: one grey outline for the hovered cell; the exe takes its colour from the theme table 0x51D7E0(14, 6).
                layout.add_rectangle(area, CornerDiameter::uniform(4.0), Color::TRANSPARENT, Color::rgb_u8(198, 198, 198), ShadowPadding::uniform(0.0));
                layout.register_click_handler(MouseButton::Left, &self.cells[cell]);
            }
            // OnCreate 0xA451A0: action [cell+0xBC] from GetEmotionActionByWndIdx, still frame [cell+0xC0] = 5
            // (0xA4528B); [cell+0xC4] stays 0, so the draw 0x52E020 never advances it.
            if let Some((sprite, actions)) = emotion_sprite() {
                layout.add_sprite_cell_frame(area, actions, sprite, entry.action, CELL_FRAME, Color::WHITE, scale);
            }
        }

        let pager = format!("{} / {}", page + 1, pages);
        let pager_width = text_width(&pager);
        let pager_left = ((DESIGN.0 - pager_width) / 2.0).floor();
        layout.add_bitmap_text(
            at(pager_left, DESIGN.1 - 20.0, pager_width, 12.0),
            &pager,
            Color::BLACK,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            12,
            false,
            scale,
        );

        let link_color = Color::rgb_u8(0xFF, 0x9A, 0x9A);
        let mut link = |text: &str, left: f32, handler: &'a Handler| {
            let area = at(left, DESIGN.1 - 22.0, text_width(text), 14.0);
            if area.check().run(layout) {
                layout.register_click_handler(MouseButton::Left, handler);
            }
            layout.add_bitmap_text(
                Area { height: 12.0 * scale, ..area },
                text,
                link_color,
                HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                12,
                false,
                scale,
            );
        };
        if page > 0 {
            link(PREV, pager_left - text_width(PREV) - 10.0, &self.previous);
        }
        if page + 1 < pages {
            link(NEXT, pager_left + pager_width + 10.0, &self.next);
        }
    }
}

#[derive(Default)]
pub struct EmotionListWindow;

impl CustomWindow<ClientState> for EmotionListWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::EmotionList)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, EmotionGrid::new()),),
        };

        window! {
            // msgstringtable 0x21E (OnDraw 0xA454B0).
            title: String::from("Emoji List"),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::EMOTION),
            title_height: selectors::sized(theme().window().title_height(), TITLE, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            elements: (elements,),
        }
    }
}
