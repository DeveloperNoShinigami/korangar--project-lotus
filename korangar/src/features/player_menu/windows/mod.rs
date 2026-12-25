//! The viewed equipment window: UIEquipWnd with the viewed flag (+0x94 = 1, MakeWindow 0x8B case 0x639995),
//! Create(280, 167) at Move(f(185), g(300)), title msgstringtable 1361. Base draw 0xA8D990 clips the children to the
//! 167 px window, so the own window's footer (Show Equip, Swap Equipment, Unequip All at y 167) is cut off. The viewed
//! flag skips the slot mouse handling (LBtnDown 0x596CD0, 0x5966D0, hover 0x579010): the slots only show the items.
//! The data fill 0x5AB940 takes job / sex / look from the viewed globals (0x11391F0 ..) and the slots from the viewed
//! list (0x855360, store +0x209C).

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use ragnarok_packets::EquipPosition;
use rust_state::{PathExt, State};

mod prohibit_list;

pub use self::prohibit_list::{ProhibitListWindow, reset_popup, take_button_release, take_popup_hover};
use super::input::PlayerMenuInput;
use super::state::PlayerMenuStatePathExt;
use crate::ItemSource;
use crate::features::party::windows::{FONT, fill, text_width};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::{COSTUME, EquipmentPath, GENERAL, ROWS, TOP, WindowClass};
use crate::renderer::LayoutExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// 280x167: the 17 px title, the tab row (20) and `equipwin_bg` (130).
const DESIGN: Design = (280.0, 167.0);

/// Height of the tab control (0x564950: tab height 0x11 + 1).
const STRIP_HEIGHT: f32 = 18.0;
/// The tab outline: the control's 0xC3C3C3 (defaults of 0x54C4C0) as the client shows it, A1R5G5B5 expanded
/// (`(v5 << 3) | (v5 >> 2)`, 195 -> 198; the rule of `skin::assets`).
const OUTLINE: Color = Color::rgb_u8(198, 198, 198);
/// The window frame column that the own window's capture shows left and right of the strip (200 -> 206 likewise).
const FRAME: Color = Color::rgb_u8(206, 206, 206);

/// A filled piece of the tab strip, in design pixels from the strip's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: Color,
}

/// The tab strip of the viewed window, drawn like the UITabControl (style 1, 0x55D1F0 -> 0x54F530, outline 0x54F0D0)
/// with two tabs of width `tab_width` (pitch `tab_width - 1`, a shared border column) and the active tab `active`: the
/// outline of a tab (active at offset 0, inactive at 1: top x + 2 .. x + W - 3, corner pixels at x + 1 and x + W - 2,
/// sides from offset + 2 to the bottom), the inactive tabs' bottom line (x, 17, W, 1) and the window's baseline right of
/// the control (0x590AA2: x = control width, y = 34 - 17, to the window's right edge). The tab fills are white on the
/// white strip background, which is what the own window's capture shows around the tabs (the exe clears the control
/// with the colour key and draws the window bitmap there; not proven).
fn strip_pieces(tab_width: f32, active: usize) -> Vec<Piece> {
    let piece = |x, y, width, height, color| Piece { x, y, width, height, color };
    let mut pieces = vec![
        piece(0.0, 0.0, 280.0, TOP, Color::WHITE),
        piece(0.0, 0.0, 1.0, TOP, FRAME),
        piece(279.0, 0.0, 1.0, TOP, FRAME),
    ];
    let pitch = tab_width - 1.0;
    for tab in 0..2 {
        let x = pitch * tab as f32;
        let offset = if tab == active { 0.0 } else { 1.0 };
        let side = STRIP_HEIGHT - offset - 2.0;
        pieces.extend([
            piece(x + 2.0, offset, tab_width - 4.0, 1.0, OUTLINE),
            piece(x + 1.0, offset + 1.0, 1.0, 1.0, OUTLINE),
            piece(x + tab_width - 2.0, offset + 1.0, 1.0, 1.0, OUTLINE),
            piece(x, offset + 2.0, 1.0, side, OUTLINE),
            piece(x + tab_width - 1.0, offset + 2.0, 1.0, side, OUTLINE),
        ]);
        if tab != active {
            pieces.push(piece(x, STRIP_HEIGHT - 1.0, tab_width, 1.0, OUTLINE));
        }
    }
    let control = 2.0 * pitch + 1.0;
    pieces.push(piece(control, STRIP_HEIGHT - 1.0, 280.0 - control, 1.0, OUTLINE));
    pieces
}

