//! Item windows in the original look: the item pick lists the server opens (identify 0x0177, card 0x017B, merge 0x096D,
//! item list 0x07E3), the item info window (right click, `UIItemCollectionWnd`), the expansion confirmation (0x0B15),
//! the NPC shop windows (`UIItemShopWnd` / `UIItemPurchaseWnd` / `UIItemSellWnd`) and their quantity box.
//! Texts are the original msgstringtable lines (id in the comments).

mod shop;

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use korangar_components::{skin_button, skin_image, skin_scroll, skin_slot_grid, skin_text};
use korangar_interface::MouseMode;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, DropHandler, Event, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::{InventoryItem, InventoryItemDetails};
use ragnarok_packets::{InventoryIndex, ItemId};
use rust_state::State;

pub use self::shop::{BuyOrSellSkinWindow, ItemParamChangeWindow, QuantityWindow, ShopCartSkinWindow, ShopListSkinWindow};
use super::ItemsInput;
use crate::Client;
use crate::graphics::{Color, CornerDiameter, ShadowPadding, Texture};
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::ItemSource;
use crate::interface::skin::components::PageState;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::loaders::ImageType;
use crate::renderer::LayoutExt;
use crate::state::inventory::InventoryPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::{ItemInfo, ItemName, ItemNameKey, ItemResource, ItemResourceKey, ResourceMetadata};

// ---------------------------------------------------------------------------------------------------------------
// rows

/// One 28 px row of the original item lists (`itemwin` list: icon at 4, amount under it, name at 32, value right).
pub struct Row {
    pub texture: Option<Arc<Texture>>,
    pub amount: String,
    pub name: String,
    pub value: String,
    pub selected: bool,
}

type RowsOf = Box<dyn Fn(&State<ClientState>) -> Vec<Row>>;
type RowClickFn = Box<dyn Fn(usize, &State<ClientState>, &mut EventQueue<ClientState>)>;
/// The drag source of row `n` and the item the cursor carries.
type DragOf = Box<dyn Fn(usize, &State<ClientState>) -> Option<(ItemSource, InventoryItem<ResourceMetadata>)>>;

struct RowClick {
    row: Cell<usize>,
    on_click: RowClickFn,
    drag: Option<DragOf>,
}

impl ClickHandler<ClientState> for RowClick {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        match &self.drag {
            // The shop rows are dragged, as in the original (a press picks the row up).
            Some(drag) => {
                if let Some((source, item)) = drag(self.row.get(), state) {
                    queue.queue(Event::SetMouseMode {
                        mouse_mode: MouseMode::Custom {
                            mode: MouseInputMode::MoveItem { source, item },
                        },
                    });
                }
            }
            None => (self.on_click)(self.row.get(), state, queue),
        }
    }
}

/// Drop target of a list: a dragged item released over it moves to `destination`.
struct RowsDrop {
    destination: ItemSource,
}

impl DropHandler<ClientState> for RowsDrop {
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

/// The rows `rows_of` returns (evaluated every layout), scrolled by `offset`; a click on row `n` calls `on_click(n)`,
/// or picks the row up when the rows are `draggable`.
pub struct SkinRows {
    rows_of: RowsOf,
    rows: RefCell<Vec<Row>>,
    offset: PageState,
    handler: RowClick,
    drop: Option<RowsDrop>,
    /// Right click on a row (the item info window).
    info: Option<RowClick>,
}

pub const ROW_HEIGHT: f32 = 28.0;
/// List selection colour of the original (`#739cee`, ui-reference.md).
const SELECTED: Color = Color::rgb_u8(0x73, 0x9c, 0xee);

impl SkinRows {
    pub fn new(
        offset: PageState,
        rows_of: impl Fn(&State<ClientState>) -> Vec<Row> + 'static,
        on_click: impl Fn(usize, &State<ClientState>, &mut EventQueue<ClientState>) + 'static,
    ) -> Self {
        Self {
            rows_of: Box::new(rows_of),
            rows: RefCell::new(Vec::new()),
            offset,
            handler: RowClick {
                row: Cell::new(0),
                on_click: Box::new(on_click),
                drag: None,
            },
            drop: None,
            info: None,
        }
    }

