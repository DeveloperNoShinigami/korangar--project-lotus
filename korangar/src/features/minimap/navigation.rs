//! Navigation (CNavigation 0x111DEF8): start 0x685BE0, route choice 0x684920 (same map 0x684180 / 0x684650, cross
//! map 0x68C120 / 0x68C480 / 0x678000), evaluate 0x682B90 with the hop pick 0x6879F0, chat lines 0x685410, window
//! 0xCB texts 0x685180 / 0x684FC0 / 0x6852D0, the end check 0x6827F0 / 0x68CA90 and the map change 0x687CC0.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use korangar_networking::MessageColor;
use ragnarok_bytes::{ByteReader, FromBytes};
use ragnarok_formats::map::{GatData, TileFlags};
use ragnarok_formats::version::MapFormatMetadata;
use ragnarok_packets::TilePosition;

use super::data::{self, NaviLink, NaviTables};
use super::exe_table::HelpLine;
use super::input::NaviInput;
use super::navi_list::{self, NaviObject, NaviRecord, QueryWords};
use super::state::{NavigationTarget, Route};
use super::windows::{
    NavigationCancelWindow, NavigationHelpWindow, NavigationIconWindow, NavigationRouteWindow, NavigationTexts, NavigationWindow,
};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::features::party::fill;
use crate::interface::windows::{ErrorWindow, WindowClass};
use crate::loaders::GameFileLoader;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::Traversable;

/// COLORREF 0x62B0FF.
pub const NAVIGATION_COLOR: MessageColor = MessageColor::Rgb { red: 255, green: 176, blue: 98 };

/// 0x685410: the MSI of a result code (-100 .. -92 -> 2294 .. 2302, 0 .. 8 -> 2303 .. 2311, 9 -> 2313, 10 -> 2312,
/// 11 -> 2314; anything else prints "NoMsg.").
pub fn navigation_message(code: i32) -> Option<u32> {
    match code {
        -100..=-92 => Some((2394 + code) as u32),
        0..=8 => Some(2303 + code as u32),
        9 => Some(2313),
        10 => Some(2312),
        11 => Some(2314),
        _ => None,
    }
}

/// 0x7FF390: the 0x08E2 flag (decimal digits: 100 paid NPCs / ships, 10 scrolls, 1 airships) as the option bits of
/// 0x685BE0 (bit 0 -> +0x127C, bit 1 -> +0x127D, bit 2 -> +0x127E).
pub fn route_options(flag: u8) -> u8 {
    let mut bits = u8::from(flag >= 100);
    let mut rest = if flag >= 100 { flag - 100 } else { flag };
    if rest >= 10 {
        bits += 2;
        rest -= 10;
    }
    if rest >= 1 { bits + 4 } else { bits }
}

/// Direction tag of a step (0x6643E0 neighbour blocks 0x6645CB..0x66475D): 0 (0,+1), 1 (-1,+1), 2 (-1,0), 3 (-1,-1),
/// 4 (0,-1), 5 (+1,-1), 6 (+1,0), 7 (+1,+1).
pub fn step_direction(from: (u16, u16), to: (u16, u16)) -> u8 {
    let dx = (i32::from(to.0) - i32::from(from.0)).signum();
    let dy = (i32::from(to.1) - i32::from(from.1)).signum();
    match (dx, dy) {
        (-1, 1) => 1,
        (-1, 0) => 2,
        (-1, -1) => 3,
        (0, -1) => 4,
        (1, -1) => 5,
        (1, 0) => 6,
        (1, 1) => 7,
        _ => 0,
    }
}

/// Route nodes start to goal; node i carries the step from node i - 1 into it (0x664840 writes [node+0x18], the
/// tag of the final parent step). Node 0 has no step (never drawn by 0x686180), 0 here.
pub fn route_nodes(path: &[TilePosition]) -> Vec<(u16, u16, u8)> {
    path.iter()
        .enumerate()
        .map(|(index, cell)| {
            let direction = index
                .checked_sub(1)
                .map_or(0, |previous| step_direction((path[previous].x, path[previous].y), (cell.x, cell.y)));
            (cell.x, cell.y, direction)
        })
        .collect()
}

/// Panel dots (0x684650 with flag 1): s = 126 / max(w, h), the shorter side centred, dot = ((int)(x s + ox),
/// (int)(126 - (y s + oy))), duplicates removed.
/// 0x684C20 / 0x687D20: cell (x, y) of a `width` x `height` map in a `size` square: s = size / max(w, h); the
/// shorter side gets the integer offset (int)((long - short) * 0.5 * s), the other 0; the point is
/// ((int)(x s + ox), (int)((int)size - (y s + oy))).
pub fn panel_point(x: u16, y: u16, width: u16, height: u16, size: f32) -> (i32, i32) {
    let (w, h) = (i32::from(width.max(1)), i32::from(height.max(1)));
    let scale = size / w.max(h) as f32;
    let offset_x = if w < h { ((h - w) as f32 * 0.5 * scale) as i32 } else { 0 };
    let offset_y = if w > h { ((w - h) as f32 * 0.5 * scale) as i32 } else { 0 };
    let x = (f32::from(x) * scale + offset_x as f32) as i32;
    let y = ((size as i32) as f32 - (f32::from(y) * scale + offset_y as f32)) as i32;
    (x, y)
}

pub fn panel_dots(nodes: &[(u16, u16, u8)], width: u16, height: u16) -> Vec<(i32, i32)> {
    let mut dots = Vec::new();
    for &(x, y, _) in nodes {
        let dot = panel_point(x, y, width, height, 126.0);
        if !dots.contains(&dot) {
            dots.push(dot);
        }
    }
    dots
}

/// Walkable 8-direction path over the whole map (0x6643E0 has no 32 cell cap like the walk path finder); diagonal
/// steps need both side cells walkable.
pub fn route_path(map: &impl Traversable, width: u16, height: u16, start: TilePosition, goal: TilePosition) -> Option<Vec<TilePosition>> {
    let (width, height) = (usize::from(width), usize::from(height));
    let index = |cell: TilePosition| usize::from(cell.y) * width + usize::from(cell.x);
    let inside = |x: i32, y: i32| x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height;
    if !inside(i32::from(goal.x), i32::from(goal.y)) || !inside(i32::from(start.x), i32::from(start.y)) || !map.is_walkable(goal) {
        return None;
    }
    let heuristic = |cell: TilePosition| {
        let (dx, dy) = (cell.x.abs_diff(goal.x) as usize, cell.y.abs_diff(goal.y) as usize);
        10 * dx.max(dy) + 4 * dx.min(dy)
    };
    let mut scores = vec![usize::MAX; width * height];
    let mut from = vec![usize::MAX; width * height];
    let mut open = BinaryHeap::new();
    scores[index(start)] = 0;
    open.push(Reverse((heuristic(start), 0usize, start.x, start.y)));
    while let Some(Reverse((_, score, x, y))) = open.pop() {
        let cell = TilePosition { x, y };
        if cell == goal {
            let mut path = vec![goal];
            let mut current = index(goal);
            while current != index(start) {
                current = from[current];
                path.push(TilePosition { x: (current % width) as u16, y: (current / width) as u16 });
            }
            path.reverse();
            return Some(path);
        }
        if score > scores[index(cell)] {
            continue;
        }
        for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let (nx, ny) = (i32::from(x) + dx, i32::from(y) + dy);
            if !inside(nx, ny) {
                continue;
            }
            let next = TilePosition { x: nx as u16, y: ny as u16 };
            let side = |sx: i32, sy: i32| map.is_walkable(TilePosition { x: sx as u16, y: sy as u16 });
            if !map.is_walkable(next) || (dx != 0 && dy != 0 && !(side(nx, i32::from(y)) && side(i32::from(x), ny))) {
                continue;
            }
            let next_score = score + if dx != 0 && dy != 0 { 14 } else { 10 };
            if next_score < scores[index(next)] {
                scores[index(next)] = next_score;
                from[index(next)] = index(cell);
                open.push(Reverse((next_score + heuristic(next), next_score, next.x, next.y)));
            }
        }
    }
    None
}