/// A click on a tab (the control picks the tab under the mouse on the press).
struct SelectTab(usize);

impl ClickHandler<ClientState> for SelectTab {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::PlayerMenu(PlayerMenuInput::ViewTab(self.0)));
    }
}

/// UITabControl (0x53FBF0) of the viewed window at (0, 17): General and Costume (the Title tab is added only when the
/// window is not the viewed one, 0x585170), both with the width of the longer label + 20 (0x563E60 uniform width).
struct TabStrip {
    labels: [String; 2],
    tab_width: f32,
    clicks: [SelectTab; 2],
}

impl TabStrip {
    fn new(labels: [String; 2]) -> Self {
        // 0x54F530: tab width = text width + 20; the uniform-width flag gives every tab the longest.
        let tab_width = labels.iter().map(|label| text_width(label, FONT)).fold(0.0, f32::max) + 20.0;
        Self {
            labels,
            tab_width,
            clicks: [SelectTab(0), SelectTab(1)],
        }
    }
}

impl Element<ClientState> for TabStrip {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: info.area.left + x * scale,
            top: info.area.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        let active = *state.get(&client_state().player_menu().viewed_tab());
        for piece in strip_pieces(self.tab_width, active) {
            fill(layout, at(piece.x, piece.y, piece.width, piece.height), piece.color);
        }
        let left_edge = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
        let pitch = self.tab_width - 1.0;
        for (tab, label) in self.labels.iter().enumerate() {
            let x = pitch * tab as f32;
            if at(x, 0.0, pitch, STRIP_HEIGHT).check().run(layout) {
                layout.register_click_handler(MouseButton::Left, &self.clicks[tab]);
            }
            // 0x54F530: label x = tab x + (W - text width) / 2, y 3 on the active tab and 4 on an inactive one.
            let label_x = x + ((self.tab_width - text_width(label, FONT)) / 2.0).floor();
            let label_y = if tab == active { 3.0 } else { 4.0 };
            layout.add_bitmap_text(at(label_x, label_y, text_width(label, FONT) + 2.0, 12.0), label, Color::BLACK, left_edge, FONT, false, scale);
        }
    }
}

pub struct ViewEquipmentWindow {
    /// msgstringtable 1361 with the viewed name.
    pub title: String,
    /// msgstringtable 1805 "General" and 2419 "Costume" (tabs added at 0x5691D0).
    pub labels: (String, String),
}

