//! MCP tools of the minimap (`kg_minimap`, `kg_navigate`, `kg_memo`) and the main-thread side of their operations.
//! Window controls queue the input event of the matching control; navigation starts CNavigation like the big
//! minimap buttons and the 0x08E2 packet do.

use serde_json::{Value, json};

use super::super::Op;
use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::features::minimap::{MinimapInput, MinimapStatePathExt, NaviInput, data};
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

#[derive(Debug)]
pub enum MinimapOp {
    State,
    Input(MinimapInput),
    /// kind 0 cell, 1 map, 2 npc, 3 mob (0x685BE0).
    Navigate { kind: u8, map: Option<String>, name: Option<String>, x: u16, y: u16, monster_id: u16 },
    /// /memo (0x011D).
    Remember,
    /// Big minimap memo point at a cell with a text (memo button, map click, typed text, OK).
    AddMemo { x: i32, y: i32, text: String },
    /// Keeps the map-name banner at an age (on: 0 ms, full alpha; fade: 5128 ms, alpha 127) or lets it run out (off).
    BannerHold(Option<u32>),
    /// The banner of another map over the current scene (a screenshot of a banner the test cannot warp to).
    BannerShow(String),
    /// A control of the navigation window 0xCB, after typing `query` into its edit.
    Navi { input: NaviInput, query: Option<String> },
    /// The small minimap drawn for another map, size, cell and direction (none: the own map again).
    Draw(Option<crate::features::minimap::DrawOverride>),
    /// Test hook of the marker depth write: 0 off, 1 marker pinned and lifted, 2 also the probe quad.
    GroundProbe(u8),
}

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_minimap",
        title: "Minimap",
        description: "Minimap, big minimap and world map. action: state (default: windows, zoom, opacity, 0x09C1 markers, 0x0144 \
                      compass, quest marks, route, banner, memo points, warp list) | zoom (value in/out) | opacity (Ctrl+Tab) | \
                      markers (the marker lists) | big (the big minimap) | world (Ctrl+`) | info (object button) | buttons \
                      (/minimap) | quest / npc / member (big minimap check boxes) | monster (world map Tab) | navigation \
                      (the navigation window) | banner_hold (value on: the map-name banner stays at full alpha until off; fade: at alpha 127, \
                      for screenshots of a slow client; it shows only banners that a map entry made) | navi (a control of \
                      the navigation window: input close / cancel_ok / cancel_no / minimize / maximize / help / road_icon / \
                      pick_icon (index 1..8) / road_list / navidata / pick_file (index) / back / combo / pick_combo (index) / \
                      search (query: the edit text first) / group (index) / entry (index) / zeny / service / share / find / \
                      move) | draw (test hook: the small minimap of map / width / height at the cell x, y with direction; \
                      without map the own map again) | ground_probe (test hook, value pin: \
                      the destination marker at frame 1, lifted 2 units toward the camera; on: also a green probe quad 1 unit \
                      under it that sorts after it; off).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["state", "zoom", "opacity", "markers", "big", "world", "info", "buttons", "quest", "npc", "member", "monster", "navigation", "banner_hold", "banner", "navi", "draw", "ground_probe"] },
                "value": { "type": "string", "enum": ["in", "out", "on", "off", "fade", "pin"], "description": "zoom: in or out. banner_hold: on, fade (held at 5128 ms, alpha 127) or off. ground_probe: pin, on or off." },
                "input": { "type": "string", "description": "navi: the control." },
                "index": { "type": "integer", "description": "navi: the row, file, combo item or icon." },
                "query": { "type": "string", "description": "navi search: the edit text." },
                "map": { "type": "string", "description": "draw: the map." },
                "width": { "type": "integer" },
                "height": { "type": "integer" },
                "x": { "type": "integer" },
                "y": { "type": "integer" },
                "direction": { "type": "integer", "description": "draw: 0..7." }
            }})
        },
    },
    ToolSpec {
        name: "kg_navigate",
        title: "Navigation",
        description: "Starts the navigation like the big minimap / world map / 0x08E2 do. target: npc (name on the map, or x/y of \
                      its Navi_Npc row) | mob (monster_id) | map (map name) | cell (x, y on the current map). map defaults to \
                      the current map. Returns the route and the navigation lines.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "target": { "type": "string", "enum": ["npc", "mob", "map", "cell"] },
                "map": { "type": "string" },
                "name": { "type": "string", "description": "npc: part of the NPC name (Navi_Npc)." },
                "x": { "type": "integer" },
                "y": { "type": "integer" },
                "monster_id": { "type": "integer" }
            }, "required": ["target"] })
        },
    },
    ToolSpec {
        name: "kg_memo",
        title: "Memo and warp points",
        description: "action: memo (/memo, 0x011D) | memo_mode (the big minimap memo button, for screens where it is below the \
                      bottom edge) | add (big minimap memo point at x, y with text) | delete (index: the memo point button, \
                      opens the delete question) | delete_ok | delete_cancel | warp_select (row) | warp_ok | warp_cancel (UIChooseWarpWnd).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["memo", "memo_mode", "add", "delete", "delete_ok", "delete_cancel", "warp_select", "warp_ok", "warp_cancel"] },
                "x": { "type": "integer" },
                "y": { "type": "integer" },
                "text": { "type": "string" },
                "index": { "type": "integer" },
                "row": { "type": "integer" }
            }})
        },
    },
];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    let op = || -> Result<MinimapOp, String> {
        let int = |key: &str| -> Result<i64, String> { args.int(key)?.ok_or(format!("{key} is required")) };
        Ok(match name {
            "kg_minimap" => match args.string("action").as_deref().unwrap_or("state") {
                "state" | "markers" => MinimapOp::State,
                "zoom" => MinimapOp::Input(match args.string("value").as_deref() {
                    Some("out") => MinimapInput::ZoomOut,
                    _ => MinimapInput::ZoomIn,
                }),
                "opacity" => MinimapOp::Input(MinimapInput::CycleOpacity),
                "big" => MinimapOp::Input(MinimapInput::ToggleBigMap),
                "world" => MinimapOp::Input(MinimapInput::ToggleWorldMap),
                "info" => MinimapOp::Input(MinimapInput::ToggleInfo),
                "buttons" => MinimapOp::Input(MinimapInput::ToggleButtons),
                "quest" => MinimapOp::Input(MinimapInput::ToggleQuest),
                "npc" => MinimapOp::Input(MinimapInput::ToggleNpc),
                "member" => MinimapOp::Input(MinimapInput::ToggleMember),
                "monster" => MinimapOp::Input(MinimapInput::ToggleMonster),
                "navigation" => MinimapOp::Input(MinimapInput::ToggleNavigation),
                "banner" => MinimapOp::BannerShow(args.string("map").ok_or("banner needs map")?),
                "banner_hold" => MinimapOp::BannerHold(match args.string("value").as_deref() {
                    Some("on") => Some(0),
                    Some("fade") => Some(5128),
                    _ => None,
                }),
                "navi" => {
                    let index = || int("index").map(|index| index as usize);
                    MinimapOp::Navi {
                        input: match args.string("input").as_deref().unwrap_or_default() {
                            "close" => NaviInput::Close,
                            "cancel_ok" => NaviInput::CancelAnswer { confirm: true },
                            "cancel_no" => NaviInput::CancelAnswer { confirm: false },
                            "minimize" => NaviInput::Minimize,
                            "maximize" => NaviInput::Maximize,
                            "help" => NaviInput::Help,
                            "road_icon" => NaviInput::RoadIcon,
                            "pick_icon" => NaviInput::PickIcon { k: index()? as u8 },
                            "road_list" => NaviInput::RoadList,
                            "navidata" => NaviInput::Navidata,
                            "pick_file" => NaviInput::PickFile { index: index()? },
                            "back" => NaviInput::Back,
                            "combo" => NaviInput::Combo,
                            "pick_combo" => NaviInput::PickCombo { index: index()? },
                            "search" => NaviInput::Search,
                            "group" => NaviInput::PickGroup { row: index()? },
                            "entry" => NaviInput::PickEntry { row: index()? },
                            "zeny" => NaviInput::Zeny { service: false },
                            "service" => NaviInput::Zeny { service: true },
                            "share" => NaviInput::Share,
                            "find" => NaviInput::Find,
                            "move" => NaviInput::Move,
                            other => return Err(format!("Unknown navi input '{other}'.")),
                        },
                        query: args.string("query"),
                    }
                }
                "draw" => MinimapOp::Draw(match args.string("map") {
                    Some(map) => Some(crate::features::minimap::DrawOverride {
                        map,
                        width: int("width")? as u16,
                        height: int("height")? as u16,
                        x: int("x")? as u16,
                        y: int("y")? as u16,
                        direction: args.int("direction")?.unwrap_or(0) as u8,
                    }),
                    None => None,
                }),
                "ground_probe" => MinimapOp::GroundProbe(match args.string("value").as_deref() {
                    Some("pin") => 1,
                    Some("on") => 2,
                    _ => 0,
                }),
                other => return Err(format!("Unknown action '{other}'.")),
            },
            "kg_navigate" => MinimapOp::Navigate {
                kind: match args.string("target").as_deref() {
                    Some("cell") => 0,
                    Some("map") => 1,
                    Some("npc") => 2,
                    Some("mob") => 3,
                    _ => return Err("target must be npc, mob, map or cell".to_owned()),
                },
                map: args.string("map"),
                name: args.string("name"),
                x: args.int("x")?.unwrap_or(0) as u16,
                y: args.int("y")?.unwrap_or(0) as u16,
                monster_id: args.int("monster_id")?.unwrap_or(0) as u16,
            },
            "kg_memo" => match args.string("action").as_deref().unwrap_or("memo") {
                "memo" => MinimapOp::Remember,
                "memo_mode" => MinimapOp::Input(MinimapInput::MemoMode),
                "add" => MinimapOp::AddMemo {
                    x: int("x")? as i32,
                    y: int("y")? as i32,
                    text: args.string("text").unwrap_or_default(),
                },
                "delete" => MinimapOp::Input(MinimapInput::MemoPointClick { index: int("index")? as usize }),
                "delete_ok" => MinimapOp::Input(MinimapInput::MemoDelete { confirm: true }),
                "delete_cancel" => MinimapOp::Input(MinimapInput::MemoDelete { confirm: false }),
                "warp_select" => MinimapOp::Input(MinimapInput::WarpSelect { row: int("row")? as usize }),
                "warp_ok" => MinimapOp::Input(MinimapInput::WarpOk),
                "warp_cancel" => MinimapOp::Input(MinimapInput::WarpCancel),
                other => return Err(format!("Unknown action '{other}'.")),
            },
            _ => return Err(String::new()),
        })
    };
    if !matches!(name, "kg_minimap" | "kg_navigate" | "kg_memo") {
        return None;
    }
    Some(op().and_then(|op| call_json(context, Op::Minimap(op)).map(ToolResult::json)))
}

