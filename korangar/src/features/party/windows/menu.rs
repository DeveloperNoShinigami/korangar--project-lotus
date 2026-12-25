//! The member menu of the party window: UIMenuWnd (MakeWindow 0x12, OnDraw 0x592470) at the mouse, one 14 px row per
//! entry (SendMsg 0x1F, row height [0x9C] = 14 set at 0x572491), background colorchip (6, 6) and (2, 2) (both white)
//! with the sysboxs corners (`white_box`: their 0xFF00FF pixels show the world, social-57), black text at (3, row + 1).
//! Any click outside the menu closes it (CGameMode 0x774091, UIWindowMgr 0xAA633C: `if [0xEE89BC] close 0x12`).
//! [`MenuWindow`] is the same window with separators (7 px) for the player right-click menu (w3-u2-player-menu), whose
//! rows act on the left button release (LBtnUp 0x597260).

use std::sync::atomic::{AtomicIsize, Ordering};

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{FONT, Send, fill, text_width};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::white_box;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::renderer::LayoutExt;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

const ROW: f32 = 14.0;
/// Hovered row (OnDraw 0x592470 fills (3, y, w - 6, 12) from colorchip.bmp (6, 2) = 709FED). The client shows the chip
/// as A1R5G5B5 expanded to 8 bits, `(v5 << 3) | (v5 >> 2)` per channel (the rule of `skin::assets`, handoff-w1-t1-ui
/// item 5): 0x70 -> 0x73, 0x9F -> 0x9C, 0xED -> 0xEF, so the bar reads 739CEF (115, 156, 239) on screen, as in the
/// captures nn-12-basket (150, 95), nn-10-qty (100, 170) and social-36-guild-tab-position (200, 77).
const HIGHLIGHT: Color = Color::rgb_u8(115, 156, 239);
/// SendMsg 0x22 at 0x5A18CB: width = max(20, widest label in the 12 px font) + 6.
const MIN_TEXT: f32 = 20.0;
const PADDING: f32 = 6.0;

/// Separator entry (SendMsg 0x48, text "-" at 0xE8C91C): one 7 px entry with a 1 px line over the full width at entry
/// y + 2 (0x592470), drawn from colorchip (14, 6). The chip pixel reads C8C8C8 (200), and the same 555 expansion
/// ((25 << 3) | (25 >> 2) = 206) gives the (206, 206, 206) that the capture social-15 shows (menu lines at menu y 30 /
/// 79 / 100 are CECECE).
const SEPARATOR: f32 = 7.0;
const SEPARATOR_COLOR: Color = Color::rgb_u8(206, 206, 206);

/// A press on a release-mode row: taken, nothing queued.
struct Swallow;

impl korangar_interface::event::ClickHandler<ClientState> for Swallow {
    fn handle_click(&self, _: &State<ClientState>, _: &mut korangar_interface::event::EventQueue<ClientState>) {}
}

/// Rows of a menu: `None` is a separator.
type Rows = Vec<Option<(String, Send)>>;

struct Body {
    rows: Rows,
    width: f32,
    /// Fire on left button release (LBtnUp 0x597260) instead of on the press: the row under the mouse is published
    /// here every frame (-1 = none) and the owner acts on it when the button goes up.
    release: Option<&'static AtomicIsize>,
}

/// Height of a menu: 14 per text row, 7 per separator (layout 0x5A18CB).
fn rows_height<T>(rows: &[Option<T>]) -> f32 {
    rows.iter().map(|row| if row.is_some() { ROW } else { SEPARATOR }).sum()
}

/// Width of a menu: max(20, widest text) + 6 (layout 0x5A18CB), whole pixels.
fn menu_width(widest_text: f32) -> f32 {
    (widest_text.max(MIN_TEXT) + PADDING).ceil()
}

impl Element<ClientState> for Body {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, _: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: info.area.left + x * scale,
            top: info.area.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        let height = rows_height(&self.rows);
        white_box(layout, at, (self.width, height));
        let left_edge = korangar_interface::prelude::HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
        let mut hovered_row = -1;
        let mut y = 0.0;
        for (index, row) in self.rows.iter().enumerate() {
            let Some((label, handler)) = row else {
                fill(layout, at(0.0, y + 2.0, self.width, 1.0), SEPARATOR_COLOR);
                y += SEPARATOR;
                continue;
            };
            if at(0.0, y, self.width, ROW).check().run(layout) {
                match self.release {
                    Some(_) => {
                        hovered_row = index as isize;
                        // The press only has to land on the menu (no window drag); the row acts on the release.
                        layout.register_click_handler(MouseButton::Left, &Swallow);
                    }
                    None => layout.register_click_handler(MouseButton::Left, handler),
                }
                fill(layout, at(3.0, y + 1.0, self.width - 6.0, ROW - 2.0), HIGHLIGHT);
            }
            layout.add_bitmap_text(at(3.0, y + 1.0, self.width - 6.0, 12.0), label, Color::BLACK, left_edge, FONT, false, scale);
            y += ROW;
        }
        if let Some(release) = self.release {
            release.store(hovered_row, Ordering::Relaxed);
        }
    }
}