    /// A right click on row `n` calls `on_info(n)`.
    pub fn with_info(mut self, on_info: impl Fn(usize, &State<ClientState>, &mut EventQueue<ClientState>) + 'static) -> Self {
        self.info = Some(RowClick {
            row: Cell::new(0),
            on_click: Box::new(on_info),
            drag: None,
        });
        self
    }

    /// Rows are picked up with `drag` instead of clicked, and items dropped on the list move to `destination`.
    pub fn draggable(
        mut self,
        drag: impl Fn(usize, &State<ClientState>) -> Option<(ItemSource, InventoryItem<ResourceMetadata>)> + 'static,
        destination: ItemSource,
    ) -> Self {
        self.handler.drag = Some(Box::new(drag));
        self.drop = Some(RowsDrop { destination });
        self
    }
}

impl Element<ClientState> for SkinRows {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, state: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        *self.rows.get_mut() = (self.rows_of)(state);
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
        let height = ROW_HEIGHT * scale;
        let visible = (area.height / height).floor().max(1.0) as usize;
        // SAFETY of the borrow: the rows are only replaced in `create_layout_info`, never while a layout holds them.
        let rows = unsafe { &*self.rows.as_ptr() };

        let moving_item = matches!(
            layout.get_mouse_mode(),
            MouseMode::Custom {
                mode: MouseInputMode::MoveItem { .. }
            }
        );
        if let Some(drop) = &self.drop
            && moving_item
            && area.check().any_mouse_mode().run(layout)
        {
            // Not in the default mouse mode, so the window has to be marked as hovered by hand.
            layout.set_hovered();
            layout.register_drop_handler(drop);
        }

        for (number, row) in rows.iter().enumerate().skip(self.offset.get()).take(visible) {
            let row_area = Area {
                left: area.left,
                top: area.top + (number - self.offset.get()) as f32 * height,
                width: area.width,
                height,
            };
            if !moving_item && row_area.check().run(layout) {
                self.handler.row.set(number);
                layout.register_click_handler(MouseButton::Left, &self.handler);
                if let Some(info) = &self.info {
                    info.row.set(number);
                    layout.register_click_handler(MouseButton::Right, info);
                }
            }
            if row.selected {
                layout.add_rectangle(
                    row_area,
                    CornerDiameter::uniform(0.0),
                    SELECTED,
                    Color::rgba_u8(0, 0, 0, 0),
                    ShadowPadding::uniform(0.0),
                );
            }
            if let Some(texture) = &row.texture {
                let icon = Area {
                    left: row_area.left + 4.0 * scale,
                    top: row_area.top + 2.0 * scale,
                    width: 24.0 * scale,
                    height: 24.0 * scale,
                };
                layout.add_texture(icon, texture.clone(), Color::WHITE, false);
            }
            let text = |left: f32, top: f32, width: f32| Area {
                left: row_area.left + left * scale,
                top: row_area.top + top * scale,
                width: width * scale,
                height: 12.0 * scale,
            };
            if !row.amount.is_empty() {
                layout.add_bitmap_text(text(14.0, 17.0, 16.0), &row.amount, Color::BLACK, HorizontalAlignment::Right { offset: 0.0, border: 0.0 }, 8, false, scale);
            }
            layout.add_bitmap_text(
                text(32.0, 9.0, area.width / scale - 110.0),
                &row.name,
                Color::BLACK,
                HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                9,
                false,
                scale,
            );
            if !row.value.is_empty() {
                layout.add_bitmap_text(
                    text(area.width / scale - 96.0, 9.0, 80.0),
                    &row.value,
                    Color::BLACK,
                    HorizontalAlignment::Right { offset: 0.0, border: 0.0 },
                    9,
                    false,
                    scale,
                );
            }
        }
    }
}

