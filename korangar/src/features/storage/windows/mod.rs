//! The storage windows in the original look: `UIItemStoreWnd` (window 0x21, MakeWindow handler 0x635A63, 280x458,
//! OnCreate 0x605550, OnDraw 0x60CB60), its filter windows `UIItemStoreSubWnd` (0x92..0x98 and 0x135, OnCreate
//! 0x605380, OnDraw 0x60C860) and the guild storage log `UIMerchantItemLogWnd` (window 0xFD, 400x250, OnCreate 0xA659C0,
//! OnDraw 0xA67060 / 0xA63D30, SendMsg 0xA6A540). Coordinates are the exe's window coordinates minus the 17 px title
//! strip of the `ItemWin` frame; bottom anchored controls are given relative to the layout height.

use std::cell::{Cell, RefCell};

use korangar_components::{skin_button, skin_image, skin_scroll, skin_slot_grid, skin_tabs};
use korangar_interface::MouseMode;
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element, ErasedElement};
use korangar_interface::event::{ClickHandler, DropHandler, Event, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::InventoryItem;
use ragnarok_packets::GuildStorageLogEntry;
use rust_state::{PathExt, Selector, State};

use super::input::StorageInput;
use super::state::StorageStatePathExt;
use super::{FILTER_CLASSES, amount_of, grade_icon, visible_items};
use crate::features::item_name::{ItemNameStatePathExt, NameItem, NameSources, card_table, item_name, name_color, name_pieces, with_shadow};
use crate::graphics::{Color, CornerDiameter, ScreenPosition, ScreenSize, ShadowPadding};
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::ItemSource;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::components::{ORIGIN, PageState, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, skin_text_box};
use crate::interface::windows::WindowClass;
use crate::renderer::LayoutExt;
use crate::settings::InterfaceSettingsPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::ResourceMetadata;

/// MakeWindow 0x21: Create(280, 458).
pub const DESIGN: Design = (280.0, 458.0);
/// MakeWindow 0x635B15: the filter windows are 140 x 145 (0x6235A0 minimum).
pub const FILTER_DESIGN: Design = (140.0, 145.0);
/// MakeWindow 0xFD: 400 x 250.
const LOG_DESIGN: Design = (400.0, 250.0);
/// Row height of the slot column.
const ROW: f32 = 32.0;
/// Rows of the log window per page (`+0x13C` pages of 10).
const LOG_ROWS: usize = 10;

/// Recipes of the eight filter check buttons (ids 0x92..0x98 and 0x135, 23 x 23 at (5 + 26 i, h - 52)).
const FILTER_BUTTONS: [&str; 8] = [
    "store_filter_1",
    "store_filter_2",
    "store_filter_3",
    "store_filter_4",
    "store_filter_5",
    "store_filter_6",
    "store_filter_7",
    "store_filter_8",
];

/// Colour of the count in the footer: 0x232323, COLORREF 0xFF (red) once the storage is full.
pub(crate) fn count_color(current: u16, maximum: u16) -> Color {
    match current >= maximum {
        true => Color::rgb_u8(255, 0, 0),
        false => Color::rgb_u8(0x23, 0x23, 0x23),
    }
}

/// The skin scale of a storage window of `class` (1 for every other class).
pub fn window_scale(state: &State<ClientState>, class: WindowClass) -> f32 {
    let design = match class {
        WindowClass::Storage => DESIGN,
        class if FILTER_CLASSES.contains(&class) => FILTER_DESIGN,
        // The chat room window's Create(280, 120) (w3-r15-chatroom).
        WindowClass::ChatRoom => (280.0, 120.0),
        _ => return 1.0,
    };
    selectors::fit(state.get(&client_state()), design)
}

/// The rows of a log tab (0xA6A540 msg 0x16): 0 every entry, 1 the deposits (action 1), 2 the withdrawals.
/// The entries carry the item name the handler resolved (the exe asks the item table while drawing).
pub fn log_rows(log: &[(GuildStorageLogEntry, String)], tab: usize) -> Vec<&(GuildStorageLogEntry, String)> {
    log.iter()
        .filter(|(entry, _)| match tab {
            1 => entry.action == 1,
            2 => entry.action != 1,
            _ => true,
        })
        .collect()
}

pub(crate) fn text_width(text: &str, size: u8) -> f32 {
    text.chars().filter_map(|character| glyph(character, size, false)).map(|glyph| f32::from(glyph.advance)).sum()
}

/// `(x, y, width, height)` design pixels inside `area` at `scale`.
pub(crate) fn rect(area: Area, scale: f32, x: f32, y: f32, width: f32, height: f32) -> Area {
    Area {
        left: area.left + x * scale,
        top: area.top + y * scale,
        width: width * scale,
        height: height * scale,
    }
}

pub(crate) fn fill<'a>(layout: &mut WindowLayout<'a, ClientState>, area: Area, color: Color) {
    layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
}

