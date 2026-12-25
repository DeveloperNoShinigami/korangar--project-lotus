//! Input of the minimap: hotkeys (0x63EAB6 Ctrl+Tab, 0x63E944 Ctrl+`, 0x63F3ED SINGLEMAP_ONOFF, 0x63F220
//! NAVIGATION_ONOFF, 0x63E2FE Tab), the zoom window buttons (SendMsg 0x5A1A10), /minimap (0x781030), /memo, the big
//! minimap (0xA76400 controls, 0xA76B40 memo click), UIChooseWarpWnd (0x59BE96) and the world map (0x5D21A0 / 0x5D9DB0).

use super::geometry;
use super::state::{MemoPoint, MinimapStatePathExt, NavigationTarget};
use super::windows::{BigMapTexts, BigMapWindow, MemoDeleteWindow, MemoField, MemoWindow, WorldMapWindow, ZoomWindow};
use crate::Client;
use crate::graphics::ScreenPosition;
use crate::input::InputEvent;
use crate::interface::windows::{ErrorWindow, WindowClass};
use crate::InterfaceSettingsPathExt;
use crate::state::{ClientStatePathExt, client_state};

#[derive(Clone, Debug)]
pub enum MinimapInput {
    /// Ctrl+Tab (MINIMAP_ONOFF): opaque -> half -> off -> opaque.
    CycleOpacity,
    /// Ctrl+` (MAPWND_ONOFF), the zoom window viewon button (0x1BE) and the world map close (0xC1): the world map 0x8C.
    ToggleWorldMap,
    /// SINGLEMAP_ONOFF, the zoom window mini button (0xB5) and the big minimap close: the big minimap 0x111 (MSI 2767
    /// on an exception map).
    ToggleBigMap,
    /// Zoom window plus (0xD0) / minus (0xD1).
    ZoomIn,
    ZoomOut,
    /// Zoom window object button (0x1BC): the towninfo icons [0xEE8818].
    ToggleInfo,
    /// /minimap: the zoom window buttons [0x11399F0].
    ToggleButtons,
    /// UIChooseWarpWnd: select a row / OK / cancel.
    WarpSelect { row: usize },
    WarpOk,
    WarpCancel,
    /// Big minimap memo button (0x15C): memo mode on.
    MemoMode,
    /// A click on the big minimap map area in memo mode: window point - 6 and the screen mouse.
    MemoClick { x: i32, y: i32, left: f32, top: f32 },
    /// OK / cancel of the memo window (0x112).
    MemoOk,
    MemoCancel,
    /// A memo point button: the delete question (MSI 2751) and its answer.
    MemoPointClick { index: usize },
    MemoDelete { confirm: bool },
    /// Big minimap check boxes 0x161 / 0xBA / 0x16D.
    ToggleQuest,
    ToggleNpc,
    ToggleMember,
    /// Big minimap towninfo / quest button: 0x685BE0(map, 0, 5, 1, x, y, 0x3EA) (0xA77507).
    NavigateTo { x: u16, y: u16 },
    /// NAVIGATION_ONOFF (0x63F220), the navigation close (0xC1) and the world map navigation button (0xC0).
    ToggleNavigation,
    /// World map: Monster check box (0xB8, Tab), the world combo, a combo row, the search (0x139 / Enter), a map rect or
    /// a floor label (0x686020), a dungeon tag (the floor popup 0x1A).
    ToggleMonster,
    WorldCombo,
    SelectWorld { index: usize },
    WorldSearch,
    WorldMapClick { map: String },
    /// A dungeon tag clicked at the window position (x, y): the floor popup 0x1A opens there.
    WorldDungeonClick { group: u32, x: f32, y: f32 },
    /// Window 0xCB and its child windows (SendMsg 0x50FF80).
    Navi(NaviInput),
}

