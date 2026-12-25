//! Input events of the package's windows.

use korangar_networking::MessageColor;

use super::state::BgInstanceGmStatePathExt;
use super::macro_reporter::{MacroConfirmWindow, MacroWindow, ROWS};
use super::windows::{InstanceWindow, QueueWindow, READY_SECONDS, ReadyWindow};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// The command of 0x02CF the exe sends for "Destroy instance": the immediate 3 stored at 0x7947BC (CGameMode::SendMsg 0x132 case 0x7947B3); the
/// server's COMMAND_MEMORIALDUNGEON_DESTROY_FORCE. Shared by the button and the `kg_instance destroy` MCP tool.
pub const DESTROY_INSTANCE_COMMAND: u32 = 3;

/// An event of a window of this package (`InputEvent::BgInstanceGm`).
#[derive(Clone, Debug)]
pub enum BgInstanceGmInput {
    /// UIMemorialDungeonWnd "Destroy instance" (id 0xCB, party leader in state 1): SendMsg 0x5D6880 case 0xCB (0x5D6971) -> CGameMode::SendMsg 0x132 -> 0x7947B3: 0x02CF {3}.
    DestroyInstance,
    /// UIBattleQueue "cancel_waiting" (id 1, 0xB15720): 0x08DA with the queue name.
    QueueCancel,
    /// UIBattleQueue btn_close (id 0): closes the window.
    QueueClose,
    /// UIBattleReady btn_ok (id 0, 0xB183D0) / btn_cancel (id 1, 0xB1839E) or the end of the countdown: 0x08E0 with result 1 / 2.
    ReadyAnswer(bool),
    /// UIMacroReporterWnd (0x11E) radio buttons: 0 character, 1 range.
    MacroMode(u8),
    /// The `btn_q_active` toggle.
    MacroActive,
    /// The `que_close` button of a list row.
    MacroRemove(u32),
    /// Wheel / arrows of the list: rows to scroll.
    MacroScroll(isize),
    /// `btn_ok`: asks "Do you want to announce %d to player?" (msgstringtable 2876).
    MacroOk,
    /// The answer of that question.
    MacroConfirm(bool),
    /// The world click taken by CGameMode 0x77A380 while the toggle is on: the actor under the mouse and / or the cell.
    MacroPick { entity: Option<u32>, tile: Option<(u16, u16)> },
}

impl Client {
    /// Handles one `InputEvent::BgInstanceGm`.
    pub(crate) fn handle_bg_instance_gm_input(&mut self, event: BgInstanceGmInput) {
        match event {
            BgInstanceGmInput::DestroyInstance => {
                let _ = self.networking_system.destroy_instance(DESTROY_INSTANCE_COMMAND);
            }
            BgInstanceGmInput::QueueCancel => {
                let name = self.client_state.follow(client_state().bg_instance_gm().queue()).as_ref().map(|entry| entry.battleground.clone());
                if let Some(name) = name {
                    let _ = self.networking_system.bg_queue_cancel(fit24(name));
                }
            }
            BgInstanceGmInput::QueueClose => self.interface.close_window_with_class(WindowClass::BgQueue),
            BgInstanceGmInput::ReadyAnswer(accept) => self.bg_ready_answer(accept),
            BgInstanceGmInput::MacroMode(mode) => *self.client_state.follow_mut(client_state().bg_instance_gm().macro_mode()) = mode,
            BgInstanceGmInput::MacroActive => {
                let active = self.client_state.follow_mut(client_state().bg_instance_gm().macro_active());
                *active = !*active;
            }
            BgInstanceGmInput::MacroRemove(account_id) => {
                self.client_state.follow_mut(client_state().bg_instance_gm().macro_rows()).retain(|id| *id != account_id);
            }
            BgInstanceGmInput::MacroScroll(rows) => {
                let state = client_state().bg_instance_gm();
                let maximum = self.client_state.follow(state.macro_rows()).len().saturating_sub(ROWS);
                let scroll = self.client_state.follow_mut(state.macro_scroll());
                *scroll = scroll.saturating_add_signed(rows).min(maximum);
            }
            BgInstanceGmInput::MacroOk => self.macro_ask(),
            BgInstanceGmInput::MacroConfirm(accept) => self.macro_confirm(accept),
            BgInstanceGmInput::MacroPick { entity, tile } => self.macro_pick(entity, tile),
        }
    }

