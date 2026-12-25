//! The vending windows in the original look (MakeWindow 0x6349A0): the setup window `UIMerchantShopMakeWnd` (0x29
//! 400 x 260, 0xAE 360 x 289; OnDraw 0x60ECD0), the item list `UIMerchantMirrorItemWnd` (0x2A / 0xAF / 0xB3, the grid
//! 0x60A4A0), another player's shop `UIMerchantItemShopWnd` (0x2B 280 x 120, 0xB1 350 x 120; OnDraw 0x60E120), the
//! purchase list `UIMerchantItemPurchaseWnd` (0x2C / 0xB2; OnDraw 0x60DBF0), the own shop `UIMerchantItemMyShopWnd`
//! (0x2D / 0xB0; OnCreate 0x606ED0), the deal confirmation `UIMerchantPurchaseMSGWnd` (0xE6 300 x 150; OnCreate
//! 0x6077B0) and the sell / purchase history (0x101 / 0x102, 450 x 152; ctor 0xA78510, OnDraw 0xA78BB0).
//! Coordinates are the exe's window coordinates; the elements subtract the 17 px title strip.

use std::cell::{Cell, RefCell};

use korangar_components::{skin_button, skin_checkbox, skin_scroll, skin_text};
use korangar_interface::MouseMode;
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, DropHandler, Event, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::InventoryItem;
use rust_state::{Path, PathExt, Selector, State};

use super::input::VendingInput;
use super::state::{VENDING_SLOTS, VendRow, VendingState, VendingStatePathExt};
use crate::features::cart::windows::{draw_cell_item, draw_footer, draw_grid_frame, draw_grid_sides, grid, texture_size};
use crate::features::items::windows::thousands;
use crate::features::storage::amount_of;
use crate::features::storage::windows::{fill, moving_item, rect, text_width};
use crate::graphics::Color;
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::ItemSource;
use crate::interface::skin::components::{ORIGIN, PageState, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, skin_text_box};
use crate::interface::windows::WindowClass;
use crate::renderer::{LayoutExt, TextureRegion};
use crate::state::inventory::InventoryPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::features::cart::CartStatePathExt;
use crate::world::ResourceMetadata;

/// MakeWindow 0x29 / 0xAE.
pub const MAKE_DESIGN: Design = (400.0, 260.0);
pub const BUYING_MAKE_DESIGN: Design = (360.0, 289.0);
/// 0x2A / 0x2B / 0x2C / 0x2D (and 0xAF / 0xB0 / 0xB2 / 0xB3): Create(280, 120).
pub const LIST_DESIGN: Design = (280.0, 120.0);
/// 0xB1: Create(350, 120).
pub const BUYING_SHOP_DESIGN: Design = (350.0, 120.0);
/// 0xE6: Create(300, 150).
pub const CONFIRM_DESIGN: Design = (300.0, 150.0);
/// 0x101 / 0x102: Create(450, 152).
pub const LOG_DESIGN: Design = (450.0, 152.0);
const CELL: f32 = 32.0;
/// Setup rows: y 0x36 + 42 i.
const MAKE_ROW: f32 = 42.0;
/// Bitmap font height of the exe's height 12 text.
const FONT: u8 = 12;

thread_local! {
    /// The setup window's first shown row and the slot of the price edit with the focus ([+0xB8] as the frame sees
    /// it), written while the window is laid out.
    static MAKE_EDITS: Cell<(usize, Option<usize>)> = const { Cell::new((0, None)) };
}

/// The slot of the focused price edit of the setup window.
pub(crate) fn make_focus() -> Option<usize> {
    MAKE_EDITS.with(|edits| edits.get().1)
}

/// The focus id of the price edit in shown row `ROW`.
struct PriceFocus<const ROW: usize>;

/// 0x6438F0 on the price edit of `slot` (shown rows only; the setup window shows 4 / 5 rows).
pub(crate) fn focus_price(interface: &mut korangar_interface::Interface<'static, ClientState>, slot: usize) {
    let offset = MAKE_EDITS.with(|edits| edits.get().0);
    match slot.checked_sub(offset) {
        Some(0) => interface.focus_element(PriceFocus::<0>),
        Some(1) => interface.focus_element(PriceFocus::<1>),
        Some(2) => interface.focus_element(PriceFocus::<2>),
        Some(3) => interface.focus_element(PriceFocus::<3>),
        Some(4) => interface.focus_element(PriceFocus::<4>),
        _ => {}
    }
}

/// A price edit that reports when it has the focus.
struct Tracked<E> {
    offset: PageState,
    row: usize,
    inner: E,
}

impl<E: Element<ClientState>> Element<ClientState> for Tracked<E> {
    type LayoutInfo = E::LayoutInfo;

    fn create_layout_info(&mut self, state: &State<ClientState>, store: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        self.inner.create_layout_info(state, store, resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, store: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        if layout.is_element_focused(store.get_element_id()) {
            let slot = self.offset.get() + self.row;
            MAKE_EDITS.with(|edits| edits.set((edits.get().0, Some(slot))));
        }
        self.inner.lay_out(state, store, layout_info, layout);
    }
}

/// COLORREF (0x00BBGGRR) to colour.
fn colorref(value: u32) -> Color {
    Color::rgb_u8(value as u8, (value >> 8) as u8, (value >> 16) as u8)
}

/// 0xA95920 with the first colour, or 0xA97A70: the first colour at x, then the second one pixel left.
fn colored_text<'a>(layout: &mut WindowLayout<'a, ClientState>, area: Area, text_: &str, colors: (u32, Option<u32>)) {
    text(layout, area, text_, colorref(colors.0), false);
    if let Some(second) = colors.1 {
        let scale = current_fixed_scale();
        text(layout, Area { left: area.left - scale, ..area }, text_, colorref(second), false);
    }
}

fn send(input: VendingInput) -> impl Fn(&State<ClientState>, &mut EventQueue<ClientState>) + Clone {
    move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Vending(input.clone()))
}

fn text<'a>(layout: &mut WindowLayout<'a, ClientState>, area: Area, text: &str, color: Color, right: bool) {
    text_sized(layout, area, text, color, right, FONT);
}

fn text_sized<'a>(layout: &mut WindowLayout<'a, ClientState>, area: Area, text: &str, color: Color, right: bool, size: u8) {
    let alignment = match right {
        true => HorizontalAlignment::Right { offset: 0.0, border: 0.0 },
        false => HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
    };
    layout.add_bitmap_text(area, text, color, alignment, size, false, current_fixed_scale());
}

/// The size of a timed stall's window: 0x620310 / 0x622D10 add 0x39 - 0x15 = 36 to the height, then SendMsg(0xE, 7
/// / 3) (0x61BD00 / 0x61D030) snaps it to 0x118 + 32 k by 0x78 + 32 k: 280 x 120 -> 280 x 152, 350 x 120 -> 344 x 152.
fn timed_design((width, height): Design) -> Design {
    let snap = |value: f32, base: f32| base + ((value - base) / 32.0).floor() * 32.0;
    (snap(width, 280.0), snap(height + 36.0, 120.0))
}

/// MSI 2927 ("%02d day %02d hour %02d min %02d sec") of the time left (0x60DA31 / 0x60E8B8).
fn countdown_text(format: &str, remaining: i64) -> String {
    let values = [remaining / 86_400_000, remaining / 3_600_000 % 24, remaining / 60_000 % 60, remaining / 1000 % 60];
    values.iter().fold(format.to_owned(), |text, value| text.replacen("%02d", &format!("{value:02}"), 1))
}