/// The amount of the icon draw 0xA4B750 for an icon at (`x`, `y`): "%d" size 11 at (x + 14, y + 15) (x + 0 from 1000),
/// black over four white copies one pixel to the right, left, below and above.
pub(crate) fn draw_amount<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    at: &impl Fn(f32, f32, f32, f32) -> Area,
    x: f32,
    y: f32,
    amount: u32,
    scale: f32,
) {
    let x = x + if amount < 1000 { 14.0 } else { 0.0 };
    let text = amount.to_string();
    let width = text_width(&text, 11) + 2.0;
    for (dx, dy, color) in [
        (1.0, 0.0, Color::WHITE),
        (-1.0, 0.0, Color::WHITE),
        (0.0, 1.0, Color::WHITE),
        (0.0, -1.0, Color::WHITE),
        (0.0, 0.0, Color::BLACK),
    ] {
        layout.add_bitmap_text(
            at(x + dx, y + 15.0 + dy, width, 14.0),
            &text,
            color,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            11,
            false,
            scale,
        );
    }
}

/// The row name 0x579EF0 draws at (`x`, `y`) in `max_width`, size 12: the composed name (0x5802B0) in the grade
/// colour (0x92D4A0), the creator part in its colour, wrapped by 0x5AC240, every piece over its 0xE0E0E0 copy.
pub(crate) fn draw_name<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    at: &impl Fn(f32, f32, f32, f32) -> Area,
    x: f32,
    y: f32,
    max_width: f32,
    item: &InventoryItem<ResourceMetadata>,
    names: &NameSources,
    scale: f32,
) {
    let name_item = NameItem::of(item);
    let name = item_name(&name_item, card_table(), names, false);
    let pieces = name_pieces(&name, name_color(&name_item, card_table()), max_width, |text| text_width(text, 12));
    for piece in with_shadow(pieces) {
        layout.add_bitmap_text(
            at(x + piece.x, y + piece.y, text_width(&piece.text, 12) + 2.0, 14.0),
            &piece.text,
            piece.color,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            12,
            false,
            scale,
        );
    }
}

/// The grade icon 0xA8DC00 draws 12 px below the item icon at (`x`, `y`) (0x60D009 / 0x60CA87: icon y + 0x21 - 0x15).
pub(crate) fn draw_grade<'a>(layout: &mut WindowLayout<'a, ClientState>, at: &impl Fn(f32, f32, f32, f32) -> Area, x: f32, y: f32, item: &InventoryItem<ResourceMetadata>) {
    if let Some(icon) = grade_icon(item) {
        draw(layout, &icon, at(x, y + 12.0, 12.0, 12.0), ORIGIN);
    }
}

/// The storage rows of `tab` with the search and sort of the storage state.
fn rows_of(state: &ClientState, tab: usize, search: bool) -> Vec<InventoryItem<ResourceMetadata>> {
    let path = client_state().storage();
    let storage = path.follow_safe(state);
    let search = if search { storage.search.as_str() } else { "" };
    let names_path = client_state().item_name().sources();
    let names = names_path.follow_safe(state);
    visible_items(&storage.items, tab, search, storage.sort, names).into_iter().cloned().collect()
}

struct RowDrag {
    item: RefCell<Option<InventoryItem<ResourceMetadata>>>,
}

impl ClickHandler<ClientState> for RowDrag {
    /// A press picks the row up (`ItemSource::Storage`); dropping it on the inventory withdraws it.
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(item) = self.item.borrow().clone() {
            queue.queue(Event::SetMouseMode {
                mouse_mode: MouseMode::Custom {
                    mode: MouseInputMode::MoveItem {
                        source: ItemSource::Storage,
                        item,
                    },
                },
            });
        }
    }
}

struct StorageDrop;

impl DropHandler<ClientState> for StorageDrop {
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        if let MouseMode::Custom {
            mode: MouseInputMode::MoveItem { source, item },
        } = mouse_mode
        {
            queue.queue(InputEvent::MoveItem {
                source: *source,
                destination: ItemSource::Storage,
                item: item.clone(),
            });
        }
    }
}

pub(crate) fn moving_item(layout: &WindowLayout<'_, ClientState>) -> bool {
    matches!(
        layout.get_mouse_mode(),
        MouseMode::Custom {
            mode: MouseInputMode::MoveItem { .. }
        }
    )
}

/// The dynamic part of the main window: the item rows (icon at (44, 21 + 32r), name at (80, 29 + 32r) width 180 size
/// 12; `+0xBC` = (h - 74) / 32 rows) and the count footer ("%d" at (22, h - 36) size 11, "/%d" right after it).
struct StorageBody {
    offset: PageState,
    /// Visible rows for the scroll bar, set from the layout height.
    visible: PageState,
    rows: Vec<InventoryItem<ResourceMetadata>>,
    drag: RowDrag,
    drop: StorageDrop,
}

