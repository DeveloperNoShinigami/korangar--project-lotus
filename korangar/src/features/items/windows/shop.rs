//! The NPC shop windows in the original look (npc-economy.md, nn-09/nn-12/nn-14): the deal type box
//! (`UIChooseSellBuyWnd` 280x120), the list (`UIItemShopWnd` 280x312 "Shop Items" / "Available Items to sell"), the
//! basket (`UIItemPurchaseWnd` / `UIItemSellWnd` 280x152 "Buying Items" / "Selling Items" with the total and the
//! buy/sell and cancel buttons) and the quantity box. As in the original, a list row is dragged into the basket and a
//! basket row dragged back onto the list (`ItemSource::ShopList` / `ShopCart`, rules in `input::shop_drop_asks`).

use korangar_components::{skin_button, skin_checkbox, skin_image, skin_scroll, skin_slot_grid, skin_text};
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::{InventoryItem, InventoryItemDetails, ItemQuantity, ShopItem};
use ragnarok_packets::{BuyOrSellOption, EquipPosition, InventoryIndex, RegularItemFlags, ShopId, SoldItemInformation};
use rust_state::{PathExt, State};

use super::{Row, SkinRows, item_window, thousands};
use crate::features::items::{ItemsInput, ItemsStatePathExt, ParamArrow};
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::resource::ItemSource;
use crate::interface::skin::components::PageState;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, skin_text_box};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::theme::InterfaceThemeType;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::ResourceMetadata;

/// The item the cursor carries while shop row `row` (of the basket when `cart`) is dragged: the own inventory item
/// on the sell side, the dealer's item as one regular item on the buy side.
fn dragged_item(state: &State<ClientState>, buy: bool, cart: bool, row: usize) -> Option<InventoryItem<ResourceMetadata>> {
    let index = match (buy, cart) {
        (true, _) => {
            let (metadata, item_id, item_type) = match cart {
                false => state.get(&client_state().shop_items()).get(row).map(|item| (item.metadata.clone(), item.item_id, item.item_type))?,
                true => state.get(&client_state().buy_cart()).get(row).map(|item| (item.metadata.0.clone(), item.item_id, item.item_type))?,
            };
            return Some(InventoryItem {
                metadata,
                index: InventoryIndex(0),
                item_id,
                item_type,
                slot: [0; 4],
                hire_expiration_date: 0,
                details: InventoryItemDetails::Regular {
                    amount: 1,
                    equipped_position: EquipPosition::NONE,
                    flags: RegularItemFlags::IDENTIFIED,
                    grade: 0,
                },
            });
        }
        (false, false) => state.get(&client_state().sell_items()).get(row)?.inventory_index,
        (false, true) => state.get(&client_state().sell_cart()).get(row)?.inventory_index,
    };
    state.get(&client_state().inventory().items()).iter().find(|item| item.index == index).cloned()
}

/// The deal type box (msgstringtable: title "message", text "Please select a Deal Type.").
pub struct BuyOrSellSkinWindow {
    pub shop_id: ShopId,
}

const DEAL_DESIGN: Design = (280.0, 120.0);