/// The countdown MSI 2927 of a timed store while [+0xF0] - now + [+0xF4] > 0: red (0xFF) at 60 s or less, else
/// black; the own buying store at (12, h - 42) in size 11, else at (20, h - 50) in size 12 (0x60DA91 / 0x60E9B1). The
/// own shop also draws its footer 0x579790(3, 0, 1) over the grid here (0x60D9FB; the shop list draws it in
/// `ListBody`, 0x60E882, under its limit text).
struct Countdown {
    own: bool,
    format: String,
}

impl Element<ClientState> for Countdown {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        whole_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        let (width, height) = (area.width / scale, area.height / scale + 17.0);
        if self.own {
            draw_footer(layout, &at, width, height, 3, 1);
        }
        let vending_path = client_state().vending();
        let vending = state.get(&vending_path);
        let (expire, buying) = match self.own {
            true => (vending.my_expire, vending.my_buying),
            false => (vending.shop_expire, false),
        };
        let Some((start, milliseconds)) = expire else {
            return;
        };
        let remaining = i64::from(milliseconds) - start.elapsed().as_millis() as i64;
        if remaining <= 0 {
            return;
        }
        let color = if remaining <= 60_000 { Color::rgb_u8(255, 0, 0) } else { Color::BLACK };
        let (x, y, size) = if self.own && buying { (12.0, height - 42.0, 11) } else { (20.0, height - 50.0, 12) };
        text_sized(layout, at(x, y, width - x, 14.0), &countdown_text(&self.format, remaining), color, false, size);
    }
}

fn whole_area(resolvers: &mut dyn Resolvers<ClientState>) -> BaseLayoutInfo {
    with_single_resolver(resolvers, |resolver| {
        let available = resolver.push_available_area();
        BaseLayoutInfo {
            area: resolver.with_height(available.height.unwrap_or(0.0)),
        }
    })
}

/// A press picks a row up as `source`.
struct VendDrag {
    source: Cell<ItemSource>,
    item: RefCell<Option<InventoryItem<ResourceMetadata>>>,
    /// The row a press on a shop / purchase list selects (`purchase`, row).
    select: Cell<Option<(bool, usize)>>,
}

impl VendDrag {
    fn new() -> Self {
        Self {
            source: Cell::new(ItemSource::VendMirror),
            item: RefCell::new(None),
            select: Cell::new(None),
        }
    }
}

impl ClickHandler<ClientState> for VendDrag {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some((purchase, row)) = self.select.get() {
            queue.queue(InputEvent::Vending(VendingInput::Select { purchase, row }));
        }
        if let Some(item) = self.item.borrow().clone() {
            queue.queue(Event::SetMouseMode {
                mouse_mode: MouseMode::Custom {
                    mode: MouseInputMode::MoveItem {
                        source: self.source.get(),
                        item,
                    },
                },
            });
        }
    }
}

struct VendRight {
    target: Cell<Option<(ItemSource, u16)>>,
}

impl ClickHandler<ClientState> for VendRight {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some((source, index)) = self.target.get() {
            queue.queue(InputEvent::Vending(VendingInput::RightClick { source, index }));
        }
    }
}

/// A drop on a vending window.
struct VendDrop {
    destination: ItemSource,
}

impl DropHandler<ClientState> for VendDrop {
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        if let MouseMode::Custom {
            mode: MouseInputMode::MoveItem { source, item },
        } = mouse_mode
        {
            queue.queue(InputEvent::MoveItem {
                source: *source,
                destination: self.destination,
                item: item.clone(),
            });
        }
    }
}

/// The item list of a mirror window: 0 the cart (0x850020), 1 the inventory of the buying store setup (0x869E20),
/// 2 the inventory items a buying store wants (0x869F90). The own shop lists its stall.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GridKind {
    Mirror(u8),
    MyShop,
}

fn grid_items(state: &ClientState, kind: GridKind) -> Vec<(InventoryItem<ResourceMetadata>, u32)> {
    let vending = client_state().vending().follow_safe(state);
    match kind {
        // 0x850020 copies the cart; a stall reopened by 0x0A7E lists the inventory items at its indices (0x89A500).
        GridKind::Mirror(0) => match &vending.mirror_indices {
            Some(indices) => client_state()
                .inventory()
                .items()
                .follow_safe(state)
                .iter()
                .filter(|item| indices.contains(&item.index.0))
                .map(|item| (item.clone(), amount_of(item)))
                .collect(),
            None => client_state().cart().items().follow_safe(state).iter().map(|item| (item.clone(), amount_of(item))).collect(),
        },
        // 0x869E20: the inventory items whose id is in data\BuyingStoreItemList.txt (session +0x1718, 0x8598B0).
        GridKind::Mirror(1) => client_state()
            .inventory()
            .items()
            .follow_safe(state)
            .iter()
            .filter(|item| vending.buying_items.as_ref().is_some_and(|items| items.contains(&item.item_id.0)))
            .map(|item| (item.clone(), amount_of(item)))
            .collect(),
        GridKind::Mirror(_) => client_state()
            .inventory()
            .items()
            .follow_safe(state)
            .iter()
            .filter(|item| vending.shop_rows.iter().any(|row| row.item.item_id == item.item_id))
            .map(|item| (item.clone(), amount_of(item)))
            .collect(),
        GridKind::MyShop => vending.my_rows.iter().map(|row| (row.item.clone(), row.amount)).collect(),
    }
}

/// The grid of 0x60A4A0 over a vending list.
struct GridBody {
    kind: GridKind,
    offset: PageState,
    columns: PageState,
    visible: PageState,
    /// Space under the grid: 0x15 for the own shop ([+0xF8]), else the btnbar.
    bottom: f32,
    drag: VendDrag,
    right_click: Vec<VendRight>,
    drop: VendDrop,
}

impl Element<ClientState> for GridBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        let info = whole_area(resolvers);
        let scale = current_fixed_scale();
        let (columns, rows) = grid(info.area.width / scale, info.area.height / scale + 17.0 - (self.bottom - 21.0));
        self.columns.set(columns);
        self.visible.set(rows);
        if self.right_click.len() < columns * rows {
            self.right_click.resize_with(columns * rows, || VendRight { target: Cell::new(None) });
        }
        info
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        let (width, height) = (area.width / scale, area.height / scale + 17.0);
        let (columns, rows) = (self.columns.get().max(1), self.visible.get());

        let moving = moving_item(layout);
        if moving && self.kind != GridKind::MyShop && area.check().any_mouse_mode().run(layout) {
            layout.set_hovered();
            layout.register_drop_handler(&self.drop);
        }
        draw_grid_frame(layout, &at, width, height, columns, rows);

        let items = grid_items(state.get(&client_state()), self.kind);
        let total_rows = items.len().div_ceil(columns);
        let first = self.offset.get().min(total_rows.saturating_sub(rows)) * columns;
        let source = match self.kind {
            GridKind::MyShop => ItemSource::VendMyShop,
            GridKind::Mirror(_) => ItemSource::VendMirror,
        };
        for (number, (item, amount)) in items.iter().enumerate().skip(first).take(columns * rows) {
            let cell = number - first;
            let (x, y) = (44.0 + CELL * (cell % columns) as f32, 21.0 + CELL * (cell / columns) as f32);
            if !moving && at(x - 4.0, y - 4.0, CELL, CELL).check().run(layout) {
                if self.kind != GridKind::MyShop {
                    self.drag.source.set(source);
                    *self.drag.item.borrow_mut() = Some(item.clone());
                    layout.register_click_handler(MouseButton::Left, &self.drag);
                }
                if let Some(handler) = self.right_click.get(cell) {
                    handler.target.set(Some((source, item.index.0)));
                    layout.register_click_handler(MouseButton::Right, handler);
                }
            }
            draw_cell_item(layout, &at, x, y, item, *amount, scale);
        }
    }
}