/// Also the menu of the small quest window (w3-r17-quest): the exe has one UIMenuWnd (0x12) at a time.
/// UIMenuWnd: one row per (label, event) (the party and the friend menus).
pub struct PartyMenuWindow {
    pub items: Vec<(String, InputEvent)>,
}

impl CustomWindow<ClientState> for PartyMenuWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyMenu)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        MenuWindow {
            rows: self.items.into_iter().map(Some).collect(),
            release: None,
            class: WindowClass::PartyMenu,
        }
        .to_window()
    }
}

/// The shared `UIMenuWnd` (window 0x12, one slot: the menus use the `PartyMenu` class, so opening one closes the
/// other; the chat room member menu keeps its `ChatRoomMenu` class) with text rows and separators (`None`), opened
/// with `open_window_at` at the mouse. Width = max(20, widest text) + 6, height = 14 per text row and 7 per separator
/// (layout 0x5A18CB).
pub struct MenuWindow {
    pub rows: Vec<Option<(String, InputEvent)>>,
    /// See `Body::release`.
    pub release: Option<&'static AtomicIsize>,
    pub class: WindowClass,
}

impl MenuWindow {
    /// Width and height in design pixels (layout 0x5A18CB).
    pub fn size(&self) -> Design {
        let widest = self.rows.iter().flatten().map(|(label, _)| text_width(label, FONT)).fold(0.0, f32::max);
        (menu_width(widest), rows_height(&self.rows))
    }
}

impl CustomWindow<ClientState> for MenuWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyMenu)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let design = self.size();
        let class = self.class;
        let rows: Rows = self
            .rows
            .into_iter()
            .map(|row| row.map(|(label, event)| (label, Send(event))))
            .collect();
        let release = self.release;
        let elements = fixed_layout! {
            width: design.0,
            height: design.1,
            scale: selectors::scale_selector(design),
            children: (at(0.0, 0.0, design.0, design.1, Body { rows, width: design.0, release }),),
        };

        window! {
            title: "",
            class: Some(class),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame(recipe::LOADING),
            title_height: selectors::sized(theme().window().title_height(), 0.0, design),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, design),
            gaps: selectors::sized(theme().window().gaps(), 0.0, design),
            border: selectors::sized(theme().window().border(), 0.0, design),
            minimum_width: selectors::sized(theme().window().minimum_width(), design.0, design),
            maximum_width: selectors::sized(theme().window().maximum_width(), design.0, design),
            minimum_height: selectors::sized(theme().window().minimum_height(), design.1, design),
            maximum_height: selectors::sized(theme().window().maximum_height(), design.1, design),
            elements: (elements,),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::party::PartyInput;

    #[test]
    fn width_is_the_widest_text_plus_six() {
        // 0x5A18CB: the initial width is 20, the final size is the widest text + 6.
        assert_eq!(menu_width(0.0), 26.0);
        assert_eq!(menu_width(19.0), 26.0);
        assert_eq!(menu_width(135.0), 141.0);
        assert_eq!(menu_width(100.2), 107.0);
    }

    #[test]
    fn height_is_14_per_row_and_7_per_separator() {
        assert_eq!(rows_height(&[Some(()), None, Some(()), Some(()), None]), 14.0 * 3.0 + 7.0 * 2.0);
        assert_eq!(rows_height::<()>(&[]), 0.0);
    }

    #[test]
    fn window_size_is_both_rules_on_its_rows() {
        let row = |label: &str| Some((label.to_owned(), InputEvent::Party(PartyInput::CloseMenu)));
        let window = MenuWindow {
            rows: vec![row("Open 1:1 Chat"), None, row("Send a mail"), row("C")],
            release: None,
            class: WindowClass::PartyMenu,
        };
        assert_eq!(window.size(), (menu_width(text_width("Open 1:1 Chat", FONT)), 14.0 * 3.0 + 7.0));
    }
}