/// Icon, amount and display name of the inventory item `index`.
fn inventory_row(state: &State<ClientState>, index: InventoryIndex, selected: bool) -> Row {
    let items_path = client_state().inventory().items();
    let item = state.get(&items_path).iter().find(|item| item.index == index);
    Row {
        texture: item.and_then(|item| item.metadata.texture.clone()),
        amount: match item.map(|item| &item.details) {
            Some(InventoryItemDetails::Regular { amount, .. }) => amount.to_string(),
            _ => String::new(),
        },
        name: item.map(|item| item.metadata.name.clone()).unwrap_or_default(),
        value: String::new(),
        selected,
    }
}

/// `1234567` -> `1,234,567` (prices and totals of the shop windows).
pub fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The window chrome of the original item windows (`ItemWin` frame, 17 px title) at the design size `design`.
macro_rules! item_window {
    ($title:expr, $class:expr, $design:expr, $flat:expr, $skin:expr) => {{
        use korangar_interface::prelude::*;
        window! {
            title: $title,
            class: $class,
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::ITEM_WIN),
            title_height: selectors::sized(theme().window().title_height(), 17.0, $design),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, $design),
            gaps: selectors::sized(theme().window().gaps(), 0.0, $design),
            border: selectors::sized(theme().window().border(), 0.0, $design),
            minimum_width: selectors::sized(theme().window().minimum_width(), $design.0, $design),
            maximum_width: selectors::sized(theme().window().maximum_width(), $design.0, $design),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, $design),
            elements: either! {
                selector: selectors::is_original(),
                on_true: $skin,
                on_false: $flat,
            },
        }
    }};
}
pub(crate) use item_window;

// ---------------------------------------------------------------------------------------------------------------
// pick windows

/// Which server list the pick window shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ItemPickKind {
    Identify,
    /// Card compounding: the card being inserted.
    Card(InventoryIndex),
    Merge,
    /// Item selection window (0x07E3) of a skill (several items can be chosen).
    ItemList,
    /// The egg list of 0x01A6 (w4-r19-pets): one egg hatches (0x01A7).
    PetEgg,
}

impl ItemPickKind {
    fn title(self) -> &'static str {
        match self {
            ItemPickKind::PetEgg => "Pet List", // 599
            ItemPickKind::Identify => "Item Appraisal", // 521
            ItemPickKind::Card(_) => "Insert Card",     // 522
            ItemPickKind::Merge => "Item Merge",        // 2169
            ItemPickKind::ItemList => "Item list: ",    // 2942
        }
    }

    /// The merge list merges every listed stack; the item list chooses any number of rows; the others one row.
    fn multiple(self) -> bool {
        matches!(self, ItemPickKind::Merge | ItemPickKind::ItemList)
    }

    fn confirm(self, picked: Vec<InventoryIndex>) -> Option<InputEvent> {
        let first = *picked.first()?;
        if self == ItemPickKind::PetEgg {
            return Some(InputEvent::Pets(crate::features::pets::PetsInput::SelectEgg { index: first }));
        }
        Some(InputEvent::Items(match self {
            ItemPickKind::PetEgg => unreachable!("handled above"),
            ItemPickKind::Identify => ItemsInput::Identify { index: Some(first) },
            ItemPickKind::Card(card_index) => ItemsInput::Compound {
                card_index,
                equip_index: first,
            },
            ItemPickKind::Merge => ItemsInput::Merge { indices: picked },
            ItemPickKind::ItemList => ItemsInput::ItemListSelect {
                confirm: true,
                materials: picked.into_iter().map(|index| (index, 1)).collect(),
            },
        }))
    }

    fn cancel(self) -> InputEvent {
        if self == ItemPickKind::PetEgg {
            return InputEvent::Pets(crate::features::pets::PetsInput::EggListCancel);
        }
        InputEvent::Items(match self {
            ItemPickKind::PetEgg => unreachable!("handled above"),
            ItemPickKind::Identify => ItemsInput::Identify { index: None },
            ItemPickKind::Card(_) => ItemsInput::CancelComposition,
            ItemPickKind::Merge => ItemsInput::CancelMerge,
            ItemPickKind::ItemList => ItemsInput::ItemListSelect {
                confirm: false,
                materials: Vec::new(),
            },
        })
    }
}