impl Element<ClientState> for StorageBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, state: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        let tab = state.get(&client_state().storage()).tab.get();
        self.rows = rows_of(state.get(&client_state()), tab, true);
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            let area = resolver.with_height(available.height.unwrap_or(0.0));
            let height = area.height / resolver.fixed_scale();
            self.visible.set(((height - 57.0) / ROW).floor().max(0.0) as usize);
            BaseLayoutInfo { area }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y, width, height);
        let height = area.height / scale;
        let visible = self.visible.get();

        let moving = moving_item(layout);
        if moving && area.check().any_mouse_mode().run(layout) {
            // Not in the default mouse mode, so the window has to be marked as hovered by hand.
            layout.set_hovered();
            layout.register_drop_handler(&self.drop);
        }

        let names_path = client_state().item_name().sources();
        let names = state.get(&names_path);
        let offset = self.offset.get().min(self.rows.len().saturating_sub(visible));
        for (number, item) in self.rows.iter().enumerate().skip(offset).take(visible) {
            let top = (number - offset) as f32 * ROW;
            if !moving && at(40.0, top, 224.0, ROW).check().run(layout) {
                *self.drag.item.borrow_mut() = Some(item.clone());
                layout.register_click_handler(MouseButton::Left, &self.drag);
            }
            if let Some(texture) = &item.metadata.texture {
                layout.add_texture(at(44.0, top + 4.0, 24.0, 24.0), texture.clone(), Color::WHITE, false);
            }
            if let korangar_networking::InventoryItemDetails::Regular { .. } = item.details {
                draw_amount(layout, &at, 44.0, top + 4.0, amount_of(item), scale);
            }
            // 0x60CFC0: 0x579EF0 at (80, 29 + 32r), width 0xB4, size 12; then the grade icon at (44, 33 + 32r).
            draw_name(layout, &at, 80.0, top + 12.0, 180.0, item, names, scale);
            draw_grade(layout, &at, 44.0, top + 4.0, item);
        }

        // The count footer: "/%d" starts where the glyphs of "%d" end (capture nn-48 "1/600").
        let storage_path = client_state().storage();
        let storage = state.get(&storage_path);
        let current = storage.current.to_string();
        let maximum = format!("/{}", storage.maximum);
        let current_width = text_width(&current, 11);
        let footer = height - 19.0;
        layout.add_bitmap_text(
            at(22.0, footer, current_width + 2.0, 14.0),
            &current,
            count_color(storage.current, storage.maximum),
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            11,
            false,
            scale,
        );
        layout.add_bitmap_text(
            at(22.0 + current_width, footer, text_width(&maximum, 11) + 2.0, 14.0),
            &maximum,
            Color::BLACK,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            11,
            false,
            scale,
        );
    }
}

/// One entry of the open sort list.
struct SortPick {
    index: Cell<usize>,
}

impl ClickHandler<ClientState> for SortPick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::Storage(StorageInput::Sort { index: self.index.get() }));
        queue.queue(Event::CloseOverlay);
    }
}

/// Row height of the sort list (`+0xB4`, 16 from the `UIListBoxEx` constructor).
const SORT_ROW: f32 = 16.0;
/// Size of the sort list (`UIItemStoreComboBox`, created 62 x 45 by OnCreate 0x555040).
const SORT_LIST: (f32, f32) = (62.0, 45.0);

/// The rows the sort list draws (OnDraw 0x5595A0: 45 / 16 = 2 from the scroll position 0).
const SORT_LIST_DRAWN: usize = (SORT_LIST.1 / SORT_ROW) as usize;

/// The hit band of sort list row `index` (click 0x55E8D0 and mouse move 0x55FA50 take y / 16): `(y, height)`.
fn sort_row_band(index: usize) -> (f32, f32) {
    let top = SORT_ROW * index as f32;
    (top, SORT_ROW.min(SORT_LIST.1 - top))
}

/// The bitmap the sort list draws at (0, 0) for its hover row `+0x90`: combobox_blue%d.bmp (58 x 45, border, background
/// and the highlighted row) only for a drawn row.
fn sort_list_bitmap(hover: usize) -> Option<String> {
    (hover < SORT_LIST_DRAWN).then(|| format!("combobox_blue{hover}"))
}

/// Draws the skin texture `name` at its own size with an explicit scale (the overlay is outside the fixed layout).
fn draw_scaled<'a>(layout: &mut WindowLayout<'a, ClientState>, name: &str, area: Area, scale: f32) {
    if let Some(texture) = crate::interface::skin::assets().and_then(|assets| assets.texture(name)) {
        layout.add_texture_region(area, texture.texture.clone(), Color::WHITE, ORIGIN, scale);
    }
}

/// The open list of the sort combo (`UIItemStoreComboBox`, OnDraw 0x5595A0): opening grows the combo by the list
/// height and moves it up (SendMsg 0x565940 msg 6), so the 62 x 45 list sits right above the combo. It draws
/// combobox_blue{hover}.bmp and the labels of the first two rows at (3, 2 + 16i) size 12 in black, clipped to the
/// list; the third row is not drawn but can be clicked (y 32..44).
struct SortList {
    sorts: [String; 3],
    scale: f32,
    pick: SortPick,
    /// `+0x90`: the row under the mouse (0 at first, kept between openings).
    hover: PageState,
}

