//! Input events of the chat room (`UIChatRoomMakeWnd` SendMsg 0x59B6A0, `UIChatRoomChangeWnd` 0x59B120,
//! `UIChatRoomWnd` 0xA593B0, `UIPasswordWnd` 0x5A30B0, the sign click 0x52F220).

use std::time::{Duration, Instant};

use korangar_networking::{ChatRoomInfo, MessageColor};
use ragnarok_packets::ItemId;

use super::state::{ChatroomStatePathExt, RoomForm, scrolled};
use super::windows::MakeWindow;
use super::{LIMITS, MakeGate, form_error, make_gate};
use crate::Client;
use crate::features::chat::{ChatChannel, TalkInput};
use crate::features::friends::{FriendsInput, FriendsStatePathExt};
use crate::features::guild::manner;
use crate::features::item_name::{ItemNameStatePathExt, card_table, item_name};
use crate::features::party::windows::MenuWindow;
use crate::graphics::ScreenPosition;
use crate::input::InputEvent;
use crate::interface::windows::{ErrorWindow, PasswordBox, WindowClass};
use crate::state::{ClientStatePathExt, client_state};

/// `mode + 0xFC`: another join waits until the answer or 1000 ms (0x78F3BC).
const PENDING: Duration = Duration::from_millis(1000);

/// A row of the member menu (msg 0x31) and the menu id msg 0x30 handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomCommand {
    /// 0: MSI 127, mode msg 0x2F (0x00E2).
    Kick,
    /// 1: MSI 128, mode msg 0x2E role 0 (0x00E0).
    GiveOwner,
    /// 2: MSI 126, the Room Setup window (0x1E, msg 0x22).
    Setup,
    /// 3: MSI 129, the MSI 191 box.
    ViewInformation,
    /// 0xB: MSI 312 (0xA60340).
    SaveChat,
    /// 0x15: MSI 358 (0x629F00).
    Friend,
}

impl RoomCommand {
    pub fn label(self) -> u32 {
        match self {
            Self::Kick => 127,
            Self::GiveOwner => 128,
            Self::Setup => 126,
            Self::ViewInformation => 129,
            Self::SaveChat => 312,
            Self::Friend => 358,
        }
    }
}

/// The rows of the member menu (msg 0x31): with a selection the owner gets Kick and Give Master (not on himself),
/// everyone View Information and Register as Friend (not on himself), the owner Room Setup; without a selection the
/// owner gets Room Setup, everyone Save Chat.
pub(crate) fn menu_commands(owner: bool, selected: Option<&str>, own_name: &str, is_friend: impl Fn(&str) -> bool) -> Vec<RoomCommand> {
    let mut commands = Vec::new();
    match selected {
        Some(name) => {
            let other = name != own_name;
            if owner && other {
                commands.extend([RoomCommand::Kick, RoomCommand::GiveOwner]);
            }
            commands.push(RoomCommand::ViewInformation);
            // [0x1226954] (server type) is never 3 in this client (exe-facts guild.md 0xB038E0).
            if other && !is_friend(name) {
                commands.push(RoomCommand::Friend);
            }
            if owner {
                commands.push(RoomCommand::Setup);
            }
        }
        None => {
            if owner {
                commands.push(RoomCommand::Setup);
            }
            commands.push(RoomCommand::SaveChat);
        }
    }
    commands
}

/// The list boxes with a scroll bar: the room window's lines and members, the open drop-down list of the Create /
/// Room Setup window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomList {
    Lines,
    Members,
    Drop,
}