/// Selected rows as a bit set (at most 64 rows can be selected, the lists are far shorter).
fn picked(items: &[InventoryIndex], selection: PageState) -> Vec<InventoryIndex> {
    items
        .iter()
        .enumerate()
        .filter(|(row, _)| *row < 64 && selection.get() & (1 << row) != 0)
        .map(|(_, index)| *index)
        .collect()
}

pub struct ItemPickWindow {
    kind: ItemPickKind,
    items: Vec<InventoryIndex>,
}

/// List area of the pick window: 5 rows of 28 px, then the 27 px button band.
const PICK_DESIGN: Design = (280.0, 17.0 + 140.0 + 27.0);

impl CustomWindow<ClientState> for ItemPickWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ItemPick)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let kind = self.kind;
        let selection = PageState::default();
        let offset = PageState::default();
        // The merge list starts with every stack chosen (the original merges all listed stacks).
        if kind == ItemPickKind::Merge {
            selection.set(usize::MAX);
        }
        let row_count = self.items.len();
        let rows_items = self.items.clone();
        let ok_items = Arc::new(self.items.clone());
        let flat_items = self.items.clone();

        let rows = SkinRows::new(
            offset,
            move |state| {
                rows_items
                    .iter()
                    .enumerate()
                    .map(|(row, index)| inventory_row(state, *index, row < 64 && selection.get() & (1 << row) != 0))
                    .collect()
            },
            move |row, _, _| match kind.multiple() {
                true => selection.set(selection.get() ^ (1 << row.min(63))),
                false => selection.set(1 << row.min(63)),
            },
        );
        let ok = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            if let Some(event) = kind.confirm(picked(&ok_items, selection)) {
                queue.queue(event);
            }
        };
        let cancel = kind.cancel();

        let skin = fixed_layout! {
            width: PICK_DESIGN.0,
            height: PICK_DESIGN.1 - 17.0,
            scale: selectors::scale_selector(PICK_DESIGN),
            children: (
                at(0.0, 0.0, 266.0, 140.0, rows),
                at(268.0, 0.0, 11.0, 140.0, skin_scroll! {
                    recipe: "light",
                    offset: offset,
                    rows: ComputedSelector::new_default(move |_: &ClientState| row_count),
                    visible: 5,
                }),
                at(0.0, 140.0, 280.0, 27.0, skin_slot_grid! { tile: "btnbar_mid2" }),
                at(186.0, 143.0, 42.0, 20.0, skin_button! { recipe: "ok", event: ok.clone() }),
                at(232.0, 143.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel.clone() }),
            ),
        };

        let flat = (
            text! { text: flat_items.iter().map(|index| index.0.to_string()).collect::<Vec<_>>().join(", ") },
            button! { text: "OK", event: ok },
            button! { text: "Cancel", event: cancel },
        );

        item_window!(kind.title(), Self::window_class(), PICK_DESIGN, flat, skin)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// item info

/// The item info window (`UIItemCollectionWnd`, `collection_bg` 280x120): the item art from `collection\<resource>.bmp`
/// (exe string 0x00D415AC), the name and the description lines.
pub struct ItemInfoWindow {
    title: String,
    lines: Vec<String>,
    art: Option<Arc<Texture>>,
}

const INFO_DESIGN: Design = (280.0, 120.0);
/// Visible description lines: 80 px of 18 px lines.
const INFO_LINES: usize = 4;

/// Draws one texture over the whole area (the collection art).
struct Art(Option<Arc<Texture>>);

impl Element<ClientState> for Art {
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
        if let Some(texture) = &self.0 {
            layout.add_texture(layout_info.area, texture.clone(), Color::WHITE, false);
        }
    }
}

