//! The cash shop window (UICashShopWnd, window id 0x13E, ctor 0xA9C0F0, `Create(0x2D3, 0x21C)` = 723 x 540, centred;
//! OnCreate 0xA9D060, OnDraw 0xA9E500). `cashshop\img_shop_bg.bmp` covers the whole window (its top 17 px are under the
//! frame, 0x57AF70 draws the title strip over it: the bitmap is drawn from source row 17 below the strip).
//!
//! Layout from OnCreate: the tab buttons `img_shop_tap%d_{off,on}` (56 x 31) at (8 + 58 k, 72) for the tab numbers 0-7 and 9
//! (0xA9D180..0xA9D39D: skipped 8 and 10, step 0x3A), the 3 x 3 item cells (172 x 126) at (8 + 175 (i % 3), 107 + 127 (i / 3))
//! (0xA9DC82..0xA9DC9C), the page arrows at y 0x1ED (L2 0xD9, L 0xEC, R 0x122, R2 0x130), charge (0x28E, 0x2E), refresh
//! (0x1C4, 0x204), search button (0x188, 0x204), buy (0x228, 0x1FC) and the cart panel (0xB9 x 0x15E at 0x219, 0x48).
//! OnDraw 0xA9E500: the "Buy List" header (msg 0xCD9) at (0x21A, 0x1B) width 0xB9 with a 1 px black shadow, the cash points
//! right aligned at (0x273, 0x33), the point rows 0xCE7 / 0xCE8 / 0xCE9 at (0x226, 0x1B2 / 0x1C2 / 0x1D2) with the values right
//! aligned at 0x2C4, the cart total centred over the buy button at (0x228, 0x1EC) width 0x9A. Item cell OnDraw 0xA9EBC0: the
//! name centred at (0, 6) (colour 0x4F3BA4 as COLORREF), the price right aligned at (0xA0, 0x32), the add button (0x6F3) at (0x53, 0x55).
//!
//! Unproven (no exe address decoded): the item collection picture (`collection\<resource>.bmp` at (5, 0x17) of the cell), the
//! limited-sale / sold-out / event bg2 cells, the search edit (0xA9D8B7: Create(0x123, 0xE), ghost text 0xCE6), the L2 / R2
//! arrow targets, the cart row layout (UICashShopWnd_CartItem 0xA9E120 / 0xA9E9C0), the banner strip (0xA9E860) and the
//! frame close button (the exe passes 0 to 0x57AF70; the window stays closable here so that ESC works).

use korangar_interface::layout::WindowLayout;
use korangar_interface::prelude::HorizontalAlignment;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::CashShopInput;
use super::input::PageMove;
use super::state::CashShopStatePathExt;
use crate::features::items::windows::thousands;
use crate::features::party::windows::widgets::{Clicks, image_button};
use crate::features::party::windows::{Body, Draw, Origin, TITLE, edit_box, party_window};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::components::draw;
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::renderer::{LayoutExt, TextureRegion};
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (723.0, 540.0);
const CASH_SHOP_FRAME: u32 = 2302;
/// Cells per page (3 columns, `[this + 0xB0]`).
pub(crate) const CELLS: usize = 9;
/// msgstringtable ids of the window texts, in the order of `CashShopWindow::texts`.
pub const TEXT_IDS: [u32; 9] = [0xCD9, 0xCE3, 0xCE4, 0xCE6, 0xCE7, 0xCE8, 0xCE9, 0xCEA, 0x6F3];
/// Tab numbers shown (0xA9D1B6 / 0xA9D1BF skip 8 and 10).
const TABS: [u16; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 9];

/// COLORREF (0x00BBGGRR) of the exe to a colour.
pub(crate) fn colorref(value: u32) -> Color {
    Color::rgb_u8(value as u8, (value >> 8) as u8, (value >> 16) as u8)
}

/// Bitmap font em of the exe text size (0x4D9A70: lfHeight = size, em = size * 3 / 4).
fn em(size: u8) -> u8 {
    size * 3 / 4
}

fn text_extent(text: &str, size: u8, bold: bool) -> f32 {
    text.chars().filter_map(|ch| glyph(ch, em(size), bold)).map(|g| f32::from(g.advance)).sum()
}

/// The alignment of 0xA95D70 (width 0 = left at x, else centred in `width`) and 0xA97510 (right edge at x).
#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Center(f32),
    Right,
}

