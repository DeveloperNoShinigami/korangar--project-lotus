//! Network events of the chat room (kro_c1.exe dispatcher 0x7A0570).

use korangar_networking::{ChatRoomInfo, ChatroomEvent, MessageColor};
use ragnarok_packets::{ClientTick, ItemId};

use super::state::{RoomLine, RowLink};
use super::windows::RoomWindow;
use super::{ChatroomState, colorref, create_message, join_fail_message};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::features::guild::manner;
use crate::features::item_name::{ItemNameStatePathExt, NameItem, card_table, item_name};
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{ItemInfo, ItemName, ItemNameKey, Table};

/// COLORREF 0xFFFF00 (MSI 64) and 0xFF (failures).
const CYAN: MessageColor = MessageColor::Rgb { red: 0, green: 255, blue: 255 };
const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 };
/// Room line colours: entering 0x808000, leaving / kicked 0x80, others' chat 0x222222, own chat 0x7800.
const ENTER: u32 = 0x808000;
const LEAVE: u32 = 0x80;
const OTHERS: u32 = 0x222222;
const OWN: u32 = 0x7800;

/// Reports an MCP event (dev build only).
macro_rules! room_event {
    ($client:expr, $name:expr, ($($json:tt)+)) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, serde_json::json!($($json)+));
        }
    };
}

impl Client {
    /// Room window msg 0x25 (0xA5A753): a line of the list box.
    pub(crate) fn room_line(&mut self, text: String, color: u32) {
        // The bad-word filter (0x66EBE0) and its censor (0x66DED0) first.
        let text = self.room_censor(&text);
        room_event!(self, "chat_room_line", ({ "text": text, "color": format!("#{color:06X}") }));
        let own = self.client_state.follow(client_state().player_name()).clone();
        let name = super::speaker(&text, &own);
        // A line with "<ITEML>" or "</ITEML>" (_mbsstr, 0xA5AA27 / 0xA5AA49) goes to the list box whole; others are cut
        // at w / 8 bytes of the room window (0xA5A80D, 0xA84AA0) and every row carries the speaker (AddItem 0xA5AB4E).
        // AddItem (0x5465F1 / 0x56A460) converts a line with both tags and wraps it by pixels, the speaker only on
        // its first row (0x56A6D9); with one tag the line is one raw row.
        let width = self.client_state.follow(client_state().chatroom()).window_width.get();
        let link_line = text.contains("<ITEML>") && text.contains("</ITEML>");
        let rows = match (link_line, text.contains("<ITEML>") || text.contains("</ITEML>")) {
            (true, _) => self.room_link_rows(&text, width),
            (false, false) => super::wrap(&text, width / 8).into_iter().map(|row| (row, Vec::new())).collect(),
            (false, true) => vec![(text, Vec::new())],
        };
        let room = self.client_state.follow_mut(client_state().chatroom());
        for (index, (row, links)) in rows.into_iter().enumerate() {
            room.push_line(RoomLine {
                text: row,
                color: colorref(color),
                name: if index == 0 || !link_line { name.clone() } else { String::new() },
                links,
            });
        }
    }

    /// 0x56A460 of the line list (`room_width` wide window): the links converted (0x549950: "<" + the name of 0x92D720
    /// fitted to list width / 2 px + ">"), the text wrapped at list width - 16 px (0x560B30 -> 0xA93C00) and a link
    /// button for each link inside a row (0x552110).
    fn room_link_rows(&mut self, text: &str, room_width: usize) -> Vec<(String, Vec<RowLink>)> {
        self.item_name_sources_ready();
        let list_width = (room_width - room_width / 5 - 3) as f32;
        let width = super::windows::text_width;
        let mut items = Vec::new();
        let sources = self.client_state.follow(client_state().item_name().sources());
        let (converted, links) = super::convert_links(text, |link| {
            // 0x560C00: an unknown id ("Unknown Item") or a name with "unknown item" fails the link.
            let item_id = ItemId(link.item_id);
            let info = <ItemInfo as Table>::try_get(&self.library, item_id)?;
            let name = self.library.get::<ItemName>(ItemNameKey { item_id, is_identified: true }).to_string();
            if name.to_ascii_lowercase().contains("unknown item") {
                return None;
            }
            let item = NameItem {
                item_id: link.item_id,
                item_type: if link.equipment { 4 } else { 0 },
                identified: true,
                damaged: false,
                refine: link.refine as u8,
                cards: link.cards,
                name,
                slots: info.slot_count(),
            };
            let shown = item_name(&item, card_table(), sources, true).text();
            items.push(item);
            Some(super::fit(&shown, (list_width / 2.0).trunc(), width))
        });
        for item in &items {
            self.item_name_request_creator(item);
        }
        let characters: Vec<char> = converted.chars().collect();
        super::wrap_pixels(&characters, list_width - 16.0, width)
            .into_iter()
            .map(|row| {
                // Only a link whose whole "<name>" is inside the row gets a button (0x55242C-0x552436).
                let row_links = links
                    .iter()
                    .zip(&items)
                    .filter(|((link, _), _)| link.start >= row.start && link.end <= row.end)
                    .map(|((link, item_id), item)| RowLink {
                        left: width(&characters[row.start..link.start]),
                        text: characters[link.clone()].iter().collect(),
                        item_id: *item_id,
                        item: item.clone(),
                    })
                    .collect();
                (characters[row].iter().collect(), row_links)
            })
            .collect()
    }