/// The walkable cells of a map's .gat (the end list of 0x68C480 for a cell on another map).
pub struct GatGrid {
    pub width: u16,
    pub height: u16,
    walkable: Vec<bool>,
}

impl GatGrid {
    pub fn load(loader: &GameFileLoader, map: &str) -> Option<Self> {
        use korangar_loaders::FileLoader;

        let bytes = loader.get(&format!("data\\{map}.gat")).ok()?;
        let mut reader: ByteReader = ByteReader::with_default_metadata::<MapFormatMetadata>(&bytes);
        let gat = GatData::from_bytes(&mut reader).ok()?;
        Some(Self {
            width: gat.map_width as u16,
            height: gat.map_height as u16,
            walkable: gat.tiles.iter().map(|tile| tile.flags.contains(TileFlags::WALKABLE)).collect(),
        })
    }
}

impl Traversable for GatGrid {
    fn is_walkable(&self, position: TilePosition) -> bool {
        position.x < self.width
            && position.y < self.height
            && self.walkable[usize::from(position.y) * usize::from(self.width) + usize::from(position.x)]
    }

    fn is_snipeable(&self, position: TilePosition) -> bool {
        self.is_walkable(position)
    }
}

/// The route option bytes +0x127C (paid NPC / ship links 0xCC), +0x127D (scrolls) and +0x127E (airship links 0xCD).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RouteOptions {
    pub paid: bool,
    pub scroll: bool,
    pub airship: bool,
}

impl RouteOptions {
    /// 0x685BE0: bit 0, bit 1, bit 2 of the option argument.
    pub fn from_bits(bits: u8) -> Self {
        Self {
            paid: bits & 1 != 0,
            scroll: bits & 2 != 0,
            airship: bits & 4 != 0,
        }
    }

    /// The link filter of 0x678000: 0xCC needs +0x127C, 0xCD needs +0x127E; 0xCA / 0xCB need +0x127C and +0x1280
    /// == 2 / 1, and +0x1280 is 0 after every reset (0x683C00), so they never pass.
    fn allows(&self, link: &NaviLink) -> bool {
        match link.kind {
            0xCC => self.paid,
            0xCD => self.airship,
            0xCA | 0xCB => false,
            _ => true,
        }
    }
}

/// 0x678000: the hop list from the start links (`start`: {link, cost}) to the destination map, as a layered search
/// by hop count over the Navi_Distance edges (levels 1 .. 99). Per level, the first entry in list order whose link
/// arrives on `destination` wins (with `any_cell` its cost, else its cost plus its end list cost, links without an end
/// list entry do not count); then every entry's edges add the links not reached yet (a same-level duplicate keeps the
/// lower cost). Returns the links from the first hop to the last and the cost; 0 is no route.
/// Scroll roots (+0x127D, Navi_Scroll) are not added: the client's Navi_Scroll holds only its NULL row.
pub fn hop_search(
    tables: &NaviTables,
    start: &[(usize, u32)],
    end: &[(usize, u32)],
    destination: &str,
    any_cell: bool,
    options: RouteOptions,
) -> (Vec<usize>, u32) {
    let links = &tables.links;
    let mut level: HashMap<usize, u32> = HashMap::new();
    // {parent entry, link, cost}
    let mut entries: Vec<(Option<usize>, usize, u32)> = Vec::new();
    for &(link, cost) in start {
        if options.allows(&links[link]) {
            level.insert(link, 0);
            entries.push((None, link, cost));
        }
    }
    let (mut low, mut high) = (0, entries.len());
    for depth in 1..100 {
        for index in low..high {
            let (_, link, cost) = entries[index];
            if links[link].destination != destination {
                continue;
            }
            let total = match any_cell {
                true => cost,
                false => match end.iter().find(|(end_link, _)| *end_link == link) {
                    Some(&(_, extra)) => cost + extra,
                    None => continue,
                },
            };
            let mut chain = Vec::new();
            let mut current = Some(index);
            while let Some(at) = current {
                chain.push(entries[at].1);
                current = entries[at].0;
            }
            chain.reverse();
            return (chain, total);
        }
        for index in low..high {
            let (_, link, cost) = entries[index];
            for &(child_id, distance) in tables.link_edges.get(&links[link].id).into_iter().flatten() {
                let Some(&child) = tables.link_index.get(&child_id) else { continue };
                match level.get(&child) {
                    Some(&reached) if reached == depth => {
                        if let Some(at) = (high..entries.len()).find(|&at| entries[at].1 == child)
                            && entries[at].2 > cost + distance
                        {
                            entries[at] = (Some(index), child, cost + distance);
                        }
                    }
                    Some(_) => {}
                    None if options.allows(&links[child]) => {
                        level.insert(child, depth);
                        entries.push((Some(index), child, cost + distance));
                    }
                    None => {}
                }
            }
        }
        if entries.len() == high {
            break;
        }
        (low, high) = (high, entries.len());
    }
    (Vec::new(), 0)
}

/// 0x6879F0: the hop to walk to on `map` from `player`. For i = n - 1 .. 1 with hop i on this map: i when hop i - 1
/// arrives on the player cell and `reachable` finds a path to the link of hop i, else (on another arrival cell) i
/// becomes a candidate; then hop 0 on this map; then the candidates in that order. The path of the pick is the route.
pub fn pick_hop<P>(links: &[NaviLink], hops: &[usize], map: &str, player: (u16, u16), mut reachable: impl FnMut(&NaviLink) -> Option<P>) -> Option<(usize, P)> {
    let mut candidates = Vec::new();
    for index in (1..hops.len()).rev() {
        let link = &links[hops[index]];
        if link.map != map {
            continue;
        }
        let previous = &links[hops[index - 1]];
        if (previous.dx, previous.dy) == player {
            if let Some(path) = reachable(link) {
                return Some((index, path));
            }
        } else {
            candidates.push(index);
        }
    }
    let first = &links[*hops.first()?];
    if first.map == map
        && let Some(path) = reachable(first)
    {
        return Some((0, path));
    }
    candidates.into_iter().find_map(|index| reachable(&links[hops[index]]).map(|path| (index, path)))
}

/// 0x685410 with code 5: the line of the hop being walked to (MSI 2316 "Talk to '%s'" with the link name and MSI 2317
/// "Please move to '%s' map" with " %s[ %s ] " (display name, map id) for NPC links 0xC9 .. 0xCC, MSI 2316 and MSI
/// 2319 for the airship 0xCD, MSI 2320 for warps). MSI 2318 is never printed (no reference in the exe).
pub fn hop_lines(tables: &NaviTables, link: &NaviLink, text: impl Fn(u32) -> String) -> Vec<String> {
    let talk = fill(&text(2316), &[&link.name]);
    match link.kind {
        0xC9..=0xCC => match tables.maps.get(&link.destination) {
            Some(map) => vec![talk, fill(&text(2317), &[&format!(" {}[ {} ] ", map.display, link.destination)])],
            None => vec![talk.clone(), talk],
        },
        0xCD => vec![talk, text(2319)],
        _ => vec![text(2320)],
    }
}