impl Element<ClientState> for SortList {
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
        let scale = self.scale;
        let area = layout_info.area;
        for index in 0..self.sorts.len() {
            let (top, height) = sort_row_band(index);
            if rect(area, scale, 0.0, top, SORT_LIST.0, height).check().run(layout) {
                self.hover.set(index);
                self.pick.index.set(index);
                layout.register_click_handler(MouseButton::Left, &self.pick);
            }
        }
        if let Some(bitmap) = sort_list_bitmap(self.hover.get()) {
            draw_scaled(layout, &bitmap, rect(area, scale, 0.0, 0.0, 58.0, SORT_LIST.1), scale);
        }
        layout.with_clip(area, |layout| {
            for (index, text) in self.sorts.iter().enumerate().take(SORT_LIST_DRAWN) {
                layout.add_bitmap_text(
                    rect(area, scale, 3.0, 2.0 + SORT_ROW * index as f32, SORT_LIST.0 - 3.0, 14.0),
                    text,
                    Color::BLACK,
                    HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                    12,
                    false,
                    scale,
                );
            }
        });
    }
}

struct OpenSortList {
    sorts: [String; 3],
    position: Cell<ScreenPosition>,
    scale: Cell<f32>,
    window_id: Cell<u64>,
    /// The list's hover row, owned by the window like the exe's list control.
    hover: PageState,
}

impl ClickHandler<ClientState> for OpenSortList {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let scale = self.scale.get();
        queue.queue(Event::OpenOverlay {
            element: ErasedElement::new(SortList {
                sorts: self.sorts.clone(),
                scale,
                pick: SortPick { index: Cell::new(0) },
                hover: self.hover,
            }),
            position: self.position.get(),
            size: ScreenSize {
                width: SORT_LIST.0 * scale,
                height: SORT_LIST.1 * scale,
            },
            window_id: self.window_id.get(),
        });
    }
}

/// The sort combo (0x53E5A0, 62 x 18 at (214, h - 52)): bg_setting at (0, 0), the label (static 0x5228B0) at (2, 3),
/// the combo_btn button (18 x 18) at the right edge; the button opens the list above it.
struct SortCombo {
    open: OpenSortList,
}

impl Element<ClientState> for SortCombo {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, store: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let scale = resolver.fixed_scale();
            let available = resolver.push_available_area();
            let area = resolver.with_height(available.height.unwrap_or(0.0));
            self.open.scale.set(scale);
            self.open.position.set(ScreenPosition {
                left: area.left,
                // SendMsg 0x565940 msg 6: the combo grows by 45 and moves up by 45, the list on top.
                top: area.top - SORT_LIST.1 * scale,
            });
            self.open.window_id.set(store.get_window_id());
            BaseLayoutInfo { area }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        draw(layout, "bg_setting", rect(area, scale, 0.0, 0.0, 44.0, 18.0), ORIGIN);
        let button = rect(area, scale, 44.0, 0.0, 18.0, 18.0);
        let hovered = button.check().run(layout);
        if hovered {
            layout.register_click_handler(MouseButton::Left, &self.open);
        }
        let name = match (hovered, crate::interface::skin::mouse_down()) {
            (true, true) => "combo_btn_c",
            (true, false) => "combo_btn_b",
            _ => "combo_btn_a",
        };
        draw(layout, name, button, ORIGIN);
        let sort = state.get(&client_state().storage()).sort.min(2);
        layout.add_bitmap_text(
            rect(area, scale, 2.0, 3.0, 40.0, 14.0),
            &self.open.sorts[sort],
            Color::BLACK,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            11,
            false,
            scale,
        );
    }
}

/// The maximum height of the main window: 458 + 32 n up to 70 % of the screen (0x61A9AD).
fn maximum_height(state: &ClientState) -> f32 {
    let scale = selectors::fit(state, DESIGN);
    let screen = client_state().window_size().follow_safe(state);
    let scaling = client_state().interface_settings().scaling().follow_safe(state).get_factor();
    DESIGN.1.max((0.7 * screen.height / scaling / scale).trunc()) * scale
}

pub struct StorageWindow {
    /// The tab control's selection (kept in `StorageState::tab`).
    pub tab: PageState,
    /// The title (msgstringtable 169; 0x6055CA: 2500 only with flag 0x11394B0, which only S2C 0x09BB result 1 sets).
    pub title: String,
    /// The entries of the sort combo (msgstringtable 3276 / 3274 / 3275).
    pub sorts: [String; 3],
}

