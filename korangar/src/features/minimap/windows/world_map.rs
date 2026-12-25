//! UIRoMapWnd (window 0x8C, ctor 0x5B4780): the full-screen world map. OnDraw 0x5CEFDD (title bar, line, background
//! 0x514B90, outlines), dungeon tags 0x5BD570, Monster mode 0x5BCE00, hover preview 0x5BBB00, clicks 0x5D21A0 and the
//! controls of 0x5C767F / 0x5C78E0 / 0x5C79E5 / 0x5C1670.

use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{Resolvers, WindowLayout};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, State};

use super::{Paint, Pending, fill_area, input, minimap_window};
use crate::features::minimap::data::{World, WorldMap, WorldView, world_view};
use crate::features::minimap::input::MinimapInput;
use crate::features::minimap::render::{game_files, ui_line, ui_texture};
use crate::features::minimap::state::{MinimapState, MinimapStatePathExt, WorldMark};
use crate::features::party::PartyStatePathExt;
use crate::graphics::{Color, ScreenPosition};
use crate::interface::skin::{components, recipe, selectors, skin_text_box};
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// Line under the title bar: COLORREF 0xF7DFC6.
const LINE: Color = Color::rgb_u8(0xC6, 0xDF, 0xF7);
/// Outline of the current map (COLORREF 0x23AEE8) and of the other maps with party members (0x7EE2F7).
const CURRENT: Color = Color::rgb_u8(0xE8, 0xAE, 0x23);
const PEOPLE: Color = Color::rgb_u8(0xF7, 0xE2, 0x7E);
/// Hover preview: name COLORREF 0xD2FF, map id white outlined 0x5C5C5C, backdrop 0x88000000.
const PREVIEW_NAME: Color = Color::rgb_u8(0xFF, 0xD2, 0x00);
const PREVIEW_OUTLINE: Color = Color::rgb_u8(0x5C, 0x5C, 0x5C);
const BACKDROP: Color = Color::rgba_u8(0, 0, 0, 0x88);
/// World combo box (110 x 18 at (17, 0)): colours (100, 100, 100) / (232, 232, 232).
const COMBO_BORDER: Color = Color::rgb_u8(100, 100, 100);
const COMBO_FILL: Color = Color::rgb_u8(232, 232, 232);
/// The search edit border 0x535A20(200, 100, 100) (0x5C7CA6); its fill 0x5359F0 is (232, 232, 232).
const EDIT_BORDER: Color = Color::rgb_u8(200, 100, 100);
const ROW: f32 = 16.0;
/// The selected row of the list draw 0x5580B0: colorchip (6, 2).
const LIST_CHOSEN: Color = Color::rgb_u8(0x70, 0x9F, 0xED);
/// The mark fill of the 16 icon colours (0x5157D3: all 0xEEFFFFFF) and wv_Select (0x5BDB5F).
const MARK_FILL: Color = Color::rgba_u8(255, 255, 255, 0xEE);
/// wv_End.bmp (0x5BDA67).
const END_TINT: Color = Color::rgba_u8(255, 255, 255, 0xCC);
/// GDI Gulim cell 14 (lfHeight 14, weight 400) advances of ASCII 32..=126, generated like the bitmap font tables.
#[rustfmt::skip]
const ADVANCE_14: [u8; 95] = [
    3, 3, 4, 7, 6, 9, 9, 3, 3, 3, 5, 8, 2, 4, 2, 4, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 2, 2, 8, 8, 8, 5, 11, 7, 6, 7, 8, 6, 5, 8,
    8, 3, 4, 6, 5, 10, 8, 8, 6, 8, 7, 6, 6, 8, 7, 10, 6, 6, 6, 3, 4, 3, 8, 5, 3, 6, 6, 5, 6, 6, 3, 6, 6, 3, 3, 5, 3, 9, 6, 6,
    6, 6, 4, 5, 4, 6, 5, 8, 5, 5, 5, 3, 3, 3, 8,
];

/// 0xA92350(text, size 14): the text width in the cell 14 font.
// ponytail: ASCII only; other characters count as a 14 px CP949 cell.
fn width_14(text: &str) -> f32 {
    text.chars()
        .map(|ch| match (ch as usize).checked_sub(32).and_then(|index| ADVANCE_14.get(index)) {
            Some(advance) => f32::from(*advance),
            None => 14.0,
        })
        .sum()
}

/// 0x5D2396: the popup at the click + (2, 1); past the screen edge it moves to W - w / H - h.
fn popup_position((x, y): (f32, f32), (width, height): (f32, f32), (screen_width, screen_height): (f32, f32)) -> (f32, f32) {
    let (x, y) = (x + 2.0, y + 1.0);
    let x = if screen_width - x - width >= 0.0 { x } else { screen_width - width };
    let y = if screen_height - y - height >= 0.0 { y } else { screen_height - height };
    (x, y)
}