/// Text at window coordinates (0xA95920 / 0xA95D70 / 0xA97510).
#[allow(clippy::too_many_arguments)]
pub(crate) fn put(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, align: Align, text: &str, color: Color, size: u8, bold: bool) {
    let width = text_extent(text, size, bold);
    let left = match align {
        Align::Left => x,
        Align::Center(box_width) => x + ((box_width - width) / 2.0).trunc(),
        Align::Right => x - width,
    };
    let area = origin.at(left, y, width + 2.0, f32::from(em(size)) + 4.0);
    layout.add_bitmap_text(area, text, color, HorizontalAlignment::Left { offset: 0.0, border: 0.0 }, em(size), bold, origin.scale);
}

struct CashShop {
    texts: Vec<String>,
}

fn cell_origin(index: usize) -> (f32, f32) {
    (8.0 + 175.0 * (index % 3) as f32, 107.0 + 127.0 * (index / 3) as f32)
}

impl Draw for CashShop {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let shop_path = client_state().cash_shop();
        let shop = state.get(&shop_path);
        // 0xA9E542..0xA9E555: img_shop_bg.bmp at (0, 0), the frame (0x57AF70) over its first 17 rows.
        draw(layout, "cs_bg", origin.at(0.0, TITLE, 723.0, 523.0), TextureRegion::Pixels { source_x: 0.0, source_y: 17.0 });

        // Tabs (0xA9D180..0xA9D39D).
        for (position, tab) in TABS.iter().enumerate() {
            let name = match u32::from(*tab) == shop.tab {
                true => format!("cs_tab{tab}_on"),
                false => format!("cs_tab{tab}_off"),
            };
            image_button(layout, origin, clicks, &name, (8.0 + 58.0 * position as f32, 72.0, 56.0, 31.0), InputEvent::CashShop(CashShopInput::Tab(*tab)));
        }

        // Header and points (0xA9E5EA..0xA9E68D).
        put(layout, origin, 538.0, 27.0, Align::Center(185.0), &self.texts[0], Color::BLACK, 14, true);
        put(layout, origin, 537.0, 26.0, Align::Center(185.0), &self.texts[0], Color::WHITE, 14, true);
        put(layout, origin, 627.0, 51.0, Align::Right, &thousands(u64::from(shop.cash_points)), Color::WHITE, 12, true);

        // The item cells (0xA9EBC0).
        let name_of = |item_id: u32| shop.names.iter().find(|(id, _)| *id == item_id).map_or_else(|| item_id.to_string(), |(_, name)| name.clone());
        let listed: Vec<(u32, u16, u32)> = match shop.npc_open {
            true => shop.npc_items.iter().map(|(item_id, price, discount, _)| (*item_id, 0, if *discount > 0 { *discount } else { *price })).collect(),
            false => shop.items.iter().filter(|(tab, ..)| u32::from(*tab) == shop.tab).map(|(tab, item_id, price)| (*item_id, *tab, *price)).collect(),
        };
        let pages = listed.len().div_ceil(CELLS).max(1);
        let page = (shop.page as usize).min(pages - 1);
        for (index, (item_id, tab, price)) in listed.iter().skip(page * CELLS).take(CELLS).enumerate() {
            let (x, y) = cell_origin(index);
            draw(layout, "cs_item_bg", origin.at(x, y, 172.0, 126.0), TextureRegion::Pixels { source_x: 0.0, source_y: 0.0 });
            let name = name_of(*item_id);
            put(layout, origin, x, y + 6.0, Align::Center(172.0), &name, colorref(0xA44F3B), 12, true);
            put(layout, origin, x + 160.0, y + 50.0, Align::Right, &thousands(u64::from(*price)), Color::WHITE, 12, true);
            let add = InputEvent::CashShop(match shop.npc_open {
                true => CashShopInput::CartAdd { item_id: *item_id, tab: 0, price: *price, name: name.clone() },
                false => CashShopInput::CartAdd { item_id: *item_id, tab: *tab, price: *price, name: name.clone() },
            });
            image_button(layout, origin, clicks, "cs_add", (x + 83.0, y + 85.0, 81.0, 24.0), add);
            put(layout, origin, x + 83.0, y + 85.0 + 6.0, Align::Center(81.0), &self.texts[8], colorref(0x313131), 12, false);
        }