/// An event triggered by the user through the chat room windows (`InputEvent::Chatroom`).
#[derive(Clone, Debug)]
pub enum ChatroomInput {
    /// Alt+C (0xAFA3A2): toggles the Create window.
    ToggleMake,
    /// OK of the Create (`change == false`) or Room Setup window.
    FormOk { change: bool },
    /// Cancel or close of the Create / Room Setup window.
    FormClose { change: bool },
    /// The Public / Private radio.
    SetPrivate { private: bool },
    /// The drop-down button of the limit (0) or type (1) list.
    Dropdown { list: u8 },
    /// A left press anywhere (pushed before the press's own events): closes the open drop-down list unless the mouse
    /// is over it (the window manager's 0x63FEF0..0x63FF1B). `room`: the press is on the room window, which becomes
    /// the PageUp / PageDown target; a press on another window or the world clears it (0x63FD46-0x63FD6B).
    DropPress { room: bool },
    /// A click on an item link button (UIItemTagButton -> list msg 0x62 -> 0x565DD7).
    LinkInfo { item: crate::features::item_name::NameItem },
    /// A click on a room sign.
    SignClick { room_id: u32, kind: u8 },
    /// Join a room (mode msg 0x2D).
    Join { room_id: u32, password: String },
    /// OK of the password box.
    PasswordOk,
    /// Enter in the room window's edit field.
    Send,
    /// A click on a member row.
    Select { name: String },
    /// A right click on the member list: the menu at the mouse.
    OpenMenu { name: Option<String>, left: f32, top: f32 },
    /// A row of the member menu.
    Menu(RoomCommand),
    CloseMenu,
    /// The room window's close button (mode msg 0x30, 0x00E3).
    Leave,
    /// Msg 7 of a list box: scroll by `rows` (bar arrows 1, track a page, wheel 3).
    Scroll { list: RoomList, rows: isize },
    /// PageUp / PageDown (the window manager's 0x63DF00 to the last clicked window): room msg 3 / 4 (0xA5ABAB /
    /// 0xA5ABD9) page the line list (msg 9 / 0xA) when it has a scroll range.
    Page { down: bool },
    /// OnLBtnDown 0x55DF60 of the line list: the row under the mouse (None past the last row).
    LineSelect { row: Option<usize> },
    /// The line list's double click (0x55DC10): the selected row's speaker becomes the chat window's whisper target.
    LineWhisper,
}

impl Client {
    /// The rows of the member menu (msg 0x31) for the current selection.
    pub(crate) fn room_menu_rows(&self) -> Vec<RoomCommand> {
        let own = self.client_state.follow(client_state().player_name());
        let room = self.client_state.follow(client_state().chatroom());
        let friends = self.client_state.follow(client_state().friends().list());
        menu_commands(self.room_owner(), room.menu.as_deref(), own, |name| friends.iter().any(|friend| friend.name == name))
    }

    pub(crate) fn room_owner(&self) -> bool {
        let name = self.client_state.follow(client_state().player_name());
        self.client_state.follow(client_state().chatroom()).role_of(name) == Some(0)
    }

    /// The Alt+C gate 0xAFA3C3 / 0xAFA3CC: [0xEE8AAC] = the vending setup 0x29 or [0xEE8AB4] = the own open vending
    /// shop 0x2D (MakeWindow 0x63624C / 0x637C77). The buying store setup 0xAE (+0x3D0) is not part of it.
    pub(crate) fn room_store_open(&self) -> bool {
        self.vending_setup_open()
            || (self.interface.is_window_with_class_open(WindowClass::VendMyShop) && !self.client_state.follow(client_state().vending()).my_buying)
    }

    fn room_message_box(&mut self, id: u32) {
        let message = self.msg_text(id);
        self.interface.open_window(ErrorWindow::new(message));
    }

    /// Opens the Create (or Room Setup) window with `form`.
    fn room_open_form(&mut self, change: bool, form: RoomForm) {
        *self.client_state.follow_mut(client_state().chatroom().form()) = form;
        let title = self.msg_text(if change { 126 } else { 125 });
        let limit_unit = self.msg_text(131);
        let kinds = vec![self.msg_text(130)];
        let labels = (self.msg_text(201), self.msg_text(200));
        self.interface.open_window(MakeWindow {
            change,
            title,
            limit_unit,
            kinds,
            labels,
        });
        // OnCreate 0x582543 gives the title edit the focus.
        self.interface.focus_element(super::windows::TitleField);
    }