/// 0x684920: the target map equals the raw server map name or its resnametable.txt name (lias).
fn same_name(raw: &str, alias: impl Fn(&str) -> String, map: &str) -> bool {
    raw == map || alias(raw) == map
}

fn near(cell: TilePosition, target: (u16, u16), range: u16) -> bool {
    cell.x.abs_diff(target.0) <= range && cell.y.abs_diff(target.1) <= range
}

impl Client {
    /// The chat line of a result code: MSI 2315 "Navigation >: %s" in 0x62B0FF (0x685410, mode 1), plus the hop line of
    /// code 5.
    fn navigation_line(&mut self, code: i32) {
        let text = navigation_message(code).map_or_else(|| "NoMsg.".to_owned(), |message| self.msg_text(message));
        let line = fill(&self.msg_text(2315), &[&text]);
        self.talk_line(line, NAVIGATION_COLOR, ChatChannel::System, 0x08E2);
        let route = &self.client_state.follow(client_state().minimap()).route;
        if code == 5
            && let Some(&link) = route.hop.and_then(|hop| route.hops.get(hop))
        {
            let tables = data::navi_tables(&self.game_file_loader);
            for line in hop_lines(tables, &tables.links[link], |message| self.msg_text(message)) {
                self.talk_line(line, NAVIGATION_COLOR, ChatChannel::System, 0x08E2);
            }
        }
    }

    /// 0x685BE0: checks the target, routes it (0x684920), prints the line; a code >= 0 refreshes window 0xCB or opens
    /// it unless hidden. This is the navigation entry point (0x08E2, quest NAVI links, world map, big minimap).
    pub(crate) fn navigation_start(&mut self, target: NavigationTarget) {
        let tables = data::navi_tables(&self.game_file_loader);
        let map = target.map_name.trim_end_matches(".gat").trim_end_matches(".rsw").to_lowercase();
        // 0x685BE0 (0x685C41..0x685C8A): the target map is looked up raw, then by its resnametable.txt name, which the object takes.
        let map = data::navi_map_name(&self.game_file_loader, &map);
        if target.kind > 4 || map.is_empty() || !tables.maps.contains_key(&map) {
            return;
        }
        let object = match target.kind {
            // 0x67C9F0: an NPC row with exactly this cell.
            2 => tables
                .npcs
                .iter()
                .position(|npc| npc.map == map && npc.x == target.x && npc.y == target.y)
                .map(NaviObject::Npc),
            // 0x67C710: a mob of the map whose key (0x67CB40) is the class id.
            3 => tables
                .mobs
                .iter()
                .position(|mob| mob.map == map && mob.class == u32::from(target.monster_id))
                .map(NaviObject::Mob),
            4 => None,
            _ => Some(NaviObject::Map(map.clone())),
        };
        let Some(object) = object else {
            self.navigation_line(-94);
            return;
        };
        // The route target +0x1124.
        self.client_state.follow_mut(client_state().minimap()).navi.target = NaviRecord {
            kind: i32::from(target.kind),
            object,
            x: i32::from(target.x),
            y: i32::from(target.y),
            name: map.clone(),
        };
        let hide = target.hide_window;
        let (kind, goal, options) = (target.kind, (target.x, target.y), RouteOptions::from_bits(target.flags));
        self.client_state.follow_mut(client_state().minimap()).navigation = Some(target);
        let code = self.navigation_route(kind, map, goal, options);
        self.navigation_line(code);
        if code < 0 {
            return;
        }
        // 0x685E74: G154 = 1, the route view.
        self.client_state.follow_mut(client_state().minimap()).navi.mode = 1;
        // An open window draws the new state itself (the exe's layout 0x50CD60).
        if hide == 0 && !self.interface.is_window_with_class_open(WindowClass::Navigation) {
            self.navigation_open_window();
        }
    }

    /// MakeWindow 0xCB at (W * 0.5 - 136, H * 0.5 - 169) (0x6392C2); OnCreate 0x50D3D0 sets the service box from G174.
    pub(crate) fn navigation_open_window(&mut self) {
        let (width, height) = self.minimap_screen();
        let position = crate::graphics::ScreenPosition {
            left: width * 0.5 - 136.0,
            top: height * 0.5 - 169.0,
        };
        let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
        navi.service_box = navi.zeny;
        self.navi_open_at(position);
    }

    /// 0x686020 / 0x688270: the query (the edit text [0x111F15C]) searched, its records grouped by the combo, an exact
    /// name group moved to the front; the lists start at the top with nothing selected.
    pub(crate) fn navi_run_search(&mut self, text: &str) {
        let words = [2322, 2323, 2324, 2325].map(|message| self.msg_text(message));
        let words = QueryWords {
            prefix: &words[0],
            level: &words[1],
            range: &words[2],
            all: &words[3],
        };
        let tables = data::navi_tables(&self.game_file_loader);
        let records = navi_list::search(tables, text, &words);
        let minimap = self.client_state.follow_mut(client_state().minimap());
        minimap.navi_query = text.to_owned();
        let navi = &mut minimap.navi;
        if let Some(records) = records {
            navi.groups = navi_list::group(tables, &records, navi.combo);
            navi_list::promote_exact(&records, &mut navi.groups, text);
            navi.records = records;
        }
        navi.group = None;
        navi.entry = None;
        navi.group_first = 0;
        navi.entry_first = 0;
        navi.selection = NaviRecord::empty();
    }

    /// 0x5DE770: the marks cleared (0x518850), then one per record with a map (0x683520: the map of the record, the
    /// Navi_Mob count (vt+0x10, word +0xE) of a mob, 10000 for an NPC, else 0) through 0x518570.
    pub(crate) fn world_marks_refresh(&mut self) {
        let tables = data::navi_tables(&self.game_file_loader);
        let view = data::world_view(&self.game_file_loader);
        let minimap = self.client_state.follow_mut(client_state().minimap());
        let mut marks = Vec::new();
        for record in &minimap.navi.records {
            let value = match (&record.object, record.kind) {
                (NaviObject::Mob(index), 3) => tables.mobs[*index].packed >> 16,
                (_, 2) => 10000,
                _ => 0,
            };
            let map = record.map(tables);
            if !map.is_empty() {
                super::windows::add_mark(view, &mut marks, map, value);
            }
        }
        minimap.world_marks = marks;
    }

    /// 0x5C1670: window 0x8C hides its search bar while window 0xCB is open and not minimized.
    pub(crate) fn world_map_relayout(&mut self) {
        let navigation = self.interface.is_window_with_class_open(WindowClass::Navigation);
        let minimap = self.client_state.follow_mut(client_state().minimap());
        minimap.world_search_bar = !navigation || minimap.navi.minimized;
    }

    /// The window 0xCB of the current size (0x50CD60: 134 x 61 minimized, else 272 x 338) at `position`.
    fn navi_open_at(&mut self, position: crate::graphics::ScreenPosition) {
        let minimized = self.client_state.follow(client_state().minimap()).navi.minimized;
        let texts = NavigationTexts::new(|message| self.msg_text(message));
        self.interface.close_window_with_class(WindowClass::Navigation);
        self.interface.open_window_at(NavigationWindow { texts, minimized }, position);
        self.world_map_relayout();
    }

    /// The screen position of an open window.
    pub(super) fn navi_window_at(&self, class: WindowClass) -> Option<crate::graphics::ScreenPosition> {
        self.interface
            .windows_info()
            .into_iter()
            .find(|(open, ..)| *open == Some(class))
            .map(|(_, _, area)| crate::graphics::ScreenPosition { left: area.left, top: area.top })
    }

