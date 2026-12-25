//! Input events of the friend mode of UIMessengerGroupWnd (kro_c1.exe 0x9E4D50), its request box (0x6D), the
//! delete question and UIFriendOptionWnd (0x44).

use ragnarok_packets::{AccountId, CharacterId};

use super::state::FriendsStatePathExt;
use super::windows::{FriendConfirmWindow, FriendListWindow, FriendOptionsWindow};
use crate::Client;
use crate::features::party::windows::PartyWindow;
use crate::features::party::{PartyInput, PartyStatePathExt};
use crate::graphics::{ScreenPosition, ScreenSize};
use crate::input::InputEvent;
use crate::interface::skin::selectors;
use crate::interface::windows::WindowClass;
use crate::settings::GameSettingsPathExt;
use crate::state::{ClientStatePathExt, client_state, this_entity, this_player};

/// An entry of the friend menu (0x9E90E1).
#[derive(Clone, Copy, Debug)]
pub enum FriendMenu {
    /// msgstringtable 360, cmd 7.
    Chat,
    /// 2808, cmd 0x3A: RODEX compose with the name (mode message 0x10C).
    Mail,
    /// 351, cmd 0x13.
    Delete,
    /// 1330, cmd 5 (online friend, own party leader, not in the party).
    Invite,
}

/// An event of the friend windows (`InputEvent::Friends`).
#[derive(Clone, Debug)]
pub enum FriendsInput {
    /// Alt+H (MsgStrID 0x68, 0x63E878): close the messenger; open it in friend mode unless that mode was open.
    ToggleWindow,
    /// Send 0x0202 (the player menu, chat room menu and MCP).
    Add { character_name: String },
    /// Send 0x0203 (MCP).
    Remove { account_id: AccountId, character_id: CharacterId },
    /// OK (0xB0) / Cancel (0xB1) of UIJoinFriendAcceptWnd: 0x0208 with 1 / 0.
    Answer { accept: bool },
    /// Left button on the list (0x9E7DE0): the row or none.
    Select { index: Option<usize> },
    /// Right button on a row (0x9E84F0) at the mouse.
    OpenMenu { index: Option<usize>, left: f32, top: f32 },
    Menu(FriendMenu),
    /// 1:1 Chat (id 0xE0): the toolbar, a double click and the menu.
    Chat,
    /// The gear (id 0xE2) and MsgStrID 0x80: toggle UIFriendOptionWnd.
    ToggleOptions,
    /// The trash (id 0xE3): msgstringtable 356 yes / no.
    AskRemove,
    /// The answer of the delete question for the friend asked about.
    ConfirmRemove { target: Option<(AccountId, CharacterId)> },
    /// A checkbox of UIFriendOptionWnd (id 0xCD).
    ToggleOption { index: usize },
    /// The scrollbar and the wheel (msg 7): first visible row.
    Scroll { first: isize },
    /// The title bar button at (w - 28, 3): id 0xC2 (compact layout 1, 243 x 179) or id 0x203 (layout 0, 273 x 326)
    /// (0x9E696B); the window is laid out again at its new size (msg 7 snaps the height, 0x9EA62E).
    SetLayout { compact: bool },
    /// The tray icon: toggles the messenger window in the mode it was last opened in ([mgr+0x704], party until Alt+H).
    ToggleLast,
}