/// Removes the `^RRGGBB` colour codes of an iteminfo description line.
fn strip_colors(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '^' && chars.clone().take(6).filter(char::is_ascii_hexdigit).count() == 6 {
            chars.nth(5);
            continue;
        }
        out.push(character);
    }
    out
}

impl CustomWindow<ClientState> for ItemInfoWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ItemInfo)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        // The description is a UITextViewer at (0x5B, 0x1F, w-0x62, h-0x28) = (91, 31, 182, 80) with 18 px lines
        // ([+0xB8] = 0x12), so 4 lines show and the scroll bar moves it line by line.
        let offset = PageState::default();
        let lines = Arc::new(self.lines.clone());
        let line_count = lines.len();
        let line = |number: usize| {
            let lines = lines.clone();
            ComputedSelector::new_default(move |_: &ClientState| lines.get(offset.get() + number).cloned().unwrap_or_default())
        };
        let skin = fixed_layout! {
            width: INFO_DESIGN.0,
            height: INFO_DESIGN.1,
            scale: selectors::scale_selector(INFO_DESIGN),
            children: (
                at(0.0, 0.0, 280.0, 120.0, skin_image! { texture: "collection_bg".to_owned() }),
                at(10.0, 11.0, 75.0, 100.0, Art(self.art.clone())),
                at(86.0, 3.0, 180.0, 14.0, skin_text! { text: self.title.clone() }),
                std::array::from_fn::<_, INFO_LINES, _>(|number| {
                    at(91.0, 31.0 + 18.0 * number as f32, 171.0, 18.0, skin_text! { text: line(number), font_size: 11.0 })
                }),
                at(262.0, 31.0, 11.0, 80.0, skin_scroll! {
                    recipe: "light",
                    offset: offset,
                    rows: ComputedSelector::new_default(move |_: &ClientState| line_count),
                    visible: INFO_LINES,
                }),
                at(266.0, 3.0, 11.0, 11.0, skin_button! { recipe: "info_close", event: InputEvent::Items(ItemsInput::CloseInfo) }),
            ),
        };

        window! {
            title: self.title.clone(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::LOADING),
            title_height: selectors::sized(theme().window().title_height(), 0.0, INFO_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, INFO_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, INFO_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, INFO_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), INFO_DESIGN.0, INFO_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), INFO_DESIGN.0, INFO_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, INFO_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: (text! { text: self.lines.join("\n") },),
            },
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// confirmation (inventory expansion)

/// The yes/no message box of the original (dialog frame, white body, OK and Cancel in the button band).
pub struct ItemConfirmWindow {
    title: &'static str,
    lines: [String; 4],
    yes: InputEvent,
    no: InputEvent,
}

const CONFIRM_DESIGN: Design = (280.0, 120.0);

impl CustomWindow<ClientState> for ItemConfirmWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ItemConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let [first, second, third, fourth] = self.lines.clone();
        let skin = fixed_layout! {
            width: CONFIRM_DESIGN.0,
            height: CONFIRM_DESIGN.1 - 17.0,
            scale: selectors::scale_selector(CONFIRM_DESIGN),
            children: (
                at(10.0, 6.0, 260.0, 14.0, skin_text! { text: first }),
                at(10.0, 22.0, 260.0, 14.0, skin_text! { text: second }),
                at(10.0, 38.0, 260.0, 14.0, skin_text! { text: third }),
                at(10.0, 54.0, 260.0, 14.0, skin_text! { text: fourth, color: Color::rgb_u8(255, 0, 0) }),
                at(186.0, 79.0, 42.0, 20.0, skin_button! { recipe: "ok", event: self.yes.clone() }),
                at(232.0, 79.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: self.no.clone() }),
            ),
        };

        window! {
            title: self.title,
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame(recipe::DIALOG),
            title_height: selectors::sized(theme().window().title_height(), 17.0, CONFIRM_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, CONFIRM_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, CONFIRM_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, CONFIRM_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), CONFIRM_DESIGN.0, CONFIRM_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), CONFIRM_DESIGN.0, CONFIRM_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, CONFIRM_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: (
                    text! { text: self.lines.join(" ") },
                    button! { text: "OK", event: self.yes },
                    button! { text: "Cancel", event: self.no },
                ),
            },
        }
    }
}

