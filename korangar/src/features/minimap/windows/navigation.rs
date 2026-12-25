//! UINavigationV4Wnd 0xCB (ctor 0x50AE90, OnCreate 0x50D3D0, layouts 0x50CD60 / 0x50D010 / 0x50CBC0, OnDraw 0x50E7A0)
//! and the windows it opens: help 0xE5, road icon 0x132, road list 0x13A and the MSI 2239 cancel box.

use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{Resolvers, WindowLayout};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, State};

use super::super::input::{MinimapInput, NaviInput};
use super::super::navi_list;
use super::super::navigation::NAVI_HELP_ROWS;
use super::super::render::{game_files, texture, ui_texture};
use super::super::state::{MinimapState, MinimapStatePathExt};
use super::{FONT, NAVIGATION_FRAME, Paint, Pending, WARP_CHOSEN, WARP_ROW, fill_area, input, minimap_window};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components;
use crate::interface::skin::selectors::{self, Design};
use crate::interface::skin::skin_text_box;
use crate::interface::windows::WindowClass;
use crate::renderer::LayoutExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// 0x6392C2 Create(272, 338); 0x50CD60 minimized 134 x 61.
pub const NAVIGATION_DESIGN: Design = (272.0, 338.0);
pub const NAVIGATION_MINI: Design = (134.0, 61.0);
const HELP_DESIGN: Design = (310.0, 200.0);
const ICON_DESIGN: Design = (158.0, 102.0);
const ROUTE_DESIGN: Design = (150.0, 338.0);
const GREY: Color = Color::rgb_u8(0xCC, 0xCC, 0xCC);
/// [list+0x7C .. +0x84] of the entry list +0xD0: bytes 240, 244, 253 (0x50D749).
const ENTRY_BACKGROUND: Color = Color::rgb_u8(240, 244, 253);
/// The 1 px right edge of a list (0x50E550 COLORREF 0xEBDEDE).
const LIST_EDGE: Color = Color::rgb_u8(0xDE, 0xDE, 0xEB);

fn navi(event: NaviInput) -> InputEvent {
    input(MinimapInput::Navi(event))
}

/// An exe COLORREF 0x00BBGGRR (red in the low byte).
fn rgb(value: u32) -> Color {
    Color::rgb_u8(value as u8, (value >> 8) as u8, (value >> 16) as u8)
}

/// The message texts of window 0xCB.
pub struct NavigationTexts {
    /// MSI 2221.
    pub title: String,
    /// Tooltips: close 3045, minimize 2204, help 2205, maximize 2203, back 3208, search 2196, Navidata 2201, road list
    /// 3205, road icon 3211, service 3212, share 3206, find 2197.
    pub tips: [String; 12],
    /// Combo items MSI 2206 .. 2209.
    pub combo: [String; 4],
    /// MSI 3207 "Search result[0]", 3210 "Search result[%d]".
    pub result_none: String,
    pub result: String,
    /// MSI 3215 (the share hint).
    pub hint: String,
    /// The density words MSI 2449 .. 2453 (0x50FAE0).
    pub density: [String; 5],
}

impl NavigationTexts {
    pub fn new(text: impl Fn(u32) -> String) -> Self {
        Self {
            title: text(2221),
            tips: [3045, 2204, 2205, 2203, 3208, 2196, 2201, 3205, 3211, 3212, 3206, 2197].map(&text),
            combo: [2206, 2207, 2208, 2209].map(&text),
            result_none: text(3207),
            result: text(3210),
            hint: text(3215),
            density: [2449, 2450, 2451, 2452, 2453].map(&text),
        }
    }
}

const CLOSE: usize = 0;
const MINIMIZE: usize = 1;
const HELP: usize = 2;
const MAXIMIZE: usize = 3;
const BACK: usize = 4;
const SEARCH: usize = 5;
const NAVIDATA: usize = 6;
const ROAD_LIST: usize = 7;
const ROAD_ICON: usize = 8;
const SERVICE: usize = 9;
const SHARE: usize = 10;
const FIND: usize = 11;