/// The controls of window 0xCB (ids of the SendMsg 0x50FF80 case table) and of the windows it opens.
#[derive(Clone, Debug)]
pub enum NaviInput {
    /// 0xC1 close (+0x94 / +0x98) and the answer of the MSI 2239 box.
    Close,
    CancelAnswer { confirm: bool },
    /// 0xC2 minimize (+0x9C), 0xC0 maximize (+0xA4).
    Minimize,
    Maximize,
    /// 0x14F help (window 0xE5) and its close / scroll.
    Help,
    HelpScroll { delta: isize },
    /// 0xB5 road icon (window 0x132), a pick there (msg 0x28, k 1 .. 8).
    RoadIcon,
    PickIcon { k: u8 },
    /// 0x1B2 road list (window 0x13A).
    RoadList,
    /// 0xB7 Navidata (popup 0x1A) and a file pick (msg 0x27).
    Navidata,
    PickFile { index: usize },
    /// 0x114 back.
    Back,
    /// The combo +0xBC: open / close its list, a pick (msg 0x27).
    Combo,
    PickCombo { index: usize },
    /// 0x139 search (also Enter in the edit, msg 0).
    Search,
    /// 0x148 group list, 0x1B1 entry list: a row picked on mouse down.
    PickGroup { row: usize },
    PickEntry { row: usize },
    /// 0xCD from the "Minimize" box +0xB4 (`service` false) or the "service" box +0xD4.
    Zeny { service: bool },
    /// 0x15A share, a left release on the share map (mode 2, window point).
    Share,
    ShareClick { x: f32, y: f32 },
    /// 0x1A6 find.
    Find,
    /// 0x1EB move: the private airplane window (w4-r23-cash-bank-misc owns it and its 0x0A49 / 0x0A4A packets).
    Move,
    /// The scroll arrows of a list (0 groups, 1 entries, 2 road list).
    Scroll { list: u8, delta: isize },
}

impl Client {
    /// The screen width in interface units.
    pub(crate) fn minimap_screen_width(&self) -> f32 {
        self.minimap_screen().0
    }

    /// The screen size in interface units.
    pub(crate) fn minimap_screen(&self) -> (f32, f32) {
        let size = self.client_state.follow(client_state().window_size());
        let factor = self.client_state.follow(client_state().interface_settings().scaling()).get_factor();
        (size.width / factor, size.height / factor)
    }

    /// MakeWindow 0xE (0x6378B6): Create(128, 140), Move(W-145, 17).
    pub(crate) fn minimap_open_zoom(&mut self) {
        let left = self.minimap_screen_width() - 145.0;
        let tooltips = [2855, 2856, 2857, 2858, 2859].map(|message| self.msg_text(message));
        self.interface
            .open_window_at(ZoomWindow { tooltips }, ScreenPosition { left, top: 17.0 });
    }

    /// MakeWindow 0x111 (0x63ACD8, SendMsg 0x22 with mgr+0x3710 -> 0xA76FAC): the kept place when the 516 x 559 window
    /// fits the screen there (0x623680), else 0x6245A0: (W - 536, 190) and the three check boxes on, even when that does
    /// not fit either (a 720 high screen); with the memo points of the map.
    fn minimap_open_big_map(&mut self) {
        let map = self.client_state.follow(client_state().minimap().map()).clone();
        let texts = BigMapTexts {
            display: super::data::display_name(&self.game_file_loader, &map),
            close: self.msg_text(2741),
            labels: [2742, 2744, 2746].map(|message| self.msg_text(message)),
            label_tips: [2743, 2745, 2747].map(|message| self.msg_text(message)),
            memo: self.msg_text(2748),
            boss: self.msg_text(2749),
            player: self.msg_text(2750),
            quest: self.msg_text(2752),
        };
        self.minimap_load_memo();
        let (width, height) = self.minimap_screen();
        let minimap = self.client_state.follow_mut(client_state().minimap());
        let place = minimap
            .big_place
            .filter(|&(left, top)| geometry::big_place_fits(left, top, width, height))
            .unwrap_or_else(|| {
                (minimap.show_quest, minimap.show_npc, minimap.show_member) = (true, true, true);
                (width - 536.0, 190.0)
            });
        minimap.big_place = Some(place);
        let position = ScreenPosition { left: place.0, top: place.1 };
        self.interface.open_window_at(BigMapWindow { texts }, position);
    }