    /// Chat packets while the room window is open (0x7A0CDD / 0x7C6710): others' 0x008D and the own 0x008E become
    /// room lines, without a speech bubble or a chat window line. `true` when the room took the text.
    pub(crate) fn room_takes_chat(&mut self, text: &str, own: bool) -> bool {
        if !self.interface.is_window_with_class_open(WindowClass::ChatRoom) {
            return false;
        }
        self.room_line(text.to_owned(), if own { OWN } else { OTHERS });
        true
    }

    /// Opens the room window for `info` with `members` ((name, role)).
    fn room_open(&mut self, info: ChatRoomInfo, members: Vec<(String, u32)>) {
        self.interface.close_window_with_class(WindowClass::ChatRoom);
        let room = self.client_state.follow_mut(client_state().chatroom());
        room.current = Some(info);
        room.members.clear();
        room.lines.clear();
        room.first = 0;
        room.member_first = 0;
        room.line_selected = None;
        room.selected = None;
        room.input.clear();
        // 0x7BB220: one msg 0x2C per member in packet order (a std::list filled by push_back at 0x7BB15F); each one with
        // role != 0 plays the sound (0xA5A6F0).
        let others: Vec<String> = members.iter().filter(|(_, role)| *role != 0).map(|(name, _)| name.clone()).collect();
        for (name, role) in members {
            room.add_member(&name, role);
        }
        for name in others {
            self.room_member_sound(&name);
        }
        self.room_retitle();
        self.interface.open_window(RoomWindow);
        // OnCreate 0xA4EA66 gives the room edit the focus (0x6438F0).
        self.interface.focus_element(super::windows::RoomInput);
        room_event!(self, "chat_room_entered", ({ "room": self.client_state.follow(client_state().chatroom()).current.as_ref().map(|room| room.room_id) }));
    }

    /// The window title of the current room (msg 0x22).
    pub(crate) fn room_retitle(&mut self) {
        let (private, public) = (self.msg_text(89), self.msg_text(90));
        let title = self
            .client_state
            .follow(client_state().chatroom())
            .current
            .as_ref()
            .map(|info| super::room_title(info, &private, &public))
            .unwrap_or_default();
        // msg 0x22 runs the title through the bad-word filter (0xA5A3D1) and its censor.
        let title = self.room_censor(&title);
        self.client_state.follow_mut(client_state().chatroom()).title = title;
    }

    /// 0x66EBE0 over `text`, 0x66DED0 when it matched (`data\manner.txt`).
    pub(crate) fn room_censor(&self, text: &str) -> String {
        let words = manner::words(&self.game_file_loader);
        match manner::has_bad_word(&encoding_rs::EUC_KR.encode(text).0, words) {
            true => manner::censor(text, words),
            false => text.to_owned(),
        }
    }

    /// msg 0x2C of a member with role != 0 plays 버튼소리.wav (0xD29700, 0x90E8A0) when the sound is on ([0x115C1A0]
    /// +0x10 / +0x14, 0xA5A6F0).
    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    fn room_member_sound(&mut self, name: &str) {
        room_event!(self, "chat_room_sound", ({ "name": name }));
        self.audio_engine.play_sound_effect(self.main_menu_click_sound_effect);
    }

    /// Closes the room windows (0x1C, 0x1E and the member menu) and forgets the room.
    pub(crate) fn room_close(&mut self) {
        self.interface.close_window_with_class(WindowClass::ChatRoom);
        self.interface.close_window_with_class(WindowClass::ChatRoomChange);
        self.interface.close_window_with_class(WindowClass::ChatRoomMenu);
        let room = self.client_state.follow_mut(client_state().chatroom());
        let signs = std::mem::take(&mut room.signs);
        let sign_bitmaps = room.sign_bitmaps.take();
        *room = ChatroomState {
            signs,
            sign_bitmaps,
            ..Default::default()
        };
    }