/// The rows of the shop (`Shop`) or purchase (`Purchase`) window.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Shop,
    Purchase,
}

fn list_rows(vending: &VendingState, kind: ListKind) -> &[VendRow] {
    match kind {
        ListKind::Shop => &vending.shop_rows,
        ListKind::Purchase => &vending.purchase,
    }
}

/// One column of 32 px rows (0x60E120 / 0x60DBF0): itemwin_mid at (40, 17 + 32 r), the icon at (44, 21 + 32 r), the
/// name at (76, 29 + 32 r) and the price right aligned at w - 18.
struct ListBody {
    kind: ListKind,
    offset: PageState,
    visible: PageState,
    /// Total / limit line at (12, h - 21) (Purchase: "Total : %s Zeny"; buying shop: MSI 1735).
    footer: String,
    /// A timed shop ([+0xF8] 0x39): the frame and rows use h - [+0xF8] + 0x15 (0x60E171, 0x60E2F9).
    timed: bool,
    drag: VendDrag,
    right_click: Vec<VendRight>,
    drop: VendDrop,
}

impl ListBody {
    /// The height the frame and the rows are laid out in.
    fn frame_height(&self, height: f32) -> f32 {
        if self.timed { height - 36.0 } else { height }
    }
}

impl Element<ClientState> for ListBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        let info = whole_area(resolvers);
        let scale = current_fixed_scale();
        let rows = ((self.frame_height(info.area.height / scale + 17.0) - 38.0) / CELL).floor().max(1.0) as usize;
        self.visible.set(rows);
        if self.right_click.len() < rows {
            self.right_click.resize_with(rows, || VendRight { target: Cell::new(None) });
        }
        info
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        let (width, height) = (area.width / scale, area.height / scale + 17.0);
        let rows = self.visible.get();
        let vending_path = client_state().vending();
        let vending = state.get(&vending_path);
        let buying = vending.shop_buying;

        let moving = moving_item(layout);
        if moving && area.check().any_mouse_mode().run(layout) {
            layout.set_hovered();
            layout.register_drop_handler(&self.drop);
        }
        draw_grid_sides(layout, &at, width, self.frame_height(height));
        draw_footer(layout, &at, width, height, 2, 1);
        // itemwin_mid at (0x28, 0x11 + 32 r) (0x60E329), then colorchip (2, 2) over (0x48, 0x11, 32 columns - 0x20,
        // 32 rows) (0x60E396; columns (w - 0x28) / 32).
        draw(layout, "itemwin_mid", at(40.0, 17.0, CELL, CELL * rows as f32), TextureRegion::Repeat);
        let columns = ((width - 40.0) / CELL).floor();
        fill(layout, at(72.0, 17.0, CELL * columns - 32.0, CELL * rows as f32), Color::WHITE);

        let list = list_rows(vending, self.kind);
        let first = self.offset.get().min(list.len().saturating_sub(rows));
        let selected = match self.kind {
            ListKind::Shop => vending.shop_selected,
            ListKind::Purchase => vending.purchase_selected,
        };
        for (number, row) in list.iter().enumerate().skip(first).take(rows) {
            let line = (number - first) as f32;
            let source = match self.kind {
                ListKind::Shop => ItemSource::VendShop { row: number },
                ListKind::Purchase => ItemSource::VendPurchase { row: number },
            };
            // 0x60E120 / 0x60DBF0: the selected row [+0xDC] / [+0xE0] in colorchip (2, 6) #567FCF, 0xBF x 0x1C at
            // (0x28 + 32 column + 0x20, 0x13 + 32 r) (0x60E555 / 0x60DF51; one column).
            if selected == Some(number) {
                // Over itemwin_right (x 260..262): the exe paints it after the bitmaps.
                layout.add_fill(at(72.0, 19.0 + CELL * line, 191.0, 28.0), colorref(0xCF7F56));
            }
            if !moving && at(32.0, 19.0 + CELL * line, width - 50.0, 28.0).check().run(layout) {
                self.drag.source.set(source);
                self.drag.select.set(Some((self.kind == ListKind::Purchase, number)));
                *self.drag.item.borrow_mut() = Some(row.item.clone());
                layout.register_click_handler(MouseButton::Left, &self.drag);
                if let Some(handler) = self.right_click.get(number - first) {
                    handler.target.set(Some((source, row.item.index.0)));
                    layout.register_click_handler(MouseButton::Right, handler);
                }
            }
            let (x, y) = (44.0, 21.0 + CELL * line);
            // The buying shop draws the icon without its amount (0xA4B610) and "%d ea." (MSI 182) right aligned on the
            // width of "  100,000,000Z".
            let shows_amount = !(buying && self.kind == ListKind::Shop);
            draw_cell_item(layout, &at, x, y, &row.item, if shows_amount { row.amount } else { 0 }, scale);
            let name_width = match self.kind {
                ListKind::Shop => (width - 76.0 - 100.0).min(130.0),
                ListKind::Purchase => 90.0,
            };
            text(layout, at(76.0, 29.0 + CELL * line, name_width, 14.0), &row.item.metadata.name, Color::BLACK, false);
            let price = thousands(u64::from(row.price));
            let y = 29.0 + CELL * line;
            match self.kind {
                // 0x60E6F3..0x60E816: "Z" black at w - width("Z") - 0x12, then " %s " in the price colours of
                // 0xA8DED0 (the 0xA8FD70 pairs) left of it.
                ListKind::Shop => {
                    let z_width = text_width("Z", FONT);
                    let body = format!(" {price} ");
                    let body_width = text_width(&body, FONT);
                    text(layout, at(width - z_width - 18.0, y, z_width + 2.0, 14.0), "Z", Color::BLACK, false);
                    let area = at(width - z_width - body_width - 18.0, y, body_width + 2.0, 14.0);
                    colored_text(layout, area, &body, super::process::price_colors(i64::from(row.price)));
                }
                // 0x60E0D0: " %s Zeny" black, right aligned at w - 0x12 (0xA97510).
                ListKind::Purchase => text(layout, at(width - 218.0, y, 200.0, 14.0), &format!(" {price} Zeny"), Color::BLACK, true),
            }
            if !shows_amount {
                let offset = text_width("  100,000,000Z", FONT);
                text(layout, at(width - 218.0 - offset, 29.0 + CELL * line, 200.0, 14.0), &format!("{} ea.", row.amount), Color::BLACK, true);
            }
        }
        let footer = match self.kind {
            ListKind::Purchase => format!("Total : {} Zeny", thousands(vending.purchase_total())),
            ListKind::Shop => self.footer.clone(),
        };
        // The limit static [+0xE4] (0x608710: 160 x 15 at (12, h - 0x15)); a timed shop draws its footer
        // 0x579790(3, 0, 1) and moves the static to (0xAA, h - 0x14) (0x60E882, 0x60E9D1).
        let (x, y) = match self.timed {
            true => {
                draw_footer(layout, &at, width, height, 3, 1);
                (170.0, height - 20.0)
            }
            false => (12.0, height - 21.0),
        };
        text(layout, at(x, y, 200.0, 15.0), &footer, Color::BLACK, false);
    }
}

/// A price or quantity edit of the setup row shown in visible row `row` (the scroll offset of `offset` added).
#[derive(Clone, Copy)]
struct MakeEdit {
    offset: PageState,
    row: usize,
    amounts: bool,
}

