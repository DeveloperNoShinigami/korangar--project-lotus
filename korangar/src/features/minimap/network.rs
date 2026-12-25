//! Network events of the minimap (kro_c1.exe 0x7A6FFB 0x0144, 0x7B8380 0x09C1, 0x7B69D0 0x0293, 0x7A609B 0x011E,
//! 0x815330 0x0ABE, 0x7FF390 0x08E2).

use korangar_networking::{MessageColor, MinimapEvent};
use ragnarok_packets::ClientTick;

use super::state::{CompassMark, MarkerInfo, NavigationTarget, WarpList};
use super::geometry;
use super::windows::ChooseWarpWindow;
use crate::Client;
use crate::features::chat::{ChatChannel, bubble_now_ms};
use crate::features::party::fill;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// COLORREF 0xFFFF00 = RGB(0, 255, 255).
const CYAN: MessageColor = MessageColor::Rgb { red: 0, green: 255, blue: 255 };
/// COLORREF 0xFF.
const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 };
/// 0x0293 lines (0x642FB0(1), 0xFFFFFF).
const WHITE: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 255 };

/// 0x011E result (table 0x7AD968): MSI and colour.
pub(crate) fn remember_message(result: u8) -> Option<(u32, bool)> {
    match result {
        0 => Some((217, false)),
        1 => Some((214, true)),
        2 => Some((216, true)),
        3 => Some((2535, true)),
        _ => None,
    }
}

/// 0x0293 (0x7B69D0): the MSI line of a boss info type and whether it carries a position.
pub(crate) fn boss_message(kind: u8, hours: u16, minutes: u16) -> (Option<u32>, bool) {
    match kind {
        0 => (Some(1223), false),
        1 => (None, true),
        2 => (Some(1225), true),
        3 if hours == 0 && minutes == 1 => (Some(1261), false),
        3 => (Some(1224), false),
        _ => (None, false),
    }
}

/// MSI 1224 of 0x0293 type 3: "... '%s' ... %02d hour(s) and %02d minute(s)." (sprintf, zero padded).
pub(crate) fn boss_timer_line(format: &str, name: &str, hours: u16, minutes: u16) -> String {
    fill(&format.replace("%02d", "%d"), &[name, &format!("{hours:02}"), &format!("{minutes:02}")])
}

/// The UIChooseWarpWnd rows (0x815330): every non-empty name, then "cancel".
pub(crate) fn warp_rows(names: Vec<String>) -> Vec<String> {
    let mut rows = names;
    rows.push("cancel".to_owned());
    rows
}

impl Client {
    pub(crate) fn handle_minimap_event(&mut self, event: MinimapEvent, _client_tick: ClientTick) {
        match event {
            // 0x7A6FFB: type 2 erases the id (0x76C720), else map[id] = {x, y, type, colour | 0xFF000000, now}.
            MinimapEvent::Compass { npc_id, kind, x, y, id, color } => {
                let minimap = self.client_state.follow_mut(client_state().minimap());
                if kind == 2 {
                    minimap.compass.remove(&id);
                } else {
                    minimap.compass.insert(id, CompassMark {
                        npc_id,
                        x,
                        y,
                        kind,
                        argb: color | 0xFF00_0000,
                        start_ms: bubble_now_ms(),
                    });
                }
            }
            // 0x7B8380: insert or update with the countdown reset to 0x78.
            MinimapEvent::MarkerInfo { account_id, x, y } => {
                self.client_state.follow_mut(client_state().minimap()).markers.insert(account_id, MarkerInfo {
                    x,
                    y,
                    countdown: geometry::MARKER_COUNTDOWN,
                });
            }
            MinimapEvent::BossInfo { kind, x, y, hours, minutes, name } => {
                let (message, position) = boss_message(kind, hours, minutes);
                self.client_state.follow_mut(client_state().minimap()).boss = position.then_some((x, y));
                if let Some(message) = message {
                    let format = self.msg_text(message);
                    let line = match message {
                        1224 => boss_timer_line(&format, &name, hours, minutes),
                        1223 => format,
                        _ => fill(&format, &[&name]),
                    };
                    self.talk_line(line, WHITE, ChatChannel::System, 0x0293);
                }
            }
            MinimapEvent::RememberResult { result } => {
                if let Some((message, red)) = remember_message(result) {
                    let line = self.msg_text(message);
                    self.talk_line(line, if red { RED } else { CYAN }, ChatChannel::System, 0x011E);
                }
            }
            // 0x815330: the open list closes, then a new UIChooseWarpWnd (0x27) gets the skill and the rows.
            MinimapEvent::WarpList { skill_id, names } => {
                self.interface.close_window_with_class(WindowClass::ChooseWarp);
                let names = warp_rows(names);
                let rows = names
                    .iter()
                    .map(|name| super::windows::warp_row_text(&self.game_file_loader, name, |message| self.msg_text(message)))
                    .collect();
                self.client_state.follow_mut(client_state().minimap()).warp_list = Some(WarpList {
                    skill_id,
                    names,
                    selected: None,
                });
                let title = self.msg_text(213);
                let position = super::windows::choose_warp_position(self.minimap_screen());
                self.interface.open_window_at(ChooseWarpWindow { title, rows }, position);
            }
            MinimapEvent::Navigation {
                kind,
                flags,
                hide_window,
                map_name,
                x,
                y,
                monster_id,
            } => self.navigation_start(NavigationTarget {
                kind,
                flags: super::navigation::route_options(flags),
                hide_window,
                map_name,
                x,
                y,
                monster_id,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_lines() {
        assert_eq!(remember_message(0), Some((217, false)));
        assert_eq!(remember_message(3), Some((2535, true)));
        assert_eq!(remember_message(4), None);
        assert_eq!(boss_message(0, 0, 0), (Some(1223), false));
        assert_eq!(boss_message(1, 0, 0), (None, true));
        assert_eq!(boss_message(2, 0, 0), (Some(1225), true));
        assert_eq!(boss_message(3, 0, 1), (Some(1261), false));
        assert_eq!(boss_message(3, 1, 1), (Some(1224), false));
        assert_eq!(
            boss_timer_line("Boss Monster, '%s' will appear in %02d hour(s) and %02d minute(s).", "Poring", 0, 9),
            "Boss Monster, 'Poring' will appear in 00 hour(s) and 09 minute(s)."
        );
        assert_eq!(warp_rows(vec!["prontera.gat".into()]), vec!["prontera.gat".to_owned(), "cancel".to_owned()]);
    }
}