    /// MakeWindow 0x89 (a no-op while it is open); the window reads the state every frame (SendMsg 0x3C refresh).
    pub(crate) fn open_instance_window(&mut self) {
        if self.interface.is_window_with_class_open(WindowClass::BgInstance) {
            return;
        }
        let texts = [1337, 1338, 1339, 1342, 1343, 1344, 1260, 3270].map(|id| self.msg_text(id));
        let own = self.own_account_id();
        let leader = self.client_state.follow(client_state().party()).member(own).is_some_and(|member| member.leader);
        self.interface.open_window(InstanceWindow {
            title: self.msg_text(1336),
            texts,
            leader,
        });
    }
}

impl Client {
    /// MakeWindow 0xD1 (a no-op while it is open).
    pub(crate) fn open_queue_window(&mut self) {
        if self.interface.is_window_with_class_open(WindowClass::BgQueue) {
            return;
        }
        let formats = [2136, 2137, 2138].map(|id| self.msg_text(id));
        self.interface.open_window(QueueWindow { title: self.msg_text(2135), formats });
    }

    /// MakeWindow 0xD2 and its text (OnCreate 0xB17920): the battleground display name line, the question, the note.
    pub(crate) fn open_ready_window(&mut self) {
        let state = client_state().bg_instance_gm();
        let display = self.client_state.follow(state.queue_display()).as_ref().map(|(name, _)| name.clone());
        let first = display.map(|name| self.msg_text(2126).replace("%s", &name)).unwrap_or_default();
        let mut lines = vec![first, self.msg_text(2127), String::new()];
        lines.extend([2128, 2129, 2130, 2131].map(|id| self.msg_text(id)));
        *self.client_state.follow_mut(state.ready_since()) = Some(std::time::Instant::now());
        self.interface.open_window(ReadyWindow { title: self.msg_text(2133), lines, countdown: self.msg_text(2134) });
    }

    /// 0xB15620 through the buttons of UIBattleReady (SendMsg 0xB18370): accept sends 0x08E0 {1} and prints "waiting for the
    /// opponents", decline {2}; both close UIBattleQueue and UIBattleReady.
    fn bg_ready_answer(&mut self, accept: bool) {
        let state = client_state().bg_instance_gm();
        let entry = self.client_state.follow(state.queue()).clone().unwrap_or_default();
        let _ = self.networking_system.bg_queue_begin_ack(if accept { 1 } else { 2 }, fit24(entry.battleground), fit24(entry.ready_game.unwrap_or_default()));
        *self.client_state.follow_mut(state.ready_since()) = None;
        self.interface.close_window_with_class(WindowClass::BgQueue);
        self.interface.close_window_with_class(WindowClass::BgReady);
        if accept {
            let text = self.msg_text(2132);
            self.talk_line(text, MessageColor::Rgb { red: 255, green: 255, blue: 100 }, ChatChannel::Normal, 0x08E0);
        }
    }

    /// UIBattleReady OnProcess (0xB18330): the countdown reaching 0 declines. The macro reporter toggle only counts while its window
    /// is open (the check of 0x77A380).
    pub(crate) fn bg_instance_gm_tick(&mut self) {
        let state = client_state().bg_instance_gm();
        if *self.client_state.follow(state.macro_active()) && !self.interface.is_window_with_class_open(WindowClass::BgMacro) {
            *self.client_state.follow_mut(state.macro_active()) = false;
        }
        let since = *self.client_state.follow(client_state().bg_instance_gm().ready_since());
        if since.is_some_and(|since| since.elapsed().as_secs() >= READY_SECONDS) {
            self.bg_ready_answer(false);
        }
    }
}

impl Client {
    /// MakeWindow 0x11E (ZC_UI_OPEN type 3; 0x0A6D only appends to an open window, 0x7F7F30): a no-op while it is open; a new window starts in the character mode with the
    /// radius "1", the toggle off and an empty list.
    pub(crate) fn open_macro_window(&mut self) {
        if self.interface.is_window_with_class_open(WindowClass::BgMacro) {
            return;
        }
        let state = client_state().bg_instance_gm();
        self.client_state.follow_mut(state.macro_rows()).clear();
        *self.client_state.follow_mut(state.macro_mode()) = 0;
        *self.client_state.follow_mut(state.macro_active()) = false;
        *self.client_state.follow_mut(state.macro_scroll()) = 0;
        *self.client_state.follow_mut(state.macro_radius()) = String::from("1");
        let texts = [2887, 2888, 2889, 2890].map(|id| self.msg_text(id));
        self.interface.open_window(MacroWindow { texts });
    }