impl MakeEdit {
    fn index(&self) -> usize {
        (self.offset.get() + self.row).min(VENDING_SLOTS - 1)
    }
}

impl Path<ClientState, String> for MakeEdit {
    fn follow<'a>(&self, state: &'a ClientState) -> Option<&'a String> {
        let vending = client_state().vending().follow_safe(state);
        let edits = if self.amounts { &vending.make_amounts } else { &vending.make_prices };
        edits.get(self.index())
    }

    fn follow_mut<'a>(&self, state: &'a mut ClientState) -> Option<&'a mut String> {
        let index = self.index();
        let vending = client_state().vending().follow_mut_safe(state);
        let edits = if self.amounts { &mut vending.make_amounts } else { &mut vending.make_prices };
        edits.get_mut(index)
    }
}

impl Selector<ClientState, String> for MakeEdit {
    fn select<'a>(&'a self, state: &'a ClientState) -> Option<&'a String> {
        self.follow(state)
    }
}

/// The texts of the setup window.
#[derive(Clone)]
pub struct MakeTexts {
    /// MSI 282.
    pub name: String,
    /// MSI 369 / 1721.
    pub price: String,
    /// MSI 3222.
    pub total: String,
    /// MSI 3223 / 3224.
    pub hint: String,
    /// MSI 2479.
    pub check: String,
    /// MSI 1723 (buying store limit).
    pub limit: String,
    /// MSI 1722 (buying store zeny).
    pub money: String,
    /// MSI 588 (buying store amount).
    pub each: String,
    /// MSI 3637 / 3638: Import and its tooltip.
    pub import: String,
    pub import_tip: String,
}

/// The price edit in setup row `row` (0x608F40: 94 x 16, moved by OnDraw to (w - 0x77, 0x36 + 42 row)).
const PRICE_X: f32 = 119.0;
/// The quantity edit of the buying store (42 x 16, OnDraw moves it to (w - 0xDD, 0x36 + 42 row)).
const AMOUNT_X: f32 = 221.0;

/// 0x60ECD0: the colorchip (2, 2) fill (0, 0x11, w, h - 0x26), the btnbar footer 0x579790(2, 0, 2) (buying) or
/// (2, 0, 1), MSI 282 at (2, 0x19), per shown row k: itemwin_mid (0xA4B710) at (3, 54 + 42 k), the vending labels
/// MSI 369 at (w - 0xA5, 57 + 42 k) and, for a valid price above 0, MSI 3222 at (w - 0xA5, 72 + 42 k) followed by the
/// taxed price with commas in the 0xA8FD70 colours; the buying store MSI 1721 at (w - 0x9B, 57 + 42 k), MSI 588 at
/// (w - 0xB0, 57 + 42 k) and MSI 3222 + the price with the tax at (w - 0x9B, 72 + 42 k). The pending items (list
/// [+0x128]) draw their icon at (7, 0x30 + 42 r) and their name (0x579EF0, 0x64 wide) at (0x27, 0x39 + 42 r). The red
/// hint is MSI 3223 at (5, h - 0x2B) or MSI 3224 at (5, h - 0x48); the buying store's footer is MSI 1723 at (5, h - 24)
/// with the limit edit and "Zeny", MSI 1722 at (5, h - 53), "%s Zeny" right at 0x9B and "Weight : %3d / %3d" right at
/// w - 0x14 (red at 50 % or more; a reopened setup "Max Weight : %3d").
/// The edits draw their own background (E8E8E8, a disabled vending price #989898: B6B6B6 less 0x1E) and text.
struct MakeBody {
    buying: bool,
    offset: PageState,
    texts: MakeTexts,
    drop: VendDrop,
}

impl Element<ClientState> for MakeBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        whole_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        let (width, height) = (area.width / scale, area.height / scale + 17.0);
        let vending_path = client_state().vending();
        let vending = state.get(&vending_path);

        if moving_item(layout) && area.check().any_mouse_mode().run(layout) {
            layout.set_hovered();
            layout.register_drop_handler(&self.drop);
        }
        let offset = self.offset.get();
        MAKE_EDITS.with(|edits| edits.set((offset, None)));
        let red = Color::rgb_u8(255, 0, 0);
        fill(layout, at(0.0, 17.0, width, height - 38.0), Color::WHITE);
        draw_footer(layout, &at, width, height, 2, if self.buying { 2 } else { 1 });
        text(layout, at(2.0, 25.0, 40.0, 14.0), &self.texts.name, Color::BLACK, false);
        // The name edit (bg E8E8E8) and its text (the text box draws none).
        fill(layout, at(41.0, 22.0, width - 66.0, 16.0), colorref(0xE8E8E8));

        // The buying store draws max([+0x12C], [+0x120]) rows (0x60EEC7), vending the shown rows [+0x13C].
        let visible = match self.buying {
            true => make_visible(true).min(vending.make_slots.max(vending.make_rows.len())),
            false => make_visible(false),
        };
        let label_x = if self.buying { width - 155.0 } else { width - 165.0 };
        let total_width = text_width(&self.texts.total, FONT);
        for k in 0..visible {
            let slot = offset + k;
            let top = 54.0 + MAKE_ROW * k as f32;
            draw(layout, "itemwin_mid", at(3.0, top, CELL, CELL), ORIGIN);
            if self.buying {
                text(layout, at(width - 176.0, top + 3.0, 21.0, 14.0), &self.texts.each, Color::BLACK, false);
            }
            text(layout, at(label_x, top + 3.0, 40.0, 14.0), &self.texts.price, Color::BLACK, false);
            if slot >= vending.make_slots {
                continue;
            }
            let enabled = self.buying || slot < vending.make_rows.len();
            let background = if enabled { 0xE8E8E8 } else { 0x989898 };
            fill(layout, at(width - PRICE_X, top, 94.0, 16.0), colorref(background));
            // The edit's text at (3, [+0xF0] + 2) (0x52D782, 0x5289B0).
            let price = vending.make_prices.get(slot).map_or("", String::as_str);
            let colors = match self.buying {
                true => super::process::BLACK_TEXT,
                false => vending.make_colors.get(slot).copied().unwrap_or(super::process::BLACK_TEXT),
            };
            colored_text(layout, at(width - PRICE_X + 3.0, top + 2.0, 91.0, 14.0), price, colors);
            if let Some(value) = super::input::price_value(price).filter(|value| *value > 0) {
                let value = super::input::taxed(value, self.buying);
                text(layout, at(label_x, top + 18.0, total_width + 2.0, 14.0), &self.texts.total, Color::BLACK, false);
                let area = at(label_x + total_width, top + 18.0, 160.0, 14.0);
                colored_text(layout, area, &thousands(value), super::process::price_colors(value as i64));
            }
        }
        for (number, row) in vending.make_rows.iter().enumerate().skip(offset).take(visible) {
            let y = 48.0 + MAKE_ROW * (number - offset) as f32;
            draw_cell_item(layout, &at, 7.0, y, &row.item, if self.buying { 0 } else { row.amount }, scale);
            text(layout, at(39.0, y + 9.0, 100.0, 14.0), &row.item.metadata.name, Color::BLACK, false);
        }
        if !self.buying {
            text(layout, at(5.0, height - 43.0, width - 10.0, 14.0), &self.texts.hint, red, false);
            return;
        }
        text(layout, at(5.0, height - 72.0, width - 10.0, 14.0), &self.texts.hint, red, false);
        let limit_x = text_width(&self.texts.limit, FONT) + 10.0;
        text(layout, at(5.0, height - 24.0, limit_x, 14.0), &self.texts.limit, Color::BLACK, false);
        text(layout, at(limit_x + 94.0 + 5.0, height - 24.0, 40.0, 14.0), "Zeny", Color::BLACK, false);
        text(layout, at(5.0, height - 53.0, 150.0, 14.0), &self.texts.money, Color::BLACK, false);
        let root = client_state();
        let state = state.get(&root);
        let zeny = crate::state::this_player().follow(state).map_or(0, |player| player.zeny);
        text(layout, at(155.0 - 150.0, height - 53.0, 150.0, 14.0), &format!("{} Zeny", thousands(u64::from(zeny))), Color::BLACK, true);
        // [0x11352F0] / [0x11352EC] hold the weights / 10 (0x7CDC41).
        let items = client_state().items().follow_safe(state);
        let (weight, maximum) = (items.weight / 10, items.maximum_weight / 10);
        let (line, color) = match vending.make_reopen {
            true => (format!("Max Weight : {maximum:3}"), Color::BLACK),
            false => {
                let heavy = weight * 100 / maximum.max(1) >= 50;
                (format!("Weight : {weight:3} / {maximum:3}"), if heavy { red } else { Color::BLACK })
            }
        };
        text(layout, at(width - 20.0 - 200.0, height - 53.0, 200.0, 14.0), &line, color, true);
    }
}