/// The list box of 0x53E930 with the OnDraw 0x50E550 (vt 0xD14B24): `background`, the 1 px right edge 0xEBDEDE, rows
/// 16 px apart from `first`, the selected row (0, 16 i, w, 15) in RGB(202, 223, 251), the icon of the row data (1 map,
/// 2 npc, 3 mob, 100 start, 200 route, 300 target) at (3, 16 i) and the text black size 12 at x 3 (+ 11 after an
/// icon); a row is picked on mouse down (0x50F2D0). With more rows than fit, the scroll bar 0x55C080 at the right edge.
#[allow(clippy::too_many_arguments)]
fn list_box<'a>(
    paint: &mut Paint<'_, 'a>,
    pending: &'a Pending,
    (x, y, width, height): (f32, f32, f32, f32),
    background: Color,
    rows: &[(String, i32)],
    first: usize,
    selected: Option<usize>,
    pick: impl Fn(usize) -> Option<InputEvent>,
    scroll: Option<u8>,
) {
    paint.rect(x, y, width, height, background);
    paint.rect(x + width - 1.0, y, 1.0, height, LIST_EDGE);
    let visible = (height / WARP_ROW) as usize;
    for (index, (text, data)) in rows.iter().enumerate().skip(first).take(visible) {
        let top = y + WARP_ROW * (index - first) as f32;
        if selected == Some(index) {
            paint.rect(x, top, width, WARP_ROW - 1.0, WARP_CHOSEN);
        }
        if let Some(event) = pick(index) {
            paint.click(pending, x, top, width, WARP_ROW, event, None);
        }
        let icons = &super::super::exe_table::table().navi_list_icons;
        if let Some(icon) = icons.iter().find(|(tag, _)| tag == data).and_then(|(_, path)| texture(path)) {
            let size = icon.get_size();
            paint.texture_sized(Some(icon), x + 3.0, top, size.width as f32, size.height as f32);
        }
        let left = if *data > 0 { 14.0 } else { 3.0 };
        paint.text(text, x + left, top, width - left, Color::BLACK);
    }
    if let Some(list) = scroll
        && rows.len() > visible
    {
        // ponytail: the arrow clicks of the bar control are not traced; its 7 px arrows step one row.
        paint.click(pending, x + width - 13.0, y, 12.0, 7.0, navi(NaviInput::Scroll { list, delta: -1 }), None);
        paint.click(pending, x + width - 13.0, y + height - 7.0, 12.0, 7.0, navi(NaviInput::Scroll { list, delta: 1 }), None);
        navi_scroll(paint, x + width - 13.0, y, height as i32, rows.len(), visible, first);
    }
}

/// The list scroll bar 0x55C680 (vt 0xD1C328, 12 x h at w - 13, 0x50FDA0): navi_scroll_mid every 7 px from 7 (one more
/// for a remainder), navi_scroll_up at 0, navi_scroll_down at h - 7, then the thumb of (h - 14) * visible / total px
/// (0x550950) at 7 + first * (h - 14 - thumb) / (total - visible): navi_bar_up, navi_bar_mid every 2 px, navi_bar_down
/// at top + 2 + thumb. Nothing while every row is visible (0x50FCF0 range 0).
fn navi_scroll(paint: &mut Paint, x: f32, y: f32, height: i32, total: usize, visible: usize, first: usize) {
    let range = total.saturating_sub(visible) as i32;
    if range == 0 {
        return;
    }
    let art = |name: &str| format!("navigation_interface3\\navi_{name}.bmp");
    let track = height - 14;
    for index in 1..=(track / 7 + i32::from(track % 7 != 0)) {
        paint.image(&art("scroll_mid"), x, y + (7 * index) as f32);
    }
    paint.image(&art("scroll_up"), x, y);
    paint.image(&art("scroll_down"), x, y + (height - 7) as f32);
    let thumb = track * visible as i32 / total as i32;
    let top = 7 + (first as i32).min(range) * (track - thumb) / range;
    paint.image(&art("bar_up"), x, y + top as f32);
    let mut row = top + 2;
    while row < top + 2 + thumb {
        paint.image(&art("bar_mid"), x, y + row as f32);
        row += 2;
    }
    paint.image(&art("bar_down"), x, y + (top + 2 + thumb) as f32);
}

/// 0xA8E5A0 (called at 0x50EF31 with the box (147, 45) 116 x 116, period 1500 ms, fit 1, Anibackground.bmp): the
/// background centred in the box, then action 0 at frame (time % period) * frames / period with the box of its layers
/// centred and scaled to fit (at most 1).
fn sprite_in_box<'a>(paint: &mut Paint<'_, 'a>, files: &'static (std::sync::Arc<crate::loaders::Sprite>, std::sync::Arc<crate::world::Actions>), (x, y, w, h): (f32, f32, f32, f32), period: u64) {
    let (sprite, actions) = files;
    let Some(action) = actions.actions.first().filter(|action| !action.motions.is_empty()) else { return };
    let frames = action.motions.len();
    let frame = (crate::features::chat::bubble_now_ms() as u64 % period) as usize * frames / period as usize;
    // The layer rectangles as render_cell_frame places them: left = x - x0 - width / 2 from the cell centre.
    let mut first = (0, 0);
    let (mut left, mut top, mut right, mut bottom) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for (index, clip) in action.motions[frame].sprite_clips.iter().enumerate() {
        let Some(texture) = sprite.textures.get(clip.sprite_number as usize) else { continue };
        let size = texture.get_size();
        let (width, height) = (size.width as i32, size.height as i32);
        if index == 0 {
            first = (clip.position.x, clip.position.y);
        }
        let (l, t) = (clip.position.x - first.0 - width / 2, clip.position.y - first.1 - height / 2);
        (left, top, right, bottom) = (left.min(l), top.min(t), right.max(l + width), bottom.max(t + height));
    }
    if left > right {
        return;
    }
    let fit = (w / (right - left).max(1) as f32).min(h / (bottom - top).max(1) as f32).min(1.0);
    let (cx, cy) = ((left + right) as f32 / 2.0 * fit, (top + bottom) as f32 / 2.0 * fit);
    let area = paint.area(x - cx, y - cy, w, h);
    let scale = paint.scale * fit;
    paint.layout.add_sprite_cell_frame(area, actions, sprite, 0, frame, Color::WHITE, scale);
}

