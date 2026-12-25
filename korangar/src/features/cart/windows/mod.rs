//! The cart windows in the original look: `UIMerchantItemWnd` (window 0x28, MakeWindow 0x63638C, Create(280, 120),
//! OnCreate 0x608840, OnDraw 0x60EA10 over the base draw 0x60A4A0, SendMsg 0x61D390, right click 0x6159D0) and the
//! select cart window `UISelectCartWnd` (window 0x5F, 385 wide, OnCreate 0x58BF90, OnDraw 0x593990, SendMsg 0x5A6EB0).
//! Coordinates are the exe's window coordinates; the elements subtract the 17 px title strip.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use korangar_components::skin_scroll;
use korangar_interface::MouseMode;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, DropHandler, Event, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::{InventoryItem, InventoryItemDetails};
use rust_state::{PathExt, State};

use super::input::CartInput;
use super::state::CartStatePathExt;
use crate::features::storage::amount_of;
use crate::features::storage::windows::{count_color, draw_amount, draw_grade, fill, moving_item, rect, text_width};
use crate::graphics::Color;
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::ItemSource;
use crate::interface::skin::components::{ORIGIN, PageState, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::renderer::{LayoutExt, TextureRegion};
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::{Actions, ResourceMetadata};

/// MakeWindow 0x28: Create(280, 120).
pub const DESIGN: Design = (280.0, 120.0);
/// SendMsg 0x61D390 button 7: 232..320 x 120..240 snapped to 280 + 32 n by 120 + 32 n.
pub const MINIMUM: Design = (248.0, 120.0);
pub const MAXIMUM: Design = (312.0, 216.0);
/// MakeWindow 0x5F: 385 wide; SendMsg 0x22 sets the height to 98 per row of five buttons.
pub const SELECT_DESIGN: Design = (385.0, 98.0);
const CELL: f32 = 32.0;

/// The grid of a window `width` x `height` (OnCreate 0x608A90 / button 7: (w - 40) / 32 columns, (h - 38) / 32 rows).
pub(crate) fn grid(width: f32, height: f32) -> (usize, usize) {
    (((width - 40.0) / CELL).floor().max(1.0) as usize, ((height - 38.0) / CELL).floor().max(1.0) as usize)
}

/// The two colorchip (2, 2) fills of 0x60A5BD: (20, 17, (w - 60) % 32, h - 38) and (20, 17 + 32 rows, w - 24,
/// (h - 38) % 32), as `(x, y, width, height)`.
pub(crate) fn chip_fills(width: f32, height: f32) -> [(f32, f32, f32, f32); 2] {
    let (w, h) = (width as i32, height as i32);
    [
        (20.0, 17.0, ((w - 60) % 32) as f32, (h - 38) as f32),
        (20.0, (17 + (h - 38) / 32 * 32) as f32, (w - 24) as f32, ((h - 38) % 32) as f32),
    ]
}

/// The btnbar footer 0x579790(variant, width, rows) for a window `width` wide: `btnbar_left%d` at (0, h - lh * k)
/// for k = 1..=rows (0x579843), `btnbar_right%d` at (w - right, h - lh * k) (0x5798E0), then per row
/// ceil((w - left - right) / mid) `btnbar_mid%d` from x `left` (0x5799B4, over the right cap). Variant 0 has no
/// number (0x5797F4). Returns (texture, x, rise above the bottom); every row rises by the left cap's height `lh`.
pub(crate) fn footer_tiles(variant: u8, width: f32, rows: usize, left: (f32, f32), mid: f32, right: f32) -> Vec<(String, f32, f32)> {
    let name = |part: &str| match variant {
        0 => format!("btnbar_{part}"),
        variant => format!("btnbar_{part}{variant}"),
    };
    let rise = |row: usize| left.1 * (row + 1) as f32;
    let mut tiles: Vec<(String, f32, f32)> = (0..rows).map(|row| (name("left"), 0.0, rise(row))).collect();
    tiles.extend((0..rows).map(|row| (name("right"), width - right, rise(row))));
    if mid > 0.0 {
        let count = ((width - left.0 - right) / mid).ceil().max(0.0) as usize;
        for row in 0..rows {
            tiles.extend((0..count).map(|index| (name("mid"), left.0 + mid * index as f32, rise(row))));
        }
    }
    tiles
}

pub(crate) fn texture_size(name: &str) -> (f32, f32) {
    crate::interface::skin::assets()
        .and_then(|assets| assets.texture(name))
        .map_or((0.0, 0.0), |texture| (texture.width, texture.height))
}

/// The frame of the shared item grid 0x60A4A0 (cart, mirror, own shop): itemwin_left / itemwin_right every 8 px
/// from y 17 (ceil((h - 38) / 8) tiles), the colorchip fills, the btnbar footer and the itemwin_mid grid at (40, 17).
/// The footer is 0x579790(2 if [+0x98] else 0, 0, 1) (0x60A653); every merchant window that draws this sets [+0x98]
/// (cart 0x5FD4EB, mirror 0x5FD564, own shop 0x5FD24E, shop 0x5FD44E), so it is variant 2.
pub(crate) fn draw_grid_frame<'a>(layout: &mut WindowLayout<'a, ClientState>, at: &impl Fn(f32, f32, f32, f32) -> Area, width: f32, height: f32, columns: usize, rows: usize) {
    draw_grid_sides(layout, at, width, height);
    draw_footer(layout, at, width, height, 2, 1);
    if columns > 0 && rows > 0 {
        draw(layout, "itemwin_mid", at(40.0, 17.0, CELL * columns as f32, CELL * rows as f32), TextureRegion::Repeat);
    }
    // btn_resize (id 7 at (w - 15, h - 15)) of the cart (0x6089D9), mirror (0x608C07) and own shop (0x60708E): a child
    // window, so it is drawn over the footer.
    let (grip_width, grip_height) = texture_size("grip");
    draw(layout, "grip", at(width - 15.0, height - 15.0, grip_width, grip_height), ORIGIN);
}