    /// Handles one `InputEvent::Chatroom`.
    pub(crate) fn handle_chatroom_input(&mut self, event: ChatroomInput) {
        match event {
            ChatroomInput::ToggleMake => {
                let make_open = self.interface.is_window_with_class_open(WindowClass::ChatRoomMake);
                let room_open = self.interface.is_window_with_class_open(WindowClass::ChatRoom);
                match make_gate(make_open, room_open, self.room_store_open()) {
                    MakeGate::Close => {
                        self.interface.close_window_with_class(WindowClass::ChatRoomMake);
                        return;
                    }
                    MakeGate::Nothing => return,
                    MakeGate::Store => {
                        self.room_message_box(587);
                        return;
                    }
                    MakeGate::Open => {}
                }
                // OnCreate 0x58150E: 0x883B40 finds EFST 0x1D (TRICKDEAD) in the own status icon list [0xEEBFBC] ->
                // MSI 661 in red, the window closes again.
                let own = self.own_account_id();
                let dead = self
                    .client_state
                    .follow(client_state().status())
                    .entities
                    .get(&own)
                    .is_some_and(|status| status.effects.iter().any(|effect| effect.index == TRICKDEAD));
                if dead {
                    let text = self.msg_text(661);
                    self.talk_line(text, RED, ChatChannel::System, 0);
                    return;
                }
                self.room_open_form(false, RoomForm { limit: 20, ..Default::default() });
            }
            ChatroomInput::FormOk { change } => {
                let form = self.client_state.follow(client_state().chatroom().form()).clone();
                let words = manner::words(&self.game_file_loader);
                let bad = manner::has_bad_word(&encoding_rs::EUC_KR.encode(&form.title).0, words);
                if let Some(id) = form_error(&form.title, bad, form.private, &form.password) {
                    self.room_message_box(id);
                    return;
                }
                let kind = u8::from(!form.private);
                if change {
                    self.interface.close_window_with_class(WindowClass::ChatRoomChange);
                    let _ = self.networking_system.change_chat_room(&form.title, &form.password, form.limit, kind);
                } else {
                    self.interface.close_window_with_class(WindowClass::ChatRoomMake);
                    self.client_state.follow_mut(client_state().chatroom()).requested = Some(ChatRoomInfo {
                        limit: form.limit,
                        kind,
                        title: form.title.clone(),
                        ..Default::default()
                    });
                    let _ = self.networking_system.create_chat_room(&form.title, &form.password, form.limit, kind);
                }
            }
            ChatroomInput::FormClose { change } => {
                let class = if change { WindowClass::ChatRoomChange } else { WindowClass::ChatRoomMake };
                self.interface.close_window_with_class(class);
            }
            ChatroomInput::SetPrivate { private } => self.client_state.follow_mut(client_state().chatroom().form()).private = private,
            ChatroomInput::Dropdown { list } => {
                // 0x59B98E: an open list is closed, then MakeWindow(0x1A) makes it again for this button, scrolled to
                // the top (0x564390) with row 0 highlighted (msg 0x28(0)).
                let form = self.client_state.follow_mut(client_state().chatroom().form());
                form.dropdown = Some(list);
                form.drop_first = 0;
                form.drop_row = Some(0);
            }
            ChatroomInput::DropPress { room } => {
                self.client_state.follow_mut(client_state().chatroom()).page_target = room;
                let form = self.client_state.follow_mut(client_state().chatroom().form());
                if !form.drop_hovered.get() {
                    form.dropdown = None;
                }
            }
            ChatroomInput::SignClick { room_id, kind } => match kind {
                // 0x52F220: a private room asks for the password (MakeWindow 0x1D + msg 0x2F), type 3 does nothing.
                0 => {
                    let room = self.client_state.follow_mut(client_state().chatroom());
                    room.password_room = Some(room_id);
                    room.password_text.clear();
                    let label = self.msg_text(15);
                    PasswordBox {
                        label,
                        text: client_state().chatroom().password_text(),
                        confirm: InputEvent::Chatroom(ChatroomInput::PasswordOk),
                        class: WindowClass::ChatRoomPassword,
                    }
                    .open(&mut self.interface);
                }
                3 => {}
                _ => self.handle_chatroom_input(ChatroomInput::Join { room_id, password: String::new() }),
            },
            ChatroomInput::Join { room_id, password } => {
                // 0x78F3BC: only with no room window and nothing pending.
                let open = self.interface.is_window_with_class_open(WindowClass::ChatRoom);
                let room = self.client_state.follow_mut(client_state().chatroom());
                if open || room.pending_ms.is_some_and(|since| since.elapsed() < PENDING) {
                    return;
                }
                room.pending_ms = Some(Instant::now());
                let _ = self.networking_system.join_chat_room(room_id, &password);
            }
            ChatroomInput::PasswordOk => {
                self.interface.close_window_with_class(WindowClass::ChatRoomPassword);
                let room = self.client_state.follow_mut(client_state().chatroom());
                let Some(room_id) = room.password_room.take() else { return };
                let password = std::mem::take(&mut room.password_text);
                self.handle_chatroom_input(ChatroomInput::Join { room_id, password });
            }
            ChatroomInput::Send => {
                let room = self.client_state.follow_mut(client_state().chatroom());
                let text = std::mem::take(&mut room.input);
                let selected = room.selected.clone();
                if text.is_empty() {
                    return;
                }
                // 0xAED970: "<NAVIL>", "</NAVIL>", "<ITEML>" or "</ITEML>" in the text -> the edit is cleared and MSI 3042
                // goes to the chat window in red (0xA59528).
                if has_link_tag(&text) {
                    let message = self.msg_text(3042);
                    self.talk_line(message, RED, ChatChannel::System, 0);
                    return;
                }
                let own = self.client_state.follow(client_state().player_name()).clone();
                // msg 6 id 0xB0: a selected member other than oneself gets a whisper, '/' runs a command, else chat.
                match selected {
                    Some(name) if name != own && !text.starts_with('/') => {
                        self.input_event_buffer.push(InputEvent::Talk(TalkInput::Whisper { name, text }));
                    }
                    _ => self.input_event_buffer.push(InputEvent::SendMessage { text }),
                }
            }
            ChatroomInput::Select { name } => {
                self.interface.close_window_with_class(WindowClass::ChatRoomMenu);
                self.client_state.follow_mut(client_state().chatroom()).selected = Some(name);
            }
            ChatroomInput::OpenMenu { name, left, top } => {
                self.interface.close_window_with_class(WindowClass::ChatRoomMenu);
                let room = self.client_state.follow_mut(client_state().chatroom());
                if let Some(name) = name {
                    room.selected = Some(name);
                }
                room.menu = room.selected.clone();
                let commands = self.room_menu_rows();
                let rows = commands
                    .into_iter()
                    .map(|command| Some((self.msg_text(command.label()), InputEvent::Chatroom(ChatroomInput::Menu(command)))))
                    .collect();
                let menu = MenuWindow {
                    rows,
                    release: None,
                    class: WindowClass::ChatRoomMenu,
                };
                // MakeWindow 0x12, Move at the mouse ([0xE9AB7C] / [0xE9AB80]) + 1, clamped to 1 .. screen - size
                // (0xA5A0A9, 0xA5A17E-0xA5A1CD); korangar keeps the window on the screen itself.
                self.interface
                    .open_window_at(menu, ScreenPosition { left: left + 1.0, top: top + 1.0 });
            }
            ChatroomInput::CloseMenu => self.interface.close_window_with_class(WindowClass::ChatRoomMenu),
            ChatroomInput::Menu(command) => {
                self.interface.close_window_with_class(WindowClass::ChatRoomMenu);
                let target = self.client_state.follow(client_state().chatroom()).menu.clone();
                match command {
                    RoomCommand::Kick => {
                        if let Some(name) = target {
                            let _ = self.networking_system.chat_room_kick(name);
                        }
                    }
                    RoomCommand::GiveOwner => {
                        if let Some(name) = target {
                            let _ = self.networking_system.chat_room_role(0, name);
                        }
                    }
                    RoomCommand::Setup => {
                        let room = self.client_state.follow(client_state().chatroom());
                        let Some(info) = room.current.clone() else { return };
                        let password = room.form.password.clone();
                        self.room_open_form(true, RoomForm {
                            title: info.title,
                            password,
                            limit: info.limit,
                            private: info.kind == 0,
                            ..Default::default()
                        });
                    }
                    RoomCommand::ViewInformation => self.room_message_box(191),
                    // 0x629F00: CZ_ADD_FRIENDS 0x0202 with the name.
                    RoomCommand::Friend => {
                        if let Some(character_name) = target {
                            self.input_event_buffer.push(InputEvent::Friends(FriendsInput::Add { character_name }));
                        }
                    }
                    RoomCommand::SaveChat => self.room_save_chat(),
                }
            }
            ChatroomInput::Leave => {
                let _ = self.networking_system.leave_chat_room();
            }
            ChatroomInput::Scroll { list, rows } => {
                let room = self.client_state.follow_mut(client_state().chatroom());
                let visible = room.rows.get();
                match list {
                    RoomList::Members => room.member_first = scrolled(room.member_first, rows, room.members.len(), visible),
                    RoomList::Lines => room.first = scrolled(room.first, rows, room.lines.len(), visible),
                    RoomList::Drop => {
                        // The type list has the one row MSI 130 (0x581546), so only the limit list scrolls.
                        let count = if room.form.dropdown == Some(0) { LIMITS.len() } else { 1 };
                        let shown = count.min(super::windows::DROP_ROWS);
                        room.form.drop_first = scrolled(room.form.drop_first, rows, count, shown);
                    }
                }
            }
            ChatroomInput::Page { down } => {
                // 0x565C5B: msg 9 top - h / 14 + 1, msg 0xA top + h / 14 - 1.
                let room = self.client_state.follow(client_state().chatroom());
                let visible = room.rows.get();
                if room.lines.len() > visible {
                    let page = visible as isize - 1;
                    let rows = if down { page } else { -page };
                    self.handle_chatroom_input(ChatroomInput::Scroll { list: RoomList::Lines, rows });
                }
            }
            ChatroomInput::LineSelect { row } => self.client_state.follow_mut(client_state().chatroom()).line_selected = row,
            ChatroomInput::LinkInfo { item } => {
                // 0x565DD7: MakeWindow 0xC (UIItemCollectionWnd) msg 0x18 with the whole item. 0x59E9F3: the item shown
                // (id, refine, cards) clicked again closes the window; otherwise the window shows the new item, its
                // name composed by 0x5802B0 with the slots (0x579D00 passes 1).
                let item_id = ItemId(item.item_id);
                let shown = self.interface.is_window_with_class_open(WindowClass::ItemInfo)
                    && self.client_state.follow(client_state().items()).info_item == Some(item_id)
                    && self.client_state.follow(client_state().chatroom()).link_info.as_ref().is_some_and(|shown| {
                        (shown.item_id, shown.refine, shown.cards) == (item.item_id, item.refine, item.cards)
                    });
                if shown {
                    self.client_state.follow_mut(client_state().chatroom()).link_info = None;
                    self.client_state.follow_mut(client_state().items()).info_item = None;
                    self.interface.close_window_with_class(WindowClass::ItemInfo);
                } else {
                    self.item_name_sources_ready();
                    let sources = self.client_state.follow(client_state().item_name().sources());
                    let title = item_name(&item, card_table(), sources, true).text();
                    self.items_open_info_window_titled(item_id, true, Some(title));
                    self.client_state.follow_mut(client_state().chatroom()).link_info = Some(item);
                }
            }
            ChatroomInput::LineWhisper => {
                // 0x55DC10: a selected row with a speaker sends msg 6 id 0x153; the room (0xA59487) calls 0x62A130.
                let room = self.client_state.follow(client_state().chatroom());
                let name = room.line_selected.and_then(|row| room.lines.get(row)).map(|line| line.name.clone());
                if let Some(name) = name.filter(|name| !name.is_empty()) {
                    self.room_whisper_target(name);
                }
            }
        }
    }