/// Focus id of the search edit.
pub struct WorldSearchField;

/// 0x514800 over the worlds (0x518700): the first row of `map` in each world, kept when its group is at least 100.
pub fn mark_place<'a>(view: &'a WorldView, map: &str) -> Option<(usize, &'a WorldMap)> {
    view.worlds.iter().enumerate().find_map(|(index, world)| {
        let entry = world.maps.iter().find(|entry| entry.map == map)?;
        (entry.group >= 100).then_some((index, entry))
    })
}

/// 0x518570(name, value): a known map keeps one mark whose value merges (0 nothing; 10000 adds the NPC flag once;
/// else the larger count, the flag kept); a new one goes to the end when [`mark_place`] finds the map.
pub fn add_mark(view: &WorldView, marks: &mut Vec<WorldMark>, map: &str, value: u32) {
    if let Some(mark) = marks.iter_mut().find(|mark| mark.map == map) {
        mark.value = match (mark.value, value) {
            (old, 0) => old,
            (old, 10000) if old < 10000 => old + 10000,
            (old, 10000) => old,
            (old, value) if old >= 10000 => match value > old - 10000 {
                true => value + 10000,
                false => old,
            },
            (old, value) => old.max(value),
        };
        return;
    }
    if let Some((world, _)) = mark_place(view, map) {
        marks.push(WorldMark { world, map: map.to_owned(), value });
    }
}

/// 0x518990: icon 10 + .. with the NPC flag, then 5 / 4 / 3 / 2 / 1 for a count of 100 / 50 / 20 / 5 / 1 and more.
pub fn mark_icon(value: u32) -> usize {
    let base = if value >= 10000 { 10 } else { 0 };
    base + match value % 10000 {
        100.. => 5,
        50.. => 4,
        20.. => 3,
        5.. => 2,
        1.. => 1,
        0 => 0,
    }
}

/// The image of a mark icon: the 16 names of 0x515660 (0xEE5FA4) in `data\korangar\exe\minimap.ron`.
fn mark_image(icon: usize) -> Option<&'static str> {
    crate::features::minimap::exe_table::table().world_mark_images.get(icon).map(String::as_str)
}

/// UIRoMapWnd position: Move(0, 0) (0x639A3B).
pub fn world_map_position(_width: f32, _height: f32) -> ScreenPosition {
    ScreenPosition { left: 0.0, top: 0.0 }
}

/// The world containing `map` (0x5183C0), else 0.
pub fn world_of(view: &WorldView, map: &str) -> usize {
    view.worlds
        .iter()
        .position(|world| world.maps.iter().any(|entry| entry.map == map))
        .unwrap_or(0)
}

/// A lua rect on the stretched background (0x517970): x' = int(x W / texW + 0.5), y' = int(y (H - 17) / texH + 0.5) + 17.
pub fn world_rect((x1, y1, x2, y2): (i32, i32, i32, i32), screen: (f32, f32), texture: (f32, f32)) -> (f32, f32, f32, f32) {
    let x = |x: i32| (x as f32 * screen.0 / texture.0 + 0.5).trunc();
    let y = |y: i32| (y as f32 * (screen.1 - 17.0) / texture.1 + 0.5).trunc() + 17.0;
    (x(x1), y(y1), x(x2), y(y2))
}

/// World map font level from the screen width (0x517B80): 641-800 -> 1, 801-1024 -> 2, > 1024 -> 3, else 0.
pub fn font_level(width: f32) -> usize {
    match width as u32 {
        0..=640 => 0,
        641..=800 => 1,
        801..=1024 => 2,
        _ => 3,
    }
}

/// worldview_info `<key><level>` (0xEE5F18 / 0xEE5F38 / 0xEE5F50 [level]): the exe text size of a label.
fn font_size(view: &WorldView, key: &str, level: usize) -> u8 {
    view.info.get(&format!("{key}{level}")).copied().unwrap_or(12).clamp(1, 255) as u8
}

/// The texts of the world map.
pub struct WorldTexts {
    /// MSI 2440 ("Monster(Tab)"), 2196 (search).
    pub monster: String,
    pub search: String,
}

