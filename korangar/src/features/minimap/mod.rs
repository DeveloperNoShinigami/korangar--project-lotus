//! Minimap, world map, navigation, map-name banner, memo and warp points (R25, w3-r25-minimap), after kro_c1.exe.
//!
//! - `state.rs`: [`MinimapState`] (`ClientState::minimap`).
//! - `network.rs`: `Client::handle_minimap_event` (0x0144 0x09C1 0x0293 0x011E 0x0ABE 0x08E2).
//! - `input.rs`: [`MinimapInput`] and `Client::handle_minimap_input` (hotkeys, window controls, 0x011B 0x011D).
//! - `render.rs`: the small minimap and the ground arrows under the windows, the banner over them.
//! - `navigation.rs`: CNavigation (route, result lines, window 0xCB texts and controls).
//! - `navi_list.rs`: the search, groups, list rows and info rows of window 0xCB.
//! - `windows/`: the zoom window, big minimap, memo, warp list, navigation windows and world map.
//! - `data.rs` / `geometry.rs`: client tables and the exe formulas. MCP tools in `mcp/tools/minimap.rs`.
//! - `exe_table.rs`: the exe-baked tables, `data\korangar\exe\minimap.ron` (shipped in `archive/`).

pub(crate) mod banner_text;
pub(crate) mod data;
mod exe_table;
pub(crate) mod geometry;
mod input;
pub(crate) mod navi_list;
pub(crate) mod navigation;
mod network;
mod render;
mod state;
pub mod windows;

use ragnarok_packets::{EntityId, QuestColor, QuestEffect, QuestEffectPacket};

pub use self::input::MinimapInput;
pub use self::input::NaviInput;
#[cfg(feature = "mcp")]
pub use self::render::GROUND_PROBE;
pub use self::render::{draw, draw_banner, draw_tooltip, install};
pub use self::state::NavigationTarget;
#[cfg(feature = "mcp")]
pub use self::state::DrawOverride;
pub use self::state::{MinimapState, MinimapStatePathExt};
use self::state::{Banner, QuestMark};
use crate::Client;
use crate::features::chat::bubble_now_ms;
use crate::state::{ClientStatePathExt, client_state};

/// 0x929660: instance maps ("0001@tower") look up their base entry ("1@tower").
fn map_info_key(map: &str) -> String {
    let mut key = map.to_lowercase();
    if let Some(at) = key.rfind('@')
        && at >= 4
    {
        key.replace_range(at - 4..at - 1, "");
    }
    key
}

/// 0x92943D: the banner of `map`, None without an entry or with notifyEnter 0.
fn banner_for(info: Option<&data::MapInfo>, unknown: &str, now: u32) -> Option<Banner> {
    let info = info.filter(|info| info.notify_enter)?;
    let background = match info.background.is_empty() {
        true => "noname".to_owned(),
        false => info.background.clone(),
    };
    let main_title = match info.sub_title.is_empty() && info.main_title.is_empty() {
        true => unknown.to_owned(),
        false => info.main_title.clone(),
    };
    Some(Banner {
        background,
        main_title,
        sub_title: info.sub_title.clone(),
        start_ms: now,
    })
}

/// 0x7D03E0: effect 9999 hides the mark (x = y = -1).
fn quest_mark(packet: &QuestEffectPacket) -> QuestMark {
    let effect = match packet.effect {
        QuestEffect::None => 9999,
        ref effect => effect.clone() as u16,
    };
    let color = match packet.color {
        QuestColor::Yellow => 0,
        QuestColor::Orange => 1,
        QuestColor::Green => 2,
        QuestColor::Purple => 3,
    };
    let (x, y) = match effect {
        9999 => (-1, -1),
        _ => (i32::from(packet.position.x), i32::from(packet.position.y)),
    };
    QuestMark { x, y, effect, color }
}

