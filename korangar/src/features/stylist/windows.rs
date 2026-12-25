//! The styling shop window (UIBeautyShopWnd-like, 0xAE6250 OnCreate, 0xAE6BA0 draw). `styleshop\bg_styling.bmp` (480 x 330)
//! is the whole window at (0, 0) under the frame (0x57AF70 with close flag 1, title msg 0xAFD).
//!
//! OnCreate: the tab buttons (`tab_hair`, `tab_accessories`, `tab_2ndcostume` (only when 0x8698E0 allows), `tab_favorite`,
//! 37 x 40, built by 0xAE4EE0) are at x 3, y 0x15 + 40 * index (0xAE4F89..0xAE4FA0); the buy button (`btn_buy_out / over /
//! down`, 80 x 20) is at (0x13C, 0xE2) (0xAE6685); the zeny row (msg 0xAD5 then the zeny of [0x11352E0], 200 x 12, size 11) is
//! at (9, 0xE6) (0xAE67A3..0xAE67B3).
//!
//! The tab page (a panel child at (48, 17), 434 x 275): the character preview (143 x 156, a draw of the player's sprite parts
//! with the chosen hair style, colour and body palette), the palette swatches (14 x 14 `colorNN`, 18 apart, 4 per row from
//! (40, 134)), the no-colour button (`color00`) at (11, 152), and the summary list at (142, 13) of 194 x 182 with seven rows of
//! pitch 26: a 17 x 13 check box at (19, 26 k + 6), the 23 x 21 icon at (35, 26 k + 1) and the text at (62, 26 k + 8) (the class
//! of the list, OnCreate 0xAE8150; the seven slots are the seven 0x0AFC fields). The tab labels of the exe are bitmaps.
//!
//! Unproven (no value decoded): the positions of the preview's arrow / rotate / refresh / favorite buttons, the text of the
//! list rows (the item names of the Add* ids), the item card grid (`bg_slot` 109 x 137 with `select_mark`), the size of the
//! panel behind the swatches (`bg_styling_color`, 110 x 42), the preview shadow (`shadow_chr`) and the text colour of the zeny
//! row (0x537E20).

use korangar_components::skin_character_preview;
use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use ragnarok_packets::Sex;
use rust_state::State;

use super::StylistInput;
use super::input::visible;
use super::state::StyleOption;
use crate::features::cash_shop::windows::{Align, colorref, put};
use crate::features::items::windows::thousands;
use crate::features::party::windows::widgets::{Clicks, image_button};
use crate::features::party::windows::{Body, Draw, Origin, TITLE, party_window};
use crate::input::InputEvent;
use crate::interface::skin::components::draw;
use crate::interface::skin::preview::{DORAM_JOB, PreviewKey};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::renderer::TextureRegion;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state, this_player};

const DESIGN: Design = (480.0, 330.0);
const STYLIST_FRAME: u32 = 2304;
/// The tab panel origin (design coordinates, the title counted).
const PANEL: (f32, f32) = (48.0, 17.0);
const PREVIEW: (f32, f32) = (143.0, 156.0);
/// The summary list: origin in the panel, rows, pitch.
const LIST: (f32, f32) = (142.0, 13.0);
const ROWS: usize = 7;
const PITCH: f32 = 26.0;
/// The item cards (`bg_slot.bmp`, 109 x 137) of the accessory tabs and how many fit a page.
const CARD: (f32, f32) = (109.0, 137.0);
const CARDS: usize = 2;
const CARDS_ORIGIN: (f32, f32) = (150.0, 20.0);

/// The tabs shown: hair, accessories, the 2nd costume when the shop lists some, favorite.
pub(crate) fn tabs(catalog: &[StyleOption]) -> Vec<&'static str> {
    let mut tabs = vec!["hair", "accessories"];
    if catalog.iter().any(|option| option.slot == 6) {
        tabs.push("2ndcostume");
    }
    tabs.push("favorite");
    tabs
}

fn is_doram(state: &State<ClientState>) -> bool {
    state.try_get(&this_player()).is_some_and(|player| player.get_common().job_id.0 == DORAM_JOB)
}