/// The route markers of the world map (list 0x5DE57D): the rect centres (x1 + (x2 - x1) * 0.5) of the hop maps (the link's
/// map) and the destination while a route runs, None for a marker outside the shown world.
pub fn route_centres(view: &WorldView, minimap: &MinimapState, screen: (f32, f32), texture: (f32, f32)) -> Vec<Option<(f32, f32)>> {
    let route = &minimap.route;
    if !route.running || route.destination_map.is_empty() {
        return Vec::new();
    }
    let tables = game_files().map(|loader| super::super::data::navi_tables(&loader));
    let hops = tables.iter().flat_map(|tables| route.hops.iter().filter_map(|&link| tables.links.get(link)).map(|link| link.map.as_str()));
    hops.chain([route.destination_map.as_str()])
        .map(|map| {
            let (index, entry) = mark_place(view, map)?;
            let (x1, y1, x2, y2) = world_rect(entry.rect, screen, texture);
            (index == minimap.world).then_some((x1 + (x2 - x1) * 0.5, y1 + (y2 - y1) * 0.5))
        })
        .collect()
}
/// The world map as the draw lays it out (kg_minimap state, for the test): the stretched background, the field rects of the
/// shown world with their Monster mode labels (0x5BCE00: name / level y alternate bottom / top per labelled field), the
/// colours and sizes, and the route markers.
#[cfg(feature = "mcp")]
pub fn layout_json(minimap: &MinimapState, screen: (f32, f32)) -> Option<serde_json::Value> {
    use serde_json::json;
    let loader = game_files()?;
    let view = world_view(&loader);
    let world = view.worlds.get(minimap.world)?;
    let image = world.image.to_lowercase();
    let size = ui_texture(&image)?.get_size();
    let texture = (size.width as f32, size.height as f32);
    let level = font_level(screen.0);
    let (name_size, level_size) = (font_size(view, "MobName_fontSize", level), font_size(view, "MobLv_fontSize", level));
    let rgb = |color: Color| json!([color.red_as_u8(), color.green_as_u8(), color.blue_as_u8(), color.alpha_as_u8()]);
    let mut top = false;
    let maps: Vec<_> = world
        .maps
        .iter()
        .filter(|entry| entry.group >= 100)
        .map(|entry| {
            let (x1, y1, x2, y2) = world_rect(entry.rect, screen, texture);
            let labelled = !entry.display.is_empty();
            let (name_y, level_y) = match top {
                true => (y1 + 3.0, y1 + 3.0 + f32::from(name_size) + 3.0),
                false => {
                    let name_y = y2 - f32::from(name_size) - 3.0;
                    (name_y, name_y - f32::from(level_size) - 3.0)
                }
            };
            if labelled {
                top = !top;
            }
            json!({ "map": entry.map, "rect": [x1, y1, x2, y2], "display": entry.display, "level": entry.level, "name_y": name_y, "level_y": level_y })
        })
        .collect();
    Some(json!({
        "screen": [screen.0, screen.1],
        "texture": [texture.0, texture.1],
        "maps": maps,
        "name_size": name_size,
        "level_size": level_size,
        "mob_line": rgb(view.color("MobBoxLine_ColorR", "MobBoxLine_ColorG", "MobBoxLine_ColorB", None)),
        "mob_name": rgb(view.color("MobName_fontColorR", "MobName_fontColorG", "MobName_fontColorB", None)),
        "mob_level": rgb(view.color("MobLv_fontColorR", "MobLv_fontColorG", "MobLv_fontColorB", None)),
        "select": rgb(view.color("SelectBox_ColorR", "SelectBox_ColorG", "SelectBox_ColorB", Some("SelectBox_Alpha"))),
        "route": route_centres(view, minimap, screen, texture),
    }))
}
struct WorldMapView<M> {
    pending: Pending,
    texts: WorldTexts,
    minimap: M,
}

impl<M> WorldMapView<M> {
    fn outline(paint: &mut Paint<'_, '_>, (x1, y1, x2, y2): (f32, f32, f32, f32), color: Color) {
        paint.rect(x1, y1, x2 - x1, 1.0, color);
        paint.rect(x1, y2 - 1.0, x2 - x1, 1.0, color);
        paint.rect(x1, y1, 1.0, y2 - y1, color);
        paint.rect(x2 - 1.0, y1, 1.0, y2 - y1, color);
    }