impl CustomWindow<ClientState> for BuyOrSellSkinWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::BuyOrSell)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let shop_id = self.shop_id;
        let buy = InputEvent::BuyOrSell {
            shop_id,
            buy_or_sell: BuyOrSellOption::Buy,
        };
        let sell = InputEvent::BuyOrSell {
            shop_id,
            buy_or_sell: BuyOrSellOption::Sell,
        };
        let cancel = InputEvent::Items(ItemsInput::CancelDeal);

        let skin = fixed_layout! {
            width: DEAL_DESIGN.0,
            height: DEAL_DESIGN.1 - 17.0,
            scale: selectors::scale_selector(DEAL_DESIGN),
            children: (
                at(10.0, 10.0, 260.0, 14.0, skin_text! { text: "Please select a Deal Type.".to_owned() }),
                at(140.0, 79.0, 42.0, 20.0, skin_button! { recipe: "buy", event: buy.clone() }),
                at(186.0, 79.0, 42.0, 20.0, skin_button! { recipe: "sell", event: sell.clone() }),
                at(232.0, 79.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel.clone() }),
            ),
        };

        window! {
            title: "message",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            frame: selectors::frame(recipe::DIALOG),
            title_height: selectors::sized(theme().window().title_height(), 17.0, DEAL_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DEAL_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DEAL_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DEAL_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DEAL_DESIGN.0, DEAL_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DEAL_DESIGN.0, DEAL_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DEAL_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: (
                    button! { text: "Buy", event: buy },
                    button! { text: "Sell", event: sell },
                    button! { text: "Cancel", event: cancel },
                ),
            },
        }
    }
}

const LIST_DESIGN: Design = (280.0, 312.0);
const LIST_ROWS: usize = 9;

/// The shop list: the dealer's items (`buy`) or the own items it buys (`!buy`).
pub struct ShopListSkinWindow {
    pub buy: bool,
}

fn list_rows(state: &State<ClientState>, buy: bool) -> Vec<Row> {
    match buy {
        true => state
            .get(&client_state().shop_items())
            .iter()
            .map(|item| Row {
                texture: item.metadata.texture.clone(),
                amount: match item.quantity {
                    ItemQuantity::Fixed(count) => count.to_string(),
                    ItemQuantity::Infinite => String::new(),
                },
                name: item.metadata.name.clone(),
                value: format!("{} Z", thousands(u64::from(item.price.0))),
                selected: false,
            })
            .collect(),
        false => state
            .get(&client_state().sell_items())
            .iter()
            .map(|item| Row {
                texture: item.metadata.0.texture.clone(),
                amount: item.metadata.1.to_string(),
                name: item.metadata.0.name.clone(),
                value: format!("{} Z", thousands(u64::from(item.overcharge_price.0))),
                selected: false,
            })
            .collect(),
    }
}

impl CustomWindow<ClientState> for ShopListSkinWindow {
    fn window_class() -> Option<WindowClass> {
        None
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let buy = self.buy;
        let class = Some(match buy {
            true => WindowClass::Buy,
            false => WindowClass::Sell,
        });
        let offset = PageState::default();
        let rows = SkinRows::new(offset, move |state| list_rows(state, buy), |_, _, _: &mut EventQueue<ClientState>| {})
            .draggable(
                move |row, state| Some((ItemSource::ShopList { buy, row }, dragged_item(state, buy, false, row)?)),
                ItemSource::ShopList { buy, row: 0 },
            )
            // Right click: the item info window, which also feeds the ATK/DEF row of the purchase (msg 0x40).
            .with_info(move |row, state, queue: &mut EventQueue<ClientState>| {
                if let Some(item) = dragged_item(state, buy, false, row) {
                    let identified = item.is_identified();
                    queue.queue(InputEvent::Items(ItemsInput::ShowInfo {
                        item_id: item.item_id,
                        identified,
                    }));
                }
            });
        let count = move |state: &ClientState| match buy {
            true => client_state().shop_items().follow_safe(state).len(),
            false => client_state().sell_items().follow_safe(state).len(),
        };

        let skin = fixed_layout! {
            width: LIST_DESIGN.0,
            height: LIST_DESIGN.1 - 17.0,
            scale: selectors::scale_selector(LIST_DESIGN),
            children: (
                at(16.0, 0.0, 250.0, 268.0, rows),
                at(268.0, 0.0, 11.0, 268.0, skin_scroll! {
                    recipe: "light",
                    offset: offset,
                    rows: ComputedSelector::new_default(count),
                    visible: LIST_ROWS,
                }),
                at(0.0, 268.0, 280.0, 27.0, skin_slot_grid! { tile: "btnbar_mid2" }),
                // msgstringtable 295 "Toggle Item Amount." (sell list): add the whole stack without the quantity box.
                at(8.0, 275.0, 13.0, 13.0, skin_checkbox! { checked: client_state().items().skip_quantity() }),
                at(26.0, 276.0, 200.0, 12.0, skin_text! { text: "Toggle Item Amount.".to_owned(), font_size: 11.0 }),
            ),
        };

        let title = match buy {
            true => "Shop Items",              // 186
            false => "Available Items to sell", // 185
        };
        let flat = (text! { text: title },);
        item_window!(title, class, LIST_DESIGN, flat, skin)
    }
}