/// Visible setup rows: (h - 58) / 42.
fn make_visible(buying: bool) -> usize {
    let design = if buying { BUYING_MAKE_DESIGN } else { MAKE_DESIGN };
    ((design.1 - 58.0) / MAKE_ROW).floor() as usize
}

/// The frame of a vending window.
macro_rules! vend_window {
    ($title:expr, $class:expr, $recipe:expr, $design:expr, $resizable:expr, $skin:expr, $flat:expr) => {
        vend_window!($title, $class, $recipe, $design, ($design, $design), $resizable, $skin, $flat)
    };
    ($title:expr, $class:expr, $recipe:expr, $design:expr, $limits:expr, $resizable:expr, $skin:expr, $flat:expr) => {{
        use korangar_interface::prelude::*;
        let design: Design = $design;
        let (minimum, maximum): (Design, Design) = $limits;
        window! {
            title: $title,
            class: $class,
            theme: InterfaceThemeType::InGame,
            // No OnCreate of these windows adds sys_close (0x578590): Escape and the title strip do not close them.
            closable: false,
            resizable: $resizable,
            frame: selectors::frame($recipe),
            title_height: selectors::sized(theme().window().title_height(), 17.0, design),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, design),
            gaps: selectors::sized(theme().window().gaps(), 0.0, design),
            border: selectors::sized(theme().window().border(), 0.0, design),
            minimum_width: selectors::sized(theme().window().minimum_width(), minimum.0, design),
            maximum_width: selectors::sized(theme().window().maximum_width(), maximum.0, design),
            minimum_height: selectors::sized(theme().window().minimum_height(), minimum.1, design),
            maximum_height: selectors::sized(theme().window().maximum_height(), maximum.1, design),
            elements: either! {
                selector: selectors::is_original(),
                on_true: $skin,
                on_false: $flat,
            },
        }
    }};
}

/// The setup window (`UIMerchantShopMakeWnd`, 0x29 / 0xAE).
pub struct ShopMakeWindow {
    pub buying: bool,
    pub slots: usize,
    pub title: String,
    pub texts: MakeTexts,
    /// The Import button (0x602E30, only from 0x012D / 0x0810).
    pub import: bool,
}

impl CustomWindow<ClientState> for ShopMakeWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendShopMake)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let buying = self.buying;
        let design = if buying { BUYING_MAKE_DESIGN } else { MAKE_DESIGN };
        let (w, h) = design;
        let offset = PageState::default();
        let visible = PageState::default();
        visible.set(make_visible(buying));
        let slots = self.slots;
        let none = |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {};
        let name_path = client_state().vending().make_name();
        let limit_path = client_state().vending().make_limit();
        let check_path = client_state().vending().price_check();
        let ok = send(VendingInput::MakeOk { zero_ok: false, billion_ok: false });
        let cancel = send(VendingInput::MakeCancel);

        // A price edit takes input only while it is enabled: always for the buying store, for vending once its row
        // holds an item (0x61E046 clears [+0xD4]; a disabled edit takes no focus, 0x52F476 / 0x52F540). Its text and
        // background are drawn by `MakeBody` in the 0xA8FD70 colours.
        macro_rules! price {
            ($row:literal) => {{
                let path = MakeEdit { offset, row: $row, amounts: false };
                let enabled = move |state: &ClientState| {
                    let vending = client_state().vending().follow_safe(state);
                    let slot = offset.get() + $row;
                    slot < vending.make_slots && (vending.make_buying || slot < vending.make_rows.len())
                };
                at(w - PRICE_X, 54.0 + MAKE_ROW * $row as f32 - 17.0, 94.0, 16.0, either! {
                    selector: ComputedSelector::new_default(enabled),
                    on_true: Tracked {
                        offset,
                        row: $row,
                        inner: text_box! {
                            ghost_text: "",
                            state: path,
                            input_handler: DefaultHandler::<_, _, 14>::new(path, none),
                            focus_id: PriceFocus::<$row>,
                            hidable: false,
                            foreground_color: Color::TRANSPARENT,
                            hovered_foreground_color: Color::TRANSPARENT,
                            focused_foreground_color: Color::TRANSPARENT,
                            background_color: Color::TRANSPARENT,
                            hovered_background_color: Color::TRANSPARENT,
                            focused_background_color: Color::TRANSPARENT,
                            hide_icon_color: Color::TRANSPARENT,
                            hovered_hide_icon_color: Color::TRANSPARENT,
                            shadow_color: Color::TRANSPARENT,
                            shadow_padding: crate::graphics::ShadowPadding::default(),
                            height: selectors::scaled(18.0),
                            font_size: selectors::scaled_font(12.0),
                            corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
                            horizontal_alignment: HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
                            overflow_behavior: crate::loaders::OverflowBehavior::Shrink,
                        },
                    },
                    on_false: (),
                })
            }};
        }
        macro_rules! amount {
            ($row:literal, $focus:ident) => {{
                struct $focus;
                let path = MakeEdit { offset, row: $row, amounts: true };
                at(w - AMOUNT_X, 54.0 + MAKE_ROW * $row as f32 - 17.0, 42.0, 16.0, skin_text_box!(path, DefaultHandler::<_, _, 5>::new(path, none), $focus, false, ""))
            }};
        }
        struct NameField;
        struct LimitField;
        let limit_x = text_width(&self.texts.limit, FONT) + 10.0;
        let import = send(VendingInput::Import);
        let has_import = self.import;

        let skin = fixed_layout! {
            width: w,
            height: h - 17.0,
            scale: selectors::scale_selector(design),
            children: (
                at(0.0, 0.0, w, h - 17.0, MakeBody { buying, offset, texts: self.texts.clone(), drop: VendDrop { destination: ItemSource::VendMake } }),
                at(41.0, 5.0, w - 66.0, 16.0, skin_text_box!(name_path, DefaultHandler::<_, _, 36>::new(name_path, none), NameField, false, "")),
                price!(0),
                price!(1),
                price!(2),
                price!(3),
                at(0.0, 0.0, 0.0, 0.0, either! {
                    selector: ComputedSelector::new_default(move |_: &ClientState| buying),
                    on_true: (
                        price!(4),
                        amount!(0, Amount0),
                        amount!(1, Amount1),
                        amount!(2, Amount2),
                        amount!(3, Amount3),
                        amount!(4, Amount4),
                        // OnDraw 0x60F1BA: Move(width(MSI 1723) + 10, h - 24).
                        at(limit_x, h - 24.0 - 17.0, 94.0, 16.0, skin_text_box!(limit_path, DefaultHandler::<_, _, 15>::new(limit_path, none), LimitField, false, "")),
                    ),
                    on_false: (
                        at(12.0, h - 37.0, 12.0, 12.0, skin_checkbox! { checked: check_path }),
                        at(26.0, h - 37.0, 140.0, 12.0, skin_text! { text: self.texts.check.clone(), font_size: 11.0 }),
                    ),
                }),
                at(w - 15.0, 0.0, 14.0, h - 58.0, skin_scroll! {
                    recipe: "vertical",
                    offset: offset,
                    rows: ComputedSelector::new_default(move |_: &ClientState| slots),
                    visible: visible,
                }),
                at(w - 92.0, h - 41.0, 42.0, 20.0, skin_button! { recipe: "ok", event: ok.clone() }),
                at(w - 46.0, h - 41.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel.clone() }),
                // 0x602E30: Import (id 0x228) 60 x 20 at (w - 156, h - 24), tooltip MSI 3638; disabled while a load runs.
                at(w - 156.0, h - 24.0 - 17.0, 60.0, 20.0, either! {
                    selector: ComputedSelector::new_default(move |_: &ClientState| has_import),
                    on_true: TextButton {
                        text: self.texts.import.clone(),
                        tooltip: self.texts.import_tip.clone(),
                        import: true,
                        event: import.clone(),
                    },
                    on_false: (),
                }),
            ),
        };
        let flat = (
            button! { text: "OK", event: ok },
            button! { text: "Cancel", event: cancel },
        );
        vend_window!(self.title.clone(), Self::window_class(), if buying { recipe::VEND_MAKE_BUYING } else { recipe::VEND_MAKE }, design, false, skin, flat)
    }
}