impl Client {
    /// Handles one `InputEvent::Friends`.
    pub(crate) fn handle_friends_input(&mut self, event: FriendsInput) {
        let locked = *self.client_state.follow(client_state().party().locked());
        match event {
            FriendsInput::ToggleWindow => {
                if self.client_state.try_follow(this_entity()).is_none() {
                    return;
                }
                match self.interface.is_window_with_class_open(WindowClass::FriendList) {
                    true => self.interface.close_window_with_class(WindowClass::FriendList),
                    false => self.open_messenger(true),
                }
            }
            FriendsInput::ToggleLast => {
                if self.client_state.try_follow(this_entity()).is_none() {
                    return;
                }
                let open = [WindowClass::FriendList, WindowClass::Party].into_iter().find(|class| self.interface.is_window_with_class_open(*class));
                match open {
                    Some(class) => self.interface.close_window_with_class(class),
                    // The tray icon (0xA432F5) opens the mode saved in the record ([mgr+0x704], RADIO).
                    None => match self.client_state.follow(client_state().game_settings().messenger()).radio {
                        0 => self.handle_friends_input(FriendsInput::ToggleWindow),
                        _ => self.handle_party_input(crate::features::party::PartyInput::ToggleWindow),
                    },
                }
            }
            FriendsInput::Add { character_name } => {
                let _ = self.networking_system.add_friend(character_name);
            }
            FriendsInput::Remove { account_id, character_id } => {
                let _ = self.networking_system.remove_friend(account_id, character_id);
            }
            FriendsInput::Answer { accept } => {
                self.interface.close_window_with_class(WindowClass::FriendRequest);
                let Some(friend) = self.client_state.follow_mut(client_state().friends().pending()).take() else {
                    return;
                };
                match accept {
                    true => {
                        let _ = self.networking_system.accept_friend_request(friend.account_id, friend.character_id);
                        // 0x792862: MakeWindow 0x22 and the Friend radio.
                        if !self.interface.is_window_with_class_open(WindowClass::FriendList) {
                            self.open_messenger(true);
                        }
                    }
                    false => {
                        let _ = self.networking_system.reject_friend_request(friend.account_id, friend.character_id);
                    }
                }
            }
            FriendsInput::Select { index } => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                let friends = self.client_state.follow_mut(client_state().friends());
                friends.selected = index.filter(|index| *index < friends.list.len());
            }
            FriendsInput::OpenMenu { index, left, top } => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                if locked {
                    return;
                }
                let friends = self.client_state.follow_mut(client_state().friends());
                let Some((index, friend)) = index.and_then(|index| Some((index, friends.list.get(index)?.clone()))) else {
                    friends.selected = None;
                    return;
                };
                friends.selected = Some(index);
                let online = friends.is_online(&friend);
                let mut entries = vec![FriendMenu::Chat, FriendMenu::Mail, FriendMenu::Delete];
                // [0x1138CD0] is set by 0x07FC for the own leadership; 0x855A10 looks the name up in the party.
                let own = self.own_account_id();
                let party = self.client_state.follow(client_state().party());
                let leader = party.member(own).is_some_and(|member| member.leader);
                if online && leader && !party.members.iter().any(|member| member.name == friend.name) {
                    entries.push(FriendMenu::Invite);
                }
                let items = entries
                    .into_iter()
                    .map(|entry| {
                        let label = match entry {
                            FriendMenu::Chat => 360,
                            FriendMenu::Mail => 2808,
                            FriendMenu::Delete => 351,
                            FriendMenu::Invite => 1330,
                        };
                        (self.msg_text(label), InputEvent::Friends(FriendsInput::Menu(entry)))
                    })
                    .collect();
                let window = crate::features::party::windows::PartyMenuWindow { items };
                self.interface.open_window_at(window, ScreenPosition { left: left + 1.0, top: top + 1.0 });
            }
            FriendsInput::Menu(entry) => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                let Some(friend) = self.client_state.follow(client_state().friends()).selection().cloned() else {
                    return;
                };
                // 0x9E983C: "<NAMELESS>" (an empty name) only shows msgstringtable 3041.
                if friend.name.is_empty() {
                    let message = self.msg_text(3041);
                    self.interface.open_window(crate::interface::windows::ErrorWindow::new(message));
                    return;
                }
                match entry {
                    FriendMenu::Chat => self.handle_friends_input(FriendsInput::Chat),
                    FriendMenu::Delete => self.handle_friends_input(FriendsInput::AskRemove),
                    FriendMenu::Invite => self.handle_party_input(PartyInput::Invite { name: friend.name }),
                    // 0x9E983C cmd 0x3A: mode message 0x10C with the name -> 0x0A08 (w3-r16-rodex, wired at staging).
                    FriendMenu::Mail => self.handle_rodex_input(crate::features::rodex::RodexInput::Write { name: friend.name }),
                }
            }
            FriendsInput::Chat => {
                // 0x9E9CCA: unlocked, a selection, not the own name; 0x642FB0(0xE, ...) opens the 1:1 window with the
                // character code of the friend.
                let friends = self.client_state.follow(client_state().friends());
                let Some(friend) = friends.selection().cloned() else {
                    return;
                };
                let own = self.client_state.follow(client_state().player_name()).clone();
                if locked || friend.name == own {
                    return;
                }
                self.open_whisper_window(&friend.name, friend.character_id.0);
            }
            FriendsInput::ToggleOptions => {
                if locked {
                    return;
                }
                if self.interface.is_window_with_class_open(WindowClass::FriendOptions) {
                    self.interface.close_window_with_class(WindowClass::FriendOptions);
                    return;
                }
                self.interface.close_window_with_class(WindowClass::PartySetup);
                let texts = [355, 361, 359, 362].map(|id| self.msg_text(id));
                // 0xA8FD30: beside the messenger at (x + w + 2, y).
                let beside = self
                    .interface
                    .windows_info()
                    .into_iter()
                    .find(|(class, ..)| *class == Some(WindowClass::FriendList))
                    .map(|(.., area)| ScreenPosition {
                        left: area.left + area.width + 2.0,
                        top: area.top,
                    });
                match beside {
                    Some(position) => self.interface.open_window_at(FriendOptionsWindow { texts }, position),
                    None => self.interface.open_window(FriendOptionsWindow { texts }),
                }
            }
            FriendsInput::AskRemove => {
                let target = self
                    .client_state
                    .follow(client_state().friends())
                    .selection()
                    .map(|friend| (friend.account_id, friend.character_id));
                if locked || target.is_none() {
                    return;
                }
                let text = self.msg_text(356);
                self.interface.open_window(FriendConfirmWindow { text, target });
            }
            FriendsInput::ConfirmRemove { target } => {
                self.interface.close_window_with_class(WindowClass::FriendConfirm);
                if let Some((account_id, character_id)) = target {
                    let _ = self.networking_system.remove_friend(account_id, character_id);
                }
            }
            FriendsInput::ToggleOption { index } => {
                // The file is written on exit (GameSettings::drop), like 0x86DD00 from the shutdown path 0x8A887C.
                if let Some(option) = self.client_state.follow_mut(client_state().game_settings().whisper_options()).get_mut(index) {
                    *option = !*option;
                }
            }
            FriendsInput::Scroll { first } => self.client_state.follow_mut(client_state().friends()).scroll_to(first),
            FriendsInput::SetLayout { compact } => {
                self.client_state.follow_mut(client_state().friends().compact()).clone_from(&compact);
                // The messenger is one window in both modes: it stays where it is and takes the new layout's size.
                self.open_messenger_in(true);
            }
        }
    }

    /// Opens one mode of UIMessengerGroupWnd where the other mode stood: the exe has one window for both
    /// (radios 0x9EA12C, Alt+H / Alt+Z 0x63E878 / 0x63E8C7).
    pub(crate) fn open_messenger(&mut self, friend: bool) {
        let other = match friend {
            true => WindowClass::Party,
            false => WindowClass::FriendList,
        };
        self.open_messenger_from(other, friend);
    }

    /// Re-opens the friend mode where it stands (a layout change).
    fn open_messenger_in(&mut self, friend: bool) {
        self.open_messenger_from(WindowClass::FriendList, friend);
    }

    /// The window stands where the other mode stands; with none open, where the record has it (X and Y, 0x9EAC40).
    fn open_messenger_from(&mut self, other: WindowClass, friend: bool) {
        let live = self
            .interface
            .windows_info()
            .into_iter()
            .find(|(class, ..)| *class == Some(other))
            .map(|(.., area)| ScreenPosition {
                left: area.left,
                top: area.top,
            });
        let position = live.unwrap_or_else(|| {
            let scale = self.messenger_scale();
            let record = self.client_state.follow(client_state().game_settings().messenger());
            ScreenPosition {
                left: record.x * scale,
                top: record.y * scale,
            }
        });
        self.interface.close_window_with_class(other);
        // [mgr+0x704] (RADIO): the mode the tray icon opens.
        self.client_state.follow_mut(client_state().game_settings().messenger()).radio = if friend { 0 } else { 1 };
        match friend {
            true => {
                self.refresh_friend_title(true);
                let texts = [98, 99, 100, 355, 351, 1626, 1627, 102, 103, 581].map(|id| self.msg_text(id));
                let compact = *self.client_state.follow(client_state().friends().compact());
                let data = super::data::data(&self.game_file_loader);
                let window = FriendListWindow { texts, compact, data };
                match other {
                    // A layout change: the new layout's own size.
                    WindowClass::FriendList => self.interface.open_window_at(window, position),
                    // A mode switch, the hotkey or the tray icon, game entry: the messenger takes the record's W and H, snapped to the
                    // rows (0x9EA62E; the default 326 becomes 311, a saved 219 stays).
                    _ => {
                        let scale = self.messenger_scale();
                        let record = self.client_state.follow(client_state().game_settings().messenger());
                        let size = ScreenSize {
                            width: record.w * scale,
                            height: record.h * scale,
                        };
                        self.interface.open_window_at_sized(window, position, size);
                    }
                }
            }
            false => self.interface.open_window_at(PartyWindow, position),
        }
    }

    /// The scale one design pixel of the messenger has on the screen (the scale of its `fixed_layout!`).
    fn messenger_scale(&self) -> f32 {
        selectors::fit(self.client_state.follow(client_state()), super::windows::DESIGN)
    }

    /// 0x634CD2: while the game windows are set up (`CharacterSelected` here), MakeWindow(0x45) makes the messenger again
    /// when SHOW was set at the end of the last session, in the saved mode.
    pub(crate) fn reopen_messenger(&mut self) {
        let record = *self.client_state.follow(client_state().game_settings().messenger());
        let open = [WindowClass::FriendList, WindowClass::Party].into_iter().any(|class| self.interface.is_window_with_class_open(class));
        if record.show && !open {
            if record.radio != 0 {
                self.refresh_party_title();
            }
            self.open_messenger(record.radio == 0);
        }
    }

    /// Keeps the one record (MESSENGERGROUPWNDINFO, `GameSettings::messenger`) in step with the window, once per frame at its
    /// start (the layout of the last frame is done): X, Y and, in the friend mode, W and H, the mode and the layout while a
    /// mode is open, and SHOW cleared when the user closes it (0x62C1FE). A window that goes with the log out (every window
    /// is closed at once, no map) and the window at exit (the file is written with it open, SHOW stays set: 0x640F10) are
    /// not a user close.
    pub(crate) fn sync_messenger_record(&mut self) {
        // Without a map only the loading screen is drawn: the windows are not laid out and their area is not real yet.
        if self.map.is_none() {
            return;
        }
        let found = self.interface.windows_info().into_iter().find_map(|(class, _, area)| match class {
            Some(WindowClass::FriendList) => Some((true, area)),
            Some(WindowClass::Party) => Some((false, area)),
            _ => None,
        });
        match found {
            Some((friend, area)) => {
                let scale = self.messenger_scale();
                let compact = *self.client_state.follow(client_state().friends().compact());
                let mut next = *self.client_state.follow(client_state().game_settings().messenger());
                next.x = (area.left / scale).round();
                next.y = (area.top / scale).round();
                if friend {
                    next.w = (area.width / scale).round();
                    next.h = (area.height / scale).round();
                }
                next.show = true;
                next.radio = if friend { 0 } else { 1 };
                next.size_mode = u8::from(compact);
                if next != *self.client_state.follow(client_state().game_settings().messenger()) {
                    *self.client_state.follow_mut(client_state().game_settings().messenger()) = next;
                }
                *self.client_state.follow_mut(client_state().friends().shown()) = true;
            }
            None => {
                if *self.client_state.follow(client_state().friends().shown()) {
                    *self.client_state.follow_mut(client_state().friends().shown()) = false;
                    if self.client_state.try_follow(this_player()).is_some() {
                        self.client_state.follow_mut(client_state().game_settings().messenger()).show = false;
                    }
                }
            }
        }
    }

    /// "%s(%d/%d)" (0xD67148): msgstringtable 102, the count and the maximum of the path: the relayout (msg 0xE, site
    /// 0x9EA8CA) writes 127, the packet refresh alone (msg 0x17, site 0x9E8FC1) 40.
    pub(crate) fn refresh_friend_title(&mut self, relayout: bool) {
        let label = self.msg_text(102);
        let maximum = match relayout {
            true => super::state::RELAYOUT_MAXIMUM,
            false => super::state::REFRESH_MAXIMUM,
        };
        let friends = self.client_state.follow_mut(client_state().friends());
        friends.title = format!("{label}({}/{maximum})", friends.list.len());
        friends.scroll_to(friends.scroll as isize);
        if friends.selected.is_some_and(|index| index >= friends.list.len()) {
            friends.selected = None;
        }
    }

    /// `/hi text` (command 0x95, 0x77E6DC / 0x858DB0): whispers "(Hi) text" ("(Hi) *^_^*" without text) to every friend,
    /// online or not, and prints "[ To Friends ] : (Hi) ..." in 0x1EFFFF, category 0.
    pub(crate) fn friends_chat_command(&mut self, text: &str) -> bool {
        let rest = match text.strip_prefix("/hi") {
            Some(rest) if rest.is_empty() || rest.starts_with(' ') => rest.trim(),
            _ => return false,
        };
        let message = format!("(Hi) {}", if rest.is_empty() { "*^_^*" } else { rest });
        let names: Vec<String> = self
            .client_state
            .follow(client_state().friends().list())
            .iter()
            .map(|friend| friend.name.clone())
            .collect();
        for name in names {
            self.handle_chat_input(crate::features::chat::TalkInput::Whisper { name, text: message.clone() });
            // 0x858E94 / 0x858EAA: +1 per friend after the request, at most 0x28.
            let counter = self.client_state.follow_mut(client_state().friends().hi_counter());
            *counter = (*counter + 1).min(0x28);
        }
        let line = format!("[ To Friends ] : {message}");
        let color = korangar_networking::MessageColor::Rgb { red: 255, green: 255, blue: 30 };
        self.talk_line(line, color, crate::features::chat::ChatChannel::System, 0x0096);
        true
    }
}

/// Rows of the wheel step: min(3, visible - 1) (0x9E85C0).
pub fn wheel_step(rows: usize) -> isize {
    3.min(rows as isize - 1)
}