    /// MakeWindow 0x8C (0x639A3B): full screen at (0, 0), the world of the current map selected (0x5C767F).
    fn minimap_open_world_map(&mut self) {
        let (width, height) = self.minimap_screen();
        let map = self.client_state.follow(client_state().minimap().map()).clone();
        let world = super::windows::world_of(super::data::world_view(&self.game_file_loader), &map);
        let minimap = self.client_state.follow_mut(client_state().minimap());
        minimap.world = world;
        minimap.world_combo = false;
        minimap.world_popup = None;
        let texts = super::windows::WorldTexts {
            monster: self.msg_text(2440),
            search: self.msg_text(2196),
        };
        self.interface.open_window_at(
            WorldMapWindow { width, height, texts },
            super::windows::world_map_position(width, height),
        );
        // 0x5C1670: the search bar shows while window 0xCB is closed or minimized.
        self.world_map_relayout();
    }

    /// The current map is listed in ExceptionMinimapNameTable.txt (0x868580 false).
    fn minimap_exception_map(&self) -> bool {
        let map = self.client_state.follow(client_state().minimap()).map.clone();
        super::data::exception_maps(&self.game_file_loader).contains(&map.to_ascii_lowercase())
    }


    pub(crate) fn handle_minimap_input(&mut self, event: MinimapInput) {
        match event {
            // 0x63EAB6: ARGB -1 -> 0xAAFFFFFF; else window 0xE open -> close; else MakeWindow 0xE and ARGB -1.
            MinimapInput::CycleOpacity => {
                let open = self.interface.is_window_with_class_open(WindowClass::MinimapZoom);
                let minimap = self.client_state.follow_mut(client_state().minimap());
                let (argb, keep_open) = geometry::opacity_step(minimap.argb, open);
                minimap.argb = argb;
                match (open, keep_open) {
                    (true, false) => self.interface.close_window_with_class(WindowClass::MinimapZoom),
                    (false, true) => self.minimap_open_zoom(),
                    _ => {}
                }
            }
            // 0x63E944: close if open, else MakeWindow 0x8C.
            MinimapInput::ToggleWorldMap => match self.interface.is_window_with_class_open(WindowClass::WorldMap) {
                true => self.interface.close_window_with_class(WindowClass::WorldMap),
                false => self.minimap_open_world_map(),
            },
            // 0x63F3ED / 0x5A1A10 0xB5: exception map -> UIMessageBox MSI 2767, else toggle 0x111.
            MinimapInput::ToggleBigMap => {
                if self.minimap_exception_map() {
                    let text = self.msg_text(2767);
                    self.interface.open_window(ErrorWindow::new(text));
                    return;
                }
                match self.interface.is_window_with_class_open(WindowClass::MinimapBig) {
                    // 0x62B6C0 keeps the place of the closed window (mgr+0x3710).
                    true => {
                        let place = self.navi_window_at(WindowClass::MinimapBig);
                        self.client_state.follow_mut(client_state().minimap()).big_place = place.map(|place| (place.left, place.top));
                        self.interface.close_window_with_class(WindowClass::MinimapBig);
                    }
                    false => self.minimap_open_big_map(),
                }
            }
            MinimapInput::ZoomIn => {
                let zoom = self.client_state.follow_mut(client_state().minimap().zoom());
                *zoom = geometry::zoom_in(*zoom);
            }
            MinimapInput::ZoomOut => {
                let zoom = self.client_state.follow_mut(client_state().minimap().zoom());
                *zoom = geometry::zoom_out(*zoom);
            }
            MinimapInput::ToggleInfo => {
                let info = self.client_state.follow_mut(client_state().minimap().show_info());
                *info = !*info;
            }
            // 0x781030: "/minimap" (MSI 2861) is a CmdOnOffOderList command, so the flag [0x11399F0] is the Command List
            // setting "/minimap" and the options command path prints MSI 2862 (on) / 2863 (off) in 0x64FFFF.
            MinimapInput::ToggleButtons => {
                let text = self.msg_text(2861);
                self.input_event_buffer.push(InputEvent::SendMessage { text });
            }
            MinimapInput::WarpSelect { row } => {
                if let Some(list) = self.client_state.follow_mut(client_state().minimap()).warp_list.as_mut()
                    && row < list.names.len()
                {
                    list.selected = Some(row);
                }
            }
            // 0x59BE96: OK sends the selected row's raw name (nothing when none is selected), Cancel sends "cancel"; both
            // close.
            MinimapInput::WarpOk | MinimapInput::WarpCancel => {
                let ok = matches!(event, MinimapInput::WarpOk);
                if let Some(list) = self.client_state.follow_mut(client_state().minimap()).warp_list.take() {
                    let name = match ok {
                        true => list.selected.and_then(|row| list.names.get(row).cloned()),
                        false => Some("cancel".to_owned()),
                    };
                    if let Some(name) = name {
                        let _ = self.networking_system.select_warp_point(list.skill_id, name);
                    }
                }
                self.interface.close_window_with_class(WindowClass::ChooseWarp);
            }
            MinimapInput::MemoMode => {
                *self.client_state.follow_mut(client_state().minimap().memo_mode()) = true;
            }
            // 0xA76B40 / 0x63AD59: memo mode off, MakeWindow 0x112 (250 x 42) at the mouse, the edit starts with MSI 2753.
            MinimapInput::MemoClick { x, y, left, top } => {
                let text = self.msg_text(2753);
                let minimap = self.client_state.follow_mut(client_state().minimap());
                minimap.memo_mode = false;
                minimap.memo_cell = Some((x, y));
                minimap.memo_text = text;
                let title = self.msg_text(2755);
                let ok = self.msg_text(2754);
                self.interface.close_window_with_class(WindowClass::MinimapMemo);
                self.interface.open_window_at(MemoWindow { title, ok }, ScreenPosition { left, top });
                self.interface.focus_element(MemoField);
            }
            MinimapInput::MemoOk => {
                let minimap = self.client_state.follow_mut(client_state().minimap());
                if let Some((x, y)) = minimap.memo_cell.take() {
                    let text = minimap.memo_text.chars().take(20).collect();
                    minimap.memo_points.push(MemoPoint { x, y, text });
                    minimap.memo_points.truncate(20);
                    self.minimap_save_memo();
                    self.minimap_load_memo();
                }
                self.interface.close_window_with_class(WindowClass::MinimapMemo);
            }
            MinimapInput::MemoCancel => {
                self.client_state.follow_mut(client_state().minimap()).memo_cell = None;
                self.interface.close_window_with_class(WindowClass::MinimapMemo);
            }
            MinimapInput::MemoPointClick { index } => {
                self.client_state.follow_mut(client_state().minimap()).memo_delete = Some(index);
                let text = self.msg_text(2751);
                self.interface.close_window_with_class(WindowClass::MinimapMemoDelete);
                self.interface.open_window(MemoDeleteWindow { text });
            }
            // OK rewrites the file without the point.
            MinimapInput::MemoDelete { confirm } => {
                let minimap = self.client_state.follow_mut(client_state().minimap());
                if let Some(index) = minimap.memo_delete.take()
                    && confirm
                    && index < minimap.memo_points.len()
                {
                    minimap.memo_points.remove(index);
                    self.minimap_save_memo();
                }
                self.interface.close_window_with_class(WindowClass::MinimapMemoDelete);
            }
            MinimapInput::ToggleQuest => {
                let value = self.client_state.follow_mut(client_state().minimap().show_quest());
                *value = !*value;
            }
            MinimapInput::ToggleNpc => {
                let value = self.client_state.follow_mut(client_state().minimap().show_npc());
                *value = !*value;
            }
            MinimapInput::ToggleMember => {
                let value = self.client_state.follow_mut(client_state().minimap().show_member());
                *value = !*value;
            }
            MinimapInput::NavigateTo { x, y } => {
                let map = self.client_state.follow(client_state().minimap().map()).clone();
                self.navigation_start(NavigationTarget {
                    kind: 0,
                    flags: 5,
                    hide_window: 1,
                    map_name: map,
                    x,
                    y,
                    monster_id: 0x3EA,
                });
            }
            // 0x63F220: an open window 0xCB gets its close (0xC1), else MakeWindow 0xCB.
            MinimapInput::ToggleNavigation => match self.interface.is_window_with_class_open(WindowClass::Navigation) {
                true => self.handle_navi_input(NaviInput::Close),
                false => self.navigation_open_window(),
            },
            MinimapInput::ToggleMonster => {
                if self.interface.is_window_with_class_open(WindowClass::WorldMap) {
                    let value = self.client_state.follow_mut(client_state().minimap().world_monster());
                    *value = !*value;
                }
            }
            MinimapInput::WorldCombo => {
                let minimap = self.client_state.follow_mut(client_state().minimap());
                minimap.world_combo = !minimap.world_combo;
                minimap.world_popup = None;
            }
            MinimapInput::SelectWorld { index } => {
                let minimap = self.client_state.follow_mut(client_state().minimap());
                minimap.world = index;
                minimap.world_combo = false;
                minimap.world_popup = None;
            }
            // 0x5D9EF2 (0x139 / Enter, a non-empty edit): 0x686020(text, 0, 1), the navigation search without its window,
            // then 0x5DE770 marks the records' maps.
            MinimapInput::WorldSearch => {
                let text = self.client_state.follow(client_state().minimap()).world_search.clone();
                if !text.is_empty() {
                    self.navi_run_search(&text);
                    self.world_marks_refresh();
                }
            }
            // 0x5D23C9 / 0x5D9FD2: the map (rsw without ".rsw") searched by 0x686020(name, 0, 0) with window 0xCB
            // ([0x111F14C] = 0, MakeWindow 0xCB or its 0xC0), group 0 (0x5116C0(0)) and its entry 0 (0x511FA0(0)), then
            // 0x5C1670.
            MinimapInput::WorldMapClick { map } => {
                let minimap = self.client_state.follow_mut(client_state().minimap());
                minimap.world_popup = None;
                minimap.world_combo = false;
                minimap.navi.minimized = false;
                self.navi_run_search(&map);
                match self.interface.is_window_with_class_open(WindowClass::Navigation) {
                    true => self.handle_navi_input(NaviInput::Maximize),
                    false => self.navigation_open_window(),
                }
                self.handle_navi_input(NaviInput::PickGroup { row: 0 });
                self.world_map_relayout();
            }
            MinimapInput::WorldDungeonClick { group, x, y } => {
                let minimap = self.client_state.follow_mut(client_state().minimap());
                minimap.world_combo = false;
                minimap.world_popup = match minimap.world_popup {
                    Some((open, ..)) if open == group => None,
                    _ => Some((group, x, y)),
                };
            }
            MinimapInput::Navi(input) => self.handle_navi_input(input),
        }
    }

    /// Slash command of the minimap: /memo (0x011D). /minimap (MSI 2861, 0x781030) is an ON/OFF command of the options.
    pub(crate) fn minimap_chat_command(&mut self, text: &str) -> bool {
        let command = text.trim();
        if command.eq_ignore_ascii_case("/memo") {
            let _ = self.networking_system.remember_warp_point();
            return true;
        }
        false
    }
}
