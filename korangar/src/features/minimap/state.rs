use std::collections::BTreeMap;

use korangar_interface::element::StateElement;
use rust_state::RustState;

use super::geometry;
use super::navi_list::{InfoRow, NaviRecord};

/// One 0x0144 entry (0x7A6FFB): map[id] = {x, y, type, colour | 0xFF000000, timeGetTime}.
#[derive(Clone, Debug)]
pub struct CompassMark {
    pub npc_id: u32,
    pub x: u32,
    pub y: u32,
    pub kind: u32,
    pub argb: u32,
    pub start_ms: u32,
}

/// One 0x09C1 entry ([0x11394A8][aid] = {x, y, countdown 0x78}).
#[derive(Clone, Debug)]
pub struct MarkerInfo {
    pub x: i16,
    pub y: i16,
    pub countdown: u32,
}

/// One 0x0446 entry (0x7D03E0, gm+0x1F0[npc] = {x, y, effect, colour}; effect 9999 -> x = y = -1).
#[derive(Clone, Debug)]
pub struct QuestMark {
    pub x: i32,
    pub y: i32,
    pub effect: u16,
    pub color: u16,
}

/// The minimap draw of another map (the MCP comparison with the original captures).
#[derive(Clone, Debug, PartialEq)]
pub struct DrawOverride {
    pub map: String,
    pub width: u16,
    pub height: u16,
    pub x: u16,
    pub y: u16,
    pub direction: u8,
}

/// One search mark (0x518797): world index, the worldview map row (rsw without .rsw) and the value of 0x683520 (the
/// Navi_Mob count, + 10000 once an NPC is in the map).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMark {
    pub world: usize,
    pub map: String,
    pub value: u32,
}

/// The warp list (0x0ABE, UIChooseWarpWnd 0x27). Nothing is selected until a row is clicked (0x59BE96).
#[derive(Clone, Debug, Default)]
pub struct WarpList {
    pub skill_id: u16,
    pub names: Vec<String>,
    pub selected: Option<usize>,
}

/// One memo point of the big minimap memo file (0xA75D60): "x y text".
#[derive(Clone, Debug, PartialEq)]
pub struct MemoPoint {
    pub x: i32,
    pub y: i32,
    pub text: String,
}

/// The 0x08E2 request (CNavigation 0x111DEF8 +0x1124 / +0x10FC).
#[derive(Clone, Debug)]
pub struct NavigationTarget {
    pub kind: u8,
    pub flags: u8,
    pub hide_window: u8,
    pub map_name: String,
    pub x: u16,
    pub y: u16,
    pub monster_id: u16,
}

/// The running route (CNavigation +0x1164 cells, +0x1294 panel dots, +0x18 .. +0x20 destination, +0x1150 hops).
#[derive(Clone, Debug, Default)]
pub struct Route {
    /// Path nodes from the player cell to the walk target (0x684650: the destination, or the link of the current hop),
    /// with the direction of each node.
    pub nodes: Vec<(u16, u16, u8)>,
    /// The destination cell (+0x1C / +0x20) and its map (+0x18); the marker draws while `marker` (+0x12B4) holds.
    pub destination: (u16, u16),
    pub destination_map: String,
    pub marker: bool,
    /// Arrows draw while +0x117C holds.
    pub arrows: bool,
    /// +0x115C: a same-map route to the destination; the end check 0x6827F0 runs only then.
    pub end_check: bool,
    /// Panel dots of window 0xCB (126 based, 0x684650 with flag 1).
    pub dots: Vec<(i32, i32)>,
    /// The destination map is the current map.
    pub same_map: bool,
    /// [+0x1258] == 2: a route is running (re-evaluated on every map change, 0x687CC0).
    pub running: bool,
    /// +0x1150: the hop list of 0x678000, Navi_Link indices from the first hop to the last.
    pub hops: Vec<usize>,
    /// +0x1160: the hop being walked to (0x6879F0).
    pub hop: Option<usize>,
}

