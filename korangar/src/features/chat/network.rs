//! Network events of the chat feature.

use korangar_networking::{MessageColor, TalkEvent};
use ragnarok_packets::{ClientTick, EntityId};

use super::msgtable;
use super::state::{BUBBLE_MS, ChatBubble, bubble_now_ms, ChatChannel, EntityFont, TalkStatePathExt, WhisperConversation, WhisperLine};
use crate::Client;
use crate::features::friends::FriendsStatePathExt;
use crate::features::guild::GuildStatePathExt;
use crate::settings::GameSettingsPathExt;
use crate::interface::windows::{CHAT_HEIGHT_STEPS, ChatWindow, ChatWindowStatePathExt, WindowClass};
use crate::state::{ChatMessage, ClientStatePathExt, client_state, this_entity};

/// Original chat colours.
pub(crate) const WHITE: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 255 };
pub(crate) const GREEN: MessageColor = MessageColor::Rgb { red: 0, green: 255, blue: 0 };
pub(crate) const YELLOW: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 0 };

fn rgb((red, green, blue): (u8, u8, u8)) -> MessageColor {
    MessageColor::Rgb { red, green, blue }
}

impl Client {
    /// Adds one chat line with its channel and reports it as MCP event `chat`.
    pub(crate) fn talk_line(&mut self, text: String, color: MessageColor, channel: ChatChannel, packet: u16) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(
                "chat",
                serde_json::json!({ "text": text, "channel": channel.name(), "packet": format!("0x{packet:04X}") }),
            );
        }
        #[cfg(not(feature = "mcp"))]
        let _ = packet;
        self.client_state
            .follow_mut(client_state().chat_messages())
            .push(ChatMessage::with_channel(text, color, channel));
    }

    /// msgstringtable line, or `[msg <id>]` when the table has no such row.
    pub(crate) fn msg_text(&self, id: u32) -> String {
        msgtable::message(&self.game_file_loader, id).unwrap_or_else(|| format!("[msg {id}]"))
    }

    /// `0x642FB0(3)` (case 0x643723): the chat window is made when missing (MakeWindow 1), shown and raised over the
    /// other windows (0x634820); SendMsg 0x10 then takes a collapsed window (0 lines) to 1 line (0x5D939E ->
    /// 0x5DDB60(1)). Called before the line the caller prints, so that the line is seen.
    // ponytail: the guard at 0x643723 ([0x1119D38] != 0 together with replay +0xB6 != 0 skips the show) is not traced;
    // it is treated as "show".
    pub(crate) fn show_chat_window(&mut self) {
        match self.interface.is_window_with_class_open(WindowClass::Chat) {
            true => self.interface.move_window_with_class_to_top(WindowClass::Chat),
            false => self
                .interface
                .open_window(ChatWindow::new(client_state().chat_window(), client_state().chat_messages())),
        }
        let step = self.client_state.follow_mut(client_state().chat_window().height_step());
        if *step == CHAT_HEIGHT_STEPS - 1 {
            *step = 0;
        }
    }

    /// kro_c1.exe 0x62A3C0 (called by 0x7AFBCB for received and 0x79F884 for own whispers): an open 1:1 window of
    /// `partner` takes `Name : text`; a closed one opens when the friend option allows it (UIFriendOptionWnd:
    /// AutoOpen1to1Window_Friend for friends, AutoOpen1to1Window for the others, both 1 by default). Otherwise the line
    /// goes to the chat window (w3-r18-friends-clan, see `whisper_chat_line`). The own name never opens a window.
    ///
    /// `sender_id` is the character id of the partner (the code in a new window's title).
    pub(crate) fn whisper_line(&mut self, partner: &str, speaker: &str, text: &str, own: bool, sender_id: u32, admin: bool) {
        let open = self
            .client_state
            .follow(client_state().chat().whispers())
            .iter()
            .any(|conversation| conversation.open && conversation.name.eq_ignore_ascii_case(partner));
        let friends = self.client_state.follow(client_state().friends());
        let is_friend = friends.is_friend(partner);
        let options = *self.client_state.follow(client_state().game_settings().whisper_options());
        let option = options[usize::from(is_friend)];
        let own_name = self.client_state.follow(client_state().player_name()) == partner;
        // 0x7AFA80 (received, before the own-name check 0x7B0667) and 0x62A3C0 (own, strangers when AutoOpen1to1Window is
        // on, before the window is made): MSI 0x395 / 0x397 when the name looks like a friend or guildsman.
        if !own && !is_friend && !admin && !self.is_guild_member_named(partner) {
            self.lookalike_warning(partner, 0x0097);
        }
        if own && !is_friend && options[0] && !self.is_guild_member_coded(sender_id) {
            self.lookalike_warning(partner, 0x09DF);
        }
        // 0x79FA3F-0x79FA8D: the own line of a result 0 with no window open is swallowed (no window, no yellow line) while the
        // /hi counter [0x113BD39] runs, and the counter goes down by one.
        if own && !open {
            let counter = self.client_state.follow_mut(client_state().friends().hi_counter());
            if *counter > 0 {
                *counter -= 1;
                return;
            }
        }
        if !open && (!option || own_name) {
            // 0x7B0667: a whisper from the own name prints nothing.
            if !(own_name && !own) {
                self.whisper_chat_line(partner, text, own, sender_id, admin);
            }
            return;
        }
        let index = self.whisper_conversation(partner);
        let conversation = &mut self.client_state.follow_mut(client_state().chat().whispers())[index];
        conversation.lines.push(WhisperLine {
            text: format!("{speaker} : {text}"),
            own,
        });
        conversation.scroll = 0;
        self.open_whisper_window(partner, sender_id);
    }

    /// 0x867E50: the name is in the guild list.
    fn is_guild_member_named(&self, name: &str) -> bool {
        self.client_state.follow(client_state().guild().members()).iter().any(|member| member.name == name)
    }

    /// 0x868030: the character id is in the guild list.
    fn is_guild_member_coded(&self, character_id: u32) -> bool {
        self.client_state.follow(client_state().guild().members()).iter().any(|member| member.character_id == character_id)
    }

    /// 0x867740 (friend list) then 0x867660 (guild list) with the predicate 0x850440; prints MSI 0x395 / 0x397 in 0xFFFF
    /// through 0x642FB0 op 1. The receive path prints a second time (0x7B0530, op 0x13): ops 1 and 0x13 share the handler
    /// 0x6434B7, which calls vtbl[0x88](0, msg, text, colour) of [mgr+0x1B0] (UINewChatWnd, ctor 0x5B44D0, vtable 0xD22CD0,
    /// slot 0x88 = 0x5D7390) with msg 0x25 for op 1 and 0x73 for op 0x13 (0x643561). Both msgs reach the same case 0x5D7F1E,
    /// whose first instructions are `cmp [ebp+0xC], 0x73; je 0x5D93B6` (xor eax, eax; return): the op 0x13 call draws
    /// nothing, so the receive path shows exactly one line, like the send path.
    fn lookalike_warning(&mut self, name: &str, packet: u16) {
        use crate::features::friends::lookalike;
        let friend = self.client_state.follow(client_state().friends().list()).iter().any(|friend| lookalike(name, &friend.name));
        let message = match friend {
            true => Some(917),
            false => self
                .client_state
                .follow(client_state().guild().members())
                .iter()
                .any(|member| lookalike(name, &member.name))
                .then_some(919),
        };
        if let Some(message) = message {
            let text = self.msg_text(message);
            self.talk_line(text, YELLOW, ChatChannel::System, packet);
        }
    }

    /// The chat line of a whisper no 1:1 window took, yellow (0xFFFF):
    /// - received (0x7B0063): `[ Friend NAME (CODE) ] : MSG`, `[ NAME (CODE) ] : MSG` (the admin flag, category 0x16),
    ///   `[ Member NAME (CODE) ] : MSG` (guild member), else `( From NAME [CODE] ) : MSG`; the code only when non-zero;
    /// - own (0x79F884): `[ To NAME (CODE) ] : MSG` for a friend or guild member, else `( To NAME (CODE) : MSG`.
    fn whisper_chat_line(&mut self, partner: &str, text: &str, own: bool, code_id: u32, admin: bool) {
        let friend = self.client_state.follow(client_state().friends()).is_friend(partner);
        let member = self
            .client_state
            .follow(client_state().guild().members())
            .iter()
            .any(|member| member.name == partner);
        let code = character_code(code_id);
        let line = match own {
            true if friend || member => format!("[ To {partner} ({code}) ] : {text}"),
            true => format!("( To {partner} ({code}) : {text}"),
            false => {
                let round = match code_id {
                    0 => String::new(),
                    _ => format!(" ({code})"),
                };
                match () {
                    _ if friend => format!("[ Friend {partner}{round} ] : {text}"),
                    _ if admin => format!("[ {partner}{round} ] : {text}"),
                    _ if member => format!("[ Member {partner}{round} ] : {text}"),
                    _ => match code_id {
                        0 => format!("( From {partner} ) : {text}"),
                        _ => format!("( From {partner} [{code}] ) : {text}"),
                    },
                }
            }
        };
        self.talk_line(line, YELLOW, ChatChannel::Whisper, if own { 0x09DF } else { 0x0097 });
    }

    /// Index of the conversation with `partner`, created when there is none.
    pub(crate) fn whisper_conversation(&mut self, partner: &str) -> usize {
        let whispers = self.client_state.follow_mut(client_state().chat().whispers());
        let index = match whispers.iter().position(|conversation| conversation.name.eq_ignore_ascii_case(partner)) {
            Some(index) => index,
            None => {
                let id = whispers.len() as u32;
                whispers.push(WhisperConversation {
                    id,
                    name: partner.to_owned(),
                    lines: Vec::new(),
                    input: String::new(),
                    open: false,
                    scroll: 0,
                });
                whispers.len() - 1
            }
        };
        index
    }

    /// Opens the 1:1 window of `partner` unless it is open (also the "Open 1:1 Chat" menu entry of the party window).
    pub(crate) fn open_whisper_window(&mut self, partner: &str, sender_id: u32) {
        self.open_whisper_window_tagged(partner, sender_id, None);
    }

    /// [`Self::open_whisper_window`] with the tag a caller passes when the partner is no friend (0x642FB0 case 0xE,
    /// third argument): the player menu's "Open 1:1 Chat" passes the exe's "GuildMember" for an own-guild member
    /// (0x78BC88-0x78BCBB).
    pub(crate) fn open_whisper_window_tagged(&mut self, partner: &str, sender_id: u32, other_tag: Option<String>) {
        use rust_state::{ManuallyAssertExt, VecLookupExt};

        let index = self.whisper_conversation(partner);
        let conversation = &mut self.client_state.follow_mut(client_state().chat().whispers())[index];
        if std::mem::replace(&mut conversation.open, true) {
            return;
        }
        let id = conversation.id;

        // Title (0x642FB0 case 0xE): "With  name", with a tag the name becomes "name  (tag)  *^_^*" (0x64313D-0x643171):
        // friends get msgstringtable 102, guild members (0x868030 of the character id) "GuildMember", else the
        // caller's tag.
        let friend = self.client_state.follow(client_state().friends()).is_friend(partner);
        let member = sender_id != 0
            && self
                .client_state
                .follow(client_state().guild().members())
                .iter()
                .any(|member| member.character_id == sender_id);
        let tag = match (friend, member) {
            (true, _) => Some(self.msg_text(102)),
            (false, true) => Some("GuildMember".to_owned()),
            _ => other_tag,
        };
        let name = match tag {
            Some(tag) => format!("{partner}  ({tag})  *^_^*"),
            None => partner.to_owned(),
        };
        // OnDraw 0x595FD0: "With  %s [%s]" when the window has a code (0x8506B0 of the sender id, 0x62A4B2).
        let code = character_code(sender_id);
        let title = match code.is_empty() {
            true => format!("With  {name}"),
            false => format!("With  {name} [{code}]"),
        };
        // 0x62A4F0: a new window first asks 0x5013D0 for "..\..\BGM\Msg_NewMsg.wav" (the BGM folder of the client root,
        // resolved by FindFirstFileA; no GRF key can match the ".."); that file plays at scale 1.0 (0x90E8A0) when it
        // loads. Without it the window plays 버튼소리.wav while the alarm option of UIFriendOptionWnd
        // (PlaySound_Open1to1Window) is on (0x62A57A). The shipped client has no Msg_NewMsg.wav.
        let alarm = self.client_state.follow(client_state().game_settings().whisper_options())[2];
        let branch = if self.game_file_loader.file_exists("bgm\\msg_newmsg.wav") {
            let sound = self.audio_engine.load("..\\..\\BGM\\Msg_NewMsg.wav");
            self.audio_engine.play_sound_effect(sound);
            "msg_newmsg_wav"
        } else if alarm {
            self.audio_engine.play_sound_effect(self.main_menu_click_sound_effect);
            "click_fallback"
        } else {
            "silent"
        };
        // Which branch of 0x62A4F0 ran (the audio itself cannot be captured).
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("whisper_sound", serde_json::json!({ "branch": branch, "alarm_option": alarm }));
        }
        #[cfg(not(feature = "mcp"))]
        let _ = branch;
        let path = client_state().chat().whispers().lookup(id).manually_asserted();
        // Later windows cascade by 17 px (0x643294).
        self.interface.open_window_cascaded(super::window::WhisperWindow::new(path, title), 17.0);
    }

    /// Battle message of a hit with damage (kro_c1.exe 0x74F1E0): msgstringtable 1605 when the player is hit, 1607
    /// when the player hits, yellow, category 15. The name loses its `#` suffix; 1604 "Someone" when unknown.
    // ponytail: party variants 1606 / 1608 (1608 is category 16, colour 0xC8C8FF, 0x74F762) need party membership,
    // which this tree does not hold yet; owned by w3-r10-party. Add the branch when that package lands.
    pub(crate) fn battle_line(&mut self, source: EntityId, destination: EntityId, damage: Option<usize>) {
        let Some(damage) = damage.filter(|damage| *damage > 0) else {
            return;
        };
        let Some(player) = self.own_talk_entity() else {
            return;
        };
        let (message, other) = match (source == player, destination == player) {
            (_, true) => (1605, source),
            (true, false) => (1607, destination),
            _ => return,
        };
        let name = self
            .client_state
            .follow(client_state().entities())
            .iter()
            .find(|entity| entity.get_entity_id() == other)
            .and_then(|entity| entity.get_details())
            .map(|details| details.split('#').next().unwrap_or_default().to_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| self.msg_text(1604));
        // The template carries `%s` before `%d`; the original fills them in that order.
        let text = self
            .msg_text(message)
            .replacen("%s", &name, 1)
            .replacen("%d", &damage.to_string(), 1);
        self.talk_line(text, YELLOW, ChatChannel::Combat, 0x08C8);
    }

    fn own_talk_entity(&self) -> Option<EntityId> {
        self.client_state.try_follow(this_entity()).map(|player| player.get_entity_id())
    }

    fn add_bubble(&mut self, entity_id: EntityId, text: String) {
        let now = bubble_now_ms();
        let bubbles = self.client_state.follow_mut(client_state().chat().bubbles());
        bubbles.retain(|bubble| bubble.entity_id != entity_id && bubble.expires_ms > now);
        bubbles.push(ChatBubble {
            entity_id,
            text,
            expires_ms: now + BUBBLE_MS,
        });
    }

    #[cfg(feature = "mcp")]
    fn talk_event(&self, kind: &str, data: serde_json::Value) {
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event(kind, data);
        }
    }

    #[cfg(not(feature = "mcp"))]
    fn talk_event<T>(&self, _kind: &str, _data: T) {}

    /// Handles one `NetworkEvent::Talk`.
    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    pub(crate) fn handle_chat_event(&mut self, event: TalkEvent, _client_tick: ClientTick) {
        #[cfg(not(feature = "mcp"))]
        macro_rules! json {
            ($($t:tt)*) => {
                ()
            };
        }
        #[cfg(feature = "mcp")]
        use serde_json::json;

        match event {
            TalkEvent::EntityChat {
                entity_id,
                text,
                color,
                packet,
            } => {
                // w3-r15-chatroom: in a room others' 0x008D go to the room window only (0x7C6710).
                if packet == 0x008D && self.room_takes_chat(&text, false) {
                    return;
                }
                let own = self.own_talk_entity() == Some(entity_id);
                // dispbottom (0x02C1 on the own entity) only goes to the chat window.
                let channel = if own && packet == 0x02C1 { ChatChannel::System } else { ChatChannel::Normal };
                if !(own && packet == 0x02C1) {
                    self.add_bubble(entity_id, text.clone());
                }
                self.talk_line(text, color.map(rgb).unwrap_or(WHITE), channel, packet);
            }
            TalkEvent::OwnChat { text } => {
                // w3-r15-chatroom: in a room the own 0x008E goes to the room window only (0x7A0CDD).
                if self.room_takes_chat(&text, true) {
                    return;
                }
                let name = self.client_state.follow(client_state().player_name()).clone();
                let own_chat = !name.is_empty() && text.starts_with(&format!("{name} : "));
                if own_chat && let Some(entity_id) = self.own_talk_entity() {
                    self.add_bubble(entity_id, text.clone());
                }
                let channel = if own_chat { ChatChannel::Normal } else { ChatChannel::System };
                self.talk_line(text, GREEN, channel, 0x008E);
            }
            TalkEvent::Broadcast { text, color, packet } => {
                self.talk_line(text, color.map(rgb).unwrap_or(YELLOW), ChatChannel::Broadcast, packet);
            }
            TalkEvent::WhisperReceived { sender_id, sender, text, is_admin } => {
                self.talk_event("whisper_received", json!({ "from": sender, "text": text, "admin": is_admin }));
                *self.client_state.follow_mut(client_state().chat().last_whisper_from()) = sender.clone();
                self.whisper_line(&sender, &sender, &text, false, sender_id, is_admin);
            }
            TalkEvent::WhisperResult { result, character_id } => {
                let pending = self.client_state.follow_mut(client_state().chat().pending_whispers());
                let whisper = (!pending.is_empty()).then(|| pending.remove(0));
                let (name, text) = whisper.map(|whisper| (whisper.name, whisper.text)).unwrap_or_default();
                self.talk_event("whisper_result", json!({ "result": result, "to": name, "text": text }));
                // kro_c1.exe 0x79F7C0: 0 puts the own line into the window (its code from the character id); 1, 2 and 3
                // print "(name)" + msgstringtable 148 / 149 / 150 in 0xFFFF (yellow), category 2.
                match result {
                    0 => {
                        let speaker = self.client_state.follow(client_state().player_name()).clone();
                        self.whisper_line(&name, &speaker, &text, true, character_id, false);
                    }
                    1 | 2 | 3 => {
                        // 0x79FB1B: result 1 (no such character / offline) is swallowed while the /hi counter runs; 2 and 3
                        // always print and leave the counter alone.
                        let counter = self.client_state.follow_mut(client_state().friends().hi_counter());
                        if result == 1 && *counter > 0 {
                            *counter -= 1;
                            return;
                        }
                        let message = self.msg_text(147 + u32::from(result));
                        self.talk_line(format!("({name}){message}"), YELLOW, ChatChannel::Whisper, 0x09DF);
                    }
                    _ => {}
                }
            }
            TalkEvent::IgnorePlayerResult { kind, result } => {
                let name = self.client_state.follow(client_state().chat().last_ignore_name()).clone();
                self.talk_event("ignore_result", json!({ "kind": kind, "result": result, "name": name }));
                let list = self.client_state.follow_mut(client_state().chat().ignore_list());
                if result == 0 {
                    list.retain(|entry| !entry.eq_ignore_ascii_case(&name));
                    if kind == 0 {
                        list.push(name.clone());
                    }
                }
                // 193 ": Whispering Blocked." 194 ": ... has failed." 195 ": ... Block List is full." 196 ": Whispering accepted." 197 ": Command has failed."
                let id = match (kind, result) {
                    (0, 0) => 193,
                    (0, 2) => 195,
                    (0, _) => 194,
                    (_, 0) => 196,
                    _ => 197,
                };
                self.talk_line(format!("{name}{}", self.msg_text(id)), MessageColor::Information, ChatChannel::System, 0x00D1);
            }
            TalkEvent::IgnoreAllResult { kind, result } => {
                self.talk_event("ignore_all_result", json!({ "kind": kind, "result": result }));
                if result == 0 {
                    *self.client_state.follow_mut(client_state().chat().ignore_all()) = kind == 0;
                }
                // 58 blocked everyone, 59 failed; 60 allowed everyone, 61 failed.
                let id = match (kind, result) {
                    (0, 0) => 58,
                    (0, _) => 59,
                    (_, 0) => 60,
                    _ => 61,
                };
                self.talk_line(self.msg_text(id), MessageColor::Information, ChatChannel::System, 0x00D2);
            }
            TalkEvent::IgnoreList { names } => {
                self.talk_event("ignore_list", json!({ "names": names }));
                if names.is_empty() {
                    // 192: No Whisper List.
                    self.talk_line(self.msg_text(192), MessageColor::Information, ChatChannel::System, 0x00D4);
                }
                for name in &names {
                    self.talk_line(name.clone(), MessageColor::Information, ChatChannel::System, 0x00D4);
                }
                *self.client_state.follow_mut(client_state().chat().ignore_list()) = names;
            }
            TalkEvent::Message {
                message_id,
                value,
                skill_id,
                color,
                packet,
            } => {
                let template = self.msg_text(message_id);
                let text = match value {
                    Some(value) => msgtable::format_value(&template, value),
                    None => template,
                };
                self.talk_event(
                    "msg",
                    json!({ "packet": format!("0x{packet:04X}"), "id": message_id, "value": value, "skill_id": skill_id, "text": text }),
                );
                self.talk_line(text, color.map(rgb).unwrap_or(GREEN), ChatChannel::System, packet);
            }
            TalkEvent::Font { account_id, font } => {
                self.talk_event("font", json!({ "account_id": account_id, "font": font }));
                let fonts = self.client_state.follow_mut(client_state().chat().fonts());
                fonts.retain(|entry| entry.account_id != account_id);
                if font != 0 {
                    fonts.push(EntityFont { account_id, font });
                }
            }
            TalkEvent::Manner { result } => {
                self.talk_event("manner", json!({ "result": result }));
                // 854: A manner point has been successfully aligned. Types 3/5 are followed by 0x014B with the name.
                if result == 0 {
                    self.talk_line(self.msg_text(854), MessageColor::Information, ChatChannel::System, 0x014A);
                }
            }
            TalkEvent::MannerGiven { kind, name } => {
                self.talk_event("manner_given", json!({ "kind": kind, "name": name }));
                // 387: Received positive manner point from %s. 388: negative.
                let text = msgtable::format_value(&self.msg_text(if kind == 0 { 387 } else { 388 }), &name);
                self.talk_line(text, MessageColor::Information, ChatChannel::System, 0x014B);
            }
        }
    }
}

/// The code of a whisper window title (kro_c1.exe 0x8506B0): the decimal digits of `id` from the most significant
/// one, each replaced through the table 0123456789 -> 3867012495 (leading zeros dropped), with a `-` before the
/// last three digits. 0 gives no code.
pub(crate) fn character_code(id: u32) -> String {
    const DIGITS: [char; 10] = ['3', '8', '6', '7', '0', '1', '2', '4', '9', '5'];
    let mut code = String::new();
    let mut divisor = 1_000_000_000u32;
    let mut rest = id;
    while divisor != 0 {
        if !code.is_empty() && divisor == 100 {
            code.push('-');
        }
        let digit = rest / divisor;
        rest %= divisor;
        if digit != 0 || !code.is_empty() {
            code.push(DIGITS[digit as usize]);
        }
        divisor /= 10;
    }
    code
}

#[cfg(test)]
mod tests {
    use super::character_code;

    #[test]
    fn whisper_codes() {
        assert_eq!(character_code(0), "");
        assert_eq!(character_code(7), "4");
        assert_eq!(character_code(150), "813");
        assert_eq!(character_code(2000001), "6333-338");
        assert_eq!(character_code(150000), "813-333");
    }
}