fn tex(name: &str) -> TextureRegion {
    let _ = name;
    TextureRegion::Pixels { source_x: 0.0, source_y: 0.0 }
}

struct Stylist {
    /// msgstringtable 0xAD5.
    on_hand: String,
}

impl Stylist {
    /// A row of `count` entries, `pages` pages: the page arrows below the area at (x, y).
    fn pager<'a>(clicks: &'a Clicks, layout: &mut WindowLayout<'a, ClientState>, origin: Origin, (x, y): (f32, f32), page: usize, pages: usize) {
        if pages > 1 {
            put(layout, origin, x + 12.0, y, Align::Center(60.0), &format!("{}/{}", page + 1, pages), colorref(0), 11, false);
            image_button(layout, origin, clicks, "style_arrow_l", (x, y, 8.0, 12.0), InputEvent::Stylist(StylistInput::Page(-1)));
            image_button(layout, origin, clicks, "style_arrow_r", (x + 76.0, y, 8.0, 12.0), InputEvent::Stylist(StylistInput::Page(1)));
        }
    }

    /// The colour swatches of the slot, 4 per row, and the no-colour button.
    fn swatches<'a>(
        clicks: &'a Clicks,
        layout: &mut WindowLayout<'a, ClientState>,
        origin: Origin,
        options: &[&StyleOption],
        slot: usize,
        selected: i16,
    ) {
        for (index, option) in options.iter().enumerate() {
            let (x, y) = (PANEL.0 + 40.0 + 18.0 * (index % 4) as f32, PANEL.1 + 134.0 + 18.0 * (index / 4) as f32);
            let name = match selected == option.id {
                true => format!("style_color{}_on", option.id.clamp(0, 8)),
                false => format!("style_color{}_off", option.id.clamp(0, 8)),
            };
            draw(layout, &name, origin.at(x, y, 14.0, 14.0), tex(&name));
            clicks.area(layout, origin.at(x, y, 14.0, 14.0), InputEvent::Stylist(StylistInput::Select { slot, id: option.id }));
        }
        let name = if selected == 0 { "style_color0_on" } else { "style_color0_off" };
        let area = origin.at(PANEL.0 + 11.0, PANEL.1 + 152.0, 16.0, 16.0);
        draw(layout, name, area, tex(name));
        clicks.area(layout, area, InputEvent::Stylist(StylistInput::Clear(slot)));
    }
}

impl Draw for Stylist {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let stylist_path = client_state().stylist();
        let stylist = state.get(&stylist_path);
        let doram = is_doram(state);
        draw(layout, "style_bg", origin.at(0.0, TITLE, 480.0, 313.0), TextureRegion::Pixels { source_x: 0.0, source_y: 17.0 });
        let tab_names = tabs(&stylist.catalog);
        for (index, tab) in tab_names.iter().enumerate() {
            let name = match index as u32 == stylist.tab {
                true => format!("style_tab_{tab}_on"),
                false => format!("style_tab_{tab}_off"),
            };
            let (x, y) = (3.0, 21.0 + 40.0 * index as f32);
            draw(layout, &name, origin.at(x, y, 37.0, 40.0), tex(&name));
            clicks.area(layout, origin.at(x, y, 37.0, 40.0), InputEvent::Stylist(StylistInput::Tab(index as u32)));
        }
        let tab = tab_names.get(stylist.tab as usize).copied().unwrap_or("hair");
        let options = |slot: u8| -> Vec<&StyleOption> { stylist.catalog.iter().filter(|option| option.slot == slot && visible(option, doram)).collect() };
        let selected = stylist.selected;