impl CustomWindow<ClientState> for StorageWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Storage)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct SearchField;

        let tab = self.tab;
        let offset = PageState::default();
        let visible = PageState::default();
        visible.set(12);
        let search_path = client_state().storage().search_text();
        let search = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Storage(StorageInput::Search));
        let close = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Storage(StorageInput::Close));
        let row_count = move |state: &ClientState| rows_of(state, tab.get(), true).len();
        let flat_maximum = theme().window().maximum_height();

        // OnCreate 0x605550 / OnDraw 0x60CB60, window y - 17, h the window height: the tab strip 20x235 at (0, 18),
        // the slot column (itemwin_mid at (40, 17 + 32i)), the scroll bar (265, 17, 14, h - 69), the eight filter
        // buttons 23x23 at (5 + 26i, h - 69), the sort combo 62x18 at (214, h - 69), icon_num at (6, h - 21 - 17),
        // bg_search 122x18 at (65, h - 40), the search button at (185, h - 40), close at (220, h - 40); the frame
        // draws btn_resize at (w - 15, h - 15).
        let skin = fixed_layout! {
            width: DESIGN.0,
            height: 0.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 1.0, 20.0, 235.0, skin_tabs! { selected: tab, recipe: "storage" }),
                at_relative(40.0, 0.0, 32.0, -57.0, [0.0, 0.0, 0.0, 1.0], skin_slot_grid! { tile: "itemwin_mid" }),
                at_relative(265.0, 0.0, 14.0, -52.0, [0.0, 0.0, 0.0, 1.0], skin_scroll! {
                    recipe: "vertical",
                    offset: offset,
                    rows: ComputedSelector::new_default(row_count),
                    visible: visible,
                }),
                std::array::from_fn::<_, 8, _>(|category| {
                    at_relative(5.0 + 26.0 * category as f32, -52.0, 23.0, 23.0, [0.0, 1.0, 0.0, 0.0], skin_button! {
                        recipe: FILTER_BUTTONS[category],
                        selected: ComputedSelector::new_default(move |state: &ClientState| {
                            client_state().storage().filters().follow_safe(state)[category]
                        }),
                        event: move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                            queue.queue(InputEvent::Storage(StorageInput::Filter { category }));
                        },
                    })
                }),
                at_relative(214.0, -52.0, 62.0, 18.0, [0.0, 1.0, 0.0, 0.0], SortCombo {
                    open: OpenSortList {
                        sorts: self.sorts.clone(),
                        position: Cell::new(ScreenPosition { left: 0.0, top: 0.0 }),
                        scale: Cell::new(1.0),
                        window_id: Cell::new(0),
                        hover: PageState::default(),
                    },
                }),
                at_relative(6.0, -21.0, 11.0, 14.0, [0.0, 1.0, 0.0, 0.0], skin_image! { texture: "icon_num".to_owned() }),
                at_relative(65.0, -23.0, 121.0, 18.0, [0.0, 1.0, 0.0, 0.0], skin_image! { texture: "bg_search".to_owned() }),
                at_relative(68.0, -23.0, 112.0, 18.0, [0.0, 1.0, 0.0, 0.0], skin_text_box!(search_path, DefaultHandler::<_, _, 24>::new(search_path, search), SearchField, false, "")),
                at_relative(185.0, -23.0, 23.0, 18.0, [0.0, 1.0, 0.0, 0.0], skin_button! { recipe: "search", event: search }),
                at_relative(220.0, -23.0, 42.0, 20.0, [0.0, 1.0, 0.0, 0.0], skin_button! { recipe: "close", event: close }),
                at_relative(0.0, 0.0, 280.0, 0.0, [0.0, 0.0, 0.0, 1.0], StorageBody {
                    offset,
                    visible,
                    rows: Vec::new(),
                    drag: RowDrag { item: RefCell::new(None) },
                    drop: StorageDrop,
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
            closable: false,
            resizable: selectors::is_original(),
            frame: selectors::frame(recipe::STORAGE),
            title_height: selectors::sized(theme().window().title_height(), 17.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), DESIGN.1, DESIGN),
            maximum_height: ComputedSelector::new_default(move |state: &ClientState| match selectors::original(state) {
                true => maximum_height(state),
                false => flat_maximum.select(state).copied().unwrap_or(f32::MAX),
            }),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: flat,
            },
        }
    }
}

/// The body of a filter window (OnDraw 0x60C860, window coordinates): white from y 17 to h - 21, the itemwin_mid grid
/// of (w - 40) / 32 x (h - 38) / 32 cells at (10, 17), the icons at (14 + 32c, 21 + 32r) with their amounts, the
/// scroll bar 0x53F4A0 at (w - 15, 14, h - 38) and the count "%d/%d" (SendMsg 0x37) at (16, h - 20) size 12.
struct FilterBody {
    category: usize,
    offset: PageState,
    rows: Vec<InventoryItem<ResourceMetadata>>,
    /// Columns and rows of the grid, set from the layout size (the scroll bar reads them).
    columns: PageState,
    visible: PageState,
    drag: RowDrag,
}