/// The thumbnail 0x50BB50(x, y, s): the panel image over a black (x, y, s, s), scaled s / image width.
fn thumbnail(paint: &mut Paint, image: Option<&str>, x: f32, y: f32, size: f32) {
    let Some(image) = image else { return };
    let texture = ui_texture(image).or_else(|| ui_texture("navigation_interface\\noimage.bmp"));
    let Some(texture) = texture else { return };
    paint.rect(x, y, size, size, Color::BLACK);
    let extent = texture.get_size();
    let scale = size / extent.width.max(1) as f32;
    let area = paint.area(x, y, size, extent.height as f32 * scale);
    paint.layout.add_texture(area, texture, Color::WHITE, false);
}

struct NavigationView<M> {
    pending: Pending,
    texts: NavigationTexts,
    minimap: M,
}

impl<M> NavigationView<M> {
    /// The minimized window (0x50E7CF): white 134 x 61, black (1, 17, 132, 43), the title black at (3, 3), close
    /// btn_close (119, 2), maximize btn_maximize (102, 2); while a route has a hop text: ico_destination (2, 18) and the
    /// texts +0x1318 (5, 21) / +0x1330 (5, 40) white.
    fn minimized<'a>(&'a self, paint: &mut Paint<'_, 'a>, minimap: &'a MinimapState) {
        let (w, h) = NAVIGATION_MINI;
        paint.rect(0.0, 0.0, w, h, Color::WHITE);
        paint.rect(1.0, 17.0, w - 2.0, h - 18.0, Color::BLACK);
        paint.text(&self.texts.title, 3.0, 3.0, w - 40.0, Color::BLACK);
        let close = Some(self.texts.tips[CLOSE].as_str());
        paint.button_states(&self.pending, "navigation_interface3\\btn_close", 119.0, 2.0, navi(NaviInput::Close), close);
        let maximize = Some(self.texts.tips[MAXIMIZE].as_str());
        paint.button_states(&self.pending, "navigation_interface3\\btn_maximize", 102.0, 2.0, navi(NaviInput::Maximize), maximize);
        if minimap.navigation_lines[1].is_empty() {
            return;
        }
        let [hop, destination] = mini_texts(minimap);
        paint.image("navigation_interface3\\ico_destination.bmp", 2.0, 18.0);
        paint.layout.with_layer(|layout| {
            let mut paint = Paint::new(layout, paint.origin);
            paint.text(&hop, 5.0, 21.0, w - 6.0, Color::WHITE);
            paint.text(&destination, 5.0, 40.0, w - 6.0, Color::WHITE);
        });
    }

    /// The list mode 0x50EE25: lines (138, 44) 1 x 270 and (139, 242) 132 x 1 in 0xCCCCCC, bg_dot (5, 46), the preview
    /// (147, 45) 116 x 116 over Anibackground for an NPC / mob with the thumbnail (227, 120) 40, else the thumbnail
    /// (155, 60) 100; then the info rows of the current mode, shadow at (x + 1, y + 1).
    fn list_mode<'a>(&'a self, paint: &mut Paint<'_, 'a>, minimap: &'a MinimapState) {
        let navi = &minimap.navi;
        paint.rect(138.0, 44.0, 1.0, 270.0, GREY);
        paint.rect(139.0, 242.0, 132.0, 1.0, GREY);
        paint.image("navigation_interface3\\bg_dot.bmp", 5.0, 46.0);
        match navi.selection.kind {
            2 | 3 => {
                paint.image("anibackground.bmp", 147.0 + (116.0 - 28.0) / 2.0, 45.0 + (116.0 - 28.0) / 2.0);
                if let Some(files) = navi.preview.as_deref().and_then(crate::interface::skin::preview::sprite_files) {
                    sprite_in_box(paint, files, (147.0, 45.0, 116.0, 116.0), 1500);
                }
                thumbnail(paint, navi.image.as_deref(), 227.0, 120.0, 40.0);
            }
            _ => thumbnail(paint, navi.image.as_deref(), 155.0, 60.0, 100.0),
        }
        for row in navi.info.iter().filter(|row| row.mode == navi.info_mode) {
            paint.text(&row.text, row.x + 1.0, row.y + 1.0, 130.0, rgb(row.shadow));
            paint.text(&row.text, row.x, row.y, 130.0, rgb(row.color));
        }
    }

    /// Mode 2 (0x50EB6C): box (1, 44) 270 x 270 0xCCCCCC, the thumbnail (3, 46) 266, the display name (9, 50) and rsw
    /// (9, 65) white; for 5 s back.bmp (12, 272) (w - 24) x 30 at 0x66 alpha, icon_mouse (18, 277) and the hint (MSI
    /// 3215, 38 characters a row) at x 42, y 7 (41 - rows) + 14 i; then the crosshair of 2 px lines 0xAA2200 at the
    /// mouse. A left release on the map shares its cell (0x50F320).
    fn share_mode<'a>(&'a self, paint: &mut Paint<'_, 'a>, minimap: &'a MinimapState) {
        let navi = &minimap.navi;
        let (w, _) = NAVIGATION_DESIGN;
        paint.rect(1.0, 44.0, 270.0, 270.0, GREY);
        thumbnail(paint, navi.image.as_deref(), 3.0, 46.0, 266.0);
        let map = game_files().map(|loader| {
            let tables = super::super::data::navi_tables(&loader);
            let map = navi.selection.map(tables).to_owned();
            let display = tables.maps.get(&map).map(|entry| entry.display.clone()).unwrap_or_default();
            (display, map)
        });
        let mouse = paint.layout.get_mouse_position();
        let (x, y) = ((mouse.left - paint.origin.left) / paint.scale, (mouse.top - paint.origin.top) / paint.scale);
        paint.click(&self.pending, 3.0, 46.0, 267.0, 267.0, navi_share_click(x, y), None);
        paint.layout.with_layer(|layout| {
            let mut paint = Paint::new(layout, paint.origin);
            if let Some((display, map)) = &map {
                paint.text(&display, 9.0, 50.0, 250.0, Color::WHITE);
                paint.text(&map, 9.0, 65.0, 250.0, Color::WHITE);
            }
            if navi.share_until > crate::features::chat::bubble_now_ms() {
                if let Some(texture) = ui_texture("navigation_interface3\\back.bmp") {
                    let area = paint.area(12.0, 272.0, w - 24.0, 30.0);
                    paint.layout.add_texture(area, texture, Color::rgba_u8(255, 255, 255, 0x66), false);
                }
                paint.image("navigation_interface3\\icon_mouse.bmp", 18.0, 277.0);
                let rows = wrap(&self.texts.hint, 38);
                for (index, row) in rows.iter().enumerate() {
                    let top = 7.0 * (41 - rows.len() as i32) as f32 + 14.0 * index as f32;
                    paint.text(row, 42.0, top, 220.0, Color::WHITE);
                }
            }
            let cross = rgb(0xAA2200);
            if x > 3.0 && x < 269.0 {
                paint.rect(x, 46.0, 2.0, 266.0, cross);
            }
            if y > 46.0 && y < 312.0 {
                paint.rect(3.0, y, 266.0, 2.0, cross);
            }
        });
    }
}