    /// The player cell, the current map and the map size. The map is the one CNavigation looks up in Navi_Map: the
    /// server's map name ([0x1134388]), or on a miss its resnametable.txt name (0x684180, 0x68C120, 0x682B90): a start
    /// map copy such as `iz_int01` is `iz_int` (`data::navi_map_name`).
    fn navigation_here(&self) -> Option<(TilePosition, String, u16, u16)> {
        let (cell, ..) = self.minimap_player()?;
        let minimap = self.client_state.follow(client_state().minimap());
        let current = data::navi_map_name(&self.game_file_loader, &minimap.map);
        Some((cell, current, minimap.width, minimap.height))
    }

    /// The id test of 0x684180 / 0x682B90 (0x6842C1 / 0x682C82 compare Navi_Map ids): `current` is the Navi_Map name of the
    /// current map (`data::navi_map_name`); the target equals it or the raw server name.
    fn navigation_is_here(&self, current: &str, map: &str) -> bool {
        current == map || self.client_state.follow(client_state().minimap()).map == map
    }

    /// The string test of 0x684920 (0x6849B4..0x684A47): the target equals the raw server name or its 0x501100 name, whether
    /// or not the raw name has a Navi_Map row. It gates only the +-1 cell shortcut (code 11).
    fn navigation_near_here(&self, map: &str) -> bool {
        let raw = &self.client_state.follow(client_state().minimap()).map;
        same_name(raw, |name| data::map_alias(&self.game_file_loader, name), map)
    }

    /// A path on the current map (0x684650 with flag 1).
    fn navigation_path(&self, from: TilePosition, to: (u16, u16)) -> Option<Vec<TilePosition>> {
        let minimap = self.client_state.follow(client_state().minimap());
        let (width, height) = (minimap.width, minimap.height);
        self.map
            .as_ref()
            .and_then(|world| route_path(world.as_ref(), width, height, from, TilePosition { x: to.0, y: to.1 }))
    }

    /// Stores the route and the window texts.
    fn navigation_store(&mut self, route: Route) {
        let lines = self.navigation_texts(&route);
        let minimap = self.client_state.follow_mut(client_state().minimap());
        minimap.route = route;
        minimap.navigation_lines = lines;
    }

    /// Window 0xCB texts: +0x12D0 (0x685180: the display name of the hop's map, else of the destination while
    /// running), +0x12E8 (0x684FC0: "%s %d %d" of the hop link, else of the destination) and +0x1300 (0x6852D0:
    /// "[%s] -> %s %d %d" with MSI 3585, or "[%s] %s" without a cell).
    fn navigation_texts(&self, route: &Route) -> [String; 3] {
        let tables = data::navi_tables(&self.game_file_loader);
        let display = |map: &str| tables.maps.get(map).map(|entry| entry.display.clone()).unwrap_or_default();
        let (goal, map) = (route.destination, route.destination_map.as_str());
        let destination = self.msg_text(3585);
        let hop = route.hop.and_then(|hop| route.hops.get(hop)).map(|&link| &tables.links[link]);
        let (first, second) = match (hop, route.running) {
            (Some(link), _) => (display(&link.map), format!("{} {} {}", link.map, link.x, link.y)),
            (None, true) => (display(map), format!("{map} {} {}", goal.0, goal.1)),
            (None, false) => (String::new(), String::new()),
        };
        let third = match (map.is_empty(), goal.0 > 0) {
            (true, _) => String::new(),
            (false, true) => format!("[{destination}] -> {map} {} {}", goal.0, goal.1),
            (false, false) => format!("[{destination}] {map}"),
        };
        [first, second, third]
    }

    /// 0x684920: the result code and the route of a target on `map`.
    fn navigation_route(&mut self, kind: u8, map: String, goal: (u16, u16), options: RouteOptions) -> i32 {
        let Some((cell, current, width, height)) = self.navigation_here() else { return -95 };
        let mut route = Route {
            destination: goal,
            destination_map: map.clone(),
            same_map: self.navigation_is_here(&current, &map),
            ..Route::default()
        };
        // 0x684920 (0x6849B4..0x684AA2): types 0 / 2 within one cell of the target on the same map (string test) are done (11).
        if matches!(kind, 0 | 2) && self.navigation_near_here(&map) && near(cell, goal, 1) {
            self.navigation_store(route);
            return 11;
        }
        if route.same_map {
            // 0x684180 on the current map; a type 0 / 2 without a path returns -93 and 0x684920 goes on to the link route
            // (0x684ABB: end list, start list, hop search, 0x682B90), as below.
            let code = match kind {
                1 => Some(6),
                3 => Some(8),
                _ => self.navigation_path(cell, goal).map(|path| {
                    route.nodes = route_nodes(&path);
                    route.dots = panel_dots(&route.nodes, width, height);
                    route.arrows = true;
                    route.marker = true;
                    route.end_check = true;
                    route.running = true;
                    if kind == 0 { 9 } else { 7 }
                }),
            };
            if let Some(code) = code {
                self.navigation_store(route);
                return code;
            }
        }

        let tables = data::navi_tables(&self.game_file_loader);
        // 0x68C480: the end list.
        let end: Vec<(usize, u32)> = match kind {
            2 => {
                let npc = tables.npcs.iter().find(|npc| npc.map == map && (npc.x, npc.y) == goal);
                npc.and_then(|npc| tables.npc_edges.get(&npc.id))
                    .into_iter()
                    .flatten()
                    .filter_map(|&(link, distance)| tables.link_index.get(&link).map(|&index| (index, distance)))
                    .collect()
            }
            0 => {
                let grid = GatGrid::load(&self.game_file_loader, &map);
                let target = TilePosition { x: goal.0, y: goal.1 };
                match grid.filter(|grid| grid.is_walkable(target)) {
                    Some(grid) => tables
                        .links
                        .iter()
                        .enumerate()
                        .filter(|(_, link)| link.destination == map)
                        .filter_map(|(index, link)| match (link.dx, link.dy) == goal {
                            true => Some((index, 1)),
                            false => route_path(&grid, grid.width, grid.height, TilePosition { x: link.dx, y: link.dy }, target)
                                .map(|path| (index, path.len() as u32)),
                        })
                        .collect(),
                    None => Vec::new(),
                }
            }
            _ => tables
                .links
                .iter()
                .enumerate()
                .filter(|(_, link)| link.destination == map)
                .map(|(index, _)| (index, 0))
                .collect(),
        };
        if end.is_empty() {
            return -97;
        }
        // 0x68C120: the start list (MSI 2293 on a map without a Navi_Map row).
        if !tables.maps.contains_key(&current) {
            let text = self.msg_text(2293);
            self.interface.open_window(ErrorWindow::new(text));
            return -98;
        }
        let start: Vec<(usize, u32)> = tables
            .links
            .iter()
            .enumerate()
            .filter(|(_, link)| link.map == current)
            .filter_map(|(index, link)| self.navigation_path(cell, (link.x, link.y)).map(|path| (index, path.len() as u32)))
            .collect();
        if start.is_empty() {
            return -98;
        }
        let (hops, cost) = hop_search(tables, &start, &end, &map, kind != 0 && kind != 2, options);
        if cost == 0 {
            return -96;
        }
        route.hops = hops;
        self.navigation_store(route);
        self.navigation_evaluate(kind)
    }