impl Element<ClientState> for FilterBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, state: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        self.rows = rows_of(state.get(&client_state()), self.category, false);
        with_single_resolver(resolvers, |resolver| {
            let scale = resolver.fixed_scale();
            let available = resolver.push_available_area();
            let area = resolver.with_height(available.height.unwrap_or(0.0));
            let (width, height) = (area.width / scale, area.height / scale + 17.0);
            self.columns.set(((width - 40.0) / ROW).floor().max(1.0) as usize);
            self.visible.set(((height - 38.0) / ROW).floor().max(1.0) as usize);
            BaseLayoutInfo { area }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        // Window coordinates: the layout starts below the 17 px title strip.
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        let (width, height) = (area.width / scale, area.height / scale + 17.0);
        let (columns, rows) = (self.columns.get(), self.visible.get());

        draw(
            layout,
            "itemwin_mid",
            at(10.0, 17.0, 32.0 * columns as f32, 32.0 * rows as f32),
            crate::renderer::TextureRegion::Repeat,
        );

        let storage_path = client_state().storage();
        let names_path = client_state().item_name().sources();
        let names = state.get(&names_path);
        let total_rows = self.rows.len().div_ceil(columns);
        let first = self.offset.get().min(total_rows.saturating_sub(rows)) * columns;
        let moving = moving_item(layout);
        for (number, item) in self.rows.iter().enumerate().skip(first).take(columns * rows) {
            let cell = number - first;
            let (x, y) = (14.0 + 32.0 * (cell % columns) as f32, 21.0 + 32.0 * (cell / columns) as f32);
            if !moving && at(x - 4.0, y - 4.0, ROW, ROW).check().run(layout) {
                *self.drag.item.borrow_mut() = Some(item.clone());
                layout.register_click_handler(MouseButton::Left, &self.drag);
            }
            if let Some(texture) = &item.metadata.texture {
                layout.add_texture(at(x, y, 24.0, 24.0), texture.clone(), Color::WHITE, false);
            }
            if let korangar_networking::InventoryItemDetails::Regular { .. } = item.details {
                draw_amount(layout, &at, x, y, amount_of(item), scale);
            }
            // 0x60CA3E: 0x579EF0 at (32c + 10 + 0x28, 32r + 0x1D), width w - (32c + 10) - 0x42, size 12; then the
            // grade icon at (32c + 14, 32r + 33).
            draw_name(layout, &at, x + 36.0, y + 8.0, width - (x - 4.0) - 66.0, item, names, scale);
            draw_grade(layout, &at, x, y, item);
        }

        let storage = state.get(&storage_path);
        layout.add_bitmap_text(
            at(16.0, height - 20.0, (width - 32.0).max(0.0), 14.0),
            &format!("{}/{}", storage.current, storage.maximum),
            Color::BLACK,
            HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            12,
            false,
            scale,
        );
    }
}

/// A filter window (`UIItemStoreSubWnd`): the items of one tab category, resizable from 140 x 145 to 320 x 336.
pub struct StorageFilterWindow {
    pub category: usize,
    pub title: String,
}

impl CustomWindow<ClientState> for StorageFilterWindow {
    fn window_class() -> Option<WindowClass> {
        None
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let category = self.category;
        let offset = PageState::default();
        let columns = PageState::default();
        let visible = PageState::default();
        columns.set(3);
        visible.set(3);
        let grid_rows = move |state: &ClientState| rows_of(state, category, false).len().div_ceil(columns.get().max(1));
        let close = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            queue.queue(InputEvent::Storage(StorageInput::Filter { category }));
        };

        let skin = fixed_layout! {
            width: 0.0,
            height: 0.0,
            scale: selectors::scale_selector(FILTER_DESIGN),
            children: (
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], FilterBody {
                    category,
                    offset,
                    rows: Vec::new(),
                    columns,
                    visible,
                    drag: RowDrag { item: RefCell::new(None) },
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
            class: Some(FILTER_CLASSES[category]),
            theme: InterfaceThemeType::InGame,
            closable: false,
            resizable: selectors::is_original(),
            frame: selectors::frame(recipe::STORAGE_FILTER),
            title_height: selectors::sized(theme().window().title_height(), 17.0, FILTER_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, FILTER_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, FILTER_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, FILTER_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), 140.0, FILTER_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), 320.0, FILTER_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 145.0, FILTER_DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), 336.0, FILTER_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: flat,
            },
        }
    }
}

/// The texts of the log window (msgstringtable).
#[derive(Clone)]
pub struct StorageLogTexts {
    /// 2548, drawn red at (234, 23) size 11.
    pub notice: String,
    /// 2542 2538 2539 2540 2541 at x 6 70 150 200 320, y 47, size 12.
    pub headers: [String; 5],
    /// The tab control at (0, 17): 2544 2545 2546 (see [`log_tabs`]).
    pub tabs: [String; 3],
}

/// Height of the log window's tab control (0x54C4C0 tab height 20, the control 21 high).
const LOG_TAB_HEIGHT: f32 = 21.0;

/// One tab of the log window's tab control, in control coordinates.
#[derive(Debug, PartialEq)]
pub(crate) struct LogTab {
    pub x: f32,
    pub width: f32,
    /// FillRect calls in order: `(x, y, width, height, colour)`.
    pub rects: Vec<(f32, f32, f32, f32, Color)>,
    /// Position of the black label (size 12).
    pub text: (f32, f32),
}