impl Client {
    /// The shop list and basket (`buy`: the dealer's items, else the sell list) in the original look, or the flat
    /// windows of the other themes.
    pub(crate) fn items_open_shop(&mut self, buy: bool) {
        use crate::interface::windows::{BuyCartWindow, BuyWindow, SellCartWindow, SellWindow};

        self.client_state.follow_mut(client_state().items()).quantity_target = None;
        match (selectors::original_in(&self.client_state), buy) {
            (true, _) => {
                self.interface.open_window(ShopListSkinWindow { buy });
                self.interface.open_window(ShopCartSkinWindow { buy });
                // The purchase MakeWindow handler opens window 0x32 after the basket (0x637C69); the sale does not.
                if buy {
                    let (attack, defense) = self.items_worn_param(None);
                    self.client_state.follow_mut(client_state().items()).param_change = [attack, attack, defense, defense];
                    self.interface.open_window(ItemParamChangeWindow);
                }
            }
            (false, true) => {
                self.interface
                    .open_window(BuyWindow::new(client_state().shop_items(), client_state().buy_cart()));
                self.interface.open_window(BuyCartWindow::new(client_state().buy_cart()));
            }
            (false, false) => {
                self.interface
                    .open_window(SellWindow::new(client_state().sell_items(), client_state().sell_cart()));
                self.interface.open_window(SellCartWindow::new(client_state().sell_cart()));
            }
        }
    }

    /// The deal type box of `ZC_SELECT_DEALTYPE`.
    pub(crate) fn items_open_deal_type(&mut self, shop_id: ragnarok_packets::ShopId) {
        match selectors::original_in(&self.client_state) {
            true => self.interface.open_window(BuyOrSellSkinWindow { shop_id }),
            false => self.interface.open_window(crate::interface::windows::BuyOrSellWindow::new(shop_id)),
        }
    }

    /// Opens the pick list for `indices` (on IdentifyList / CompositionList / MergeList / ItemListWindow).
    pub(crate) fn items_open_pick_window(&mut self, kind: ItemPickKind, indices: &[InventoryIndex]) {
        self.interface.close_window_with_class(WindowClass::ItemPick);
        self.interface.open_window(ItemPickWindow {
            kind,
            items: indices.to_vec(),
        });
    }

    /// The item info window of `item_id` (right click on an inventory item).
    pub(crate) fn items_open_info_window(&mut self, item_id: ItemId, is_identified: bool) {
        self.items_open_info_window_titled(item_id, is_identified, None);
    }

    /// [`Self::items_open_info_window`] with the title of a whole item (refine, cards) instead of the table name.
    pub(crate) fn items_open_info_window_titled(&mut self, item_id: ItemId, is_identified: bool, title: Option<String>) {
        let title = title.unwrap_or_else(|| self.library.get::<ItemName>(ItemNameKey { item_id, is_identified }).to_string());
        let lines = self
            .library
            .get::<ItemInfo>(item_id)
            .description(is_identified)
            .iter()
            .map(|line| strip_colors(line))
            .filter(|line| !line.trim().is_empty())
            .collect();
        let resource = self.library.get::<ItemResource>(ItemResourceKey { item_id, is_identified });
        let art = self
            .texture_loader
            .get_or_load(&format!("유저인터페이스\\collection\\{resource}.bmp"), ImageType::Color)
            .ok();
        self.interface.close_window_with_class(WindowClass::ItemInfo);
        self.client_state.follow_mut(client_state().items()).info_item = Some(item_id);
        self.interface.open_window(ItemInfoWindow { title, lines, art });

        // msg 0x40 (from 0x59E740): with the ATK/DEF row open, the new values are the current ones plus this item
        // minus what is worn where it goes.
        let location = self
            .client_state
            .follow(client_state().shop_items())
            .iter()
            .find(|item| item.item_id == item_id)
            .map(|item| item.location);
        if self.interface.is_window_with_class_open(WindowClass::ItemParamChange)
            && let Some(location) = location
        {
            let (attack, defense) = self.items_worn_param(None);
            let (worn_attack, worn_defense) = self.items_worn_param(Some(location));
            let (item_attack, item_defense) = self.library.get::<ItemInfo>(item_id).param();
            self.client_state.follow_mut(client_state().items()).param_change = [
                attack,
                attack + item_attack - worn_attack,
                defense,
                defense + item_defense - worn_defense,
            ];
        }
    }