fn navi_share_click(x: f32, y: f32) -> InputEvent {
    navi(NaviInput::ShareClick { x, y })
}

/// 0xA84AA0: `text` in rows of at most `width` bytes (CP949 width: 2 for a wide character).
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut rows = vec![String::new()];
    let mut used = 0;
    for ch in text.chars() {
        let size = if ch.is_ascii() { 1 } else { 2 };
        if used + size > width {
            rows.push(String::new());
            used = 0;
        }
        rows.last_mut().unwrap().push(ch);
        used += size;
    }
    rows
}

/// +0x1318 (0x684CD0: "%s %d %d..." of the hop link, else of the destination while navigating) and +0x1330
/// (0x684EA0: ">.%s %d %d", ">.%s" without a cell).
fn mini_texts(minimap: &MinimapState) -> [String; 2] {
    let route = &minimap.route;
    let (map, (x, y)) = (&route.destination_map, route.destination);
    let hop = game_files().and_then(|loader| {
        let tables = super::super::data::navi_tables(&loader);
        let link = &tables.links[*route.hop.and_then(|hop| route.hops.get(hop))?];
        Some(format!("{} {} {}...", link.map, link.x, link.y))
    });
    let first = match (hop, route.running) {
        (Some(hop), _) => hop,
        (None, true) => format!("{map} {x} {y}..."),
        (None, false) => String::new(),
    };
    let second = match (map.is_empty(), x > 0) {
        (true, _) => String::new(),
        (false, true) => format!(">.{map} {x} {y}"),
        (false, false) => format!(">.{map}"),
    };
    [first, second]
}

impl<M: Path<ClientState, MinimapState>> Element<ClientState> for NavigationView<M> {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        fill_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let minimap: &'a MinimapState = state.get(&self.minimap);
        let ui = &minimap.navi;
        let mut paint = Paint::new(layout, layout_info.area);
        if ui.minimized {
            self.minimized(&mut paint, minimap);
            return;
        }
        let (w, h) = NAVIGATION_DESIGN;
        let tip = |index: usize| Some(self.texts.tips[index].as_str());
        // OnDraw 0x50E7A0: the title strip 0x57AF70(1, MSI 2221, "") with close sys_close (w - 14, 3), minimize
        // sys_mini (244, 3) and help NaviHelp (230, 3); body 0x5793C0(17), bottom bar 0x579790(0, 0, 1), the line
        // (0, 43, 272, 1) 0xCCCCCC and bg_down (0, h - 24).
        paint.body(17.0, w, h);
        paint.footer(0, w, h);
        paint.title_bar(&self.pending, w, &self.texts.title, Some((navi(NaviInput::Close), &self.texts.tips[CLOSE])));
        let hovered = paint.click(&self.pending, 244.0, 3.0, 11.0, 11.0, navi(NaviInput::Minimize), tip(MINIMIZE));
        paint.skin(if hovered { "sys_mini_hover" } else { "sys_mini" }, 244.0, 3.0, 11.0, 11.0);
        let hovered = paint.click(&self.pending, 230.0, 3.0, 11.0, 11.0, navi(NaviInput::Help), tip(HELP));
        paint.image(if hovered { "navigation_interface\\navihelp_on.bmp" } else { "navigation_interface\\navihelp_off.bmp" }, 230.0, 3.0);
        paint.rect(0.0, 43.0, w, 1.0, GREY);
        paint.image("navigation_interface3\\bg_down.bmp", 0.0, h - 24.0);