/// Window 0xCB and the CNavigation search fields (globals 0x111F14C .. 0x111F1C4).
#[derive(Clone, Debug)]
pub struct NaviUi {
    /// G154 [0x111F154]: 0 search list, 1 route view, 2 share map.
    pub mode: u8,
    /// G14C [0x111F14C]: the 134 x 61 window.
    pub minimized: bool,
    /// G174 [0x111F174]: zeny routes (paid NPCs and airships); the "Minimize" and "service" check boxes both write it
    /// (one id 0xCD) and draw their own states.
    pub zeny: bool,
    pub minimize_box: bool,
    pub service_box: bool,
    /// G1C4 [0x111F1C4]: the road icon set 1 .. 8 (ctor 0x680740).
    pub icon: u8,
    /// [0x111F158]: combo 0 All, 1 Map, 2 Npc, 3 Mob, and its list.
    pub combo: usize,
    pub combo_open: bool,
    pub records: Vec<NaviRecord>,
    pub groups: Vec<Vec<usize>>,
    /// [0x111F1BC] / [0x111F1C0].
    pub group: Option<usize>,
    pub entry: Option<usize>,
    /// The selection +0x10FC and the route target +0x1124.
    pub selection: NaviRecord,
    pub target: NaviRecord,
    /// [wnd+0xF8]: the share hint shows until this time (ms).
    pub share_until: u32,
    /// The first rows of the two lists and of the help viewer.
    pub group_first: usize,
    pub entry_first: usize,
    pub help_first: usize,
    /// The Navidata popup 0x1A: the file names of `<client>\Navigationdata\*.txt`.
    pub files: Option<Vec<String>>,
    /// [0x111F17C] and the info rows [0x111F1A0].
    pub info_mode: u8,
    pub info: Vec<InfoRow>,
    /// The panel image [0x111F180] (below `유저인터페이스\`) and the preview sprite of the selection (spr / act path
    /// without extension).
    pub image: Option<String>,
    pub preview: Option<String>,
}

impl Default for NaviUi {
    fn default() -> Self {
        Self {
            mode: 0,
            minimized: false,
            zeny: false,
            minimize_box: false,
            service_box: false,
            icon: 1,
            combo: 0,
            combo_open: false,
            records: Vec::new(),
            groups: Vec::new(),
            group: None,
            entry: None,
            selection: NaviRecord::empty(),
            target: NaviRecord::empty(),
            share_until: 0,
            group_first: 0,
            entry_first: 0,
            help_first: 0,
            files: None,
            info_mode: 0,
            info: Vec::new(),
            image: None,
            preview: None,
        }
    }
}

/// The map-name banner of the last map change (0x9293E0 / 0x9285E0).
#[derive(Clone, Debug)]
pub struct Banner {
    pub background: String,
    pub main_title: String,
    pub sub_title: String,
    pub start_ms: u32,
}