impl Client {
    pub(crate) fn mcp_minimap_json(&self) -> Value {
        let minimap = self.client_state.follow(client_state().minimap());
        let open = |class: WindowClass| self.interface.is_window_with_class_open(class);
        let screen_size: crate::graphics::ScreenSize = self.graphics_engine.get_window_size().into();
        let player = self.minimap_player().map(|(cell, direction, _)| {
            let angle = crate::features::minimap::geometry::arrow_angle(crate::features::minimap::geometry::roty(direction));
            json!({ "x": cell.x, "y": cell.y, "direction": direction, "arrow_angle": angle })
        });
        json!({
            "map": minimap.map,
            "size": [minimap.width, minimap.height],
            "player": player,
            "windows": {
                "zoom": open(WindowClass::MinimapZoom),
                "big": open(WindowClass::MinimapBig),
                "memo": open(WindowClass::MinimapMemo),
                "memo_delete": open(WindowClass::MinimapMemoDelete),
                "choose_warp": open(WindowClass::ChooseWarp),
                "world": open(WindowClass::WorldMap),
                "navigation": open(WindowClass::Navigation),
            },
            "argb": format!("{:08X}", minimap.argb),
            "zoom": minimap.zoom,
            "show_info": minimap.show_info,
            "show_buttons": self.client_state.follow(client_state().game_settings()).command("/minimap"),
            "markers": minimap.markers.iter().map(|(id, marker)| json!({ "account_id": id, "x": marker.x, "y": marker.y, "countdown": marker.countdown })).collect::<Vec<_>>(),
            "compass": minimap.compass.iter().map(|(id, mark)| json!({ "id": id, "npc_id": mark.npc_id, "x": mark.x, "y": mark.y, "kind": mark.kind, "argb": format!("{:08X}", mark.argb) })).collect::<Vec<_>>(),
            "quest_marks": minimap.quest_marks.iter().map(|(id, mark)| json!({ "npc": id, "x": mark.x, "y": mark.y, "effect": mark.effect, "color": mark.color })).collect::<Vec<_>>(),
            "boss": minimap.boss,
            "navigation": minimap.navigation.as_ref().map(|target| json!({ "kind": target.kind, "map": target.map_name, "x": target.x, "y": target.y })),
            "route": {
                "nodes": minimap.route.nodes.len(),
                "first": minimap.route.nodes.first(),
                "last": minimap.route.nodes.last(),
                "destination": minimap.route.destination,
                "destination_map": minimap.route.destination_map,
                "arrows": minimap.route.arrows,
                "marker": minimap.route.marker,
                "same_map": minimap.route.same_map,
                "dots": minimap.route.dots.len(),
                "hops": minimap.route.hops.len(),
                "running": minimap.route.running,
            },
            "navigation_lines": minimap.navigation_lines,
            "ground_quads": self.minimap_ground_quad_list().iter().map(|(art, quad)| {
                // the corners as the ground quad pass draws them: moved by depth_offset along the view axis
                let (view, _) = crate::world::Camera::view_projection_matrices(&self.player_camera);
                let offset = cgmath::Vector3::new(view.x.z, view.y.z, view.z.z) * quad.depth_offset;
                let screen: Vec<[f32; 2]> = quad.corners.iter().map(|corner: &cgmath::Point3<f32>| {
                    let clip = crate::world::Camera::view_projection_matrix(&self.player_camera) * (corner - offset).to_homogeneous();
                    let screen = crate::world::Camera::clip_to_screen_space(&self.player_camera, clip);
                    [screen.x * screen_size.width, screen.y * screen_size.height]
                }).collect();
                let corners: Vec<[f32; 3]> = quad.corners.iter().map(|corner| [corner.x, corner.y, corner.z]).collect();
                json!({ "art": art, "screen": screen, "corners": corners, "color": format!("{:02X}{:02X}{:02X}{:02X}", quad.color.alpha_as_u8(), quad.color.red_as_u8(), quad.color.green_as_u8(), quad.color.blue_as_u8()), "depth_offset": quad.depth_offset })
            }).collect::<Vec<_>>(),
            "banner_hold": minimap.banner_hold,
            "banner": minimap.banner.as_ref().map(|banner| json!({ "background": banner.background, "main_title": banner.main_title, "sub_title": banner.sub_title, "start_ms": banner.start_ms, "font": crate::features::minimap::banner_text::font_face() })),
            "show_quest": minimap.show_quest,
            "show_npc": minimap.show_npc,
            "show_member": minimap.show_member,
            "memo_mode": minimap.memo_mode,
            "memo_points": minimap.memo_points.iter().map(|point| json!({ "x": point.x, "y": point.y, "text": point.text })).collect::<Vec<_>>(),
            "memo_text": minimap.memo_text,
            "warp_list": minimap.warp_list.as_ref().map(|list| json!({ "skill_id": list.skill_id, "names": list.names, "selected": list.selected })),
            "world": minimap.world,
            "world_monster": minimap.world_monster,
            "world_layout": open(WindowClass::WorldMap).then(|| crate::features::minimap::windows::layout_json(minimap, (screen_size.width, screen_size.height))).flatten(),
            "world_search": minimap.world_search,
            "world_search_bar": minimap.world_search_bar,
            "world_marks": minimap.world_marks.iter().map(|mark| json!({ "world": mark.world, "map": mark.map, "value": mark.value, "icon": crate::features::minimap::windows::mark_icon(mark.value) })).collect::<Vec<_>>(),
            "navi": {
                "mode": minimap.navi.mode,
                "minimized": minimap.navi.minimized,
                "query": minimap.navi_query,
                "combo": minimap.navi.combo,
                "combo_open": minimap.navi.combo_open,
                "groups": minimap.navi.groups.len(),
                "records": minimap.navi.records.len(),
                "group": minimap.navi.group,
                "entry": minimap.navi.entry,
                "selection": { "kind": minimap.navi.selection.kind, "name": minimap.navi.selection.name, "x": minimap.navi.selection.x, "y": minimap.navi.selection.y },
                "files": minimap.navi.files,
                "icon": minimap.navi.icon,
                "zeny": minimap.navi.zeny,
                "minimize_box": minimap.navi.minimize_box,
                "service_box": minimap.navi.service_box,
                "info_mode": minimap.navi.info_mode,
                "info": minimap.navi.info.iter().map(|row| json!({ "mode": row.mode, "x": row.x, "y": row.y, "text": row.text })).collect::<Vec<_>>(),
                "image": minimap.navi.image,
                "preview": minimap.navi.preview,
            },
        })
    }