/// UIBasicButton 0x521400 with a text (0x5267E0, 12 px, centred): btn_{out,over,press,disable}_{left,mid,right}
/// (0x52BDE0); the text out D7D7D7 at (+1, +1) under 000000, over C7A796 under 000000, pressed FFFFFF under 000000 at
/// (+1, +1), disabled E2E2E2 over 6F6F6F at (+1, +1). Disabled here while Import waits ([+0xAC] = 1, 0x61F1B8).
struct TextButton<E> {
    text: String,
    /// None when empty.
    tooltip: String,
    /// The Import button: disabled while a load runs.
    import: bool,
    event: E,
}

impl<E: ClickHandler<ClientState>> Element<ClientState> for TextButton<E> {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        whole_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let disabled = self.import && *state.get(&client_state().vending().import_busy());
        let hovered = !disabled && area.check().run(layout);
        let pressed = hovered && crate::interface::skin::mouse_down();
        let kind = match (disabled, pressed, hovered) {
            (true, ..) => "disable",
            (_, true, _) => "press",
            (_, _, true) => "over",
            _ => "out",
        };
        let (left, _) = texture_size(&format!("btn_{kind}_left"));
        let (right, _) = texture_size(&format!("btn_{kind}_right"));
        let width = area.width / scale;
        let at = |x: f32, width: f32| rect(area, scale, x, 0.0, width, area.height / scale);
        draw(layout, &format!("btn_{kind}_left"), at(0.0, left), ORIGIN);
        draw(layout, &format!("btn_{kind}_mid"), at(left, width - left - right), TextureRegion::Repeat);
        draw(layout, &format!("btn_{kind}_right"), at(width - right, right), ORIGIN);
        // (colour, dx, dy) in draw order (0x52BDE0).
        let pairs = match kind {
            "disable" => [(0xE2E2E2, 0.0, 0.0), (0x6F6F6F, 1.0, 1.0)],
            "press" => [(0xFFFFFF, 0.0, 0.0), (0x000000, 1.0, 1.0)],
            "over" => [(0xC7A796, 1.0, 1.0), (0x000000, 0.0, 0.0)],
            _ => [(0xD7D7D7, 1.0, 1.0), (0x000000, 0.0, 0.0)],
        };
        let x = ((width - text_width(&self.text, FONT)) / 2.0).floor();
        let y = ((area.height / scale - 12.0) / 2.0).floor();
        for (color, dx, dy) in pairs {
            text(layout, rect(area, scale, x + dx, y + dy, width, 14.0), &self.text, colorref(color), false);
        }
        if hovered {
            layout.register_click_handler(MouseButton::Left, &self.event);
            if !self.tooltip.is_empty() {
                layout.add_tooltip(&self.tooltip, ImportTooltip.tooltip_id());
            }
        }
    }
}

struct ImportTooltip;

/// A grid window over a vending list (`UIMerchantMirrorItemWnd` or the own shop's grid).
fn grid_skin<'a>(kind: GridKind, bottom: f32) -> impl Element<ClientState> + 'a {
    use korangar_interface::prelude::*;

    let offset = PageState::default();
    let columns = PageState::default();
    let visible = PageState::default();
    columns.set(7);
    visible.set(2);
    let rows = move |state: &ClientState| grid_items(state, kind).len().div_ceil(columns.get().max(1));
    let destination = match kind {
        GridKind::Mirror(2) => ItemSource::VendMirror,
        GridKind::Mirror(_) => ItemSource::VendMirror,
        GridKind::MyShop => ItemSource::VendMyShop,
    };
    fixed_layout! {
        width: 0.0,
        height: 0.0,
        scale: selectors::scale_selector(LIST_DESIGN),
        children: (
            at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], GridBody {
                kind,
                offset,
                columns,
                visible,
                bottom,
                drag: VendDrag::new(),
                right_click: Vec::new(),
                drop: VendDrop { destination },
            }),
            at_relative(-15.0, -3.0, 14.0, -bottom, [1.0, 0.0, 0.0, 1.0], skin_scroll! {
                recipe: "vertical",
                offset: offset,
                rows: ComputedSelector::new_default(rows),
                visible: visible,
            }),
        ),
    }
}

/// The item list beside the setup window or the buying store (`UIMerchantMirrorItemWnd` 0x2A / 0xAF / 0xB3).
pub struct MirrorWindow {
    /// 0 cart, 1 buying store setup, 2 selling to a buying store.
    pub mode: u8,
    /// MSI 232 / 1733 / 1738.
    pub title: String,
}

impl CustomWindow<ClientState> for MirrorWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendMirror)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;
        let skin = grid_skin(GridKind::Mirror(self.mode), 21.0);
        let flat = (text! { text: self.title.clone() },);
        // btn_resize 7 (0x608C07), SendMsg 0x61D750: 232..320 x 120..240 snapped to 280 + 32 n by 120 + 32 n.
        let limits = (crate::features::cart::windows::MINIMUM, crate::features::cart::windows::MAXIMUM);
        vend_window!(self.title.clone(), Self::window_class(), recipe::VEND_LIST, LIST_DESIGN, limits, selectors::is_original(), skin, flat)
    }
}

/// Another player's shop (`UIMerchantItemShopWnd` 0x2B / 0xB1): "%s - %s" (owner, MSI 227 / 1737).
pub struct ShopWindow {
    pub buying: bool,
    pub title: String,
    /// MSI 1735 with the limit (buying store, at (12, h - 21)).
    pub limit: String,
    /// A timed store (0x622D10, `shop_expire`): the window 36 px higher, snapped by 0x61D030.
    pub timed: bool,
    /// MSI 2927.
    pub countdown: String,
}