        // 0x50E93E: the route panel while navigating in mode 1, mode 2 the share map, else the list mode.
        let route = &minimap.route;
        match (route.running && ui.mode == 1, ui.mode) {
            (true, _) => {
                let player = state.get(&client_state().entities()).first().map(|player| {
                    let cell = player.get_tile_position();
                    (cell.x, cell.y)
                });
                route_panel(&mut paint, minimap, player)
            }
            (false, 2) => self.share_mode(&mut paint, minimap),
            _ => self.list_mode(&mut paint, minimap),
        }

        // The children of the layouts (0x50D010 list, 0x50CBC0 route: without +0xC8 .. +0xE0).
        // 0x50DEF9: states 0 / 3 bt_back.bmp, 1 / 2 bt_back_on.bmp.
        let back = ["navigation_interface3\\bt_back.bmp", "navigation_interface3\\bt_back_on.bmp", "navigation_interface3\\bt_back_on.bmp"];
        paint.button_art(&self.pending, back, 4.0, 21.0, navi(NaviInput::Back), tip(BACK));
        // The combo 0x53E030 / 0x5493C0 (29, 21) 61 x 18: fill 0xE8E8E8 and bg_combo (0x5590F0), the button 0x109
        // dropdown_on_out / _over / _press at (61 - 18, 0) toggles the list (0x564D60), the static (2, 3) draws the
        // chosen item black over a white +1 shadow (0x52E7E0).
        paint.rect(29.0, 21.0, 61.0, 18.0, Color::rgb_u8(0xE8, 0xE8, 0xE8));
        paint.image("navigation_interface3\\bg_combo.bmp", 29.0, 21.0);
        let hovered = paint.click(&self.pending, 72.0, 21.0, 18.0, 18.0, navi(NaviInput::Combo), None);
        let state = match hovered {
            true if crate::interface::skin::mouse_down() => "press",
            true => "over",
            false => "out",
        };
        paint.image(&format!("navigation_interface3\\dropdown_on_{state}.bmp"), 72.0, 21.0);
        let chosen = &self.texts.combo[ui.combo.min(3)];
        paint.text(chosen, 32.0, 25.0, 41.0, Color::WHITE);
        paint.text(chosen, 31.0, 24.0, 41.0, Color::BLACK);
        paint.image("navigation_interface3\\bg_search.bmp", 94.0, 21.0);
        paint.button_states(&self.pending, "navigation_interface3\\btn_searchbar", 207.0, 21.0, navi(NaviInput::Search), tip(SEARCH));
        paint.button_states(&self.pending, "navigation_interface3\\btn_navidata_open", 236.0, 21.0, navi(NaviInput::Navidata), tip(NAVIDATA));
        paint.button_states(&self.pending, "navigation_interface3\\btn_roadlistwnd", 203.0, 317.0, navi(NaviInput::RoadList), tip(ROAD_LIST));
        let icon = format!("navigation_interface3\\btn_roadiocn_select{}", ui.icon);
        paint.button_states(&self.pending, &icon, 237.0, 317.0, navi(NaviInput::RoadIcon), tip(ROAD_ICON));
        paint.checkbox(&self.pending, 9.0, 321.0, ui.minimize_box, "", navi(NaviInput::Zeny { service: false }), &self.texts.tips[MINIMIZE]);
        if ui.mode == 0 {
            let count = ui.groups.len();
            let label = match count {
                0 => self.texts.result_none.clone(),
                _ => crate::features::party::fill(&self.texts.result, &[&count.to_string()]),
            };
            paint.layout.with_layer(|layout| {
                let mut paint = Paint::new(layout, paint.origin);
                paint.text(&label, 20.0, 52.0, 100.0, Color::BLACK);
            });
            let tables = game_files().map(|loader| super::super::data::navi_tables(&loader));
            let groups = tables.map(|tables| navi_list::group_rows(tables, &ui.records, &ui.groups)).unwrap_or_default();
            let pick_group = |row: usize| Some(navi(NaviInput::PickGroup { row }));
            list_box(&mut paint, &self.pending, (1.0, 70.0, 138.0, 244.0), Color::WHITE, &groups, ui.group_first, ui.group, pick_group, Some(0));
            let entries = tables
                .zip(ui.group.and_then(|group| ui.groups.get(group)))
                .map(|(tables, group)| navi_list::entry_rows(tables, &ui.records, group, |message| self.texts.density.get(message.wrapping_sub(2449) as usize).cloned().unwrap_or_default()))
                .unwrap_or_default();
            let pick_entry = |row: usize| Some(navi(NaviInput::PickEntry { row }));
            list_box(&mut paint, &self.pending, (139.0, 166.0, 132.0, 80.0), ENTRY_BACKGROUND, &entries, ui.entry_first, ui.entry, pick_entry, Some(1));
            paint.checkbox(&self.pending, 146.0, 247.0, ui.service_box, "", navi(NaviInput::Zeny { service: true }), &self.texts.tips[SERVICE]);
            paint.button_states(&self.pending, "private_airplane\\btn_share", 145.0, 263.0, navi(NaviInput::Share), tip(SHARE));
            paint.button_states(&self.pending, "private_airplane\\btn_find", 207.0, 263.0, navi(NaviInput::Find), tip(FIND));
            paint.button_states(&self.pending, "private_airplane\\btn_move", 145.0, 288.0, navi(NaviInput::Move), None);
        }
        // The combo list (0x53DDF0) 61 x 67 below the combo, the Navidata popup 0x1A 160 x min(16 n, 160) at (w - 165, 36).
        if ui.combo_open {
            let rows = self.texts.combo.to_vec();
            popup(&mut paint, &self.pending, (29.0, 39.0, 61.0, 67.0), &rows, Some(ui.combo), |index| NaviInput::PickCombo { index });
        }
        if let Some(files) = &ui.files {
            let height = (16.0 * files.len() as f32).min(160.0);
            popup(&mut paint, &self.pending, (w - 165.0, 36.0, 160.0, height), files, None, |index| NaviInput::PickFile { index });
        }
    }
}