        if tab != "favorite" {
            // The preview buttons: style arrows (hair tab), rotate, refresh, favorite.
            if tab == "hair" {
                image_button(layout, origin, clicks, "style_arrow_l", (PANEL.0 + 15.0, PANEL.1 + 30.0, 8.0, 12.0), InputEvent::Stylist(StylistInput::Step { slot: 1, delta: -1 }));
                image_button(layout, origin, clicks, "style_arrow_r", (PANEL.0 + 95.0, PANEL.1 + 30.0, 8.0, 12.0), InputEvent::Stylist(StylistInput::Step { slot: 1, delta: 1 }));
            }
            image_button(layout, origin, clicks, "style_rotate_l", (PANEL.0 + 24.0, PANEL.1 + 122.0, 21.0, 9.0), InputEvent::Stylist(StylistInput::Rotate(-1)));
            image_button(layout, origin, clicks, "style_rotate_r", (PANEL.0 + 98.0, PANEL.1 + 122.0, 21.0, 9.0), InputEvent::Stylist(StylistInput::Rotate(1)));
            image_button(layout, origin, clicks, "style_refresh", (PANEL.0 + 4.0, PANEL.1 + 4.0, 16.0, 16.0), InputEvent::Stylist(StylistInput::Refresh));
            image_button(layout, origin, clicks, "style_fav", (PANEL.0 + 123.0, PANEL.1 + 4.0, 16.0, 16.0), InputEvent::Stylist(StylistInput::Favorite));
        }

        match tab {
            "hair" => {
                Self::swatches(clicks, layout, origin, &options(0), 0, selected[0]);
                // The summary list: one row per 0x0AFC field; a checked row is bought, its box clears it.
                for row in 0..ROWS {
                    let (x, y) = (PANEL.0 + LIST.0, PANEL.1 + LIST.1 + PITCH * row as f32);
                    let id = selected[row];
                    let name = if id != 0 { "style_check" } else { "style_notcheck" };
                    let area = origin.at(x + 19.0, y + 6.0, 17.0, 13.0);
                    draw(layout, name, area, tex(name));
                    if id != 0 {
                        clicks.area(layout, area, InputEvent::Stylist(StylistInput::Clear(row)));
                        if matches!(row, 0 | 2) {
                            draw(layout, "style_icon_color", origin.at(x + 35.0, y + 1.0, 23.0, 21.0), tex("style_icon_color"));
                        }
                        put(layout, origin, x + 62.0, y + 8.0, Align::Left, &id.to_string(), colorref(0), 11, false);
                        let zeny = stylist.catalog.iter().find(|option| usize::from(option.slot) == row && option.id == id && visible(option, doram)).map_or(0, |option| option.zeny);
                        if zeny > 0 {
                            put(layout, origin, x + 188.0, y + 8.0, Align::Right, &format!("{} z", thousands(u64::from(zeny))), colorref(0), 11, false);
                        }
                    }
                    draw(layout, "style_dotted", origin.at(x + 10.0, y + PITCH - 1.0, 174.0, 1.0), tex("style_dotted"));
                }
            }
            "accessories" | "2ndcostume" => {
                if tab == "accessories" {
                    Self::swatches(clicks, layout, origin, &options(2), 2, selected[2]);
                }
                let cards: Vec<&StyleOption> = match tab {
                    "accessories" => stylist.catalog.iter().filter(|option| (3..=5).contains(&option.slot)).collect(),
                    _ => options(6),
                };
                let pages = cards.len().div_ceil(CARDS).max(1);
                let page = (stylist.page as usize).min(pages - 1);
                for (index, option) in cards.iter().skip(page * CARDS).take(CARDS).enumerate() {
                    let (x, y) = (PANEL.0 + CARDS_ORIGIN.0 + CARD.0 * index as f32, PANEL.1 + CARDS_ORIGIN.1);
                    draw(layout, "style_slot", origin.at(x, y, CARD.0, CARD.1), tex("style_slot"));
                    let chosen = selected[usize::from(option.slot)] == option.id;
                    if chosen {
                        draw(layout, "style_mark", origin.at(x, y - 3.0, 108.0, 144.0), tex("style_mark"));
                    }
                    put(layout, origin, x, y + 60.0, Align::Center(CARD.0), &option.id.to_string(), colorref(0), 12, true);
                    if option.zeny > 0 {
                        put(layout, origin, x, y + 118.0, Align::Center(CARD.0), &format!("{} z", thousands(u64::from(option.zeny))), colorref(0), 11, false);
                    }
                    clicks.area(layout, origin.at(x, y, CARD.0, CARD.1), InputEvent::Stylist(StylistInput::Select { slot: usize::from(option.slot), id: option.id }));
                }
                Self::pager(clicks, layout, origin, (PANEL.0 + CARDS_ORIGIN.0 + 66.0, PANEL.1 + 168.0), page, pages);
            }
            _ => {
                // The favorite tab: the saved looks of the local LikeListInfoFile.lua, seven rows a page.
                let pages = stylist.favorites.len().div_ceil(ROWS).max(1);
                let page = (stylist.page as usize).min(pages - 1);
                for (row, favorite) in stylist.favorites.iter().enumerate().skip(page * ROWS).take(ROWS) {
                    let (x, y) = (PANEL.0 + LIST.0, PANEL.1 + LIST.1 + PITCH * (row - page * ROWS) as f32);
                    let text = favorite.iter().filter(|id| **id != 0).map(i16::to_string).collect::<Vec<_>>().join(" ");
                    put(layout, origin, x + 12.0, y + 8.0, Align::Left, &text, colorref(0), 11, false);
                    clicks.area(layout, origin.at(x, y, 170.0, PITCH), InputEvent::Stylist(StylistInput::LoadFavorite(row)));
                    image_button(layout, origin, clicks, "style_delete", (x + 176.0, y + 7.0, 11.0, 12.0), InputEvent::Stylist(StylistInput::DeleteFavorite(row)));
                    draw(layout, "style_dotted", origin.at(x + 10.0, y + PITCH - 1.0, 174.0, 1.0), tex("style_dotted"));
                }
                Self::pager(clicks, layout, origin, (PANEL.0 + LIST.0 + 55.0, PANEL.1 + LIST.1 + 186.0), page, pages);
            }
        }