    /// 0x682B90: the route from the player cell: on the destination map types 1 / 3 end (6 / 8, 0x68CA90), the player
    /// on the target ends (11), else the same-map path (9 / 7); otherwise (or without a path) the hop pick 0x6879F0
    /// (4 for a scroll hop, 5) or -96.
    fn navigation_evaluate(&mut self, kind: u8) -> i32 {
        let tables = data::navi_tables(&self.game_file_loader);
        let Some((cell, current, width, height)) = self.navigation_here() else { return -95 };
        let mut route = self.client_state.follow(client_state().minimap()).route.clone();
        route.arrows = false;
        route.end_check = false;
        route.marker = false;
        route.same_map = self.navigation_is_here(&current, &route.destination_map);
        self.navigation_store(route.clone());
        if !tables.maps.contains_key(&current) {
            return -93;
        }
        let goal = route.destination;
        if route.same_map {
            match kind {
                0 | 2 if (cell.x, cell.y) == goal => {
                    self.navigation_reset();
                    return 11;
                }
                0 | 2 => {
                    if let Some(path) = self.navigation_path(cell, goal) {
                        route.hops.clear();
                        route.hop = None;
                        route.nodes = route_nodes(&path);
                        route.dots = panel_dots(&route.nodes, width, height);
                        route.arrows = true;
                        route.end_check = true;
                        route.marker = true;
                        route.running = true;
                        self.navigation_store(route);
                        return if kind == 0 { 9 } else { 7 };
                    }
                }
                _ => {
                    self.navigation_reset();
                    return match kind {
                        1 => 6,
                        3 => 8,
                        _ => -96,
                    };
                }
            }
        }
        let picked = pick_hop(&tables.links, &route.hops, &current, (cell.x, cell.y), |link| {
            self.navigation_path(cell, (link.x, link.y))
        });
        let code = match picked {
            Some((index, path)) => {
                route.hop = Some(index);
                route.nodes = route_nodes(&path);
                route.dots = panel_dots(&route.nodes, width, height);
                route.arrows = true;
                route.running = true;
                5
            }
            // a scroll first hop (type 0x190) is walked without a path; the client has no scroll links
            None => -96,
        };
        self.navigation_store(route);
        code
    }

    /// 0x68CA90: the route ends (0x683C00 clears the path, the hops, +0x115C, +0x117C and +0x1258; the destination
    /// +0x18 .. +0x20 and the marker +0x12B4 stay; window 0xCB goes back to its search state) with MSI 2309 in 0x62B0FF.
    fn navigation_reset(&mut self) {
        let route = self.client_state.follow(client_state().minimap()).route.clone();
        self.navigation_store(Route {
            destination: route.destination,
            destination_map: route.destination_map,
            marker: route.marker,
            same_map: route.same_map,
            ..Route::default()
        });
        // 0x68CAA3: G154 = 0.
        self.client_state.follow_mut(client_state().minimap()).navi.mode = 0;
        let line = self.msg_text(2309);
        self.talk_line(line, NAVIGATION_COLOR, ChatChannel::System, 0x08E2);
    }

    /// 0x687CC0 on a map change: a running route is evaluated again from the new map (0x682B90, line 0x685410 mode 1)
    /// and window 0xCB opens unless it was hidden.
    pub(crate) fn navigation_map_changed(&mut self) {
        let minimap = self.client_state.follow(client_state().minimap());
        let Some(target) = minimap.navigation.clone().filter(|_| minimap.route.running) else {
            return;
        };
        let code = self.navigation_evaluate(target.kind);
        self.navigation_line(code);
        if target.hide_window == 0 && !self.interface.is_window_with_class_open(WindowClass::Navigation) {
            self.navigation_open_window();
        }
    }

    /// 0x6827F0, once per own move message with its destination cell: a same-map route ends when the destination is
    /// within 5 cells of the move target (0x68CA90).
    pub(crate) fn navigation_check_end(&mut self, target: TilePosition) {
        let route = &self.client_state.follow(client_state().minimap()).route;
        if route.running && route.end_check && near(target, route.destination, 5) {
            self.navigation_reset();
        }
    }

    /// Re-paths from the player cell to the last node when no arrow was drawn (0x686180).
    pub(crate) fn navigation_repath(&mut self, cell: TilePosition) {
        let (width, height, last) = {
            let minimap = self.client_state.follow(client_state().minimap());
            (minimap.width, minimap.height, minimap.route.nodes.last().map(|&(x, y, _)| (x, y)))
        };
        let path = last.and_then(|last| self.navigation_path(cell, last));
        let route = &mut self.client_state.follow_mut(client_state().minimap()).route;
        match path {
            Some(path) => {
                route.nodes = route_nodes(&path);
                route.dots = panel_dots(&route.nodes, width, height);
            }
            None => route.arrows = false,
        }
    }

    /// 0x68B660: the panel of the selection: info mode 1, the image (map\<rsw>.bmp for Navi_Map types 5001 / 5005,
    /// collection\불의주문서.bmp for a scroll hop, else Interior.bmp; NoImage.bmp when missing), the info rows
    /// (0x68BBE0) and for an NPC / mob the preview sprite of its job name (npc\ first for an NPC, 몬스터\ first for a
    /// mob) with info mode 2.
    fn navi_refresh(&mut self) {
        use korangar_loaders::FileLoader;

        let tables = data::navi_tables(&self.game_file_loader);
        let selection = self.client_state.follow(client_state().minimap()).navi.selection.clone();
        let rows = navi_list::info_rows(tables, &selection, |message| self.msg_text(message));
        let map = selection.map(tables).to_owned();
        let image = (!map.is_empty()).then(|| match &selection.object {
            NaviObject::Link(index) if tables.links[*index].kind == 400 => "collection\\불의주문서.bmp".to_owned(),
            _ => match tables.maps.get(&map).map(|entry| entry.kind) {
                Some(5001 | 5005) => format!("map\\{map}.bmp"),
                _ => "navigation_interface\\interior.bmp".to_owned(),
            },
        });
        let job = match &selection.object {
            NaviObject::Npc(index) => Some((tables.npcs[*index].job, ["npc", "몬스터"])),
            NaviObject::Mob(index) => Some((tables.mobs[*index].class, ["몬스터", "npc"])),
            _ => None,
        };
        let preview = job.and_then(|(job, folders)| {
            let name = self.library.get::<crate::world::JobIdentity>(ragnarok_packets::JobId(job as u16)).to_string();
            folders
                .iter()
                .map(|folder| format!("{folder}\\{name}"))
                .find(|path| self.game_file_loader.get(&format!("data\\sprite\\{path}.spr")).is_ok())
        });
        let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
        navi.info_mode = if job.is_some() { 2 } else { 1 };
        navi.info = rows;
        navi.image = image;
        navi.preview = preview;
    }

    /// 0x6898D0: the record of the picked group / entry becomes the selection (entry 0 when the entry is bad); bad
    /// indices reset it.
    fn navi_select(&mut self) {
        let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
        let group = navi.group.and_then(|group| navi.groups.get(group));
        let record = group.and_then(|group| group.get(navi.entry.unwrap_or(0)).or(group.first()));
        if record.is_some() && navi.entry.is_none_or(|entry| group.is_some_and(|group| entry >= group.len())) {
            navi.entry = Some(0);
        }
        navi.selection = record.map_or_else(NaviRecord::empty, |&index| navi.records[index].clone());
        self.navi_refresh();
    }

    /// 0x68C880(0x6839B0()): the selection is the route target, or the hop being walked to (type 6).
    fn navi_select_hop(&mut self) {
        let tables = data::navi_tables(&self.game_file_loader);
        let minimap = self.client_state.follow_mut(client_state().minimap());
        let hop = minimap.route.hop.and_then(|hop| minimap.route.hops.get(hop));
        minimap.navi.selection = match hop {
            Some(&link) => NaviRecord {
                kind: 6,
                object: NaviObject::Link(link),
                x: i32::from(tables.links[link].x),
                y: i32::from(tables.links[link].y),
                name: tables.links[link].name.clone(),
            },
            None => minimap.navi.target.clone(),
        };
        self.navi_refresh();
    }