/// The itemwin_left / itemwin_right tiles and the colorchip fills of a grid frame laid out `height` high.
pub(crate) fn draw_grid_sides<'a>(layout: &mut WindowLayout<'a, ClientState>, at: &impl Fn(f32, f32, f32, f32) -> Area, width: f32, height: f32) {
    let tiles = ((height - 38.0) / 8.0).ceil().max(0.0) as usize;
    let (right_width, _) = texture_size("itemwin_right");
    for tile in 0..tiles {
        let y = 17.0 + 8.0 * tile as f32;
        draw(layout, "itemwin_left", at(0.0, y, texture_size("itemwin_left").0, 8.0), ORIGIN);
        draw(layout, "itemwin_right", at(width - right_width, y, right_width, 8.0), ORIGIN);
    }
    for (x, y, fill_width, fill_height) in chip_fills(width, height) {
        if fill_width > 0.0 && fill_height > 0.0 {
            fill(layout, at(x, y, fill_width, fill_height), Color::WHITE);
        }
    }
}

/// The btnbar footer 0x579790(`variant`, 0, `rows`) along the bottom of a window `width` x `height`.
pub(crate) fn draw_footer<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    at: &impl Fn(f32, f32, f32, f32) -> Area,
    width: f32,
    height: f32,
    variant: u8,
    rows: usize,
) {
    let suffix = match variant {
        0 => String::new(),
        variant => variant.to_string(),
    };
    let left = texture_size(&format!("btnbar_left{suffix}"));
    let (mid, _) = texture_size(&format!("btnbar_mid{suffix}"));
    let (right, _) = texture_size(&format!("btnbar_right{suffix}"));
    for (name, x, rise) in footer_tiles(variant, width, rows, left, mid, right) {
        let (tile_width, tile_height) = texture_size(&name);
        draw(layout, &name, at(x, height - rise, tile_width, tile_height), ORIGIN);
    }
}