    /// A 1 px line of 1 x 1 rects (the tag to marker line of 0x5BD570).
    fn line(paint: &mut Paint<'_, '_>, from: (f32, f32), to: (f32, f32), color: Color) {
        let steps = (to.0 - from.0).abs().max((to.1 - from.1).abs()).max(1.0) as usize;
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            paint.rect((from.0 + (to.0 - from.0) * t).trunc(), (from.1 + (to.1 - from.1) * t).trunc(), 1.0, 1.0, color);
        }
    }

    /// Centred label with its shadow (0x5BCBA0: shadow at (x + 1, y + 3), text at (x, y + 2)).
    #[allow(clippy::too_many_arguments)]
    fn label<'a>(paint: &mut Paint<'_, 'a>, text: &'a str, centre: f32, y: f32, color: Color, shadow: Color, size: u8) {
        paint.text_sized(text, centre + 1.0, y + 3.0, 0.0, shadow, size, false, true);
        paint.text_sized(text, centre, y + 2.0, 0.0, color, size, false, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn maps<'a>(
        &'a self,
        paint: &mut Paint<'_, 'a>,
        view: &'a WorldView,
        world: &'a World,
        minimap: &'a MinimapState,
        people: &[String],
        screen: (f32, f32),
        texture: (f32, f32),
    ) -> Option<&'a WorldMap> {
        let mut hovered = None;
        let level = font_level(screen.0);
        let mob_line = view.color("MobBoxLine_ColorR", "MobBoxLine_ColorG", "MobBoxLine_ColorB", None);
        let mob_name = view.color("MobName_fontColorR", "MobName_fontColorG", "MobName_fontColorB", None);
        let mob_shadow = view.color("MobName_fontColorRS", "MobName_fontColorGS", "MobName_fontColorBS", None);
        let mob_level = view.color("MobLv_fontColorR", "MobLv_fontColorG", "MobLv_fontColorB", None);
        let mob_level_outline = view.color("MobLv_fontColorRS", "MobLv_fontColorGS", "MobLv_fontColorBS", None);
        let name_size = font_size(view, "MobName_fontSize", level);
        let level_size = font_size(view, "MobLv_fontSize", level);
        // 0x5BCE00 [ebp-0x29]: the labels alternate bottom / top per drawn field, starting at the bottom.
        let mut top = false;
        for entry in world.maps.iter().filter(|entry| entry.group >= 100) {
            let rect = world_rect(entry.rect, screen, texture);
            let (x1, y1, x2, y2) = rect;
            if paint.click(&self.pending, x1, y1, x2 - x1, y2 - y1, input(MinimapInput::WorldMapClick { map: entry.map.clone() }), None) {
                hovered = Some(entry);
            }
            if entry.map == minimap.map {
                Self::outline(paint, rect, CURRENT);
            } else if people.iter().any(|map| *map == entry.map) {
                Self::outline(paint, rect, PEOPLE);
            }
            // Monster mode (0x5BCE00), every row of a field group with a display name (+0x2C): the rounded outline
            // 0xA8E0A0 in MobBoxLine, the name centred (trunc((x1 + x2 - w) * 0.5)) in the MobName size, shadow at
            // (x + 1, y + 1) and (x - 1, y - 1), then the colour; the level (+0x44) bold, outlined 0xA96890 in the MobLv
            // size. Bottom: name y2 - size - 3, level above it at name - lv size - 3; top: name y1 + 3, level below it
            // at name + size + 3.
            if minimap.world_monster && !entry.display.is_empty() {
                paint.outline(x1, y1, x2 - x1, y2 - y1, mob_line);
                let (name_y, level_y) = match top {
                    true => (y1 + 3.0, y1 + 3.0 + f32::from(name_size) + 3.0),
                    false => {
                        let name_y = y2 - f32::from(name_size) - 3.0;
                        (name_y, name_y - f32::from(level_size) - 3.0)
                    }
                };
                top = !top;
                for (offset, color) in [(1.0, mob_shadow), (-1.0, mob_shadow), (0.0, mob_name)] {
                    paint.text_sized(&entry.display, x1 + offset, name_y + offset, x2 - x1, color, name_size, false, true);
                }
                if !entry.level.is_empty() {
                    paint.outlined(&entry.level, x1, level_y, x2 - x1, mob_level, mob_level_outline, level_size, true, true);
                }
            }
        }
        hovered
    }

    /// 0x5BC470 (window manager 0x641768, after the window's own draw): the search marks of the shown world in
    /// insertion order, (x1 + 1, y1 + 1, w - 2, h - 2) filled 0xEEFFFFFF, then the icon art stretched over it; the route
    /// markers 0x5BD810 while navigating (hop maps, then the destination: wv_End.bmp 0xCCFFFFFF with its bottom right
    /// corner at the centre of the destination's inner rect); wv_Select.bmp 0xEEFFFFFF over the selected map (0x5BDB20).
    fn marks(paint: &mut Paint<'_, '_>, view: &WorldView, world: &World, minimap: &MinimapState, screen: (f32, f32), texture: (f32, f32)) {
        let world_index = minimap.world;
        let inner = |map: &str| {
            let (index, entry) = mark_place(view, map)?;
            let (x1, y1, x2, y2) = world_rect(entry.rect, screen, texture);
            (index == world_index).then_some((x1 + 1.0, y1 + 1.0, x2 - x1 - 2.0, y2 - y1 - 2.0))
        };
        for mark in minimap.world_marks.iter().filter(|mark| mark.world == world_index) {
            let Some(entry) = world.maps.iter().find(|entry| entry.map == mark.map) else { continue };
            let (x1, y1, x2, y2) = world_rect(entry.rect, screen, texture);
            let (x, y, w, h) = (x1 + 1.0, y1 + 1.0, x2 - x1 - 2.0, y2 - y1 - 2.0);
            paint.rect(x, y, w, h, MARK_FILL);
            paint.texture_sized(mark_image(mark_icon(mark.value)).and_then(crate::features::minimap::render::texture), x, y, w, h);
        }
        // The route markers 0x5BD810 over the list 0x5DE57D built: the hop maps (the link's map) and the destination.
        // Between each marker and the one before it, both in the shown world, the textured line 0x4D7E70 (wv_Airf2.bmp,
        // 0x99FFFFFF, 5 px either side) joins the centres of their rects (x1 + (x2 - x1) * 0.5, not truncated).
        let route = &minimap.route;
        {
            let stops = route_centres(view, minimap, screen, texture);
            for pair in stops.windows(2) {
                if let (Some(from), Some(to)) = (pair[0], pair[1])
                    && let Some((line, left, top)) = ui_line("worldview_interface\\wv_airf2.bmp", from, to, 5.0, 0x99)
                {
                    let size = line.get_size();
                    let area = paint.area(left, top, size.width as f32, size.height as f32);
                    crate::renderer::LayoutExt::add_texture(paint.layout, area, line, Color::WHITE, false);
                }
            }
        }
        if route.running
            && !route.destination_map.is_empty()
            && let Some((x, y, w, h)) = inner(&route.destination_map)
            && let Some(end) = ui_texture("worldview_interface\\wv_end.bmp")
        {
            let size = end.get_size();
            let (width, height) = (size.width as f32, size.height as f32);
            let (left, top) = ((x + w * 0.5 - width).trunc(), (y + h * 0.5 - height).trunc());
            let area = paint.area(left, top, width, height);
            crate::renderer::LayoutExt::add_texture(paint.layout, area, end, END_TINT, false);
        }
        let selected = game_files().map(|loader| minimap.navi.selection.map(super::super::data::navi_tables(&loader)).to_owned());
        if let Some((index, entry)) = selected.as_deref().filter(|map| !map.is_empty()).and_then(|map| mark_place(view, map))
            && index == world_index
            && let Some(select) = ui_texture("worldview_interface\\wv_select.bmp")
        {
            let (x1, y1, x2, y2) = world_rect(entry.rect, screen, texture);
            let area = paint.area(x1, y1, x2 - x1, y2 - y1);
            crate::renderer::LayoutExt::add_texture(paint.layout, area, select, MARK_FILL, false);
        }
    }
}