    /// 0x683C00(1): groups, records, target, selection, hops, state, combo, search text and image cleared.
    fn navi_reset(&mut self) {
        let minimap = self.client_state.follow_mut(client_state().minimap());
        let navi = &mut minimap.navi;
        *navi = super::state::NaviUi {
            zeny: navi.zeny,
            icon: navi.icon,
            ..Default::default()
        };
        minimap.navigation = None;
        self.navigation_store(Route::default());
    }

    fn navi_toggle(&mut self, class: WindowClass, open: impl FnOnce(&mut Self)) {
        match self.interface.is_window_with_class_open(class) {
            true => self.interface.close_window_with_class(class),
            false => open(self),
        }
    }

    /// The controls of window 0xCB (0x50FF80) and its child windows.
    pub(crate) fn handle_navi_input(&mut self, input: NaviInput) {
        let running = self.client_state.follow(client_state().minimap()).route.running;
        match input {
            // 0x510738: while navigating the MSI 2239 box; else 0x5107BF: reset and close.
            NaviInput::Close if running => {
                let text = self.msg_text(2239);
                self.interface.close_window_with_class(WindowClass::NavigationCancel);
                self.interface.open_window(NavigationCancelWindow { text });
            }
            NaviInput::Close => {
                self.navi_reset();
                self.interface.close_window_with_class(WindowClass::NavigationRoute);
                self.interface.close_window_with_class(WindowClass::Navigation);
                self.world_map_relayout();
            }
            // OK (0xB3): hidden, G154 = 0, the route cleared (0x682A10), window 0x13A closed; 0xCB stays.
            NaviInput::CancelAnswer { confirm } => {
                self.interface.close_window_with_class(WindowClass::NavigationCancel);
                if confirm {
                    let minimap = self.client_state.follow_mut(client_state().minimap());
                    minimap.navi.mode = 0;
                    if let Some(target) = minimap.navigation.as_mut() {
                        target.hide_window = 1;
                    }
                    self.navigation_store(Route::default());
                    self.interface.close_window_with_class(WindowClass::NavigationRoute);
                }
            }
            NaviInput::Minimize | NaviInput::Maximize => {
                let minimized = matches!(input, NaviInput::Minimize);
                self.client_state.follow_mut(client_state().minimap()).navi.minimized = minimized;
                if let Some(position) = self.navi_window_at(WindowClass::Navigation) {
                    self.navi_open_at(position);
                }
            }
            // 0x63934C: Create(310, 200), Move(100, 100).
            NaviInput::Help => self.navi_toggle(WindowClass::NavigationHelp, |client| {
                client.client_state.follow_mut(client_state().minimap()).navi.help_first = 0;
                let title = client.msg_text(2240);
                let close = client.msg_text(2202);
                let lines = super::exe_table::table()
                    .navi_help_lines
                    .iter()
                    .map(|line| match line {
                        HelpLine::Msi(message) => client.msg_text(*message),
                        HelpLine::Text(text) => text.clone(),
                    })
                    .collect();
                let window = NavigationHelpWindow { title, close, lines };
                client.interface.open_window_at(window, crate::graphics::ScreenPosition { left: 100.0, top: 100.0 });
            }),
            NaviInput::HelpScroll { delta } => {
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                let lines = super::exe_table::table().navi_help_lines.len();
                navi.help_first = navi.help_first.saturating_add_signed(delta).min(lines.saturating_sub(NAVI_HELP_ROWS));
            }
            // 0x6393AE: Create(158, 102), Move(nav.x + 113, nav.y + 211).
            NaviInput::RoadIcon => self.navi_toggle(WindowClass::NavigationIcon, |client| {
                let Some(nav) = client.navi_window_at(WindowClass::Navigation) else { return };
                let window = NavigationIconWindow {
                    title: client.msg_text(3203),
                    close: client.msg_text(3045),
                };
                let position = crate::graphics::ScreenPosition { left: nav.left + 113.0, top: nav.top + 211.0 };
                client.interface.open_window_at(window, position);
            }),
            // 0x511CB0: 1 <= k <= 8.
            NaviInput::PickIcon { k } => {
                if (1..=8).contains(&k) {
                    self.client_state.follow_mut(client_state().minimap()).navi.icon = k;
                }
            }
            // 0x510438: toggle 0x13A, opened only with hops; 0x63942B: Move(nav.x + 272, nav.y), else (472, 200).
            NaviInput::RoadList => {
                if self.interface.is_window_with_class_open(WindowClass::NavigationRoute) {
                    self.interface.close_window_with_class(WindowClass::NavigationRoute);
                } else if !self.client_state.follow(client_state().minimap()).route.hops.is_empty() {
                    let position = self.navi_window_at(WindowClass::Navigation).map_or(
                        crate::graphics::ScreenPosition { left: 472.0, top: 200.0 },
                        |nav| crate::graphics::ScreenPosition { left: nav.left + 272.0, top: nav.top },
                    );
                    let window = NavigationRouteWindow {
                        title: self.msg_text(3204),
                        close: self.msg_text(3045),
                    };
                    self.interface.open_window_at(window, position);
                }
            }
            // 0x510251: the popup closes when open, else lists <client>\Navigationdata\*.txt (none: nothing).
            NaviInput::Navidata => {
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                if navi.files.take().is_some() {
                    return;
                }
                // 0x5056C0: FindFirstFile / FindNextFile "*.txt" order (read_dir is the same call), ".txt" kept.
                let files: Vec<String> = std::fs::read_dir(data::client_folder().join("Navigationdata"))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .filter(|name| name.to_ascii_lowercase().ends_with(".txt"))
                    .collect();
                navi.files = (!files.is_empty()).then_some(files);
                navi.combo_open = false;
            }
            // 0x511270: the file's cells become the records, one group each.
            NaviInput::PickFile { index } => {
                let Some(name) = self
                    .client_state
                    .follow_mut(client_state().minimap())
                    .navi
                    .files
                    .take()
                    .and_then(|files| files.get(index).cloned())
                else {
                    return;
                };
                let text = std::fs::read(data::client_folder().join("Navigationdata").join(name)).unwrap_or_default();
                let text = encoding_rs::EUC_KR.decode(&text).0.into_owned();
                let tables = data::navi_tables(&self.game_file_loader);
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                navi.records = navi_list::parse_navidata(tables, &text);
                navi.groups = (0..navi.records.len()).map(|index| vec![index]).collect();
                navi.group = None;
                navi.entry = None;
                navi.group_first = 0;
                navi.entry_first = 0;
                navi.mode = 0;
                navi.selection = NaviRecord::empty();
                self.navi_refresh();
            }
            // 0x510539.
            NaviInput::Back => {
                let navi = &self.client_state.follow(client_state().minimap()).navi;
                let target = navi.target.object != NaviObject::None;
                let to_route = match (target, navi.mode) {
                    (false, 2) => Some(running),
                    (false, _) => None,
                    (true, 1) => Some(false),
                    (true, 2) => Some(running),
                    (true, _) => Some(true),
                };
                match to_route {
                    Some(true) => {
                        self.client_state.follow_mut(client_state().minimap()).navi.mode = 1;
                        self.navi_select_hop();
                    }
                    Some(false) => {
                        self.client_state.follow_mut(client_state().minimap()).navi.mode = 0;
                        self.navi_select();
                    }
                    None => {}
                }
            }
            NaviInput::Combo => {
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                navi.combo_open = !navi.combo_open;
                navi.files = None;
            }
            // msg 0x27 from the combo: [0x111F158], regroup 0x689AC0, the group list refilled.
            NaviInput::PickCombo { index } => {
                let tables = data::navi_tables(&self.game_file_loader);
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                navi.combo_open = false;
                if index < 4 {
                    navi.combo = index;
                    navi.groups = navi_list::group(tables, &navi.records, index);
                    navi.group = None;
                    navi.entry = None;
                    navi.group_first = 0;
                    navi.entry_first = 0;
                }
            }
            // 0x510120 / 0x688270: an empty edit does nothing.
            NaviInput::Search => {
                let text = self.client_state.follow(client_state().minimap()).navi_query.clone();
                if text.is_empty() {
                    return;
                }
                self.navi_run_search(&text);
                self.client_state.follow_mut(client_state().minimap()).navi.mode = 0;
                self.navi_refresh();
                if self.interface.is_window_with_class_open(WindowClass::WorldMap) {
                    self.world_marks_refresh();
                }
            }
            // 0x510475: the entry list of the group, entry 0 selected.
            NaviInput::PickGroup { row } => {
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                if row < navi.groups.len() {
                    navi.group = Some(row);
                    navi.entry = Some(0);
                    navi.entry_first = 0;
                    self.navi_select();
                }
            }
            // 0x510515 / 0x511FA0.
            NaviInput::PickEntry { row } => {
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                if navi.group.and_then(|group| navi.groups.get(group)).is_some_and(|group| row < group.len()) {
                    navi.entry = Some(row);
                    self.navi_select();
                }
            }
            // 0x5101AF: G174 = the new state of the clicked box (both are id 0xCD).
            NaviInput::Zeny { service } => {
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                let state = match service {
                    true => &mut navi.service_box,
                    false => &mut navi.minimize_box,
                };
                *state = !*state;
                navi.zeny = *state;
            }
            // 0x510620: a map (or empty) selection opens the share map for 5 s of hints; an NPC shares its cell, the
            // others (1000, 1000).
            NaviInput::Share => {
                let tables = data::navi_tables(&self.game_file_loader);
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                let map = navi.selection.map(tables).to_owned();
                if map.is_empty() {
                    return;
                }
                let (x, y) = match navi.selection.kind {
                    ..=1 => {
                        navi.mode = 2;
                        navi.share_until = crate::features::chat::bubble_now_ms().wrapping_add(5000);
                        return;
                    }
                    2 => (navi.selection.x, navi.selection.y),
                    _ => (1000, 1000),
                };
                self.navi_share(navi_list::share_text(&map, x, y));
            }
            // 0x50F320: the cell under the mouse of the share map.
            NaviInput::ShareClick { x, y } => {
                let tables = data::navi_tables(&self.game_file_loader);
                let navi = &self.client_state.follow(client_state().minimap()).navi;
                let map = navi.selection.map(tables).to_owned();
                let size = tables.maps.get(&map).map(|entry| (entry.width, entry.height));
                if navi.mode == 2
                    && let Some((cell_x, cell_y)) = size.and_then(|size| navi_list::share_cell(size, (x, y)))
                {
                    self.navi_share(navi_list::share_text(&map, cell_x, cell_y));
                }
            }
            // 0x51005C: commit (0x68C320), route (0x684920) with the zeny options, the line (0x685410).
            NaviInput::Find => {
                let tables = data::navi_tables(&self.game_file_loader);
                let navi = &self.client_state.follow(client_state().minimap()).navi;
                let selection = navi.selection.clone();
                let options = RouteOptions {
                    paid: navi.zeny,
                    scroll: false,
                    airship: navi.zeny,
                };
                let code = match selection.kind {
                    6 => -92,
                    0..=3 if selection.object != NaviObject::None => {
                        let map = selection.map(tables).to_owned();
                        let monster_id = match &selection.object {
                            NaviObject::Mob(index) => tables.mobs[*index].class as u16,
                            _ => 0,
                        };
                        let (x, y) = match selection.kind {
                            0 | 2 => (selection.x.max(0) as u16, selection.y.max(0) as u16),
                            _ => (0, 0),
                        };
                        let minimap = self.client_state.follow_mut(client_state().minimap());
                        minimap.navi.target = selection.clone();
                        minimap.navigation = Some(NavigationTarget {
                            kind: selection.kind as u8,
                            flags: 0,
                            hide_window: 0,
                            map_name: map.clone(),
                            x,
                            y,
                            monster_id,
                        });
                        self.navigation_route(selection.kind as u8, map, (x, y), options)
                    }
                    _ => -97,
                };
                if code >= 0 {
                    self.client_state.follow_mut(client_state().minimap()).navi.mode = 1;
                    self.navi_select_hop();
                }
                self.navigation_line(code);
            }
            // ponytail: the private airplane window (0x51083F) and its 0x0A49 / 0x0A4A packets belong to
            // w4-r23-cash-bank-misc; the button stays without a window until that package registers it.
            NaviInput::Move => {}
            NaviInput::Scroll { list, delta } => {
                let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                let (first, total, visible) = match list {
                    0 => (&mut navi.group_first, navi.groups.len(), NAVI_GROUP_ROWS),
                    1 => {
                        let total = navi.group.and_then(|group| navi.groups.get(group)).map_or(0, Vec::len);
                        (&mut navi.entry_first, total, NAVI_ENTRY_ROWS)
                    }
                    _ => return,
                };
                *first = first.saturating_add_signed(delta).min(total.saturating_sub(visible));
            }
        }
    }