/// The icon draw 0xA4B750 of a cell at (`x`, `y`): the icon, the amount of a stack and the grade icon.
pub(crate) fn draw_cell_item<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    at: &impl Fn(f32, f32, f32, f32) -> Area,
    x: f32,
    y: f32,
    item: &InventoryItem<ResourceMetadata>,
    amount: u32,
    scale: f32,
) {
    if let Some(texture) = &item.metadata.texture {
        layout.add_texture(at(x, y, 24.0, 24.0), texture.clone(), Color::WHITE, false);
    }
    // the callers pass 0 where the window shows no amount (search rows, buying rows)
    if amount > 0 && let InventoryItemDetails::Regular { .. } = item.details {
        draw_amount(layout, at, x, y, amount, scale);
    }
    draw_grade(layout, at, x, y, item);
}

struct CellDrag {
    item: RefCell<Option<InventoryItem<ResourceMetadata>>>,
}

impl ClickHandler<ClientState> for CellDrag {
    /// A press picks the item up (`ItemSource::Cart`); dropping it on the inventory or the storage moves it.
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(item) = self.item.borrow().clone() {
            queue.queue(Event::SetMouseMode {
                mouse_mode: MouseMode::Custom {
                    mode: MouseInputMode::MoveItem {
                        source: ItemSource::Cart,
                        item,
                    },
                },
            });
        }
    }
}

struct CellRightClick {
    index: Cell<Option<u16>>,
}

impl ClickHandler<ClientState> for CellRightClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(index) = self.index.get() {
            queue.queue(InputEvent::Cart(CartInput::RightClick { index }));
        }
    }
}

struct CartDrop;

impl DropHandler<ClientState> for CartDrop {
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        if let MouseMode::Custom {
            mode: MouseInputMode::MoveItem { source, item },
        } = mouse_mode
        {
            queue.queue(InputEvent::MoveItem {
                source: *source,
                destination: ItemSource::Cart,
                item: item.clone(),
            });
        }
    }
}

/// The body of the cart window (0x60A4A0 + 0x60EA10, window coordinates): itemwin_left / itemwin_right every 8 px
/// from y 17 ((h - 38) / 8 rounded up), the colorchip fills, the btnbar footer, the itemwin_mid grid at
/// (40 + 32c, 17 + 32r), the icons at (44 + 32c, 21 + 32r) with their amounts and grade icons, icon_num at
/// (10, h - 22), the count at (23, h - 19) size 11 (0x232323, red once full) and "/%d" black at 24 + its extent,
/// icon_weight at (75, h - 20), the weight at (90, h - 19) (red once at the maximum) and "/%d" at 91 + its extent.
struct CartBody {
    offset: PageState,
    columns: PageState,
    visible: PageState,
    drag: CellDrag,
    right_click: Vec<CellRightClick>,
    drop: CartDrop,
}