    /// Handles one `NetworkEvent::Chatroom`.
    pub(crate) fn handle_chatroom_event(&mut self, event: ChatroomEvent, _client_tick: ClientTick) {
        match event {
            ChatroomEvent::Created { result } => {
                self.client_state.follow_mut(client_state().chatroom()).pending_ms = None;
                room_event!(self, "chat_room_created", ({ "result": result }));
                if let Some(id) = create_message(result) {
                    let text = self.msg_text(id);
                    self.talk_line(text, if result == 0 { CYAN } else { RED }, ChatChannel::System, 0x00D6);
                }
                if result != 0 {
                    return;
                }
                // The info of the request (mode + 0x3C0): room id -1 until a 0x00DF names it; the creator is the owner.
                let name = self.client_state.follow(client_state().player_name()).clone();
                let own_id = self.own_account_id();
                let room = self.client_state.follow(client_state().chatroom());
                let info = room.requested.clone().unwrap_or_default();
                let info = ChatRoomInfo {
                    owner_id: own_id,
                    room_id: u32::MAX,
                    users: 1,
                    ..info
                };
                self.room_open(info, vec![(name, 0)]);
            }
            ChatroomEvent::Display { info } => {
                room_event!(self, "chat_room_sign", ({ "room_id": info.room_id, "owner_id": info.owner_id, "title": info.title, "users": info.users, "limit": info.limit, "kind": info.kind }));
                self.room_load_sign_bitmaps();
                let room = self.client_state.follow_mut(client_state().chatroom());
                room.signs.retain(|sign| sign.room_id != info.room_id && sign.owner_id != info.owner_id);
                room.signs.push(info);
            }
            ChatroomEvent::Destroyed { room_id } => {
                let room = self.client_state.follow_mut(client_state().chatroom());
                room.signs.retain(|sign| sign.room_id != room_id);
                if room.current.as_ref().is_some_and(|current| current.room_id == room_id) {
                    self.room_close();
                }
            }
            ChatroomEvent::JoinFailed { result } => {
                self.client_state.follow_mut(client_state().chatroom()).pending_ms = None;
                room_event!(self, "chat_room_join_failed", ({ "result": result }));
                if let Some(id) = join_fail_message(result) {
                    let text = self.msg_text(id);
                    self.talk_line(text, RED, ChatChannel::System, 0x00DA);
                }
            }
            ChatroomEvent::Entered { room_id, members } => {
                let room = self.client_state.follow_mut(client_state().chatroom());
                room.pending_ms = None;
                // 0x7BAF30 looks the room up by the owner actor's sign.
                let Some(mut info) = room.signs.iter().find(|sign| sign.room_id == room_id).cloned() else {
                    return;
                };
                let members: Vec<(String, u32)> = members.into_iter().map(|(role, name)| (name, role)).collect();
                // 0x7BB209: the user count of the copied sign info becomes the number of members in the packet.
                info.users = members.len() as _;
                self.room_open(info, members);
            }
            ChatroomEvent::MemberJoined { users, name } => {
                let room = self.client_state.follow_mut(client_state().chatroom());
                if room.current.is_none() {
                    return;
                }
                room.add_member(&name, 1);
                if let Some(current) = room.current.as_mut() {
                    current.users = users;
                }
                self.room_member_sound(&name);
                self.room_retitle();
                let text = self.msg_text(179).replacen("%s", &name, 1);
                self.room_line(text, ENTER);
            }
            ChatroomEvent::MemberLeft { users, name, kind } => {
                if self.client_state.follow(client_state().chatroom()).current.is_none() {
                    return;
                }
                let own = self.client_state.follow(client_state().player_name()).clone();
                if name == own {
                    room_event!(self, "chat_room_left", ({ "kind": kind }));
                    self.room_close();
                    return;
                }
                let room = self.client_state.follow_mut(client_state().chatroom());
                room.remove_member(&name);
                if let Some(current) = room.current.as_mut() {
                    current.users = users;
                }
                self.room_retitle();
                let id = if kind == 1 { 181 } else { 180 };
                let text = self.msg_text(id).replacen("%s", &name, 1);
                self.room_line(text, LEAVE);
            }
            ChatroomEvent::Changed { info } => {
                let room = self.client_state.follow_mut(client_state().chatroom());
                if let Some(current) = room.current.as_mut() {
                    *current = info;
                    self.room_retitle();
                }
            }
            ChatroomEvent::RoleChanged { role, name } => {
                let room = self.client_state.follow_mut(client_state().chatroom());
                if room.current.is_some() {
                    room.set_member(&name, role);
                    room_event!(self, "chat_room_role", ({ "name": name, "role": role }));
                }
            }
        }
    }
}