impl CustomWindow<ClientState> for ShopWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendShop)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;
        let design = if self.buying { BUYING_SHOP_DESIGN } else { LIST_DESIGN };
        let timed = self.timed;
        let design = if timed { timed_design(design) } else { design };
        let offset = PageState::default();
        let visible = PageState::default();
        visible.set(2);
        let rows = |state: &ClientState| client_state().vending().shop_rows().follow_safe(state).len();
        // The scroll bar keeps its OnCreate size: 0x61D030 moves no child.
        let scroll_bottom = if timed { 21.0 + design.1 - 120.0 } else { 21.0 };
        let skin = fixed_layout! {
            width: 0.0,
            height: 0.0,
            scale: selectors::scale_selector(design),
            children: (
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], ListBody {
                    kind: ListKind::Shop,
                    offset,
                    visible,
                    footer: if self.buying { self.limit.clone() } else { String::new() },
                    timed,
                    drag: VendDrag::new(),
                    right_click: Vec::new(),
                    drop: VendDrop { destination: ItemSource::VendShop { row: 0 } },
                }),
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], either! {
                    selector: ComputedSelector::new_default(move |_: &ClientState| timed),
                    on_true: Countdown { own: false, format: self.countdown.clone() },
                    on_false: (),
                }),
                at_relative(-15.0, -3.0, 14.0, -scroll_bottom, [1.0, 0.0, 0.0, 1.0], skin_scroll! {
                    recipe: "vertical",
                    offset: offset,
                    rows: ComputedSelector::new_default(rows),
                    visible: visible,
                }),
            ),
        };
        let flat = (text! { text: self.title.clone() },);
        vend_window!(self.title.clone(), Self::window_class(), if self.buying { recipe::VEND_SHOP_BUYING } else { recipe::VEND_LIST }, design, false, skin, flat)
    }
}

/// The purchase (sell) list (`UIMerchantItemPurchaseWnd` 0x2C / 0xB2): title MSI 228 (MSI 168), buy (sell) at
/// (w - 106, h - 24), cancel at (w - 61, h - 24).
pub struct PurchaseWindow {
    pub buying: bool,
    pub title: String,
}

impl CustomWindow<ClientState> for PurchaseWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendPurchase)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;
        let (w, h) = LIST_DESIGN;
        let buying = self.buying;
        let offset = PageState::default();
        let visible = PageState::default();
        visible.set(2);
        let rows = |state: &ClientState| client_state().vending().purchase().follow_safe(state).len();
        let ok = send(VendingInput::PurchaseOk);
        let cancel = send(VendingInput::PurchaseCancel);
        let skin = fixed_layout! {
            width: w,
            height: h - 17.0,
            scale: selectors::scale_selector(LIST_DESIGN),
            children: (
                at(0.0, 0.0, w, h - 17.0, ListBody {
                    kind: ListKind::Purchase,
                    offset,
                    visible,
                    footer: String::new(),
                    timed: false,
                    drag: VendDrag::new(),
                    right_click: Vec::new(),
                    drop: VendDrop { destination: ItemSource::VendPurchase { row: 0 } },
                }),
                at(w - 15.0, -3.0, 14.0, h - 38.0, skin_scroll! {
                    recipe: "vertical",
                    offset: offset,
                    rows: ComputedSelector::new_default(rows),
                    visible: visible,
                }),
                at(w - 106.0, h - 41.0, 42.0, 20.0, either! {
                    selector: ComputedSelector::new_default(move |_: &ClientState| buying),
                    on_true: skin_button! { recipe: "sell", event: ok.clone() },
                    on_false: skin_button! { recipe: "buy", event: ok.clone() },
                }),
                at(w - 61.0, h - 41.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel.clone() }),
            ),
        };
        let flat = (button! { text: "OK", event: ok }, button! { text: "Cancel", event: cancel });
        vend_window!(self.title.clone(), Self::window_class(), recipe::VEND_LIST, LIST_DESIGN, false, skin, flat)
    }
}

/// The own shop (`UIMerchantItemMyShopWnd` 0x2D / 0xB0): "%s : %s" (MSI 226 / 1734, the shop name), the notify box
/// 240 x 12 at (12, h - 18) (MSI 2642 / 2698), close at (w - 61, h - 24); the buying store shows MSI 1735 at (12, h - 26).
pub struct MyShopWindow {
    pub buying: bool,
    pub title: String,
    pub check: String,
    pub limit: String,
    /// A timed stall (0x620310): 280 x 152 ([+0xF8] 0x39, snapped by 0x61BD00), no notify box ([+0xE4] hidden) and
    /// button 0x1F2.
    pub timed: bool,
    /// MSI 2925, the text of button 0x1F2.
    pub button: String,
    /// MSI 2927.
    pub countdown: String,
}

impl CustomWindow<ClientState> for MyShopWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendMyShop)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;
        let timed = self.timed;
        let design = if timed { timed_design(LIST_DESIGN) } else { LIST_DESIGN };
        let w = design.0;
        let close = send(VendingInput::MyShopClose);
        let timed_close = send(VendingInput::TimedClose);
        let notify = client_state().vending().notify();
        // Relative to the bottom of the body (h - 12 / h - 18 in window coordinates).
        let check_y = if self.buying { -12.0 } else { -18.0 };
        let limit = if self.buying { self.limit.clone() } else { String::new() };
        // The resize 0x61BD00 moves the scroll bar, the notify box to (12, h - 18 / h - 12), the limit to (12, h - 26)
        // and close to (w - 61, h - 24); button 0x1F2 stays.
        let skin = fixed_layout! {
            width: 0.0,
            height: 0.0,
            scale: selectors::scale_selector(design),
            children: (
                // 0x61BD72: the grid's rows and scroll bar end [+0xF8] above the bottom.
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], grid_skin(GridKind::MyShop, if timed { 57.0 } else { 21.0 })),
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], either! {
                    selector: ComputedSelector::new_default(move |_: &ClientState| timed),
                    on_true: Countdown { own: true, format: self.countdown.clone() },
                    on_false: (),
                }),
                at_relative(12.0, -26.0, 200.0, 12.0, [0.0, 1.0, 0.0, 0.0], skin_text! { text: limit, font_size: 12.0 }),
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], either! {
                    selector: ComputedSelector::new_default(move |_: &ClientState| timed),
                    // 0x620384: Move(w - 42 - 0x42, h - 0x18) at the height before the resize (120).
                    on_true: at(w - 42.0 - 66.0, 120.0 - 24.0 - 17.0, 42.0, 20.0, TextButton {
                        text: self.button.clone(),
                        tooltip: String::new(),
                        import: false,
                        event: timed_close.clone(),
                    }),
                    on_false: (
                        at_relative(12.0, check_y, 12.0, 12.0, [0.0, 1.0, 0.0, 0.0], skin_checkbox! { checked: notify }),
                        at_relative(26.0, check_y, 226.0, 12.0, [0.0, 1.0, 0.0, 0.0], skin_text! { text: self.check.clone(), font_size: 11.0 }),
                    ),
                }),
                at_relative(-61.0, -24.0, 42.0, 20.0, [1.0, 1.0, 0.0, 0.0], skin_button! { recipe: "close", event: close.clone() }),
            ),
        };
        let flat = (text! { text: self.title.clone() }, button! { text: "Close", event: close });
        // btn_resize 7 (0x60708E), SendMsg 0x61BD00: 232..320 x 120..240 snapped to 280 + 32 n by 120 + 32 n.
        let limits = (crate::features::cart::windows::MINIMUM, crate::features::cart::windows::MAXIMUM);
        vend_window!(self.title.clone(), Self::window_class(), recipe::VEND_LIST, design, limits, selectors::is_original(), skin, flat)
    }
}