impl Element<ClientState> for CartBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let scale = resolver.fixed_scale();
            let available = resolver.push_available_area();
            let area = resolver.with_height(available.height.unwrap_or(0.0));
            let (columns, rows) = grid(area.width / scale, area.height / scale + 17.0);
            self.columns.set(columns);
            self.visible.set(rows);
            if self.right_click.len() < columns * rows {
                self.right_click
                    .resize_with(columns * rows, || CellRightClick { index: Cell::new(None) });
            }
            BaseLayoutInfo { area }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        let (width, height) = (area.width / scale, area.height / scale + 17.0);
        let (columns, rows) = (self.columns.get(), self.visible.get());

        let moving = moving_item(layout);
        if moving && area.check().any_mouse_mode().run(layout) {
            layout.set_hovered();
            layout.register_drop_handler(&self.drop);
        }

        draw_grid_frame(layout, &at, width, height, columns, rows);

        let cart_path = client_state().cart();
        let cart = state.get(&cart_path);
        let total_rows = cart.items.len().div_ceil(columns);
        let first = self.offset.get().min(total_rows.saturating_sub(rows)) * columns;
        for (number, item) in cart.items.iter().enumerate().skip(first).take(columns * rows) {
            let cell = number - first;
            let (x, y) = (44.0 + CELL * (cell % columns) as f32, 21.0 + CELL * (cell / columns) as f32);
            let hit = at(x - 4.0, y - 4.0, CELL, CELL);
            if !moving && hit.check().run(layout) {
                *self.drag.item.borrow_mut() = Some(item.clone());
                layout.register_click_handler(MouseButton::Left, &self.drag);
                if let Some(handler) = self.right_click.get(cell) {
                    handler.index.set(Some(item.index.0));
                    layout.register_click_handler(MouseButton::Right, handler);
                }
            }
            draw_cell_item(layout, &at, x, y, item, amount_of(item), scale);
        }

        // 0x60EA42: the footer counts.
        let footer = height - 19.0;
        let text = |layout: &mut WindowLayout<'a, ClientState>, x: f32, text: &str, color: Color| {
            layout.add_bitmap_text(
                at(x, footer, text_width(text, 11) + 2.0, 14.0),
                text,
                color,
                HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                11,
                false,
                scale,
            );
        };
        let (num_width, num_height) = texture_size("icon_num");
        draw(layout, "icon_num", at(10.0, height - 22.0, num_width, num_height), ORIGIN);
        let count = cart.count.to_string();
        text(layout, 23.0, &count, count_color(cart.count, cart.maximum));
        text(layout, 24.0 + text_width(&count, 11), &format!("/{}", cart.maximum), Color::BLACK);
        let (weight_width, weight_height) = texture_size("icon_weight");
        draw(layout, "icon_weight", at(75.0, height - 20.0, weight_width, weight_height), ORIGIN);
        let weight = cart.weight.to_string();
        let weight_color = match cart.weight >= cart.maximum_weight {
            true => Color::rgb_u8(255, 0, 0),
            false => Color::rgb_u8(0x23, 0x23, 0x23),
        };
        text(layout, 90.0, &weight, weight_color);
        text(layout, 91.0 + text_width(&weight, 11), &format!("/{}", cart.maximum_weight), Color::BLACK);
    }
}

/// The cart window (`UIMerchantItemWnd`, window 0x28).
pub struct CartWindow {
    /// msgstringtable 222 (the title static of OnCreate 0x6088AC).
    pub title: String,
}

impl CustomWindow<ClientState> for CartWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Cart)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let offset = PageState::default();
        let columns = PageState::default();
        let visible = PageState::default();
        columns.set(7);
        visible.set(2);
        let grid_rows = move |state: &ClientState| client_state().cart().items().follow_safe(state).len().div_ceil(columns.get().max(1));
        let close = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Cart(CartInput::Close));

        // The scroll bar 0x53F4A0 at (w - 15, 14), h - 38 high (0x608A68).
        let skin = fixed_layout! {
            width: 0.0,
            height: 0.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], CartBody {
                    offset,
                    columns,
                    visible,
                    drag: CellDrag { item: RefCell::new(None) },
                    right_click: Vec::new(),
                    drop: CartDrop,
                }),
                at_relative(-15.0, -3.0, 14.0, -21.0, [1.0, 0.0, 0.0, 1.0], skin_scroll! {
                    recipe: "vertical",
                    offset: offset,
                    rows: ComputedSelector::new_default(grid_rows),
                    visible: visible,
                }),
            ),
        };

        let flat = (
            text! { text: self.title.clone() },
            button! { text: "close", event: close },
        );

        window! {
            title: self.title.clone(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: selectors::is_original(),
            frame: selectors::frame(recipe::CART),
            title_height: selectors::sized(theme().window().title_height(), 17.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), MINIMUM.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), MAXIMUM.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), MINIMUM.1, DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), MAXIMUM.1, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: flat,
            },
        }
    }
}

/// The sprite of a cart look (0x57E090): 0 NOTHING_CART, 1 손수레, 2..9 손수레1..8, 10 선물상자카트, 11 포링싣은카트,
/// 12 포링카트, 13 마도카트.
pub(crate) const CART_SPRITES: [&str; 14] = [
    "NOTHING_CART",
    "손수레",
    "손수레1",
    "손수레2",
    "손수레3",
    "손수레4",
    "손수레5",
    "손수레6",
    "손수레7",
    "손수레8",
    "선물상자카트",
    "포링싣은카트",
    "포링카트",
    "마도카트",
];

