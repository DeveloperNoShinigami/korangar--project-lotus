use korangar_components::{item_box, skin_button, skin_image, skin_item_slot, skin_scroll, skin_slot_grid, skin_tabs, skin_text};
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::InventoryItem;
use rust_state::{Path, PathExt, State, VecIndexExt};

use crate::ItemSource;
use crate::features::items::{ItemsInput, ItemsStatePathExt};
use crate::input::InputEvent;
use crate::interface::skin::components::{PageState, in_tab};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::ResourceMetadata;

/// The design size of the original Inventory (`R21`): the title strip, the slot area and the button band.
const DESIGN: Design = (280.0, 219.0);

pub struct InventoryWindow<P> {
    items_path: P,
}

impl<P> InventoryWindow<P> {
    pub fn new(items_path: P) -> Self {
        Self { items_path }
    }
}

impl<P> CustomWindow<ClientState> for InventoryWindow<P>
where
    P: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Inventory)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        // TODO: Probably this should be more dynamic
        const INVENTORY_ROWS: usize = 4;
        const INVENTORY_COLUMNS: usize = 10;

        // The original inventory (280x219): the item window frame, the tabs on the left, the oval slot grid with its
        // scroll bar and the footer.
        const SKIN_COLUMNS: usize = 7;
        const SKIN_ROWS: usize = 5;
        const SKIN_CELLS: usize = SKIN_COLUMNS * SKIN_ROWS;

        let items_path = self.items_path;
        let tab = PageState::default();
        let row = PageState::default();
        let rows_of_tab = move |state: &ClientState| {
            let favorites = client_state().items().favorites().follow_safe(state);
            let count = items_path.follow_safe(state).iter().filter(|item| in_tab(favorites, item, tab.get())).count();
            count.div_ceil(SKIN_COLUMNS)
        };
        let skip = move |state: &ClientState| row.get().min(rows_of_tab(state).saturating_sub(SKIN_ROWS)) * SKIN_COLUMNS;

        // The 2022 layout (ie-04): Use/Eqp/Etc/Fav tabs down the left (body rows 0..180), the slot grid, the footer
        // from row 181 with the bag icon and count, the item drop lock and the compare magnifier, the grip.
        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - 17.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 181.0, 280.0, 21.0, skin_slot_grid! { tile: "btnbar_mid2" }),
                // `icon_num` is UIBitmapButton 0x219 (tooltip msgstringtable 3560, 0x606CDC). SendMsg 0x61B290 case 0x219
                // (0x61B4CC) sends message 0x136, which builds 0x0B14 (0x7947DA); the 0x0B15 confirm window follows.
                at(23.0, 185.0, 11.0, 14.0, skin_button! {
                    recipe: "none",
                    icon: "icon_num".to_owned(),
                    event: |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                        queue.queue(InputEvent::Items(ItemsInput::OpenExtendInventory));
                    },
                }),
                at(79.0, 186.0, 14.0, 11.0, skin_image! { texture: "item_drop_lock".to_owned() }),
                at(103.0, 186.0, 12.0, 12.0, skin_image! { texture: "item_compare".to_owned() }),
                at(266.0, 188.0, 13.0, 13.0, skin_image! { texture: "grip".to_owned() }),
                at(36.0, 186.0, 40.0, 12.0, skin_text! {
                    text: ComputedSelector::new_default(move |state: &ClientState| {
                        // The base limit is 100, the expansion (0x0B18) adds slots.
                        let limit = 100 + *client_state().items().inventory_expansion().follow_safe(state) as usize;
                        format!("{}/{limit}", items_path.follow_safe(state).len())
                    }),
                }),
                at(1.0, 0.0, 20.0, 181.0, skin_tabs! {
                    selected: tab,
                }),
                at(44.0, 3.0, 224.0, 160.0, skin_slot_grid! { tile: "itemwin_mid" }),
                std::array::from_fn::<_, SKIN_CELLS, _>(|index| {
                    at(
                        44.0 + 32.0 * (index % SKIN_COLUMNS) as f32,
                        3.0 + 32.0 * (index / SKIN_COLUMNS) as f32,
                        32.0,
                        32.0,
                        skin_item_slot! {
                            items: items_path,
                            index: index,
                            tab: tab,
                            skip: ComputedSelector::new_default(skip),
                        },
                    )
                }),
                at(268.0, 3.0, 11.0, 160.0, skin_scroll! {
                    recipe: "light",
                    offset: row,
                    rows: ComputedSelector::new_default(rows_of_tab),
                    visible: SKIN_ROWS,
                }),
            ),
        };

        window! {
            title: client_state().localization().inventory_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            // The original Inventory has the grip art; the contents are not re-flowed when it is dragged.
            resizable: selectors::is_original(),
            frame: selectors::frame(recipe::ITEM_WIN),
            title_height: selectors::sized(theme().window().title_height(), 17.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: std::array::from_fn::<_, INVENTORY_ROWS, _>(|row| {
                    split! {
                        gaps: theme().window().gaps(),
                        children: std::array::from_fn::<_, INVENTORY_COLUMNS, _>(|column| {
                            let path = self.items_path.index(row * INVENTORY_COLUMNS + column);

                            item_box! {
                                item_path: path,
                                source: ItemSource::Inventory,
                            }
                        }),
                    }
                }),
            },
        }
    }
}