    /// 0x62A130: nothing without the chat window; the name joins the whisper name list ([chat+0xA0]+0x118, appended
    /// when missing) and chat msg 0x27 (0x5D7E24) puts it into the whisper name edit, then focuses the line edit.
    fn room_whisper_target(&mut self, name: String) {
        use crate::interface::windows::{ChatTextBox, ChatWindowStatePathExt};
        if !self.interface.is_window_with_class_open(WindowClass::Chat) {
            return;
        }
        self.whisper_conversation(&name);
        *self.client_state.follow_mut(client_state().chat_window().whisper_name()) = name;
        self.interface.focus_element(ChatTextBox);
    }

    /// Save Chat (0xA60340): `%s\Chat` (0xD23B34) beside the client ([0x113B820]), made by _mkdir when _access fails
    /// (nothing on a failed _mkdir); the name is the room title of msg 0x22 ([+0x94]: the raw title cut at the first
    /// '\r', not the "Pub:... (n/m)" window title) cleaned by [`file_name`]; `%s\Chat\%s.txt` (0xD6EBF4) or, while
    /// _access finds it, `%s\Chat\%s%03d.txt` (0xD6EC04) from 1; 0x56B1F0 writes the list box rows as wrapped when they
    /// arrived (fopen "w": each row + "\r\n" in CP949). Then the chat window comes up (window manager msg 3 at 0xA60568)
    /// and gets "<path> is Saved." (0xCF2D44) in 0xFF00 (0x642FB0(1) at 0xA60592).
    fn room_save_chat(&mut self) {
        let room = self.client_state.follow(client_state().chatroom());
        let title = room.current.as_ref().map(|info| info.title.split('\r').next().unwrap_or_default().to_owned());
        let name = file_name(&title.unwrap_or_default());
        let rows: Vec<String> = room.lines.iter().map(|line| line.text.clone()).collect();
        let directory = std::env::current_dir().unwrap_or_default().join("Chat");
        if !directory.exists() && std::fs::create_dir(&directory).is_err() {
            return;
        }
        let mut path = directory.join(format!("{name}.txt"));
        let mut number = 0;
        while path.exists() {
            number += 1;
            path = directory.join(format!("{name}{number:03}.txt"));
        }
        let mut bytes = Vec::new();
        for row in rows {
            bytes.extend_from_slice(&encoding_rs::EUC_KR.encode(&row).0);
            bytes.extend_from_slice(b"\r\n");
        }
        if std::fs::write(&path, bytes).is_err() {
            return;
        }
        self.raise_chat_window();
        let text = format!("{} is Saved.", path.display());
        self.talk_line(text, GREEN, ChatChannel::System, 0);
    }