const CART_DESIGN: Design = (280.0, 152.0);

/// The basket: "Buying Items" / "Selling Items", the total and the buy/sell and cancel buttons.
pub struct ShopCartSkinWindow {
    pub buy: bool,
}

fn cart_rows(state: &State<ClientState>, buy: bool) -> Vec<Row> {
    match buy {
        true => state
            .get(&client_state().buy_cart())
            .iter()
            .map(|item| Row {
                texture: item.metadata.0.texture.clone(),
                amount: item.metadata.1.to_string(),
                name: item.metadata.0.name.clone(),
                value: format!("{} Z", thousands(u64::from(item.price.0))),
                selected: false,
            })
            .collect(),
        false => state
            .get(&client_state().sell_cart())
            .iter()
            .map(|item| Row {
                texture: item.metadata.0.texture.clone(),
                amount: item.metadata.1.to_string(),
                name: item.metadata.0.name.clone(),
                value: format!("{} Z", thousands(u64::from(item.overcharge_price.0))),
                selected: false,
            })
            .collect(),
    }
}

/// Zeny of the whole basket.
pub fn cart_total(state: &ClientState, buy: bool) -> u64 {
    match buy {
        true => client_state()
            .buy_cart()
            .follow_safe(state)
            .iter()
            .map(|item| u64::from(item.price.0) * u64::from(item.metadata.1))
            .sum(),
        false => client_state()
            .sell_cart()
            .follow_safe(state)
            .iter()
            .map(|item| u64::from(item.overcharge_price.0) * u64::from(item.metadata.1))
            .sum(),
    }
}

impl CustomWindow<ClientState> for ShopCartSkinWindow {
    fn window_class() -> Option<WindowClass> {
        None
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let buy = self.buy;
        let class = Some(match buy {
            true => WindowClass::BuyCart,
            false => WindowClass::SellCart,
        });
        let offset = PageState::default();
        let rows = SkinRows::new(offset, move |state| cart_rows(state, buy), |_, _, _: &mut EventQueue<ClientState>| {}).draggable(
            move |row, state| Some((ItemSource::ShopCart { buy, row }, dragged_item(state, buy, true, row)?)),
            ItemSource::ShopCart { buy, row: 0 },
        );
        let count = move |state: &ClientState| match buy {
            true => client_state().buy_cart().follow_safe(state).len(),
            false => client_state().sell_cart().follow_safe(state).len(),
        };
        let confirm = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| match buy {
            true => {
                let items = state
                    .get(&client_state().buy_cart())
                    .iter()
                    .map(|item| ShopItem {
                        metadata: item.metadata.1,
                        ..item.clone()
                    })
                    .collect();
                queue.queue(InputEvent::BuyItems { items });
            }
            false => {
                let items = state
                    .get(&client_state().sell_cart())
                    .iter()
                    .map(|item| SoldItemInformation {
                        inventory_index: item.inventory_index,
                        amount: item.metadata.1,
                    })
                    .collect();
                queue.queue(InputEvent::SellItems { items });
            }
        };

        let skin = fixed_layout! {
            width: CART_DESIGN.0,
            height: CART_DESIGN.1 - 17.0,
            scale: selectors::scale_selector(CART_DESIGN),
            children: (
                at(16.0, 0.0, 250.0, 108.0, rows),
                at(268.0, 0.0, 11.0, 108.0, skin_scroll! {
                    recipe: "light",
                    offset: offset,
                    rows: ComputedSelector::new_default(count),
                    visible: 3,
                }),
                at(0.0, 108.0, 280.0, 27.0, skin_slot_grid! { tile: "btnbar_mid2" }),
                at(10.0, 116.0, 150.0, 12.0, skin_text! {
                    text: ComputedSelector::new_default(move |state: &ClientState| format!("Total : {} Zeny", thousands(cart_total(state, buy)))),
                    font_size: 11.0,
                }),
                at(176.0, 112.0, 42.0, 20.0, skin_button! {
                    recipe: match buy { true => "buy", false => "sell" },
                    event: confirm,
                }),
                at(223.0, 112.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: InputEvent::CloseShop }),
            ),
        };