/// The tabs of `UITabControl` kind 1 as the log window sets it up (OnCreate 0xA659C0: 0x54C4C0 with tab height 20,
/// padding 50, faces 0xFFFFFF, edges 0xC3C3C3, black labels and arg3 1 -> byte +0x8C, so 0x563E60 (called by AddTab
/// 0x5691D0 at 0x56937C) makes every tab the widest label + 50 wide), each tab starting on the last pixel of the one
/// before; OnDraw 0xA67060 sets the selected face to 0xC89623, drawn
/// by 0x4D1BC0 as rgb(35, 150, 200)). Draw 0x54F530: the selected tab fills (x + 1, 1, w - 2, 20) and draws its edge
/// (0x54F0D0) from y 0 with the label at y 4; an unselected tab is one pixel lower (face to the control's bottom, label
/// at y 5) with a grey line at y 20. Labels sit at x + ceil((w - label width) / 2) (0x54F59C).
pub(crate) fn log_tabs(label_widths: &[f32], selected: usize) -> Vec<LogTab> {
    let edge = Color::rgb_u8(0xC3, 0xC3, 0xC3);
    let width = label_widths.iter().copied().fold(0.0, f32::max) + 50.0;
    let mut x = 0.0;
    label_widths
        .iter()
        .enumerate()
        .map(|(index, label_width)| {
            let distance = width - label_width;
            let text_x = x + distance - (distance / 2.0).trunc();
            let tab = match index == selected {
                true => LogTab {
                    x,
                    width,
                    rects: vec![
                        (x + 1.0, 1.0, width - 2.0, 20.0, Color::rgb_u8(35, 150, 200)),
                        (x + 2.0, 0.0, width - 4.0, 1.0, edge),
                        (x + 1.0, 1.0, 1.0, 1.0, edge),
                        (x, 2.0, 1.0, 19.0, edge),
                        (x + width - 2.0, 1.0, 1.0, 1.0, edge),
                        (x + width - 1.0, 2.0, 1.0, 19.0, edge),
                    ],
                    text: (text_x, 4.0),
                },
                false => LogTab {
                    x,
                    width,
                    rects: vec![
                        (x + 1.0, 2.0, width - 2.0, 19.0, Color::WHITE),
                        (x + 2.0, 1.0, width - 4.0, 1.0, edge),
                        (x + 1.0, 2.0, 1.0, 1.0, edge),
                        (x, 3.0, 1.0, 18.0, edge),
                        (x + width - 2.0, 2.0, 1.0, 1.0, edge),
                        (x + width - 1.0, 3.0, 1.0, 18.0, edge),
                        (x, 20.0, width, 1.0, edge),
                    ],
                    text: (text_x, 5.0),
                },
            };
            x += width - 1.0;
            tab
        })
        .collect()
}

struct LogTabClick {
    tab: Cell<usize>,
}

impl ClickHandler<ClientState> for LogTabClick {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::Storage(StorageInput::LogTab { tab: self.tab.get() }));
    }
}

/// The log window body (window coordinates, OnDraw 0xA67060 / 0xA63D30): the notice, the tab control, the headers,
/// ten rows of 15 px from y 60 (basic_interface in.bmp / out.bmp of data.grf at x 6, item name at x 50 width 100,
/// amount at 150 width 20, character at 190 width 80, time at 280 width 130; red for attribute 1) and "%02d / %02d"
/// at (175, 228).
struct LogBody {
    texts: StorageLogTexts,
    tab_click: LogTabClick,
}

impl Element<ClientState> for LogBody {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let area = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| rect(area, scale, x, y - 17.0, width, height);
        let text = |layout: &mut WindowLayout<'a, ClientState>, x: f32, y: f32, width: f32, value: &str, color: Color, size: u8| {
            layout.add_bitmap_text(
                at(x, y, width, 14.0),
                value,
                color,
                HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                size,
                false,
                scale,
            );
        };
        let storage_path = client_state().storage();
        let storage = state.get(&storage_path);

        // The tab control is a child window at (0, 17): drawn above the body.
        let widths: Vec<f32> = self.texts.tabs.iter().map(|label| text_width(label, 12)).collect();
        let tabs = log_tabs(&widths, storage.log_tab);
        layout.with_layer(|layout| {
            for (index, (tab, label)) in tabs.iter().zip(&self.texts.tabs).enumerate() {
                // The tabs overlap by their one pixel edge; the next tab takes it.
                let hit_width = if index + 1 < tabs.len() { tab.width - 1.0 } else { tab.width };
                if at(tab.x, 17.0, hit_width, LOG_TAB_HEIGHT).check().run(layout) {
                    self.tab_click.tab.set(index);
                    layout.register_click_handler(MouseButton::Left, &self.tab_click);
                }
                for &(x, y, width, height, color) in &tab.rects {
                    fill(layout, at(x, 17.0 + y, width, height), color);
                }
                layout.add_bitmap_text(
                    at(tab.text.0, 17.0 + tab.text.1, text_width(label, 12) + 2.0, 14.0),
                    label,
                    Color::BLACK,
                    HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                    12,
                    false,
                    scale,
                );
            }
        });

        text(layout, 234.0, 23.0, 160.0, &self.texts.notice, Color::rgb_u8(255, 0, 0), 11);
        for (header, x) in self.texts.headers.iter().zip([6.0, 70.0, 150.0, 200.0, 320.0]) {
            text(layout, x, 47.0, 80.0, header, Color::BLACK, 12);
        }

        let rows = log_rows(&storage.log, storage.log_tab);
        let pages = rows.len().div_ceil(LOG_ROWS);
        let page = storage.log_page.max(1);
        for (number, (entry, name)) in rows.iter().skip((page - 1) * LOG_ROWS).take(LOG_ROWS).enumerate() {
            let y = 60.0 + 15.0 * number as f32;
            // 0xA63D30 keeps the action of each shown row (vector +0x164); OnDraw puts in.bmp (action 1, 32 x 11) or
            // out.bmp (32 x 10) at (6, 60 + 15i) with DrawBitmap.
            let (icon, height) = match entry.action {
                1 => ("log_in", 11.0),
                _ => ("log_out", 10.0),
            };
            draw(layout, icon, at(6.0, y, 32.0, height), ORIGIN);
            let color = match entry.attribute {
                1 => Color::rgb_u8(255, 0, 0),
                _ => Color::BLACK,
            };
            text(layout, 50.0, y, 100.0, name, color, 12);
            text(layout, 150.0, y, 20.0, &entry.amount.to_string(), color, 12);
            text(layout, 190.0, y, 80.0, &entry.name, color, 12);
            text(layout, 280.0, y, 130.0, &entry.time, color, 12);
        }

        let page_text = match pages {
            0 => format!("{page:02} / 01"),
            pages => format!("{page:02} / {pages:02}"),
        };
        text(layout, 175.0, 228.0, 50.0, &page_text, Color::BLACK, 12);
    }
}