    /// ATK and DEF of `itemParamTable` summed over the worn items the exe counts (0x599920: client equip slots 0..7,
    /// location bits 0xFF, so neither the upper nor the middle headgear); only those at `location` when given.
    fn items_worn_param(&self, location: Option<u32>) -> (i32, i32) {
        self.client_state
            .follow(client_state().inventory().items())
            .iter()
            .filter_map(|item| match &item.details {
                InventoryItemDetails::Regular { equipped_position, .. } | InventoryItemDetails::Equippable { equipped_position, .. } => {
                    let bits = equipped_position.bits();
                    (bits & 0xFF != 0 && location.is_none_or(|location| bits & location != 0)).then_some(item.item_id)
                }
            })
            .map(|item_id| self.library.get::<ItemInfo>(item_id).param())
            .fold((0, 0), |(attack, defense), (item_attack, item_defense)| (attack + item_attack, defense + item_defense))
    }

    /// msgstringtable 3560/3561: the expansion offer of 0x0B15 (result 0) for `item_id`.
    pub(crate) fn items_open_expansion_confirm(&mut self, item_id: ItemId) {
        let name = self.library.get::<ItemName>(ItemNameKey { item_id, is_identified: true }).to_string();
        // rAthena adds 10 slots per expansion item (clif_parse_inventory_expansion_request); the base is 100.
        let from = 100 + u32::from(self.client_state.follow(client_state().items()).inventory_expansion);
        self.interface.close_window_with_class(WindowClass::ItemConfirm);
        self.interface.open_window(ItemConfirmWindow {
            title: "Expand possession limit",
            lines: [
                format!("Do you want to expand the maximum possession limit by using {name}?"),
                String::new(),
                format!("It will expand from ({from}) to ({}).", from + 10),
                "Expanded item possession limit can't be reversed.".to_owned(),
            ],
            yes: InputEvent::Items(ItemsInput::ExtendInventory { confirm: true }),
            no: InputEvent::Items(ItemsInput::ExtendInventory { confirm: false }),
        });
    }

    /// The bind on equip confirmation (window 0x8A, msgstringtable 1327) before equipping `index` at `position`.
    pub(crate) fn items_open_bind_confirm(&mut self, index: InventoryIndex, position: ragnarok_packets::EquipPosition) {
        self.interface.close_window_with_class(WindowClass::ItemConfirm);
        self.interface.open_window(ItemConfirmWindow {
            // ASSUMPTION: the 280x120 UIChooseSellBuyWnd box carries the generic "message" title (as the deal box).
            title: "message",
            lines: [
                "This item will be permanently bound to this".to_owned(),
                "character once it is equipped. Do you really".to_owned(),
                "want to equip this item?".to_owned(),
                String::new(),
            ],
            yes: InputEvent::Items(ItemsInput::BindEquip { index, position, confirm: true }),
            no: InputEvent::Items(ItemsInput::BindEquip { index, position, confirm: false }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(250), "250");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(strip_colors("^0000FFATK^000000 : 17"), "ATK : 17");
        assert_eq!(strip_colors("no ^code"), "no ^code");
    }
}
