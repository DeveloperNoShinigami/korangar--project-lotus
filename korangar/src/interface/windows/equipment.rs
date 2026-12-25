use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::{InventoryItem, InventoryItemDetails};
use ragnarok_packets::{EquipPosition, InventoryIndex};
use rust_state::{Path, PathExt, Selector, State};

use crate::ItemSource;
use crate::features::achievements::windows::TitleList;
use crate::features::items::{ItemsInput, ItemsStatePathExt};
use crate::features::party::windows::Body;
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::skin::components::PageState;
use crate::interface::skin::preview::PreviewKey;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::state::theme::InterfaceThemeType;
use crate::world::ResourceMetadata;

pub(crate) struct EquipmentPath<P> {
    pub(crate) equip_position: EquipPosition,
    pub(crate) path: P,
    /// Select the item of the equip switch list instead of the worn one.
    pub(crate) switch: bool,
}

impl<P: Copy> Clone for EquipmentPath<P> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P: Copy> Copy for EquipmentPath<P> {}

impl<P> Selector<ClientState, InventoryItem<ResourceMetadata>, false> for EquipmentPath<P>
where
    P: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
{
    fn select<'a>(&'a self, state: &'a ClientState) -> Option<&'a InventoryItem<ResourceMetadata>> {
        self.follow(state)
    }
}

impl<P> Path<ClientState, InventoryItem<ResourceMetadata>, false> for EquipmentPath<P>
where
    P: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
{
    fn follow<'a>(&self, state: &'a ClientState) -> Option<&'a InventoryItem<ResourceMetadata>> {
        match self.switch {
            false => self.path.follow_safe(state).iter().find(|item| worn_at(item, self.equip_position)),
            true => {
                let index = self.switch_index(state)?;
                self.path.follow_safe(state).iter().find(|item| item.index == index)
            }
        }
    }

    fn follow_mut<'a>(&self, state: &'a mut ClientState) -> Option<&'a mut InventoryItem<ResourceMetadata>> {
        match self.switch {
            false => self.path.follow_mut_safe(state).iter_mut().find(|item| worn_at(item, self.equip_position)),
            true => {
                let index = self.switch_index(state)?;
                self.path.follow_mut_safe(state).iter_mut().find(|item| item.index == index)
            }
        }
    }
}

impl<P> EquipmentPath<P> {
    /// The item the equip switch list (0x0A9B) holds for this slot.
    fn switch_index(&self, state: &ClientState) -> Option<InventoryIndex> {
        let bits = self.equip_position.bits();
        client_state()
            .items()
            .equip_switch()
            .follow_safe(state)
            .iter()
            .find(|(_, position)| bits != 0 && position & bits == bits)
            .map(|(index, _)| *index)
    }
}

/// Whether the item is worn at `position`; equipped ammunition is a regular item.
fn worn_at(item: &InventoryItem<ResourceMetadata>, position: EquipPosition) -> bool {
    match &item.details {
        InventoryItemDetails::Equippable { equipped_position, .. } | InventoryItemDetails::Regular { equipped_position, .. } => {
            !position.is_empty() && equipped_position.contains(position)
        }
    }
}

/// A filled box or a 1 px frame over the whole area (the Title page boxes of `UIEquipWnd::OnDraw`).
struct SkinRect {
    color: Color,
    frame: bool,
}

impl Element<ClientState> for SkinRect {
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
        let area = layout_info.area;
        let line = current_fixed_scale();
        let rectangles = match self.frame {
            false => vec![area],
            true => vec![
                Area { height: line, ..area },
                Area { top: area.top + area.height - line, height: line, ..area },
                Area { width: line, ..area },
                Area { left: area.left + area.width - line, width: line, ..area },
            ],
        };
        for rectangle in rectangles {
            layout.add_rectangle(rectangle, CornerDiameter::uniform(0.0), self.color, Color::rgba_u8(0, 0, 0, 0), ShadowPadding::uniform(0.0));
        }
    }
}