/// Where 0x577B30 puts button `index` of look `kind`: (70 col, 28 + 82 row) moved by the jump table 0x577E30, 100 x 100.
pub(crate) fn select_button_position(index: usize, kind: u8) -> (f32, f32) {
    let (column, row) = ((index % 5) as f32, (index / 5) as f32);
    let (dx, dy) = match kind {
        1 | 2 | 10 => (0.0, -13.0),
        4 => (18.0, -10.0),
        5 => (15.0, -5.0),
        6..=9 => (13.0, 0.0),
        11 => (16.0, -13.0),
        12 => (0.0, -23.0),
        13 => (4.0, -10.0),
        _ => (0.0, 0.0),
    };
    (70.0 * column + dx, 82.0 * row + 28.0 + dy)
}

/// SendMsg 0x22 (0x5A6F62): 98 px per row of five buttons.
pub(crate) fn select_height(count: usize) -> f32 {
    98.0 * count.max(1).div_ceil(5) as f32
}

struct SelectPick {
    kind: Cell<u8>,
}

impl ClickHandler<ClientState> for SelectPick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::Cart(CartInput::Select { kind: self.kind.get() }));
    }
}

/// 0xA8E0A0(x, y, w, h, colour): the 1 px chamfered outline as (x, y, w, h) fills, the 12 fill-rect calls (vtbl +0x28)
/// of 0xA8E106..0xA8E3CC in order: top (x + 3 .. x + w - 3, y) and bottom line, left (x, y + 3 .. y + h - 3) and right
/// line, then the corner steps (x + 1, y + 1, 2, 1), (x + 1, y + h - 2, 2, 1), (x + w - 3, ...), and the single pixels
/// (x + 1, y + 2), (x + 1, y + h - 3), (x + w - 2, y + 2), (x + w - 2, y + h - 3). (0, 0), (1, 0), (2, 0), (0, 1), (0, 2)
/// and their mirrors stay undrawn.
pub(crate) fn chamfer_outline(x: f32, y: f32, w: f32, h: f32) -> [(f32, f32, f32, f32); 12] {
    let (right, bottom) = (x + w, y + h);
    [
        (x + 3.0, y, w - 6.0, 1.0),
        (x + 3.0, bottom - 1.0, w - 6.0, 1.0),
        (x, y + 3.0, 1.0, h - 6.0),
        (right - 1.0, y + 3.0, 1.0, h - 6.0),
        (x + 1.0, y + 1.0, 2.0, 1.0),
        (x + 1.0, bottom - 2.0, 2.0, 1.0),
        (right - 3.0, y + 1.0, 2.0, 1.0),
        (right - 3.0, bottom - 2.0, 2.0, 1.0),
        (x + 1.0, y + 2.0, 1.0, 1.0),
        (x + 1.0, bottom - 3.0, 1.0, 1.0),
        (right - 2.0, y + 2.0, 1.0, 1.0),
        (right - 2.0, bottom - 3.0, 1.0, 1.0),
    ]
}

/// 0xA8E3F0(x, y, w, h, colour): the fill (x + 1, y + 1) .. (x + w - 1, y + h - 1) (0xA8E45C), then 0xA8E0A0 over it in
/// the same colour: a box with chamfered corners.
pub(crate) fn chamfer_box(x: f32, y: f32, w: f32, h: f32) -> impl Iterator<Item = (f32, f32, f32, f32)> {
    std::iter::once((x + 1.0, y + 1.0, w - 2.0, h - 2.0)).chain(chamfer_outline(x, y, w, h))
}