/// A list of window 0x1A drawn by the shared [`components::combo_rows`] (16 px rows, at most 160 px) and its scroll bar.
fn popup<'a>(paint: &mut Paint<'_, 'a>, pending: &'a Pending, (x, y, width, height): (f32, f32, f32, f32), rows: &[String], chosen: Option<usize>, pick: impl Fn(usize) -> NaviInput) {
    let visible = (height / 16.0) as usize;
    let mouse_row = (0..rows.len().min(visible)).find(|&row| paint.hovered(x, y + 16.0 * row as f32, width, 16.0));
    if let Some(row) = mouse_row {
        paint.click(pending, x, y + 16.0 * row as f32, width, 16.0, navi(pick(row)), None);
    }
    let (origin, scale) = (paint.origin, paint.scale);
    let at = move |left: f32, top: f32, w: f32, h: f32| Area {
        left: origin.left + (x + left) * scale,
        top: origin.top + (y + top) * scale,
        width: w * scale,
        height: h * scale,
    };
    paint.layout.with_layer(|layout| {
        components::combo_rows(layout, at, (width, height), rows, 0, |row| mouse_row.or(chosen) == Some(row), FONT);
        components::scroll_bar(layout, |top, h| at(width - 13.0, top, 13.0, h), height, rows.len(), visible, 0);
    });
}

/// The route panel (G150 == 2 and G154 == 1): panel (1, 44) 270 x 270 0xCCCCCC, the map image (3, 46) 266 x 266, the
/// route dots, ico_destination, ico_location and the three texts white at (10, 48), (10, 68), (10, h - 42).
fn route_panel<'a>(paint: &mut Paint<'_, 'a>, minimap: &'a MinimapState, player: Option<(u16, u16)>) {
    let (_, h) = NAVIGATION_DESIGN;
    let route = &minimap.route;
    let origin = paint.origin;
    paint.rect(1.0, 44.0, 270.0, 270.0, GREY);
    let kind = game_files().and_then(|loader| super::super::data::navi_tables(&loader).maps.get(&route.destination_map).map(|entry| entry.kind));
    let image = match kind {
        Some(5001 | 5005) => format!("map\\{}.bmp", route.destination_map),
        _ => "navigation_interface\\interior.bmp".to_owned(),
    };
    if !paint.image_sized(&image, 3.0, 46.0, 266.0, 266.0) {
        paint.image_sized("navigation_interface\\noimage.bmp", 3.0, 46.0, 266.0, 266.0);
    }
    paint.layout.with_layer(|layout| {
        let mut paint = Paint::new(layout, origin);
        // Route dots 2x2 COLORREF 0xF0F00A, ico_destination at the last dot (-8, -21).
        let dot = |(x, y): (i32, i32)| ((x as f32 * 2.078125 + 3.0).trunc(), (y as f32 * 2.078125 + 46.0).trunc());
        if route.same_map {
            for &position in &route.dots {
                let (x, y) = dot(position);
                paint.rect(x, y, 2.0, 2.0, rgb(0xF0F00A));
            }
            if let Some(&position) = route.dots.last() {
                let (x, y) = dot(position);
                paint.image("navigation_interface3\\ico_destination.bmp", x - 8.0, y - 21.0);
            }
        }
        // 0x50EAD5: ico_location at (o.x - 6, o.y + 29), o the player cell on the current map in the 266 square
        // (0x684B60; (-1, -1) without a Navi_Map row).
        if let Some((x, y)) = player {
            let size = game_files().and_then(|loader| {
                let current = super::super::data::navi_map_name(&loader, &minimap.map);
                super::super::data::navi_tables(&loader).maps.get(&current).map(|entry| (entry.width, entry.height))
            });
            let (ox, oy) = size.map_or((-1, -1), |(width, height)| super::super::navigation::panel_point(x, y, width, height, 266.0));
            paint.image("navigation_interface3\\ico_location.bmp", ox as f32 - 6.0, oy as f32 + 29.0);
        }
        for (text, y) in minimap.navigation_lines.iter().zip([48.0, 68.0, h - 42.0]) {
            paint.text(text, 10.0, y, 252.0, Color::WHITE);
        }
    });
}