/// The guild storage log (`UIMerchantItemLogWnd`, MakeWindow 0xFD).
pub struct StorageLogWindow {
    pub title: String,
    pub texts: StorageLogTexts,
}

impl CustomWindow<ClientState> for StorageLogWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::StorageLog)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let page = |next: bool| {
            move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Storage(StorageInput::LogPage { next }))
        };
        let close = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Storage(StorageInput::LogClose));

        // Window coordinates - 17: stickon 14x9 at (160, 229), stickoff at (215, 229), btn_close 42x20 at (350, 225) (the
        // English loose basic_interface\btn_close*.bmp, the same files as the "close" recipe's u0_english copies).
        let skin = fixed_layout! {
            width: LOG_DESIGN.0,
            height: LOG_DESIGN.1 - 17.0,
            scale: selectors::scale_selector(LOG_DESIGN),
            children: (
                at(0.0, 0.0, LOG_DESIGN.0, LOG_DESIGN.1 - 17.0, LogBody {
                    texts: self.texts.clone(),
                    tab_click: LogTabClick { tab: Cell::new(0) },
                }),
                at(160.0, 212.0, 14.0, 9.0, skin_button! { recipe: "log_previous", event: page(false) }),
                at(215.0, 212.0, 14.0, 9.0, skin_button! { recipe: "log_next", event: page(true) }),
                at(350.0, 208.0, 42.0, 20.0, skin_button! { recipe: "close", event: close }),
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
            closable: false,
            frame: selectors::frame(recipe::STORAGE_LOG),
            title_height: selectors::sized(theme().window().title_height(), 17.0, LOG_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, LOG_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, LOG_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, LOG_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), LOG_DESIGN.0, LOG_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), LOG_DESIGN.0, LOG_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, LOG_DESIGN),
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
    use super::{LogTab, log_tabs, sort_list_bitmap, sort_row_band};
    use crate::graphics::Color;

    #[test]
    fn log_tab_geometry() {
        let edge = Color::rgb_u8(0xC3, 0xC3, 0xC3);
        let tabs = log_tabs(&[21.0, 40.0, 30.0], 1);
        // 0x563E60 (+0x8C = 1): every tab is the widest label + 50 = 90 wide, each starting on the last pixel of the
        // one before.
        assert_eq!(tabs.iter().map(|tab| (tab.x, tab.width)).collect::<Vec<_>>(), [(0.0, 90.0), (89.0, 90.0), (178.0, 90.0)]);
        assert_eq!(tabs[0], LogTab {
            x: 0.0,
            width: 90.0,
            rects: vec![
                (1.0, 2.0, 88.0, 19.0, Color::WHITE),
                (2.0, 1.0, 86.0, 1.0, edge),
                (1.0, 2.0, 1.0, 1.0, edge),
                (0.0, 3.0, 1.0, 18.0, edge),
                (88.0, 2.0, 1.0, 1.0, edge),
                (89.0, 3.0, 1.0, 18.0, edge),
                (0.0, 20.0, 90.0, 1.0, edge),
            ],
            // x + ceil((90 - 21) / 2) (0x54F59C).
            text: (35.0, 5.0),
        });
        assert_eq!(tabs[1].rects[0], (90.0, 1.0, 88.0, 20.0, Color::rgb_u8(35, 150, 200)));
        assert_eq!(tabs[1].rects[1..], [
            (91.0, 0.0, 86.0, 1.0, edge),
            (90.0, 1.0, 1.0, 1.0, edge),
            (89.0, 2.0, 1.0, 19.0, edge),
            (177.0, 1.0, 1.0, 1.0, edge),
            (178.0, 2.0, 1.0, 19.0, edge),
        ]);
        assert_eq!(tabs[1].text, (114.0, 4.0));
        assert_eq!(tabs[2].text, (178.0 + 30.0, 5.0));
    }

    #[test]
    fn sort_list_rows() {
        // 16 px rows in the 45 px list: two drawn, the third clickable over y 32..44.
        assert_eq!([0, 1, 2].map(sort_row_band), [(0.0, 16.0), (16.0, 16.0), (32.0, 13.0)]);
        assert_eq!(sort_list_bitmap(0).as_deref(), Some("combobox_blue0"));
        assert_eq!(sort_list_bitmap(1).as_deref(), Some("combobox_blue1"));
        assert_eq!(sort_list_bitmap(2), None);
    }
}