/// 0x5793C0(y, 0, "") on a `width` x `height` window, in drawing order: the chamfered outline 0xA8E0A0 (0, y, w, h - y)
/// and a 5 row band (0, y, w, 5) in colorchip.bmp (14, 6) = C8C8C8 (0x57942C), then colorchip (2, 2) = white over
/// (1, y, w - 2, h - y - 2) and (2, h - 2, w - 4, 1) (0x5794C7 / 0x5794F4).
pub(crate) fn outline_box(width: f32, height: f32, y: f32) -> Vec<(f32, f32, f32, f32, Color)> {
    let grey = Color::rgb_u8(0xC8, 0xC8, 0xC8);
    let white = Color::WHITE;
    chamfer_outline(0.0, y, width, height - y)
        .into_iter()
        .map(|(x, y, w, h)| (x, y, w, h, grey))
        .chain([
            (0.0, y, width, 5.0, grey),
            (1.0, y, width - 2.0, height - y - 2.0, white),
            (2.0, height - 2.0, width - 4.0, 1.0, white),
        ])
        .collect()
}

/// The buttons of the select cart window: still frame 0 of action 0 of each look's sprite (UISpriteButton, `+0xBC` /
/// `+0xC0` = 0), and the grey outline (0x5793C0, colorchip (14, 6)) with the sysboxs_ld / sysboxs_rd corners.
struct SelectBody {
    carts: Vec<(u8, Option<(Arc<crate::loaders::Sprite>, Arc<Actions>)>)>,
    picks: Vec<SelectPick>,
}

impl Element<ClientState> for SelectBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(&'a self, _: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        let (width, height) = (area.width / scale, area.height / scale + 17.0);

        for (x, y, w, h, color) in outline_box(width, height, 17.0) {
            fill(layout, at(x, y, w, h), color);
        }
        let (ld_width, ld_height) = texture_size("sysboxs_ld");
        draw(layout, "sysboxs_ld", at(0.0, height - ld_height, ld_width, ld_height), ORIGIN);
        let (rd_width, rd_height) = texture_size("sysboxs_rd");
        draw(layout, "sysboxs_rd", at(width - rd_width, height - rd_height, rd_width, rd_height), ORIGIN);

        for (index, ((kind, sprite), pick)) in self.carts.iter().zip(&self.picks).enumerate() {
            let (x, y) = select_button_position(index, *kind);
            let button = at(x, y, 100.0, 100.0);
            if button.check().run(layout) {
                pick.kind.set(*kind);
                layout.register_click_handler(MouseButton::Left, pick);
            }
            if let Some((sprite, actions)) = sprite {
                layout.add_sprite_cell_frame(button, actions, sprite, 0, 0, Color::WHITE, scale);
            }
        }
    }
}

/// The select cart window (`UISelectCartWnd`, window 0x5F): one sprite button per look of 0x097F; a click sends the
/// look (message 0x9A) and closes the window.
pub struct SelectCartWindow {
    /// msgstringtable 659 (OnDraw 0x5939A0).
    pub title: String,
    pub carts: Vec<u8>,
}