/// The design size of the 2022 Equip window (R22, ie-15): the 17 px title bar, the General/Costume/Title tab row
/// (20 px), `equipwin_bg2` cut at 129 px and the footer (21 px) with Show Equip and the two buttons.
const DESIGN: Design = (280.0, 187.0);
/// Body row where `equipwin_bg2` starts (below the tab row).
pub(crate) const TOP: f32 = 20.0;

/// Slot rows of `equipwin_bg2` and `equipwin_bg` (same ovals).
pub(crate) const ROWS: [f32; 5] = [TOP + 4.0, TOP + 29.0, TOP + 55.0, TOP + 81.0, TOP + 107.0];
pub(crate) const GENERAL: [[EquipPosition; 5]; 2] = [
    [
        EquipPosition::HEAD_TOP,
        EquipPosition::HEAD_LOWER,
        EquipPosition::RIGHT_HAND,
        EquipPosition::GARMENT,
        EquipPosition::LEFT_ACCESSORY,
    ],
    [
        EquipPosition::HEAD_MIDDLE,
        EquipPosition::ARMOR,
        EquipPosition::LEFT_HAND,
        EquipPosition::SHOES,
        EquipPosition::RIGTH_ACCESSORY,
    ],
];
// ASSUMPTION: the Costume tab puts the costume headgear / garment and the shadow gear on the matching rows of
// the same art.
pub(crate) const COSTUME: [[EquipPosition; 5]; 2] = [
    [
        EquipPosition::COSTUME_HEAD_TOP,
        EquipPosition::COSTUME_HEAD_LOWER,
        EquipPosition::SHADOW_WEAPON,
        EquipPosition::COSTUME_GARMENT,
        EquipPosition::SHADOW_LEFT_ACCESSORY,
    ],
    [
        EquipPosition::COSTUME_HEAD_MIDDLE,
        EquipPosition::SHADOW_ARMOR,
        EquipPosition::SHADOW_SHIELD,
        EquipPosition::SHADOW_SHOES,
        EquipPosition::SHADOW_RIGHT_ACCESSORY,
    ],
];

pub struct EquipmentWindow<A> {
    items_path: A,
}

impl<A> EquipmentWindow<A> {
    pub fn new(items_path: A) -> Self {
        Self { items_path }
    }
}