impl<M: Path<ClientState, MinimapState>> Element<ClientState> for WorldMapView<M> {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        fill_area(resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let origin = layout_info.area;
        let mut paint = Paint::new(layout, origin);
        paint.scale = 1.0;
        let screen = (origin.width, origin.height);
        let (w, h) = screen;
        let minimap: &'a MinimapState = state.get(&self.minimap);
        let Some(view) = game_files().map(|loader| world_view(&loader)) else { return };
        let Some(world) = view.worlds.get(minimap.world) else { return };

        // Background stretched to (0, 17, W, H - 17), the title bar 0x57AF70(1, "", 0) and the line (0, 16, W, 2).
        let image = world.image.to_lowercase();
        let texture = ui_texture(&image).map_or((1280.0, 1024.0), |texture| {
            let size = texture.get_size();
            (size.width as f32, size.height as f32)
        });
        paint.image_sized(&image, 0.0, 17.0, w, h - 17.0);
        paint.title_bar(&self.pending, w, "", None);
        paint.rect(0.0, 16.0, w, 2.0, LINE);

        // Maps with party members (other than the own character).
        let own_id = state.get(&client_state().entities()).first().map_or(0, |player| player.get_entity_id().0);
        let people: Vec<String> = state
            .get(&client_state().party().members())
            .iter()
            .filter(|member| member.online && member.account_id != own_id)
            .map(|member| member.map_name.trim_end_matches(".gat").to_lowercase())
            .collect();

        let hovered = self.maps(&mut paint, view, world, minimap, &people, screen, texture);

        // Dungeon tags: wv_dunSelect at the tag rect tinted with the dungeon colour (white when hovered), a line from the
        // tag centre to the wv_dunPos marker, the name centred.
        let level = font_level(w);
        let box_color = view.color("DungeonBox_ColorR", "DungeonBox_ColorG", "DungeonBox_ColorB", Some("DungeonBox_Alpha"));
        let font = view.color("Dungeon_FontColorR", "Dungeon_FontColorG", "Dungeon_FontColorB", None);
        let shadow = view.color("Dungeon_FontColorRS", "Dungeon_FontColorGS", "Dungeon_FontColorBS", None);
        let select = view.color("Dungeon_SelectColorR", "Dungeon_SelectColorG", "Dungeon_SelectColorB", None);
        let mut popup_anchor = None;
        for dungeon in &world.dungeons {
            let Some(tag) = world.maps.iter().find(|entry| entry.group == dungeon.group) else { continue };
            let (x1, y1, x2, y2) = world_rect(tag.rect, screen, texture);
            let marker = world_rect(dungeon.rect, screen, texture);
            let mouse = paint.layout.get_mouse_position();
            let (mouse_x, mouse_y) = (mouse.left - origin.left, mouse.top - origin.top);
            let event = input(MinimapInput::WorldDungeonClick {
                group: dungeon.group,
                x: mouse_x,
                y: mouse_y,
            });
            let hovered_tag = paint.click(&self.pending, x1, y1, x2 - x1, y2 - y1, event, None);
            let centre = ((x1 + x2) / 2.0, (y1 + y2) / 2.0);
            Self::line(&mut paint, centre, ((marker.0 + marker.2) / 2.0, (marker.1 + marker.3) / 2.0), box_color);
            paint.image_sized("worldview_interface\\wv_dunpos.bmp", marker.0, marker.1, marker.2 - marker.0, marker.3 - marker.1);
            if let Some(texture) = ui_texture("worldview_interface\\wv_dunselect.bmp") {
                let area = paint.area(x1, y1, x2 - x1, y2 - y1);
                let tint = if hovered_tag { Color::WHITE } else { box_color };
                crate::renderer::LayoutExt::add_texture(paint.layout, area, texture, tint, false);
            }
            let size = font_size(view, "Dungeon_fontSize", level);
            let top = (y1 + y2 - f32::from(size)) / 2.0 - 2.0;
            Self::label(&mut paint, &dungeon.name, centre.0, top, if hovered_tag { select } else { font }, shadow, size);
            // Monster mode (0x5BCE00, group < 100): the dungeon's level text centred at y1 + size + 2 (shadow + 1).
            if minimap.world_monster && !dungeon.level.is_empty() {
                Self::label(&mut paint, &dungeon.level, centre.0, y1 + f32::from(size), font, shadow, size);
            }
            if let Some((group, x, y)) = minimap.world_popup.filter(|(group, ..)| *group == dungeon.group) {
                popup_anchor = Some((group, x, y));
            }
        }

        // Top row: world combo (17, 0) 110 x 18, search edit (131, 0) 200 x 18, NaviSearch (335, 0), the navigation
        // button scroll0down (375, 3), the Monster check box (W - 100, 3) and the close button (W - 18, 0). The combo
        // (0x558510) and the edit (0x52D670) fill their surfaces over the title bar: the border colour, then (1, 1, w - 1,
        // h - 1) in the fill colour. The combo button txtbox_btn_a/b (0x554950) sits at its right edge, the selected name
        // in the static at (2, 3). The edit keeps MSI 2210 at +0xBC but neither draw path shows it (nor do the captures).
        paint.rect(17.0, 0.0, 110.0, 18.0, COMBO_BORDER);
        paint.rect(18.0, 1.0, 108.0, 16.0, COMBO_FILL);
        paint.click(&self.pending, 17.0, 0.0, 110.0, 18.0, input(MinimapInput::WorldCombo), None);
        let combo_art = if paint.hovered(109.0, 0.0, 18.0, 18.0) { "basic_interface\\txtbox_btn_b.bmp" } else { "basic_interface\\txtbox_btn_a.bmp" };
        paint.image(combo_art, 109.0, 0.0);
        paint.text(&world.name, 19.0, 3.0, 88.0, Color::BLACK);
        if minimap.world_search_bar {
            paint.rect(131.0, 0.0, 200.0, 18.0, EDIT_BORDER);
            paint.rect(132.0, 1.0, 198.0, 16.0, COMBO_FILL);
            let search = input(MinimapInput::WorldSearch);
            let hovered_search = paint.click(&self.pending, 335.0, 0.0, 38.0, 18.0, search, Some(&self.texts.search));
            let search_art = if hovered_search { "navigation_interface\\navisearch_b.bmp" } else { "navigation_interface\\navisearch_a.bmp" };
            paint.image(search_art, 335.0, 0.0);
            paint.click(&self.pending, 375.0, 3.0, 13.0, 13.0, input(MinimapInput::ToggleNavigation), None);
            paint.image("scroll0down.bmp", 375.0, 3.0);
        }
        // The Monster check box is 80 x 12 at (W - 100, 3) (exe 0x5C7A13, Resize(80, 12)); the generic 100 x 12 `Paint::checkbox` box
        // reached over the close button (W - 18, 0, 14 x 16) and swallowed its clicks (D32). The close button is added first like the exe (0x5C7977).
        let hovered_close = paint.click(&self.pending, w - 18.0, 0.0, 14.0, 16.0, input(MinimapInput::ToggleWorldMap), Some("ctrl+`"));
        paint.click(&self.pending, w - 100.0, 3.0, 80.0, 12.0, input(MinimapInput::ToggleMonster), Some(""));
        paint.skin(if minimap.world_monster { "checkbox_1" } else { "checkbox_0" }, w - 100.0, 4.0, 10.0, 10.0);
        paint.text(&self.texts.monster, w - 87.0, 3.0, 67.0, Color::BLACK);
        paint.image(if hovered_close { "basic_interface\\world_close_on.bmp" } else { "basic_interface\\world_close_off.bmp" }, w - 18.0, 0.0);

        paint.layout.with_layer(|layout| {
            let mut paint = Paint::new(layout, origin);
            paint.scale = 1.0;
            // Hover preview (0x5BBB00): the select box, map\<rsw>.bmp 130 x 130 at (x2 + 10, y1 + 10) (x1 - 140 past the
            // right edge, clamped), the display name (+3, +3) and the map id (+3, +115), backdrop 0x88000000.
            if let Some(entry) = hovered.filter(|_| minimap.world_popup.is_none() && !minimap.world_combo) {
                let (x1, y1, x2, y2) = world_rect(entry.rect, screen, texture);
                let select = view.color("SelectBox_ColorR", "SelectBox_ColorG", "SelectBox_ColorB", Some("SelectBox_Alpha"));
                paint.rect(x1, y1, x2 - x1, y2 - y1, select);
                let left = if x2 + 10.0 + 130.0 > w { x1 - 140.0 } else { x2 + 10.0 };
                let top = (y1 + 10.0).min(h - 130.0).max(17.0);
                paint.rect(left, top, 130.0, 130.0, BACKDROP);
                paint.image_sized(&format!("map\\{}.bmp", entry.map), left, top, 130.0, 130.0);
                paint.text(&entry.display, left + 3.0, top + 3.0, 127.0, PREVIEW_NAME);
                for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                    paint.text(&entry.map, left + 3.0 + dx, top + 115.0 + dy, 127.0, PREVIEW_OUTLINE);
                }
                paint.text(&entry.map, left + 3.0, top + 115.0, 127.0, Color::WHITE);
            }
            Self::marks(&mut paint, view, world, minimap, screen, texture);
            // The floor popup 0x1A (0x5D22B3): width = the widest floor name at size 14, height min(16 n, 160), at the
            // click + (2, 1), pulled back inside the screen. Its list draw 0x5580B0 is the shared `combo_rows`.
            if let Some((group, mouse_x, mouse_y)) = popup_anchor {
                let floors: Vec<&WorldMap> = world.maps.iter().filter(|entry| entry.group == group).collect();
                let width = floors.iter().map(|floor| width_14(&floor.display)).fold(0.0, f32::max);
                let height = (floors.len() as f32 * ROW).min(160.0);
                let (x, y) = popup_position((mouse_x, mouse_y), (width, height), (w, h));
                let mut chosen = None;
                for (row, floor) in floors.iter().enumerate().take((height / ROW) as usize) {
                    let event = input(MinimapInput::WorldMapClick { map: floor.map.clone() });
                    // ponytail: the selection [+0x94] of the popup list follows the hovered row (its writer is not traced).
                    if paint.click(&self.pending, x, y + row as f32 * ROW, width, ROW, event, None) {
                        chosen = Some(row);
                    }
                }
                let rows: Vec<String> = floors.iter().map(|floor| floor.display.clone()).collect();
                let at = |left: f32, top: f32, width: f32, height: f32| Area {
                    left: origin.left + x + left,
                    top: origin.top + y + top,
                    width,
                    height,
                };
                // Exe size 12 is the 9 px bitmap face.
                components::combo_rows(paint.layout, at, (width, height), &rows, 0, |row| chosen == Some(row), 9);
                components::scroll_bar(paint.layout, |top, height| at(width - 13.0, top, 13.0, height), height, rows.len(), 10, 0);
            }
            // The world combo list.
            if minimap.world_combo {
                let height = view.worlds.len() as f32 * ROW;
                paint.rect(17.0, 18.0, 110.0, height + 2.0, COMBO_BORDER);
                paint.rect(18.0, 19.0, 108.0, height, COMBO_FILL);
                for (index, entry) in view.worlds.iter().enumerate() {
                    let top = 19.0 + index as f32 * ROW;
                    if paint.click(&self.pending, 18.0, top, 108.0, ROW, input(MinimapInput::SelectWorld { index }), None) || index == minimap.world {
                        paint.rect(18.0, top, 108.0, ROW, LIST_CHOSEN);
                    }
                    paint.text(&entry.name, 21.0, top + 2.0, 104.0, Color::BLACK);
                }
            }
        });
    }
}