        let zeny = state.try_get(&this_player()).map_or(0, |player| u64::from(player.zeny));
        put(layout, origin, 9.0, 230.0, Align::Left, &format!("{} {} z", self.on_hand, thousands(zeny)), colorref(0), 11, false);
        image_button(layout, origin, clicks, "style_buy", (316.0, 226.0, 80.0, 20.0), InputEvent::Stylist(StylistInput::BuySelected));
    }
}

/// The preview of the tab page: the player with the chosen hair style, colour and body palette; none on the favorite tab.
fn preview_key(state: &ClientState) -> Option<PreviewKey> {
    use rust_state::{Path, PathExt};
    let stylist = client_state().stylist().follow_safe(state);
    if stylist.tab as usize + 1 == tabs(&stylist.catalog).len() {
        return None;
    }
    let common = this_player().follow(state)?.get_common();
    let mut look = common.look;
    let selected = stylist.selected;
    if selected[0] != 0 {
        look.hair_color = selected[0] as u16;
    }
    if selected[1] != 0 {
        look.hair_style = selected[1] as u16;
    }
    if selected[2] != 0 {
        look.clothes_color = selected[2] as u16;
    }
    Some(PreviewKey {
        job: common.job_id.0,
        female: common.sex == Sex::Female,
        look,
        direction: stylist.direction,
        motion: 0,
        card: false,
    })
}

/// The styling shop window. `title`: msgstringtable 0xAFD; `on_hand`: 0xAD5.
pub struct StylistWindow {
    pub title: String,
    pub on_hand: String,
}

impl CustomWindow<ClientState> for StylistWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Stylist)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let title = self.title;
        let body = Body::new(Stylist { on_hand: self.on_hand });
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),
                // The character of the tab page, feet near the swatch rows.
                at(PANEL.0, PANEL.1 - TITLE, PREVIEW.0, PREVIEW.1, skin_character_preview! {
                    key: ComputedSelector::new_default(preview_key),
                    foot_margin: 34.0,
                }),
            ),
        };
        party_window!(title, Self::window_class(), STYLIST_FRAME, DESIGN, true, (elements,))
    }
}