impl CustomWindow<ClientState> for ViewEquipmentWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ViewEquipment)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_components::{skin_character_preview, skin_equip_slot, skin_image};
        use korangar_interface::prelude::*;

        let items = client_state().player_menu().viewed_items();
        let tab = client_state().player_menu().viewed_tab();
        let on_tab = move |page: usize| ComputedSelector::new_default(move |state: &ClientState| *tab.follow_safe(state) == page);
        let slot = move |position: EquipPosition, right: bool| {
            skin_equip_slot! {
                item_path: EquipmentPath { equip_position: position, path: items, switch: false },
                source: ItemSource::Equipment { position },
                right: right,
                passive: true,
            }
        };
        let slots = move |columns: [[EquipPosition; 5]; 2]| {
            (
                std::array::from_fn::<_, 5, _>(move |row| at(4.0, ROWS[row], 108.0, 24.0, slot(columns[0][row], false))),
                std::array::from_fn::<_, 5, _>(move |row| at(168.0, ROWS[row], 108.0, 24.0, slot(columns[1][row], true))),
            )
        };
        let body_height = DESIGN.1 - 17.0;

        let elements = fixed_layout! {
            width: DESIGN.0,
            height: body_height,
            scale: selectors::scale_selector(DESIGN),
            children: (
                // UITabControl at (0, 17): General / Costume (the Title tab is not added for the viewed window).
                at(0.0, 0.0, 280.0, TOP, TabStrip::new([self.labels.0, self.labels.1])),
                at(0.0, TOP, 280.0, 130.0, skin_image! { texture: "equipwin_bg".to_owned() }),
                at(114.0, TOP, 56.0, 125.0, skin_character_preview! {
                    key: ComputedSelector::new_default(|state: &ClientState| {
                        *client_state().player_menu().viewed_key().follow_safe(state)
                    }),
                    foot_margin: 8.0,
                }),
                at(0.0, 0.0, 280.0, body_height, either! {
                    selector: on_tab(1),
                    on_true: fixed_layout! {
                        width: DESIGN.0,
                        height: body_height,
                        scale: selectors::scale_selector(DESIGN),
                        children: slots(COSTUME),
                    },
                    on_false: fixed_layout! {
                        width: DESIGN.0,
                        height: body_height,
                        scale: selectors::scale_selector(DESIGN),
                        children: (
                            slots(GENERAL),
                            at(130.0, TOP + 102.0, 24.0, 24.0, slot(EquipPosition::AMMO, false)),
                        ),
                    },
                }),
            ),
        };

        window! {
            title: self.title,
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::ITEM_WIN),
            title_height: selectors::sized(theme().window().title_height(), 17.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), DESIGN.1, DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), DESIGN.1, DESIGN),
            elements: (elements,),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour of pixel (x, y) of the strip: the last piece that covers it.
    fn pixel(pieces: &[Piece], x: f32, y: f32) -> Color {
        pieces
            .iter()
            .rev()
            .find(|piece| x >= piece.x && x < piece.x + piece.width && y >= piece.y && y < piece.y + piece.height)
            .map(|piece| piece.color)
            .expect("the background covers the strip")
    }

    #[test]
    fn strip_matches_the_traced_geometry_at_width_56() {
        // W = 56 (text width 36 + 20), General active. Values from the probe of the capture-derived strip: top outline
        // x 2 .. 53 at y 0, corner pixels at (1, 1) and (54, 1), tab 1 at x 55 with its outline one row lower (57 .. 108
        // at y 1, corners (56, 2) and (109, 2)), the shared border column x 55, the bottom line from x 55 at y 17.
        let pieces = strip_pieces(56.0, 0);
        let line = OUTLINE;
        let white = Color::WHITE;
        for x in [2.0, 30.0, 53.0] {
            assert_eq!(pixel(&pieces, x, 0.0), line);
        }
        assert_eq!((pixel(&pieces, 1.0, 1.0), pixel(&pieces, 54.0, 1.0)), (line, line));
        assert_eq!(pixel(&pieces, 1.0, 0.0), white);
        assert_eq!(pixel(&pieces, 30.0, 1.0), white);
        for x in [57.0, 80.0, 108.0] {
            assert_eq!(pixel(&pieces, x, 1.0), line);
        }
        assert_eq!((pixel(&pieces, 56.0, 2.0), pixel(&pieces, 109.0, 2.0)), (line, line));
        assert_eq!((pixel(&pieces, 55.0, 2.0), pixel(&pieces, 0.0, 2.0)), (line, line));
        // The active tab has no bottom line, the inactive one has: y 17 is white under General, outline from x 55 on.
        assert_eq!(pixel(&pieces, 30.0, 17.0), white);
        for x in [55.0, 56.0, 100.0, 110.0, 111.0, 200.0, 279.0] {
            assert_eq!(pixel(&pieces, x, 17.0), line);
        }
        // The frame columns of the capture stay on the rows below the control.
        assert_eq!((pixel(&pieces, 0.0, 18.0), pixel(&pieces, 279.0, 19.0), pixel(&pieces, 100.0, 19.0)), (FRAME, FRAME, white));
    }

    #[test]
    fn the_costume_tab_swaps_the_active_tab() {
        let pieces = strip_pieces(56.0, 1);
        // Tab 1 active: its outline at y 0 (x 57 .. 108), no bottom line under it (white at y 17), tab 0 inactive with
        // its outline on y 1 and its bottom line.
        assert_eq!(pixel(&pieces, 80.0, 0.0), OUTLINE);
        assert_eq!(pixel(&pieces, 80.0, 17.0), Color::WHITE);
        assert_eq!(pixel(&pieces, 30.0, 1.0), OUTLINE);
        assert_eq!(pixel(&pieces, 30.0, 17.0), OUTLINE);
        // Right of the control (x 111 ..) the baseline runs to the window edge.
        assert_eq!(pixel(&pieces, 250.0, 17.0), OUTLINE);
    }
}