/// Focus id of the search edit (+0xC0, id 0x1FC).
pub struct NaviField;

pub struct NavigationWindow {
    pub texts: NavigationTexts,
    pub minimized: bool,
}

impl CustomWindow<ClientState> for NavigationWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Navigation)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let view = NavigationView {
            pending: Pending::default(),
            texts: self.texts,
            minimap: client_state().minimap(),
        };
        let design = if self.minimized { NAVIGATION_MINI } else { NAVIGATION_DESIGN };
        let text = client_state().minimap().navi_query();
        // msg 0 from the edit with text: the search button 0x139.
        let enter = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(navi(NaviInput::Search));
        let edit = skin_text_box!(text, DefaultHandler::<_, _, 30>::new(text, enter), NaviField, false, "");
        let elements = fixed_layout! {
            width: design.0,
            height: design.1,
            scale: selectors::scale_selector(design),
            children: (
                at(0.0, 0.0, design.0, design.1, view),
                at(if self.minimized { -1000.0 } else { 94.0 }, 21.0, 113.0, 18.0, edit),
            ),
        };
        minimap_window!("Navigation", Self::window_class(), NAVIGATION_FRAME, design, (elements,))
    }
}

/// The MSI 2239 question 0x62E260 (flags 2, 1, "Message", 280 x 120): OK 0xB3 cancels the route.
pub struct NavigationCancelWindow {
    pub text: String,
}

impl CustomWindow<ClientState> for NavigationCancelWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::NavigationCancel)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        crate::features::party::windows::message_box(
            self.text,
            Self::window_class(),
            "Message",
            navi(NaviInput::CancelAnswer { confirm: true }),
            navi(NaviInput::CancelAnswer { confirm: false }),
        )
    }
}

/// UINavigationHelpWnd 0xE5 (OnCreate 0x5C45C0, OnDraw 0x5CE180): title MSI 2240 with close (MSI 2202), body
/// 0x5793C0(17), the UITextViewer (5, 22) 300 x 173 in RGB(0xD2, 0xD2, 0xD2) with 18 px lines black from (3, 4).
struct HelpView {
    pending: Pending,
    title: String,
    close: String,
    lines: Vec<String>,
}

impl Element<ClientState> for HelpView {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        fill_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let first = state.get(&client_state().minimap()).navi.help_first;
        let (w, h) = HELP_DESIGN;
        let mut paint = Paint::new(layout, layout_info.area);
        paint.body(17.0, w, h);
        paint.title_bar(&self.pending, w, &self.title, Some((navi(NaviInput::Help), &self.close)));
        paint.rect(5.0, 22.0, 300.0, 173.0, Color::rgb_u8(0xD2, 0xD2, 0xD2));
        for (index, line) in self.lines.iter().skip(first).take(NAVI_HELP_ROWS).enumerate() {
            paint.text(line, 8.0, 26.0 + 18.0 * index as f32, 280.0, Color::BLACK);
        }
        paint.click(&self.pending, 292.0, 22.0, 13.0, 13.0, navi(NaviInput::HelpScroll { delta: -1 }), None);
        paint.click(&self.pending, 292.0, 181.0, 13.0, 13.0, navi(NaviInput::HelpScroll { delta: 1 }), None);
        let (origin, scale) = (paint.origin, paint.scale);
        let bar = move |top: f32, height: f32| Area {
            left: origin.left + 292.0 * scale,
            top: origin.top + (22.0 + top) * scale,
            width: 13.0 * scale,
            height: height * scale,
        };
        components::scroll_bar(paint.layout, bar, 173.0, self.lines.len(), NAVI_HELP_ROWS, first);
    }
}

pub struct NavigationHelpWindow {
    pub title: String,
    pub close: String,
    pub lines: Vec<String>,
}

impl CustomWindow<ClientState> for NavigationHelpWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::NavigationHelp)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let view = HelpView {
            pending: Pending::default(),
            title: self.title,
            close: self.close,
            lines: self.lines,
        };
        let elements = fixed_layout! {
            width: HELP_DESIGN.0,
            height: HELP_DESIGN.1,
            scale: selectors::scale_selector(HELP_DESIGN),
            children: (at(0.0, 0.0, HELP_DESIGN.0, HELP_DESIGN.1, view),),
        };
        minimap_window!("Navigation help", Self::window_class(), NAVIGATION_FRAME, HELP_DESIGN, (elements,))
    }
}

/// UINavigationroadiconWnd 0x132 (OnCreate 0x50E1D0, OnDraw 0x50F040): title MSI 3203 with close (MSI 3045),
/// bg_roadIocn_select (0, 17), the highlight img_roadIocn_bg_select at (36 col - 26, k < 5 ? 24 : 60); a left release
/// in a cell (rows y 25 .. 55 / 63 .. 91, columns x 11 .. 41 / 47 .. 77 / 83 .. 113 / 119 .. 149) sends k (0x50F4E0).
struct IconView {
    pending: Pending,
    title: String,
    close: String,
}