impl<A> CustomWindow<ClientState> for EquipmentWindow<A>
where
    A: Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Equipment)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        fn equip_box(
            items_path: impl Path<ClientState, Vec<InventoryItem<ResourceMetadata>>>,
            equip_position: EquipPosition,
        ) -> impl Element<ClientState> {
            use korangar_components::item_box;
            use korangar_interface::prelude::*;

            let equipment_path = EquipmentPath {
                equip_position,
                path: items_path,
                switch: false,
            };

            let display_name = match equip_position {
                _ if equip_position.contains(EquipPosition::HEAD_LOWER) => "Head lower",
                _ if equip_position.contains(EquipPosition::HEAD_MIDDLE) => "Head middle",
                _ if equip_position.contains(EquipPosition::HEAD_TOP) => "Head top",
                _ if equip_position.contains(EquipPosition::RIGHT_HAND) => "Right hand",
                _ if equip_position.contains(EquipPosition::LEFT_HAND) => "Left hand",
                _ if equip_position.contains(EquipPosition::ARMOR) => "Armor",
                _ if equip_position.contains(EquipPosition::SHOES) => "Shoes",
                _ if equip_position.contains(EquipPosition::GARMENT) => "Garment",
                _ if equip_position.contains(EquipPosition::LEFT_ACCESSORY) => "Left accessory",
                _ if equip_position.contains(EquipPosition::RIGTH_ACCESSORY) => "Right accessory",
                _ if equip_position.contains(EquipPosition::COSTUME_HEAD_TOP) => "Costume head top",
                _ if equip_position.contains(EquipPosition::COSTUME_HEAD_MIDDLE) => "Costume head middle",
                _ if equip_position.contains(EquipPosition::COSTUME_HEAD_LOWER) => "Costume head lower",
                _ if equip_position.contains(EquipPosition::COSTUME_GARMENT) => "Costume garment",
                _ if equip_position.contains(EquipPosition::AMMO) => "Ammo",
                _ if equip_position.contains(EquipPosition::SHADOW_ARMOR) => "Shadow ammo",
                _ if equip_position.contains(EquipPosition::SHADOW_WEAPON) => "Shadow weapon",
                _ if equip_position.contains(EquipPosition::SHADOW_SHIELD) => "Shadow shield",
                _ if equip_position.contains(EquipPosition::SHADOW_SHOES) => "Shadow shoes",
                _ if equip_position.contains(EquipPosition::SHADOW_RIGHT_ACCESSORY) => "Shadow right accessory",
                _ if equip_position.contains(EquipPosition::SHADOW_LEFT_ACCESSORY) => "Shadow left accessory",
                _ if equip_position.contains(EquipPosition::LEFT_RIGHT_ACCESSORY) => "Accessory",
                _ if equip_position.contains(EquipPosition::LEFT_RIGHT_HAND) => "Two hand weapon",
                _ if equip_position.contains(EquipPosition::SHADOW_LEFT_RIGHT_ACCESSORY) => "Shadow accessory",
                _ => panic!("no display name for equip position"),
            };

            split! {
                gaps: theme().window().gaps(),
                children: (
                    item_box! {
                        item_path: equipment_path,
                        source: ItemSource::Equipment { position: equip_position },
                    },
                    text! {
                        text: display_name,
                        // Get this height from the skill box theme.
                        height: 40.0,
                        overflow_behavior: OverflowBehavior::Shrink,
                    }
                ),
            }
        }

        // The original Equipment window (`UIEquipWnd`, OnCreate 0x584820, OnDraw 0x590A30): the General / Costume /
        // Title tab strip (`UITabControl` at (0,17), tab index [+0xCC]), `equipwin_bg2` (slot ovals with baked labels
        // and the doll well) and the footer with Show Equip, Swap Equipment (0x1F4 at (193,167)) and Unequip All
        // (0x237 at (235,167)). Left column upper head / lower head / R-hand / robe / acc.1, right column middle head /
        // body / L-hand / shoes / acc.2, ammo under the doll. Swap Equipment opens `UISwapEquipmentWnd` (280x179)
        // under the window.
        use korangar_components::{skin_button, skin_character_preview, skin_equip_slot, skin_image, skin_text};

        let items_path = self.items_path;
        let tab = client_state().items().equip_tab();
        let swap = PageState::default();
        let on_tab = move |page: usize| ComputedSelector::new_default(move |state: &ClientState| *tab.follow_safe(state) == page);
        /// Body row of the swap panel (under the footer); its slot rows match `ROWS` (ovals 20 px lower in the art).
        const SWAP_TOP: f32 = 170.0;
        // The ten slot rows of one page, worn items or (swap panel) the equip switch list.
        let slots = move |columns: [[EquipPosition; 5]; 2], switch: bool, top: f32| {
            let source = move |position: EquipPosition| match switch {
                true => ItemSource::EquipSwitch { position },
                false => ItemSource::Equipment { position },
            };
            let path = move |position: EquipPosition| EquipmentPath {
                equip_position: position,
                path: items_path,
                switch,
            };
            (
                std::array::from_fn::<_, 5, _>(move |row| {
                    at(4.0, top + ROWS[row], 108.0, 24.0, skin_equip_slot! {
                        item_path: path(columns[0][row]),
                        source: source(columns[0][row]),
                    })
                }),
                std::array::from_fn::<_, 5, _>(move |row| {
                    at(168.0, top + ROWS[row], 108.0, 24.0, skin_equip_slot! {
                        item_path: path(columns[1][row]),
                        source: source(columns[1][row]),
                        right: true,
                    })
                }),
            )
        };
        let set_tab = move |page: usize| {
            move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| {
                state.update_value(tab, page);
                // The Title tab closes the swap panel (SendMsg 0x59CCF0).
                if page == 2 {
                    swap.set(0);
                }
            }
        };

        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: ComputedSelector::new_default(move |_: &ClientState| match swap.get() {
                0 => DESIGN.1 - 17.0,
                _ => DESIGN.1 - 17.0 + 179.0,
            }),
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, 280.0, TOP, skin_image! {
                    texture: ComputedSelector::new_default(move |state: &ClientState| match *tab.follow_safe(state) {
                        1 => "equip_tabs_1".to_owned(),
                        2 => "equip_tabs_2".to_owned(),
                        _ => "equip_tabs".to_owned(),
                    }),
                }),
                std::array::from_fn::<_, 3, _>(|page| {
                    at(55.0 * page as f32, 0.0, 55.0, TOP, skin_button! { recipe: "none", event: set_tab(page) })
                }),
                at(0.0, TOP, 280.0, 129.0, skin_image! { texture: "equipwin_bg2".to_owned() }),
                at(0.0, 149.0, 280.0, 21.0, skin_image! { texture: "equip_footer".to_owned() }),
                at(0.0, 0.0, 280.0, 149.0, either! {
                    selector: on_tab(2),
                    // Title page: a white box over the art, the grey list frame (OnDraw 0x590BB1) and the title list
                    // (UIListBoxTitle 0x1D8): Disable Title and the owned titles, a click sends 0x0A2E (0x59D585).
                    on_true: fixed_layout! {
                        width: DESIGN.0,
                        height: 149.0,
                        scale: selectors::scale_selector(DESIGN),
                        children: (
                            at(1.0, 18.0, 278.0, 131.0, SkinRect { color: Color::WHITE, frame: false }),
                            at(2.0, 41.0, 276.0, 107.0, SkinRect { color: Color::rgb_u8(0x64, 0x64, 0x64), frame: true }),
                            at(0.0, 0.0, 280.0, 149.0, Body::new(TitleList)),
                        ),
                    },
                    on_false: fixed_layout! {
                        width: DESIGN.0,
                        height: 149.0,
                        scale: selectors::scale_selector(DESIGN),
                        children: (
                            at(114.0, TOP, 56.0, 125.0, skin_character_preview! {
                                key: ComputedSelector::new_default(|state: &ClientState| {
                                    client_state().entities().follow_safe(state).first().map(|player| {
                                        let common = player.get_common();
                                        PreviewKey {
                                            job: common.job_id.0,
                                            female: common.sex == ragnarok_packets::Sex::Female,
                                            look: common.look,
                                            direction: 0,
                                            motion: 0,
                                            card: false,
                                        }
                                    })
                                }),
                                foot_margin: 8.0,
                            }),
                            at(0.0, 0.0, 280.0, 149.0, either! {
                                selector: on_tab(1),
                                on_true: fixed_layout! {
                                    width: DESIGN.0,
                                    height: 149.0,
                                    scale: selectors::scale_selector(DESIGN),
                                    children: slots(COSTUME, false, 0.0),
                                },
                                on_false: fixed_layout! {
                                    width: DESIGN.0,
                                    height: 149.0,
                                    scale: selectors::scale_selector(DESIGN),
                                    children: (
                                        slots(GENERAL, false, 0.0),
                                        at(130.0, TOP + 102.0, 24.0, 24.0, skin_equip_slot! {
                                            item_path: EquipmentPath { equip_position: EquipPosition::AMMO, path: items_path, switch: false },
                                            source: ItemSource::Equipment { position: EquipPosition::AMMO },
                                        }),
                                    ),
                                },
                            }),
                        ),
                    },
                }),
                at(10.0, 156.0, 10.0, 10.0, skin_button! {
                    recipe: "equip_check",
                    selected: client_state().items().show_equip(),
                    event: |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                        let show = !*state.get(&client_state().items().show_equip());
                        queue.queue(InputEvent::Items(ItemsInput::SetShowEquip { show }));
                    },
                }),
                at(24.0, 155.0, 80.0, 12.0, skin_text! { text: "Show Equip".to_owned() }),
                // msgstringtable 2986 "Swap Equipment": toggles the swap panel (General or Costume set by the tab).
                at(193.0, 150.0, 40.0, 20.0, skin_button! {
                    recipe: "equip_swap",
                    selected: ComputedSelector::new_default(move |_: &ClientState| swap.get() != 0),
                    event: move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| {
                        if *state.get(&tab) != 2 {
                            swap.set(1 - swap.get().min(1));
                        }
                    },
                }),
                // msgstringtable 3955 "Unequip All": 0x0BAD.
                at(235.0, 150.0, 40.0, 20.0, skin_button! {
                    recipe: "equip_off",
                    event: |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                        queue.queue(InputEvent::Items(ItemsInput::TakeOffAll));
                    },
                }),
                at(0.0, SWAP_TOP, 280.0, 179.0, either! {
                    selector: ComputedSelector::new_default(move |_: &ClientState| swap.get() != 0),
                    // `UISwapEquipmentWnd` (OnCreate 0xAEC130): `equipwin_bg2_change`, the switch list slots and
                    // the CHANGE button (msgstringtable 3111) at (81,155), which sends 0x0A9C.
                    on_true: fixed_layout! {
                        width: DESIGN.0,
                        height: 179.0,
                        scale: selectors::scale_selector(DESIGN),
                        children: (
                            at(0.0, 0.0, 280.0, 179.0, skin_image! { texture: "equipwin_bg2_change".to_owned() }),
                            at(0.0, 0.0, 280.0, 179.0, either! {
                                selector: on_tab(1),
                                on_true: fixed_layout! {
                                    width: DESIGN.0,
                                    height: 179.0,
                                    scale: selectors::scale_selector(DESIGN),
                                    children: slots(COSTUME, true, 0.0),
                                },
                                on_false: fixed_layout! {
                                    width: DESIGN.0,
                                    height: 179.0,
                                    scale: selectors::scale_selector(DESIGN),
                                    children: slots(GENERAL, true, 0.0),
                                },
                            }),
                            at(81.0, 155.0, 118.0, 20.0, skin_button! {
                                recipe: "swap_change",
                                text: "CHANGE".to_owned(),
                                event: |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                                    queue.queue(InputEvent::Items(ItemsInput::EquipSwitchAll));
                                },
                            }),
                        ),
                    },
                    on_false: fixed_layout! {
                        width: DESIGN.0,
                        height: 0.0,
                        scale: selectors::scale_selector(DESIGN),
                        children: (),
                    },
                }),
            ),
        };

        window! {
            // The 2022 client titles the window "Equip" (ie-14-equip.png).
            title: "Equip",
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
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: [
                equip_box(self.items_path, EquipPosition::HEAD_TOP),
                equip_box(self.items_path, EquipPosition::HEAD_MIDDLE),
                equip_box(self.items_path, EquipPosition::HEAD_LOWER),
                equip_box(self.items_path, EquipPosition::ARMOR),
                equip_box(self.items_path, EquipPosition::GARMENT),
                equip_box(self.items_path, EquipPosition::SHOES),
                equip_box(self.items_path, EquipPosition::LEFT_HAND),
                equip_box(self.items_path, EquipPosition::RIGHT_HAND),
                equip_box(self.items_path, EquipPosition::AMMO),
            ],
            },
        }
    }
}
