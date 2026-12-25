//! UIClanInfoManageWnd (MakeWindow 0xED, kro_c1.exe ctor 0xA439E0): 400 x 317, created at (0, 147) and moved by the
//! layout message 0x22 to the saved rect or the default (0, 34) of 0x6241A0. Base OnDraw 0xA446E0 draws the frame
//! (title bar without text, grey band, white tab, body, footer variant 2), OnDraw 0xA43EE0 the record. The only
//! controls are the "Clan Info" static (3, 22) and the close button; there is no leave button and no selection.

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use crate::features::party::windows::{FONT, Origin, TITLE, fill, party_window, text};
use crate::graphics::Color;
use crate::interface::skin::components::{ORIGIN, draw, draw_loaded};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (400.0, 317.0);
/// `original.ron` frame: title bar and close button only (0x57AF70 with 0: no sys_base, no title text).
const CLAN_FRAME: u32 = 1801;
/// colorchip.bmp (10, 2), (14, 6), (6, 2).
const BAND: Color = Color::rgb_u8(180, 180, 180);
const GREY: Color = Color::rgb_u8(200, 200, 200);
const EMBLEM_FRAME: Color = Color::rgb_u8(112, 159, 237);

/// "Castles Owned" (0xA440D2): the 16-byte map name with ".gat" replaced by ".rsw" (names longer than 4 bytes), looked
/// up in mapnametable; not found gives the manager's default string (empty).
// ponytail: a long name without ".gat" throws out_of_range inside the exe's OnDraw; here it shows the empty default.
pub(crate) fn castle_name(map: &str) -> String {
    let name = match map.len() > 4 {
        true => match map.find(".gat") {
            Some(position) => format!("{}.rsw{}", &map[..position], &map[position + 4..]),
            None => return String::new(),
        },
        false => map.to_owned(),
    };
    match name.is_empty() {
        true => String::new(),
        false => crate::interface::skin::strings::map_table_name(&name).unwrap_or_default(),
    }
}

/// The footer 0x579790(2, 0, 1): btnbar_left2 at (0, h - 29), btnbar_right2 at (w - 21, h - 29), then
/// ceil((w - 42) / 21) btnbar_mid2 tiles from x 21 (over the right cap).
pub(crate) fn footer2(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, width: f32, height: f32) {
    let top = height - 29.0;
    draw(layout, "btnbar_left2", origin.at(0.0, top, 21.0, 29.0), ORIGIN);
    draw(layout, "btnbar_right2", origin.at(width - 21.0, top, 21.0, 29.0), ORIGIN);
    let tiles = ((width - 42.0) / 21.0).ceil().max(0.0) as usize;
    for tile in 0..tiles {
        draw(layout, "btnbar_mid2", origin.at(21.0 + 21.0 * tile as f32, top, 21.0, 29.0), ORIGIN);
    }
}

struct Body {
    title: String,
    labels: [String; 8],
}

impl Element<ClientState> for Body {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let origin = Origin {
            area: info.area,
            scale: current_fixed_scale(),
        };
        let (width, height) = DESIGN;
        let clan_path = client_state().clan();
        let clan = state.get(&clan_path);
        let [name, level, leader, members, castles, emblem, ally, hostile] = &self.labels;

        // 0xA446E0.
        fill(layout, origin.at(0.0, 17.0, width, 24.0), BAND);
        fill(layout, origin.at(1.0, 18.0, 64.0, 23.0), Color::WHITE);
        fill(layout, origin.at(0.0, 41.0, width, height - 41.0), GREY);
        fill(layout, origin.at(1.0, 41.0, width - 2.0, height - 41.0), Color::WHITE);
        footer2(layout, origin, width, height);
        // The UIStaticText child (OnCreate 0xA43E07): 62 x 15 at (3, 22), size 12 black.
        text(layout, origin, 3.0, 22.0, &self.title, Color::BLACK, FONT);

        // 0xA43EE0: size 12 black.
        text(layout, origin, 8.0, 49.0, &format!("{name} : {}", clan.name), Color::BLACK, FONT);
        text(layout, origin, 8.0, 65.0, &format!("{level} : {}", clan.level), Color::BLACK, FONT);
        text(layout, origin, 8.0, 81.0, &format!("{leader} : {}", clan.master), Color::BLACK, FONT);
        text(layout, origin, 8.0, 97.0, &format!("{members} : "), Color::BLACK, FONT);
        draw(layout, "grp_online", origin.at(128.0, 95.0, 15.0, 15.0), ORIGIN);
        // Online members only; the total (mgr+0x3C) is never drawn.
        text(layout, origin, 138.0, 97.0, &format!("   {}", clan.online), Color::BLACK, FONT);
        text(layout, origin, 8.0, 113.0, &format!("{castles} : {}", castle_name(&clan.map)), Color::BLACK, FONT);

        // 0xA44270: the illustration file of the clan id (any id, `friends_clan.ron`) at (8, 145), the fallback bitmap when
        // it is missing; clan id 0 puts the fallback at (50, 145). Drawn at the bitmap's own size.
        if let Some(texture) = &clan.illustration {
            let size = texture.get_size();
            let left = if clan.id == 0 { 50.0 } else { 8.0 };
            draw_loaded(layout, texture, origin.at(left, 145.0, size.width as f32, size.height as f32));
        }
        text(layout, origin, 200.0, 65.0, emblem, Color::BLACK, FONT);
        fill(layout, origin.at(279.0, 64.0, 26.0, 26.0), EMBLEM_FRAME);
        // 0xA44940: loaded only while joined with a clan id (clan_emblem%02d, the fallback emblem when it is missing).
        if let Some(texture) = &clan.emblem {
            draw_loaded(layout, texture, origin.at(280.0, 65.0, 24.0, 24.0));
        }
        text(layout, origin, 200.0, 139.0, ally, Color::BLACK, FONT);
        text(layout, origin, 200.0, 213.0, hostile, Color::BLACK, FONT);
        fill(layout, origin.at(200.0, 155.0, 168.0, 48.0), GREY);
        for (index, ally) in clan.allies.iter().take(3).enumerate() {
            text(layout, origin, 204.0, 157.0 + 16.0 * index as f32, ally, Color::BLACK, FONT);
        }
        fill(layout, origin.at(200.0, 229.0, 168.0, 48.0), GREY);
        for (index, hostile) in clan.hostiles.iter().take(3).enumerate() {
            text(layout, origin, 204.0, 231.0 + 16.0 * index as f32, hostile, Color::BLACK, FONT);
        }
    }
}

/// The clan window (Ctrl+G). `labels`: msgstringtable 2357 2356 2362 2363 2364 2358 2359 2360.
pub struct ClanWindow {
    pub title: String,
    pub labels: [String; 8],
}

impl CustomWindow<ClientState> for ClanWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Clan)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let body = Body {
            title: self.title,
            labels: self.labels,
        };
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),),
        };

        party_window!(String::new(), Self::window_class(), CLAN_FRAME, DESIGN, true, (elements,))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn castle_name_follows_the_exe() {
        // Not in the (unloaded) table: the default string.
        assert_eq!(super::castle_name("prtg_cas01.gat"), "");
        assert_eq!(super::castle_name(""), "");
        assert_eq!(super::castle_name("prtg_cas01"), "");
    }
}