impl Element<ClientState> for IconView {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        fill_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let k = state.get(&client_state().minimap()).navi.icon;
        let (w, _) = ICON_DESIGN;
        let mut paint = Paint::new(layout, layout_info.area);
        paint.title_bar(&self.pending, w, &self.title, Some((navi(NaviInput::RoadIcon), &self.close)));
        paint.image("navigation_interface3\\bg_roadiocn_select.bmp", 0.0, 17.0);
        let column = if k <= 4 { k } else { k - 4 };
        let top = if k < 5 { 24.0 } else { 60.0 };
        paint.image("navigation_interface3\\img_roadiocn_bg_select.bmp", 36.0 * f32::from(column) - 26.0, top);
        for (row, (top, bottom)) in [(25.0, 55.0), (63.0, 91.0)].into_iter().enumerate() {
            for (column, left) in [11.0, 47.0, 83.0, 119.0].into_iter().enumerate() {
                let k = (column + 1 + 4 * row) as u8;
                paint.click(&self.pending, left, top, 31.0, bottom - top + 1.0, navi(NaviInput::PickIcon { k }), None);
            }
        }
    }
}

pub struct NavigationIconWindow {
    pub title: String,
    pub close: String,
}

impl CustomWindow<ClientState> for NavigationIconWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::NavigationIcon)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let view = IconView {
            pending: Pending::default(),
            title: self.title,
            close: self.close,
        };
        let elements = fixed_layout! {
            width: ICON_DESIGN.0,
            height: ICON_DESIGN.1,
            scale: selectors::scale_selector(ICON_DESIGN),
            children: (at(0.0, 0.0, ICON_DESIGN.0, ICON_DESIGN.1, view),),
        };
        minimap_window!("Navigation icon", Self::window_class(), NAVIGATION_FRAME, ICON_DESIGN, (elements,))
    }
}

/// UINavigationRuideWnd 0x13A (OnCreate 0x50D2A0, OnDraw 0x50E740): fill 0xCCCCCC, title MSI 3204 with close (MSI
/// 3045), body 0x5793C0(17), bottom bar, the list (2, 20) 146 x 293 white with one row per hop "%s (%d %d)" (tag 100
/// for the first, else 200) and the destination (tag 300, "%s" without a cell) (0x511080).
struct RouteView<M> {
    pending: Pending,
    title: String,
    close: String,
    minimap: M,
}

impl<M: Path<ClientState, MinimapState>> Element<ClientState> for RouteView<M> {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        fill_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let minimap: &'a MinimapState = state.get(&self.minimap);
        let route = &minimap.route;
        let (w, h) = ROUTE_DESIGN;
        let mut paint = Paint::new(layout, layout_info.area);
        paint.rect(0.0, 0.0, w, h, GREY);
        paint.body(17.0, w, h);
        paint.footer(0, w, h);
        paint.title_bar(&self.pending, w, &self.title, Some((navi(NaviInput::RoadList), &self.close)));
        let mut rows: Vec<(String, i32)> = game_files()
            .map(|loader| {
                let tables = super::super::data::navi_tables(&loader);
                route
                    .hops
                    .iter()
                    .enumerate()
                    .map(|(index, &link)| {
                        let link = &tables.links[link];
                        (format!("{} ({} {})", link.map, link.x, link.y), if index == 0 { 100 } else { 200 })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (map, (x, y)) = (&route.destination_map, route.destination);
        rows.push((if x > 0 { format!("{map} ({x} {y})") } else { map.clone() }, 300));
        list_box(&mut paint, &self.pending, (2.0, 20.0, 146.0, 293.0), Color::WHITE, &rows, 0, None, |_| None, None);
    }
}

pub struct NavigationRouteWindow {
    pub title: String,
    pub close: String,
}

impl CustomWindow<ClientState> for NavigationRouteWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::NavigationRoute)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let view = RouteView {
            pending: Pending::default(),
            title: self.title,
            close: self.close,
            minimap: client_state().minimap(),
        };
        let elements = fixed_layout! {
            width: ROUTE_DESIGN.0,
            height: ROUTE_DESIGN.1,
            scale: selectors::scale_selector(ROUTE_DESIGN),
            children: (at(0.0, 0.0, ROUTE_DESIGN.0, ROUTE_DESIGN.1, view),),
        };
        minimap_window!("Navigation route", Self::window_class(), NAVIGATION_FRAME, ROUTE_DESIGN, (elements,))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_rows_and_mini_texts() {
        assert_eq!(wrap("abcd", 3), vec!["abc", "d"]);
        assert_eq!(wrap("가나다", 4), vec!["가나", "다"]);
        let mut minimap = MinimapState::default();
        assert_eq!(mini_texts(&minimap), [String::new(), String::new()]);
        minimap.route.destination_map = "prontera".into();
        minimap.route.destination = (150, 99);
        minimap.route.running = true;
        assert_eq!(mini_texts(&minimap), ["prontera 150 99...".to_owned(), ">.prontera 150 99".to_owned()]);
        minimap.route.destination = (0, 0);
        assert_eq!(mini_texts(&minimap)[1], ">.prontera");
    }
}