        // Page arrows and the page number between them (0xA9D3DA..0xA9D5DF; the number 0xA9E5EA, width 0x2B).
        for (name, x, width, movement) in [
            ("cs_arrow_l2", 217.0, 16.0, PageMove::First),
            ("cs_arrow_l", 236.0, 11.0, PageMove::Previous),
            ("cs_arrow_r", 290.0, 11.0, PageMove::Next),
            ("cs_arrow_r2", 304.0, 16.0, PageMove::Last),
        ] {
            image_button(layout, origin, clicks, name, (x, 493.0, width, 12.0), InputEvent::CashShop(CashShopInput::Page(movement)));
        }
        put(layout, origin, 247.0, 494.0, Align::Center(43.0), &format!("{}/{}", page + 1, pages), colorref(0x6B2921), 12, false);

        // The cart panel (UICashShopWnd_Cart at (0x219, 0x48), 185 x 350) and the rows 0xCE7 / 0xCE8 / 0xCE9.
        draw(layout, "cs_cart_bg", origin.at(537.0, 72.0, 185.0, 350.0), TextureRegion::Pixels { source_x: 0.0, source_y: 0.0 });
        let mut total = 0u64;
        for (row, (_, _, price, name)) in shop.cart.iter().enumerate().take(20) {
            total += u64::from(*price);
            let y = 80.0 + 16.0 * row as f32;
            clicks.area(layout, origin.at(540.0, y, 178.0, 14.0), InputEvent::CashShop(CashShopInput::CartRemove(row)));
            put(layout, origin, 545.0, y, Align::Left, name, Color::BLACK, 12, false);
            put(layout, origin, 712.0, y, Align::Right, &thousands(u64::from(*price)), Color::BLACK, 12, false);
        }
        put(layout, origin, 550.0, 434.0, Align::Left, &self.texts[4], Color::BLACK, 12, false);
        put(layout, origin, 708.0, 434.0, Align::Right, &thousands(u64::from(shop.kafra_points)), Color::BLACK, 12, false);
        put(layout, origin, 550.0, 450.0, Align::Left, &self.texts[5], Color::BLACK, 12, false);
        put(layout, origin, 550.0, 466.0, Align::Left, &self.texts[6], Color::BLACK, 12, false);
        put(layout, origin, 708.0, 466.0, Align::Right, &thousands(u64::from(shop.cash_points)), Color::BLACK, 12, false);
        put(layout, origin, 552.0, 492.0, Align::Center(154.0), &thousands(total), Color::WHITE, 14, true);

        // Buttons: charge (0x28E, 0x2E), refresh (0x1C4, 0x204), search (0x188, 0x204), buy (0x228, 0x1FC) and their labels.
        image_button(layout, origin, clicks, "cs_charge", (654.0, 46.0, 64.0, 20.0), InputEvent::CashShop(CashShopInput::List));
        put(layout, origin, 654.0, 46.0 + 4.0, Align::Center(64.0), &self.texts[1], colorref(0x313131), 12, false);
        image_button(layout, origin, clicks, "cs_refresh", (452.0, 516.0, 76.0, 18.0), InputEvent::CashShop(CashShopInput::List));
        put(layout, origin, 452.0, 516.0 + 3.0, Align::Center(76.0), &self.texts[7], colorref(0x313131), 12, false);
        image_button(layout, origin, clicks, "cs_search", (392.0, 516.0, 54.0, 18.0), InputEvent::CashShop(CashShopInput::List));
        put(layout, origin, 96.0, 519.0, Align::Left, &self.texts[3], colorref(0xB1B1B1), 12, false);
        image_button(layout, origin, clicks, "cs_buy", (552.0, 508.0, 154.0, 23.0), InputEvent::CashShop(CashShopInput::BuyCart));
        put(layout, origin, 552.0, 508.0 + 5.0, Align::Center(154.0), &self.texts[2], colorref(0x313131), 12, false);
    }
}

/// The cash shop window. `title`: msgstringtable 0xCD8; `texts`: `TEXT_IDS`.
pub struct CashShopWindow {
    pub title: String,
    pub texts: Vec<String>,
}

impl CustomWindow<ClientState> for CashShopWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::CashShop)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let title = self.title;
        struct UsePointsField;

        let use_points = client_state().cash_shop().use_points();
        let body = Body::new(CashShop { texts: self.texts });
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),
                at(636.0, 448.0 - TITLE, 62.0, 14.0, edit_box!(use_points, 10, UsePointsField, "")),
            ),
        };
        party_window!(title, Self::window_class(), CASH_SHOP_FRAME, DESIGN, true, (elements,))
    }
}