    /// Whether an actor with this account id is on the map.
    fn macro_actor(&self, account_id: u32) -> Option<ragnarok_packets::TilePosition> {
        self.client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id().0 == account_id)
            .map(|entity| entity.get_tile_position())
    }

    /// Adds a listed account id once.
    fn macro_add(&mut self, account_id: u32) {
        let rows = self.client_state.follow_mut(client_state().bg_instance_gm().macro_rows());
        if !rows.contains(&account_id) {
            rows.push(account_id);
        }
    }

    /// The left click of the world while the toggle is on (0x77A380): the character mode lists the actor under the mouse, the range
    /// mode asks the account ids around the cell (0x0A6C) with the radius of the edit; an invalid radius prints msgstringtable 2891.
    fn macro_pick(&mut self, entity: Option<u32>, tile: Option<(u16, u16)>) {
        let state = client_state().bg_instance_gm();
        if *self.client_state.follow(state.macro_mode()) == 0 {
            if let Some(account_id) = entity.filter(|id| self.macro_actor(*id).is_some()) {
                self.macro_add(account_id);
            }
            return;
        }
        let radius = self.client_state.follow(state.macro_radius()).trim().parse::<u8>().ok().filter(|radius| (1..=5).contains(radius));
        let Some(radius) = radius else {
            let text = self.msg_text(2891);
            self.talk_line(text, MessageColor::Rgb { red: 255, green: 0, blue: 0 }, ChatChannel::Normal, 0x0A6C);
            return;
        };
        let position = tile
            .map(|(x, y)| ragnarok_packets::TilePosition { x, y })
            .or_else(|| entity.and_then(|id| self.macro_actor(id)));
        if let Some(position) = position {
            let _ = self.networking_system.request_players_in_range(position, radius as i8);
        }
    }

    /// 0x0A6D: each account id with an actor on the map joins the list (0xABBED0).
    pub(crate) fn macro_answer(&mut self, account_ids: &[u32]) {
        if !self.interface.is_window_with_class_open(WindowClass::BgMacro) {
            return;
        }
        for account_id in account_ids {
            if self.macro_actor(*account_id).is_some() {
                self.macro_add(*account_id);
            }
        }
    }

    /// `btn_ok` (0xABD...): the confirm window "Do you want to announce %d to player?" with the number of listed ids.
    fn macro_ask(&mut self) {
        let count = self.client_state.follow(client_state().bg_instance_gm().macro_rows()).len();
        if count == 0 {
            return;
        }
        let text = self.msg_text(2876).replace("%d", &count.to_string());
        self.interface.open_window(MacroConfirmWindow { text });
    }

    /// Yes: 0x0A56 per listed account id, then the list is cleared (0xABDAE2).
    fn macro_confirm(&mut self, accept: bool) {
        self.interface.close_window_with_class(WindowClass::BgMacroConfirm);
        if !accept {
            return;
        }
        let rows = std::mem::take(self.client_state.follow_mut(client_state().bg_instance_gm().macro_rows()));
        for account_id in rows {
            let _ = self.networking_system.macro_report(account_id);
        }
        *self.client_state.follow_mut(client_state().bg_instance_gm().macro_scroll()) = 0;
    }

    /// 0x0A57 (0x7F67D0): status 0 / 1 / 2 prints msgstringtable 2877 / 2878 / 2879 in red.
    pub(crate) fn macro_report_ack(&mut self, status: u32) {
        if status <= 2 {
            let text = self.msg_text(2877 + status);
            self.talk_line(text, MessageColor::Rgb { red: 255, green: 0, blue: 0 }, ChatChannel::Normal, 0x0A57);
        }
    }
}

/// The packet writer encodes the 24 byte name fields as UTF-8 and panics on overflow; cut at a character boundary.
fn fit24(mut name: String) -> String {
    while name.len() > 23 {
        name.pop();
    }
    name
}