/// The deal confirmation (`UIMerchantPurchaseMSGWnd` 0xE6): MSI 2326 title, statics 200 x 15 at (10, 20) MSI 2327,
/// (10, 40) the total + MSI 2328, (10, 60) MSI 2329; buy at (w - 106, h - 24), cancel at (w - 61, h - 24).
pub struct ConfirmWindow {
    pub texts: [String; 4],
    pub total: u64,
}

impl CustomWindow<ClientState> for ConfirmWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;
        let (w, h) = CONFIRM_DESIGN;
        let [title, first, unit, last] = self.texts;
        let total = format!("{}{unit}", thousands(self.total));
        let buy = send(VendingInput::ConfirmBuy);
        let cancel = send(VendingInput::ConfirmCancel);
        let skin = fixed_layout! {
            width: w,
            height: h - 17.0,
            scale: selectors::scale_selector(CONFIRM_DESIGN),
            children: (
                at(0.0, 0.0, w, h - 17.0, ConfirmFooter),
                at(10.0, 3.0, 200.0, 15.0, skin_text! { text: first.clone(), font_size: 12.0 }),
                at(10.0, 23.0, 200.0, 15.0, skin_text! { text: total.clone(), font_size: 12.0 }),
                at(10.0, 43.0, 200.0, 15.0, skin_text! { text: last.clone(), font_size: 12.0 }),
                at(w - 106.0, h - 41.0, 42.0, 20.0, skin_button! { recipe: "buy", event: buy.clone() }),
                at(w - 61.0, h - 41.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel.clone() }),
            ),
        };
        let flat = (text! { text: format!("{first} {total}") }, button! { text: "Buy", event: buy }, button! { text: "Cancel", event: cancel });
        vend_window!(title, Self::window_class(), recipe::VEND_CONFIRM, CONFIRM_DESIGN, false, skin, flat)
    }
}

/// PurchaseMSG OnDraw 0x60DBC0: the btnbar footer 0x579790(2, 0, 1) under the buttons.
struct ConfirmFooter;

impl Element<ClientState> for ConfirmFooter {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        whole_area(resolvers)
    }

    fn lay_out<'a>(&'a self, _: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        draw_footer(layout, &at, area.width / scale, area.height / scale + 17.0, 2, 1);
    }
}

/// The yes / no box of the setup OK (MSI 604 / 2467).
pub struct QuestionWindow {
    pub text: String,
}

impl CustomWindow<ClientState> for QuestionWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendQuestion)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        crate::features::party::windows::message_box(
            self.text,
            Self::window_class(),
            "Message",
            InputEvent::Vending(VendingInput::Question { accept: true }),
            InputEvent::Vending(VendingInput::Question { accept: false }),
        )
    }
}

/// "%02d/%02d - %02d:%02d:%02d" (month, day, hour, minute, second) of a time32 in local time.
pub(crate) fn log_date(date: u32) -> String {
    use chrono::{Datelike, TimeZone, Timelike};
    match chrono::Local.timestamp_opt(i64::from(date), 0).single() {
        Some(time) => format!("{:02}/{:02} - {:02}:{:02}:{:02}", time.month(), time.day(), time.hour(), time.minute(), time.second()),
        None => String::new(),
    }
}

/// 0xA78BB0: the colorchip fill (0, 17, w, h - 38), itemwin_left / right, itemwin_mid at (40, 17 + 32 r), the icon at
/// (44, 21 + 32 r), the name (26 characters) at (w - 370, 29 + 32 r), " %10s Zeny" at + 150 and the date at + 260.
struct LogBody {
    offset: PageState,
    visible: PageState,
}

impl Element<ClientState> for LogBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        whole_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        let (width, height) = (area.width / scale, area.height / scale + 17.0);
        let rows = ((height - 38.0) / CELL).floor().max(1.0) as usize;
        self.visible.set(rows);
        fill(layout, at(0.0, 17.0, width, height - 38.0), Color::WHITE);
        let tiles = ((height - 38.0) / 8.0).ceil() as usize;
        let (right_width, _) = texture_size("itemwin_right");
        for tile in 0..tiles {
            let y = 17.0 + 8.0 * tile as f32;
            draw(layout, "itemwin_left", at(0.0, y, texture_size("itemwin_left").0, 8.0), ORIGIN);
            draw(layout, "itemwin_right", at(width - right_width, y, right_width, 8.0), ORIGIN);
        }
        draw_footer(layout, &at, width, height, 2, 1);
        let log_path = client_state().vending().log();
        let log = state.get(&log_path);
        let first = self.offset.get().min(log.len().saturating_sub(rows));
        for (number, entry) in log.iter().enumerate().skip(first).take(rows) {
            let line = (number - first) as f32;
            draw(layout, "itemwin_mid", at(40.0, 17.0 + CELL * line, CELL, CELL), ORIGIN);
            draw_cell_item(layout, &at, 44.0, 21.0 + CELL * line, &entry.item, entry.amount, scale);
            let x = width - 370.0;
            let name: String = entry.item.metadata.name.chars().take(26).collect();
            text(layout, at(x, 29.0 + CELL * line, 150.0, 14.0), &name, Color::BLACK, false);
            let zeny = format!(" {:>10} Zeny", thousands(entry.zeny.unsigned_abs()));
            text(layout, at(x + 150.0, 29.0 + CELL * line, 110.0, 14.0), &zeny, Color::BLACK, false);
            text(layout, at(x + 260.0, 29.0 + CELL * line, 110.0, 14.0), &log_date(entry.date), Color::BLACK, false);
        }
    }
}

/// The sell / purchase history (0x101 / 0x102, MSI 2559 / 2560), shown when the own shop closes.
pub struct LogWindow {
    pub title: String,
}

impl CustomWindow<ClientState> for LogWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::VendLog)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;
        let (w, h) = LOG_DESIGN;
        let offset = PageState::default();
        let visible = PageState::default();
        visible.set(3);
        let rows = |state: &ClientState| client_state().vending().log().follow_safe(state).len();
        let close = send(VendingInput::LogClose);
        let skin = fixed_layout! {
            width: w,
            height: h - 17.0,
            scale: selectors::scale_selector(LOG_DESIGN),
            children: (
                at(0.0, 0.0, w, h - 17.0, LogBody { offset, visible }),
                at(w - 15.0, -3.0, 14.0, h - 38.0, skin_scroll! {
                    recipe: "vertical",
                    offset: offset,
                    rows: ComputedSelector::new_default(rows),
                    visible: visible,
                }),
                at(w - 61.0, h - 41.0, 42.0, 20.0, skin_button! { recipe: "close", event: close.clone() }),
            ),
        };
        let flat = (button! { text: "Close", event: close },);
        vend_window!(self.title.clone(), Self::window_class(), recipe::VEND_LOG, LOG_DESIGN, false, skin, flat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry() {
        assert_eq!(make_visible(false), 4);
        assert_eq!(make_visible(true), 5);
        assert_eq!(log_date(0).len(), "01/01 - 00:00:00".len());
        assert_eq!(timed_design(LIST_DESIGN), (280.0, 152.0));
        assert_eq!(timed_design(BUYING_SHOP_DESIGN), (344.0, 152.0));
    }

    #[test]
    fn countdown() {
        let format = "%02d day %02d hour %02d min %02d sec";
        assert_eq!(countdown_text(format, 90_061_000), "01 day 01 hour 01 min 01 sec");
        assert_eq!(countdown_text(format, 59_999), "00 day 00 hour 00 min 59 sec");
    }
}