/// Minimap state (CGameMode minimap fields, UIWindowMgr +0x4C zoom / +0x58 ARGB, the marker lists, CNavigation, the
/// world map 0x8C).
#[derive(RustState, StateElement)]
pub struct MinimapState {
    /// Rsw name without extension (the texture `map\<map>.bmp`, 0x778039).
    pub map: String,
    /// Map size in cells (world +0x110 / +0x114).
    pub width: u16,
    pub height: u16,
    /// M_MINIMAPARGB [0xEE8820].
    pub argb: u32,
    /// [0xEE8814].
    #[hidden_element]
    pub zoom: f32,
    /// [0xEE8818]: towninfo icons (zoom window object button 0x1BC), on by default (0x627ED2).
    pub show_info: bool,
    #[hidden_element]
    pub compass: BTreeMap<u8, CompassMark>,
    #[hidden_element]
    pub markers: BTreeMap<u32, MarkerInfo>,
    #[hidden_element]
    pub quest_marks: BTreeMap<u32, QuestMark>,
    /// Boss position gm+0x5E0 / +0x5E4 (-1 = none).
    #[hidden_element]
    pub boss: Option<(u32, u32)>,
    #[hidden_element]
    pub warp_list: Option<WarpList>,
    #[hidden_element]
    pub navigation: Option<NavigationTarget>,
    #[hidden_element]
    pub route: Route,
    /// Window 0xCB texts (+0x12D0 / +0x12E8 / +0x1300).
    #[hidden_element]
    pub navigation_lines: [String; 3],
    /// The search edit of window 0xCB (+0xC0, id 0x1FC); [0x111F15C] keeps the text of the last search in `navi`.
    pub navi_query: String,
    #[hidden_element]
    pub navi: NaviUi,
    #[hidden_element]
    pub banner: Option<Banner>,
    /// `kg_minimap banner_hold`: keeps the banner at this age (ms; 0 full alpha), so a slow test still sees the one of
    /// the map entry.
    pub banner_hold: Option<u32>,
    /// Big minimap check boxes SHOWQUEST / SHOWNPC / SHOWMEMBER (mgr +0x3728 / +0x372C / +0x3730, default 1).
    pub show_quest: bool,
    pub show_npc: bool,
    pub show_member: bool,
    /// Big minimap memo mode [+0xF8] (memo_ready pressed, waiting for a click on the map).
    pub memo_mode: bool,
    #[hidden_element]
    pub memo_points: Vec<MemoPoint>,
    /// The memo input window (0x112): its cell and text.
    #[hidden_element]
    pub memo_cell: Option<(i32, i32)>,
    pub memo_text: String,
    /// The memo point whose delete question (MSI 2751) is open.
    #[hidden_element]
    pub memo_delete: Option<usize>,
    /// World map 0x8C: selected world (mgr+0x6C), Monster check box [+0xC0], search text.
    pub world: usize,
    pub world_monster: bool,
    pub world_search: String,
    /// The world combo list is open.
    pub world_combo: bool,
    /// The dungeon floor popup 0x1A: dungeon id and its anchor (screen units of the window).
    #[hidden_element]
    pub world_popup: Option<(u32, f32, f32)>,
    /// The search marks of the world object 0xEE5E88 vector B (0x518570), in insertion order.
    #[hidden_element]
    pub world_marks: Vec<WorldMark>,
    /// 0x5C1670: the search bar of window 0x8C is shown (window 0xCB closed or minimized).
    pub world_search_bar: bool,
    /// Test hook (MCP kg_minimap draw): the small minimap drawn for another map, size, cell and direction.
    #[hidden_element]
    pub draw_override: Option<DrawOverride>,
    /// mgr+0x3710: the place of window 0x111 when it was last closed.
    #[hidden_element]
    pub big_place: Option<(f32, f32)>,
}

impl Default for MinimapState {
    fn default() -> Self {
        Self {
            map: String::new(),
            width: 0,
            height: 0,
            argb: geometry::HALF,
            zoom: geometry::ZOOM_MIN,
            show_info: true,
            compass: BTreeMap::new(),
            markers: BTreeMap::new(),
            quest_marks: BTreeMap::new(),
            boss: None,
            warp_list: None,
            navigation: None,
            route: Route::default(),
            navigation_lines: Default::default(),
            navi_query: String::new(),
            navi: NaviUi::default(),
            banner: None,
            banner_hold: None,
            show_quest: true,
            show_npc: true,
            show_member: true,
            memo_mode: false,
            memo_points: Vec::new(),
            memo_cell: None,
            memo_text: String::new(),
            memo_delete: None,
            world: 0,
            world_monster: false,
            world_search: String::new(),
            world_combo: false,
            world_popup: None,
            world_marks: Vec::new(),
            world_search_bar: true,
            draw_override: None,
            big_place: None,
        }
    }
}