    /// 0x511DC0: the share text goes into the chat input.
    // ponytail: appended to the chat edit and focused; the exe's focus branches 0x511EB2 .. 0x511F15 are only partly
    // traced (msg 0x99 to the focused edit).
    fn navi_share(&mut self, text: String) {
        use crate::interface::windows::ChatWindowStatePathExt;

        self.client_state.follow_mut(client_state().chat_window().current_text()).push_str(&text);
        self.interface.focus_element(crate::interface::windows::ChatTextBox);
    }
}

/// The rows the help viewer (173 px, 18 px lines) and the two lists (244 / 80 px, 16 px rows) show.
pub const NAVI_HELP_ROWS: usize = 9;
pub const NAVI_GROUP_ROWS: usize = 15;
pub const NAVI_ENTRY_ROWS: usize = 5;

#[cfg(test)]
mod tests {
    use super::*;

    /// 0x684920 string test: the raw name or its resnametable.txt name, with or without a Navi_Map row of the raw name.
    #[test]
    fn near_shortcut_string_test_is_raw_or_alias() {
        let alias = |name: &str| match name {
            "lhz_airport" => "airport".to_owned(),
            "new_1-1" => "new_zone01".to_owned(),
            other => other.to_owned(),
        };
        // own-row map whose alias is another map (lhz_airport -> airport)
        assert!(same_name("lhz_airport", alias, "airport"));
        assert!(same_name("lhz_airport", alias, "lhz_airport"));
        // alias target without a row (new_1-1 -> new_zone01): the +-1 case ends with code 11, no box
        assert!(same_name("new_1-1", alias, "new_zone01"));
        assert!(near(TilePosition { x: 10, y: 10 }, (11, 9), 1));
        assert!(!near(TilePosition { x: 10, y: 10 }, (12, 10), 1));
        assert!(!same_name("prontera", alias, "airport"));
    }

    struct Open(u16, u16);

    impl Traversable for Open {
        fn is_walkable(&self, position: TilePosition) -> bool {
            position.x < self.0 && position.y < self.1 && !(position.x == 5 && position.y < 8)
        }