impl Client {
    /// The memo points of the current map (0xA75D60).
    pub(crate) fn minimap_load_memo(&mut self) {
        let map = self.client_state.follow(client_state().minimap().map()).clone();
        let points = std::fs::read(data::memo_path(&map))
            .map(|bytes| data::parse_memo(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default();
        self.client_state.follow_mut(client_state().minimap()).memo_points = points;
    }

    /// Rewrites the memo file of the current map ("%d\t%d\t%s\r\n" per point).
    pub(crate) fn minimap_save_memo(&mut self) {
        let minimap = self.client_state.follow(client_state().minimap());
        let path = data::memo_path(&minimap.map);
        let text = data::format_memo(&minimap.memo_points);
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(path, text);
    }

    /// 0x0446 (0x7D03E0): gm+0x1F0[npc] = {x, y, effect, colour}.
    pub(crate) fn minimap_quest_effect(&mut self, packet: &QuestEffectPacket) {
        let mark = quest_mark(packet);
        self.client_state
            .follow_mut(client_state().minimap())
            .quest_marks
            .insert(packet.entity_id.0, mark);
    }

    pub(crate) fn minimap_remove_quest_effect(&mut self, entity_id: EntityId) {
        self.client_state.follow_mut(client_state().minimap()).quest_marks.remove(&entity_id.0);
    }

    /// Map change: a new CGameMode (the compass, quest marks and boss position start empty); the 0x09C1 list, the
    /// store search marker and CNavigation (global 0x111DEF8) stay.
    pub(crate) fn minimap_change_map(&mut self, map_name: &str) {
        let minimap = self.client_state.follow_mut(client_state().minimap());
        minimap.map = map_name.trim_end_matches(".gat").trim_end_matches(".rsw").to_lowercase();
        minimap.compass.clear();
        minimap.quest_marks.clear();
        minimap.boss = None;
        minimap.memo_mode = false;
    }

    /// Map loaded (CGameMode init 0x777BF0): map size, the zoom window (0x634CA3), the banner (0x778415 when Display Map
    /// Name is on), the memo points and the running navigation.
    pub(crate) fn minimap_map_loaded(&mut self, (width, height): (u16, u16)) {
        let map = {
            let minimap = self.client_state.follow_mut(client_state().minimap());
            minimap.width = width;
            minimap.height = height;
            minimap.map.clone()
        };
        if !self.interface.is_window_with_class_open(crate::interface::windows::WindowClass::MinimapZoom) {
            self.minimap_open_zoom();
        }
        if self.client_state.follow(client_state().game_settings()).display_map_name {
            let unknown = self.msg_text(187);
            let info = data::map_info(&self.game_file_loader).get(&map_info_key(&map));
            if let Some(banner) = banner_for(info, &unknown, bubble_now_ms()) {
                self.client_state.follow_mut(client_state().minimap()).banner = Some(banner);
            }
        }
        self.minimap_load_memo();
        self.navigation_map_changed();
    }

    /// Test hook (kg_minimap banner): the banner 0x9293E0 makes for `map`, shown over the current scene.
    #[cfg(feature = "mcp")]
    pub(crate) fn minimap_show_banner(&mut self, map: &str) {
        let unknown = self.msg_text(187);
        let info = data::map_info(&self.game_file_loader).get(&map_info_key(map));
        let banner = banner_for(info, &unknown, bubble_now_ms());
        self.client_state.follow_mut(client_state().minimap()).banner = banner;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_rules() {
        assert_eq!(map_info_key("0001@tower"), "1@tower");
        assert_eq!(map_info_key("prontera"), "prontera");
        let info = data::MapInfo {
            display_name: "Prontera".into(),
            notify_enter: true,
            sub_title: String::new(),
            main_title: String::new(),
            background: String::new(),
        };
        let banner = banner_for(Some(&info), "Unknown Area", 7).unwrap();
        assert_eq!((banner.background.as_str(), banner.main_title.as_str(), banner.start_ms), ("noname", "Unknown Area", 7));
        assert!(banner_for(Some(&data::MapInfo { notify_enter: false, ..info }), "x", 0).is_none());
        assert!(banner_for(None, "x", 0).is_none());
    }
}