    pub(crate) fn mcp_minimap_op(&mut self, op: MinimapOp) -> Result<Value, String> {
        match op {
            MinimapOp::State => return Ok(self.mcp_minimap_json()),
            MinimapOp::Input(input) => {
                self.mcp_require_in_game()?;
                self.input_event_buffer.push(InputEvent::Minimap(input));
                return Ok(json!({ "queued": true }));
            }
            MinimapOp::Navigate {
                kind,
                map,
                name,
                mut x,
                mut y,
                monster_id,
            } => {
                self.mcp_require_in_game()?;
                let map = map.unwrap_or_else(|| self.client_state.follow(client_state().minimap().map()).clone());
                if kind == 2
                    && let Some(name) = name
                {
                    let tables = data::navi_tables(&self.game_file_loader);
                    let name = name.to_lowercase();
                    let npc = tables
                        .npcs
                        .iter()
                        .find(|npc| npc.map == map && npc.name.to_lowercase().contains(&name))
                        .ok_or(format!("No Navi_Npc row on {map} matches '{name}'."))?;
                    (x, y) = (npc.x, npc.y);
                }
                self.navigation_start(crate::features::minimap::NavigationTarget {
                    kind,
                    flags: 0,
                    hide_window: 0,
                    map_name: map,
                    x,
                    y,
                    monster_id,
                });
            }
            MinimapOp::Remember => {
                self.mcp_require_in_game()?;
                let _ = self.networking_system.remember_warp_point();
            }
            MinimapOp::AddMemo { x, y, text } => {
                self.mcp_require_in_game()?;
                self.client_state.follow_mut(client_state().minimap()).memo_cell = Some((x, y));
                self.client_state.follow_mut(client_state().minimap()).memo_text = text;
                self.handle_minimap_input(MinimapInput::MemoOk);
            }
            MinimapOp::Draw(over) => self.client_state.follow_mut(client_state().minimap()).draw_override = over,
            MinimapOp::BannerShow(map) => self.minimap_show_banner(&map),
            MinimapOp::BannerHold(hold) => self.client_state.follow_mut(client_state().minimap()).banner_hold = hold,
            MinimapOp::GroundProbe(mode) => crate::features::minimap::GROUND_PROBE.store(mode, std::sync::atomic::Ordering::Relaxed),
            MinimapOp::Navi { input, query } => {
                self.mcp_require_in_game()?;
                if let Some(query) = query {
                    self.client_state.follow_mut(client_state().minimap()).navi_query = query;
                }
                self.input_event_buffer.push(InputEvent::Minimap(MinimapInput::Navi(input)));
                return Ok(json!({ "queued": true }));
            }
        }
        Ok(self.mcp_minimap_json())
    }
}