        fn is_snipeable(&self, position: TilePosition) -> bool {
            self.is_walkable(position)
        }
    }

    #[test]
    fn panel_point_truncates_the_offset() {
        // 300 x 200 in 266: s = 0.8867, oy = (int)44.33 = 44; y 10 -> (int)(266 - 52.87) = 213 (212 with a float offset).
        assert_eq!(panel_point(0, 10, 300, 200, 266.0), (0, 213));
        // 200 x 300: ox = 44 -> (int)(10 s + 44) = 52.
        assert_eq!(panel_point(10, 0, 200, 300, 266.0), (52, 266));
    }

    #[test]
    fn codes_map_to_messages() {
        assert_eq!(navigation_message(-100), Some(2294));
        assert_eq!(navigation_message(-94), Some(2300));
        assert_eq!(navigation_message(-92), Some(2302));
        assert_eq!(navigation_message(4), Some(2307));
        assert_eq!(navigation_message(5), Some(2308));
        assert_eq!(navigation_message(6), Some(2309));
        assert_eq!(navigation_message(9), Some(2313));
        assert_eq!(navigation_message(10), Some(2312));
        assert_eq!(navigation_message(11), Some(2314));
        assert_eq!(navigation_message(12), None);
        assert_eq!(navigation_message(-91), None);
    }

    #[test]
    fn packet_flags_become_option_bits() {
        // 0x7FF390
        assert_eq!(route_options(0), 0);
        assert_eq!(route_options(1), 4);
        assert_eq!(route_options(10), 2);
        assert_eq!(route_options(11), 6);
        assert_eq!(route_options(100), 1);
        assert_eq!(route_options(111), 7);
        assert_eq!(RouteOptions::from_bits(5), RouteOptions { paid: true, scroll: false, airship: true });
    }

    #[test]
    fn long_paths_go_around_walls() {
        let map = Open(100, 100);
        let path = route_path(&map, 100, 100, TilePosition { x: 0, y: 0 }, TilePosition { x: 90, y: 2 }).unwrap();
        assert!(path.len() > 32);
        assert_eq!(path.first(), Some(&TilePosition { x: 0, y: 0 }));
        assert_eq!(path.last(), Some(&TilePosition { x: 90, y: 2 }));
        assert!(path.iter().all(|cell| map.is_walkable(*cell)));
        assert!(route_path(&map, 100, 100, TilePosition { x: 0, y: 0 }, TilePosition { x: 5, y: 1 }).is_none());
        let nodes = route_nodes(&path[..3]);
        assert_eq!(nodes[0].2, 0);
        assert_eq!(nodes[1].2, step_direction((path[0].x, path[0].y), (path[1].x, path[1].y)));
        assert_eq!(nodes[2].2, step_direction((path[1].x, path[1].y), (path[2].x, path[2].y)));
        // 0x6645CB..0x66475D
        let tags: Vec<u8> = [(0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1), (1, 0), (1, 1)]
            .iter()
            .map(|&(dx, dy): &(i32, i32)| step_direction((5, 5), ((5 + dx) as u16, (5 + dy) as u16)))
            .collect();
        assert_eq!(tags, vec![0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(panel_dots(&[(0, 0, 0), (0, 0, 0), (100, 50, 0)], 100, 50), vec![(0, 95), (126, 32)]);
    }

    fn link(map: &str, id: u32, kind: u32, to: &str, at: (u16, u16), arrive: (u16, u16)) -> NaviLink {
        NaviLink {
            map: map.into(),
            id,
            kind,
            name: format!("L{id}"),
            x: at.0,
            y: at.1,
            destination: to.into(),
            dx: arrive.0,
            dy: arrive.1,
        }
    }

    /// a -> b by warp 1 or by a paid ship 2; b -> c by warp 3 (edge 1 -> 3 costs 50, 2 -> 3 costs 5).
    fn tables() -> NaviTables {
        let mut tables = NaviTables::default();
        tables.links = vec![
            link("a", 1, 200, "b", (10, 10), (20, 20)),
            link("a", 2, 0xCC, "b", (12, 10), (30, 30)),
            link("b", 3, 200, "c", (40, 40), (5, 5)),
        ];
        tables.link_index = tables.links.iter().enumerate().map(|(index, link)| (link.id, index)).collect();
        tables.link_edges.insert(1, vec![(3, 50)]);
        tables.link_edges.insert(2, vec![(3, 5)]);
        tables
    }

    #[test]
    fn hop_search_is_layered_by_hop_count() {
        let tables = tables();
        let start = [(0, 7), (1, 3)];
        // the paid ship is filtered without +0x127C
        assert_eq!(hop_search(&tables, &start, &[], "c", true, RouteOptions::default()), (vec![0, 2], 57));
        // with it, both reach link 3 in the same layer: the cheaper parent (2, 3 + 5) replaces 1 (7 + 50)
        let paid = RouteOptions { paid: true, ..RouteOptions::default() };
        assert_eq!(hop_search(&tables, &start, &[], "c", true, paid), (vec![1, 2], 8));
        // the first qualifying entry of a layer wins even when a later one is cheaper
        assert_eq!(hop_search(&tables, &start, &[], "b", true, paid), (vec![0], 7));
        // a cell target needs an end list entry (its cost is added)
        assert_eq!(hop_search(&tables, &start, &[(2, 4)], "c", false, RouteOptions::default()), (vec![0, 2], 61));
        assert_eq!(hop_search(&tables, &start, &[], "c", false, RouteOptions::default()), (vec![], 0));
        assert_eq!(hop_search(&tables, &start, &[], "d", true, paid), (vec![], 0));
    }

    #[test]
    fn hop_pick_follows_the_arrival_cell() {
        let tables = tables();
        let hops = [0, 2];
        let any = |_: &NaviLink| Some(());
        // on map a: hop 0
        assert_eq!(pick_hop(&tables.links, &hops, "a", (1, 1), any).map(|(index, _)| index), Some(0));
        // on map b at the arrival of hop 0: hop 1
        assert_eq!(pick_hop(&tables.links, &hops, "b", (20, 20), any).map(|(index, _)| index), Some(1));
        // on map b elsewhere: hop 1 as a candidate
        assert_eq!(pick_hop(&tables.links, &hops, "b", (2, 2), any).map(|(index, _)| index), Some(1));
        // no path to the hop: none
        assert_eq!(pick_hop(&tables.links, &hops, "b", (20, 20), |_| None::<()>), None);
        assert_eq!(pick_hop(&tables.links, &hops, "c", (5, 5), any), None);
    }

    #[test]
    fn hop_lines_by_link_type() {
        let mut tables = tables();
        tables.maps.insert("b".into(), data::NaviMap {
            display: "Bee".into(),
            kind: 0,
            width: 1,
            height: 1,
        });
        let text = |message: u32| match message {
            2316 => "Talk to '%s'".to_owned(),
            2317 => "Please move to '%s' map".to_owned(),
            other => format!("M{other}"),
        };
        assert_eq!(hop_lines(&tables, &tables.links[0], text), vec!["M2320"]);
        assert_eq!(hop_lines(&tables, &tables.links[1], text), vec!["Talk to 'L2'", "Please move to ' Bee[ b ] ' map"]);
        let airship = link("a", 9, 0xCD, "z", (0, 0), (0, 0));
        assert_eq!(hop_lines(&tables, &airship, text), vec!["Talk to 'L9'", "M2319"]);
        let unknown = link("a", 8, 0xC9, "z", (0, 0), (0, 0));
        assert_eq!(hop_lines(&tables, &unknown, text), vec!["Talk to 'L8'", "Talk to 'L8'"]);
    }
}