    /// Window manager msg 3 (0x643723): the chat window is shown (MakeWindow(1) when missing, SetShow(1) 0x5DDA20) and
    /// brought to the front (0x634820).
    fn raise_chat_window(&mut self) {
        use crate::interface::windows::ChatWindow;
        match self.interface.is_window_with_class_open(WindowClass::Chat) {
            true => self.interface.move_window_with_class_to_top(WindowClass::Chat),
            false => self
                .interface
                .open_window(ChatWindow::new(client_state().chat_window(), client_state().chat_messages())),
        }
    }
}
/// EFST id of Play Dead.
const TRICKDEAD: u16 = 0x1D;
/// COLORREF 0xFF and 0xFF00.
const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 };
const GREEN: MessageColor = MessageColor::Rgb { red: 0, green: 255, blue: 0 };

/// 0xAED970: the tags the room edit refuses (std::string::find, case-sensitive).
pub(crate) fn has_link_tag(text: &str) -> bool {
    ["<NAVIL>", "</NAVIL>", "<ITEML>", "</ITEML>"].iter().any(|tag| text.contains(tag))
}

/// 0xA603F0-0xA60448: every byte of the CP949 title (trail bytes included) that is one of \ / : * ? " < > | becomes
/// '_' (0x5F).
pub(crate) fn file_name(title: &str) -> String {
    let mut bytes = encoding_rs::EUC_KR.encode(title).0.into_owned();
    for byte in &mut bytes {
        if b"\\/:*?\"<>|".contains(byte) {
            *byte = b'_';
        }
    }
    encoding_rs::EUC_KR.decode(&bytes).0.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_rows() {
        use RoomCommand::*;
        let none = |_: &str| false;
        assert_eq!(menu_commands(true, Some("bot"), "me", none), vec![Kick, GiveOwner, ViewInformation, Friend, Setup]);
        assert_eq!(menu_commands(true, Some("bot"), "me", |name| name == "bot"), vec![Kick, GiveOwner, ViewInformation, Setup]);
        assert_eq!(menu_commands(true, Some("me"), "me", none), vec![ViewInformation, Setup]);
        assert_eq!(menu_commands(false, Some("bot"), "me", none), vec![ViewInformation, Friend]);
        assert_eq!(menu_commands(true, None, "me", none), vec![Setup, SaveChat]);
        assert_eq!(menu_commands(false, None, "me", none), vec![SaveChat]);
    }

    #[test]
    fn edit_tags_and_file_names() {
        assert!(has_link_tag("look <ITEML>x</ITEML>"));
        assert!(has_link_tag("<NAVIL>prt_fild08 1 1</NAVIL>"));
        assert!(!has_link_tag("<iteml> lower case"));
        // The raw room title (not the "Pub:... (n/m)" window title), byte by byte.
        assert_eq!(file_name("Lotus Setup"), "Lotus Setup");
        assert_eq!(file_name("a\\b/c:d*e?f\"g<h>i|j"), "a_b_c_d_e_f_g_h_i_j");
        assert_eq!(file_name("\u{AC00}:\u{C544}"), "\u{AC00}_\u{C544}");
    }
}