pub struct WorldMapWindow {
    pub width: f32,
    pub height: f32,
    pub texts: WorldTexts,
}

impl CustomWindow<ClientState> for WorldMapWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::WorldMap)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let design = (self.width, self.height);
        let text = client_state().minimap().world_search();
        let enter = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(input(MinimapInput::WorldSearch));
        let view = WorldMapView {
            pending: Pending::default(),
            texts: self.texts,
            minimap: client_state().minimap(),
        };
        let elements = fixed_layout! {
            width: design.0,
            height: design.1,
            scale: 1.0,
            children: (
                at(0.0, 0.0, design.0, design.1, view),
                // 0x5C1670: the edit (with the search button and scroll0down) moves to (-100, -100) while window 0xCB is
                // open and not minimized.
                at(132.0, 0.0, 198.0, 18.0, either! {
                    selector: client_state().minimap().world_search_bar(),
                    on_true: skin_text_box!(text, DefaultHandler::<_, _, 60>::new(text, enter), WorldSearchField, false, ""),
                    on_false: (),
                }),
            ),
        };
        minimap_window!("World Map", Self::window_class(), recipe::LOADING, design, (elements,))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_geometry() {
        // 0x517970 on a 1280 x 1024 background at 1024 x 768: prontera {812, 587, 870, 643}.
        assert_eq!(world_rect((812, 587, 870, 643), (1024.0, 768.0), (1280.0, 1024.0)), (650.0, 448.0, 696.0, 489.0));
        assert_eq!(font_level(640.0), 0);
        assert_eq!(font_level(800.0), 1);
        assert_eq!(font_level(1024.0), 2);
        assert_eq!(font_level(1280.0), 3);
        // 0x5D22B3: the widest name at size 14; the popup at the click + (2, 1), pulled back inside 1280 x 720.
        assert_eq!(width_14("Ab 1"), 7.0 + 6.0 + 3.0 + 6.0);
        assert_eq!(popup_position((100.0, 50.0), (120.0, 48.0), (1280.0, 720.0)), (102.0, 51.0));
        assert_eq!(popup_position((1200.0, 700.0), (120.0, 48.0), (1280.0, 720.0)), (1160.0, 672.0));
    }

    #[test]
    fn search_marks() {
        let row = |group, map: &str| crate::features::minimap::data::WorldMap {
            group,
            map: map.to_owned(),
            rect: (0, 0, 1, 1),
            display: String::new(),
            level: String::new(),
        };
        let world = |maps| crate::features::minimap::data::World {
            name: String::new(),
            image: String::new(),
            maps,
            dungeons: Vec::new(),
        };
        let view = WorldView {
            worlds: vec![world(vec![row(1, "prontera")]), world(vec![row(100, "prontera"), row(150, "izlude")])],
            info: Default::default(),
        };
        // 0x518797: a row of group < 100 is skipped, the first kept row places the mark; unknown maps add nothing.
        assert_eq!(mark_place(&view, "prontera").map(|(world, _)| world), Some(1));
        let mut marks = Vec::new();
        add_mark(&view, &mut marks, "nowhere", 3);
        add_mark(&view, &mut marks, "prontera", 3);
        assert_eq!(marks, vec![WorldMark { world: 1, map: "prontera".to_owned(), value: 3 }]);
        // 0x518570 merge: 0 keeps, max, 10000 once, a larger count keeps the flag.
        let merged = |values: &[u32]| {
            let mut marks = Vec::new();
            values.iter().for_each(|&value| add_mark(&view, &mut marks, "izlude", value));
            marks[0].value
        };
        assert_eq!(merged(&[3, 0, 2]), 3);
        assert_eq!(merged(&[3, 10000, 10000]), 10003);
        assert_eq!(merged(&[10000, 7, 2]), 10007);
        assert_eq!(merged(&[0, 10000]), 10000);
        // 0x518990 / 0x515660.
        assert_eq!([0, 1, 4, 5, 20, 50, 99, 100, 10000, 10001, 10100].map(mark_icon), [0, 1, 1, 2, 3, 4, 4, 5, 10, 11, 15]);
        let image = |icon| mark_image(icon).map(|path| path.trim_start_matches("유저인터페이스\\worldview_interface\\wv_Sreach"));
        assert_eq!([0, 3, 7, 10, 15, 16].map(image), [Some("Map.bmp"), Some("Mob3.bmp"), Some("NoImage.bmp"), Some("Npc.bmp"), Some("Npc_Mob5.bmp"), None]);
    }
}