        let title = match buy {
            true => "Buying Items",   // 166
            false => "Selling Items", // 168
        };
        let flat = (button! { text: "OK", event: confirm }, button! { text: "Cancel", event: InputEvent::CloseShop });
        item_window!(title, class, CART_DESIGN, flat, skin)
    }
}

const PARAM_DESIGN: Design = (280.0, 34.0);

/// The ATK/DEF row under the purchase basket (`UIItemParamChangeDisplayWnd`, window 0x32, 280x34): "ATK" (269) at
/// x 20, the current value at 70, the arrow at 90..98, the new value at 110; "DEF" (270) at 152, 202, 222..230 and
/// 242; text size 12 at y 10 (OnDraw 0x592140).
pub struct ItemParamChangeWindow;

/// The white body and the two arrows of the ATK/DEF row.
struct ParamBody;

impl Element<ClientState> for ParamBody {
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
        let mut fill = |left: f32, top: f32, width: f32, height: f32, color: Color| {
            let rectangle = Area {
                left: area.left + left * scale,
                top: area.top + top * scale,
                width: width * scale,
                height: height * scale,
            };
            layout.add_rectangle(rectangle, CornerDiameter::uniform(0.0), color, Color::rgba_u8(0, 0, 0, 0), ShadowPadding::uniform(0.0));
        };
        fill(0.0, 0.0, PARAM_DESIGN.0, PARAM_DESIGN.1, Color::WHITE);
        let [attack, new_attack, defense, new_defense] = *state.get(&client_state().items().param_change());
        for (left, current, new) in [(90.0, attack, new_attack), (222.0, defense, new_defense)] {
            match ParamArrow::of(current, new) {
                // Triangle (94,11) (90,19) (98,19) in 0x0000FF, drawn as 1 px rows.
                ParamArrow::Up => (0..8).for_each(|row| {
                    let width = row as f32 + 1.0;
                    fill(left + 4.0 - width / 2.0, 11.0 + row as f32, width, 1.0, Color::rgb_u8(0, 0, 255));
                }),
                // Bar (90,13)..(98,17) in 0x505050.
                ParamArrow::Same => fill(left, 13.0, 8.0, 4.0, Color::rgb_u8(0x50, 0x50, 0x50)),
                // Triangle (90,11) (98,11) (94,19) in 0xFF0000.
                ParamArrow::Down => (0..8).for_each(|row| {
                    let width = 8.0 - row as f32;
                    fill(left + 4.0 - width / 2.0, 11.0 + row as f32, width, 1.0, Color::rgb_u8(255, 0, 0));
                }),
            }
        }
    }
}