impl CustomWindow<ClientState> for SelectCartWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::SelectCart)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let height = select_height(self.carts.len());
        let carts: Vec<_> = self
            .carts
            .iter()
            .map(|kind| (*kind, CART_SPRITES.get(usize::from(*kind)).and_then(|name| crate::interface::skin::preview::effect_sprite(name))))
            .collect();
        let picks = carts.iter().map(|_| SelectPick { kind: Cell::new(0) }).collect();
        // The flat theme lists nothing to pick: the frame's close button closes it.
        let flat = (text! { text: self.title.clone() },);

        let skin = fixed_layout! {
            width: 0.0,
            height: 0.0,
            scale: selectors::scale_selector(SELECT_DESIGN),
            children: (
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], SelectBody { carts, picks }),
            ),
        };

        window! {
            title: self.title.clone(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::SELECT_CART),
            title_height: selectors::sized(theme().window().title_height(), 17.0, SELECT_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, SELECT_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, SELECT_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, SELECT_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), SELECT_DESIGN.0, SELECT_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), SELECT_DESIGN.0, SELECT_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), height, SELECT_DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), height, SELECT_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: flat,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry() {
        assert_eq!(grid(280.0, 120.0), (7, 2));
        assert_eq!(grid(312.0, 216.0), (8, 5));
        assert_eq!(grid(248.0, 152.0), (6, 3));
        assert_eq!(chip_fills(280.0, 120.0), [(20.0, 17.0, 28.0, 82.0), (20.0, 81.0, 256.0, 18.0)]);
        let tiles = footer_tiles(0, 280.0, 1, (21.0, 21.0), 21.0, 21.0);
        assert_eq!(tiles[1], ("btnbar_right".to_owned(), 259.0, 21.0));
        assert_eq!(tiles.len(), 2 + 12);
        // The cart: variant 2 (21 x 29) at h - 29; the buying setup: two rows, the second 58 above the bottom.
        let tiles = footer_tiles(2, 280.0, 1, (21.0, 29.0), 21.0, 21.0);
        assert_eq!(tiles[0], ("btnbar_left2".to_owned(), 0.0, 29.0));
        assert_eq!(tiles[2], ("btnbar_mid2".to_owned(), 21.0, 29.0));
        let tiles = footer_tiles(2, 360.0, 2, (21.0, 29.0), 21.0, 21.0);
        assert_eq!(tiles[1], ("btnbar_left2".to_owned(), 0.0, 58.0));
        assert_eq!(tiles.len(), 4 + 2 * 16);
        assert_eq!(footer_tiles(3, 280.0, 1, (21.0, 57.0), 21.0, 21.0)[1], ("btnbar_right3".to_owned(), 259.0, 57.0));
        assert_eq!(select_button_position(0, 1), (0.0, 15.0));
        assert_eq!(select_button_position(6, 6), (83.0, 110.0));
        assert_eq!(select_button_position(2, 3), (140.0, 28.0));
        assert_eq!(select_height(5), 98.0);
        assert_eq!(select_height(6), 196.0);
        assert_eq!(CART_SPRITES[13], "마도카트");
    }

    /// 0x5793C0 painted in order on a 20 x 40 window from y 17: the white fill covers the band and the top line inside the
    /// left / right columns; the bottom keeps the chamfer.
    #[test]
    fn outline_pixels() {
        let (width, height) = (20usize, 40usize);
        let mut pixels = vec![None; width * height];
        for (x, y, w, h, color) in outline_box(width as f32, height as f32, 17.0) {
            for row in y as usize..(y + h) as usize {
                for column in x as usize..(x + w) as usize {
                    pixels[row * width + column] = Some(color);
                }
            }
        }
        let at = |x: usize, y: usize| pixels[y * width + x];
        let (grey, white) = (Some(Color::rgb_u8(0xC8, 0xC8, 0xC8)), Some(Color::WHITE));
        assert_eq!([at(0, 17), at(1, 17), at(19, 21), at(18, 21)], [grey, white, grey, white]);
        assert_eq!([at(0, 36), at(0, 37), at(1, 37), at(1, 38), at(2, 38)], [grey, None, white, grey, white]);
        assert_eq!([at(17, 38), at(18, 38), at(19, 38), at(2, 39), at(3, 39), at(16, 39), at(17, 39)], [white, grey, None, None, grey, grey, None]);
        assert_eq!(at(0, 16), None);
    }

    /// 0xA8E3F0 on a 10 x 8 box: every pixel but the five cut ones per corner.
    #[test]
    fn chamfer_box_pixels() {
        let mut pixels = [[false; 10]; 8];
        for (x, y, w, h) in chamfer_box(0.0, 0.0, 10.0, 8.0) {
            for row in y as usize..(y + h) as usize {
                for column in x as usize..(x + w) as usize {
                    pixels[row][column] = true;
                }
            }
        }
        let cut = [(0, 0), (1, 0), (2, 0), (0, 1), (0, 2)];
        for (row, line) in pixels.iter().enumerate() {
            for (column, drawn) in line.iter().enumerate() {
                let corner = (column.min(9 - column), row.min(7 - row));
                assert_eq!(*drawn, !cut.contains(&corner), "pixel ({column}, {row})");
            }
        }
    }
}