impl CustomWindow<ClientState> for ItemParamChangeWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ItemParamChange)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let value = |slot: usize| {
            ComputedSelector::new_default(move |state: &ClientState| client_state().items().param_change().follow_safe(state)[slot].to_string())
        };
        let skin = fixed_layout! {
            width: PARAM_DESIGN.0,
            height: PARAM_DESIGN.1,
            scale: selectors::scale_selector(PARAM_DESIGN),
            children: (
                at(0.0, 0.0, PARAM_DESIGN.0, PARAM_DESIGN.1, ParamBody),
                at(0.0, 0.0, 7.0, 7.0, skin_image! { texture: "sysboxs_lu".to_owned() }),
                at(0.0, 27.0, 7.0, 7.0, skin_image! { texture: "sysboxs_ld".to_owned() }),
                at(273.0, 0.0, 7.0, 7.0, skin_image! { texture: "sysboxs_ru".to_owned() }),
                at(273.0, 27.0, 7.0, 7.0, skin_image! { texture: "sysboxs_rd".to_owned() }),
                at(20.0, 10.0, 48.0, 14.0, skin_text! { text: "ATK".to_owned(), font_size: 12.0 }),
                at(70.0, 10.0, 20.0, 14.0, skin_text! { text: value(0), font_size: 12.0 }),
                at(110.0, 10.0, 40.0, 14.0, skin_text! { text: value(1), font_size: 12.0 }),
                at(152.0, 10.0, 48.0, 14.0, skin_text! { text: "DEF".to_owned(), font_size: 12.0 }),
                at(202.0, 10.0, 20.0, 14.0, skin_text! { text: value(2), font_size: 12.0 }),
                at(242.0, 10.0, 36.0, 14.0, skin_text! { text: value(3), font_size: 12.0 }),
            ),
        };

        window! {
            title: "ATK / DEF",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            frame: selectors::frame(recipe::LOADING),
            title_height: selectors::sized(theme().window().title_height(), 0.0, PARAM_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, PARAM_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, PARAM_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, PARAM_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), PARAM_DESIGN.0, PARAM_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), PARAM_DESIGN.0, PARAM_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, PARAM_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: (skin_text! {
            text: ComputedSelector::<_, String>::new_default(|state: &ClientState| {
                let [attack, new_attack, defense, new_defense] = *client_state().items().param_change().follow_safe(state);
                format!("ATK {attack} -> {new_attack}  DEF {defense} -> {new_defense}")
            }),
        },),
            },
        }
    }
}

/// The quantity box (number field and OK) for the row `ItemsState::quantity_target` names.
pub struct QuantityWindow {
    pub name: String,
}

const QUANTITY_DESIGN: Design = (182.0, 46.0 + 17.0);

impl CustomWindow<ClientState> for QuantityWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ItemConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct QuantityField;

        let text_path = client_state().items().quantity_text();
        let confirm = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Items(ItemsInput::QuantityConfirm));

        let skin = fixed_layout! {
            width: QUANTITY_DESIGN.0,
            height: QUANTITY_DESIGN.1 - 17.0,
            scale: selectors::scale_selector(QUANTITY_DESIGN),
            children: (
                at(6.0, 4.0, 170.0, 12.0, skin_text! { text: self.name.clone(), font_size: 11.0 }),
                at(6.0, 20.0, 120.0, 18.0, skin_text_box!(
                    text_path,
                    DefaultHandler::<_, _, 6>::new(text_path, confirm),
                    QuantityField,
                    false,
                    "",
                )),
                at(134.0, 20.0, 42.0, 20.0, skin_button! { recipe: "ok", event: confirm }),
            ),
        };

        window! {
            title: self.name.clone(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::MESSAGE),
            title_height: selectors::sized(theme().window().title_height(), 17.0, QUANTITY_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, QUANTITY_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, QUANTITY_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, QUANTITY_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), QUANTITY_DESIGN.0, QUANTITY_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), QUANTITY_DESIGN.0, QUANTITY_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, QUANTITY_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: (
                    text_box! {
                        ghost_text: "",
                        state: text_path,
                        input_handler: DefaultHandler::<_, _, 6>::new(text_path, confirm),
                        focus_id: QuantityField,
                        overflow_behavior: OverflowBehavior::Shrink,
                    },
                    button! { text: "OK", event: confirm },
                ),
            },
        }
    }
}
