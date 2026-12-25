//! Input events of the chat feature (chat window, MCP tools).

use korangar_networking::SendChannel;

use super::state::{PendingWhisper, TalkStatePathExt};
use crate::Client;
use crate::state::{ClientStatePathExt, client_state};

/// An event triggered by the user through the chat window (`InputEvent::Talk`).
#[derive(Clone, Debug)]
pub enum TalkInput {
    /// Whisper `text` to the character `name` (the name box of the chat window).
    Whisper { name: String, text: String },
    /// Send `text` on a channel with its own packet (party, guild, clan, battle, GM broadcasts).
    Channel { channel: SendChannel, text: String },
    /// Block (`ignore = true`) or allow the whispers of one character.
    Ignore { name: String, ignore: bool },
    /// Block or allow the whispers of everybody.
    IgnoreAll { ignore: bool },
    /// Ask the server for the ignore list.
    RequestIgnoreList,
    /// Show msgstringtable row `id` in a message box (for example 1578 "Cannot add more." past the last tab).
    ShowMessage { id: u32 },
    /// Open the battle message option window for a tab, or close it when it shows that tab already (message 6 /
    /// 0xB9, 0x5D52A4): `None` the selected tab of the chat window (`battle_option2`), `Some(id)` the detached tab `id`
    /// (`battle_option` of its window, 0x5DD0B4).
    BattleOptions { detached: Option<u32> },
    /// `stickoff`: tear the selected tab off into its own window (UINewChatWnd message 0x75, 0x5D74C4).
    DetachTab,
    /// Put the detached tab `id` back (chat message 0x76): `stickon` of its window `window_id`, or (`released`) the
    /// left button released over that window (OnLBtnUp 0x5D24A0), which only counts when the window lies on the chat
    /// window.
    AttachTab { id: u32, window_id: u64, released: bool },
    /// `wnd_mini` of the window `window_id` of the detached tab `id` (button 0xC2, 0x5DD116): the tab is dropped.
    DropTab { id: u32, window_id: u64 },
    /// Left button pressed on the window of the detached tab `id` (OnLBtnDown 0x5D2090): with the tab edit flag an
    /// open option window shows that tab (message 6 / 0xB9, mode 2).
    PressSubChat { id: u32 },
    /// `battle_option` (+) of the chat window (0x5D8DA0).
    AddTab,
    /// `wnd_mini` (-) of the chat window (0x5D9052).
    RemoveTab,
    /// Show msgstringtable row `id` as a red chat line (category 0, shown in every tab).
    RedLine { id: u32 },
}

impl Client {
    /// Handles one `InputEvent::Talk`.
    pub(crate) fn handle_chat_input(&mut self, event: TalkInput) {
        match event {
            TalkInput::Whisper { name, text } => {
                // The own line goes to the window with the 0x09DF result (kro_c1.exe 0x79F7C0).
                if self.networking_system.send_whisper(name.clone(), text.clone()).is_ok() {
                    self.client_state
                        .follow_mut(client_state().chat().pending_whispers())
                        .push(PendingWhisper { name, text });
                }
            }
            // w3-r18-friends-clan: the clan target runs the clan send (mode message 0x121, 0x6404B5).
            TalkInput::Channel {
                channel: SendChannel::Clan,
                text,
            } => self.handle_clan_input(crate::features::clan::ClanInput::Chat { text, public: true }),
            TalkInput::Channel { channel, text } => {
                let line = match channel {
                    SendChannel::Broadcast | SendChannel::LocalBroadcast => text,
                    _ => format!("{} : {}", self.client_state.follow(client_state().player_name()), text),
                };
                let _ = self.networking_system.send_channel_chat(channel, line);
            }
            TalkInput::Ignore { name, ignore } => {
                *self.client_state.follow_mut(client_state().chat().last_ignore_name()) = name.clone();
                let _ = self.networking_system.ignore_player(name, ignore);
            }
            TalkInput::IgnoreAll { ignore } => {
                let _ = self.networking_system.ignore_all(ignore);
            }
            TalkInput::RequestIgnoreList => {
                let _ = self.networking_system.request_ignore_list();
            }
            TalkInput::ShowMessage { id } => {
                let message = self.msg_text(id);
                self.interface.open_window(crate::interface::windows::ErrorWindow::new(message));
            }
            TalkInput::BattleOptions { detached } => {
                use crate::interface::windows::WindowClass;

                let open = self.interface.is_window_with_class_open(WindowClass::BattleOptions);
                let target = &mut self.client_state.follow_mut(client_state().chat_window()).option_target;
                if open && *target == detached {
                    self.interface.close_window_with_class(WindowClass::BattleOptions);
                    return;
                }
                *target = detached;
                if !open {
                    let labels = super::CATEGORY_MESSAGES.iter().map(|id| self.msg_text(*id)).collect();
                    let window = super::BattleOptionsWindow::new(client_state().chat_window(), self.msg_text(1777), labels);
                    self.interface.open_window(window);
                }
            }
            TalkInput::DetachTab => {
                use crate::interface::windows::{DetachedTab, SubChatWindow, WindowClass};

                // Only with the tab edit flag (0x113433C) and more than one tab; the tab before it is selected next.
                let window = self.client_state.follow_mut(client_state().chat_window());
                if !window.can_drag || window.tabs.len() <= 1 {
                    return;
                }
                let active = window.active_tab.min(window.tabs.len() - 1);
                let tab = window.tabs.remove(active);
                window.active_tab = active.saturating_sub(1);
                // 0x5D76ED: 0x5B94C0 shows the new selection in an open option window.
                window.option_target = None;
                let id = window.next_detached;
                window.next_detached += 1;
                let title = tab.name.clone();
                window.detached.push(DetachedTab { id, tab, scroll: 0 });
                let sub = SubChatWindow::new(client_state().chat_window(), client_state().chat_messages(), id, title);
                // The new window is moved to the chat window's corner and grabbed there (0x5D7746: Move to the chat
                // window, then OnLBtnDown at the mouse less the tab's place), so it follows the mouse until the button is
                // released and jumps under the torn tab with the first move.
                let chat = self.interface.windows_info().into_iter().find(|(class, ..)| *class == Some(WindowClass::Chat));
                match chat {
                    Some((_, _, chat)) => {
                        let root = client_state();
                        let state = self.client_state.get(&root);
                        let window = self.client_state.follow(client_state().chat_window());
                        let (position, shift) = window.detached_position(state, chat, active);
                        self.interface.open_window_dragged(sub, position, shift);
                    }
                    None => self.interface.open_window(sub),
                }
            }
            TalkInput::AttachTab { id, window_id, released } => {
                use crate::interface::windows::WindowClass;

                let window = self.client_state.follow(client_state().chat_window());
                if !window.can_drag || !window.detached.iter().any(|detached| detached.id == id) {
                    return;
                }
                if released {
                    // OnLBtnUp 0x5D24A0: the left edge within the chat window's width and the bottom edge within its height.
                    let windows = self.interface.windows_info();
                    let area = |wanted: &dyn Fn(Option<WindowClass>, u64) -> bool| {
                        windows.iter().find(|(class, id, _)| wanted(*class, *id)).map(|(.., area)| *area)
                    };
                    let (Some(chat), Some(sub)) = (area(&|class, _| class == Some(WindowClass::Chat)), area(&|_, id| id == window_id)) else {
                        return;
                    };
                    let bottom = sub.top + sub.height;
                    let over = (chat.left..=chat.left + chat.width).contains(&sub.left) && (chat.top..=chat.top + chat.height).contains(&bottom);
                    if !over {
                        return;
                    }
                }
                let window = self.client_state.follow_mut(client_state().chat_window());
                match window.reattach(id) {
                    // The tab is selected and an open option window moves to it (reattach clears the target).
                    Ok(true) => self.interface.close_window(window_id),
                    Ok(false) => {}
                    Err(message) => self.handle_chat_input(TalkInput::RedLine { id: message }),
                }
            }
            TalkInput::AddTab => {
                use crate::interface::windows::SubChatWindow;

                let window = self.client_state.follow_mut(client_state().chat_window());
                match window.add_tab() {
                    Ok(None) => {}
                    Ok(Some(id)) => {
                        let title = window.detached.last().map(|detached| detached.tab.name.clone()).unwrap_or_default();
                        let sub = SubChatWindow::new(client_state().chat_window(), client_state().chat_messages(), id, title);
                        // One window per detached tab: open it even while another sub chat window is open.
                        self.interface.open_window_cascaded(sub, 0.0);
                    }
                    Err(message) => self.handle_chat_input(TalkInput::ShowMessage { id: message }),
                }
            }
            TalkInput::RemoveTab => {
                use crate::interface::windows::WindowClass;

                if self.client_state.follow_mut(client_state().chat_window()).remove_tab() {
                    self.interface.close_window_with_class(WindowClass::BattleOptions);
                }
            }
            TalkInput::PressSubChat { id } => {
                use crate::interface::windows::WindowClass;

                let open = self.interface.is_window_with_class_open(WindowClass::BattleOptions);
                let window = self.client_state.follow_mut(client_state().chat_window());
                if open && window.can_drag && window.detached.iter().any(|detached| detached.id == id) {
                    window.option_target = Some(id);
                }
            }
            TalkInput::DropTab { id, window_id } => {
                use crate::interface::windows::WindowClass;

                let window = self.client_state.follow_mut(client_state().chat_window());
                window.detached.retain(|detached| detached.id != id);
                // Message 6 / 0xB9 mode 1 (0x5DD1F2): an option window showing the tab closes.
                if window.option_target == Some(id) {
                    window.option_target = None;
                    self.interface.close_window_with_class(WindowClass::BattleOptions);
                }
                self.interface.close_window(window_id);
            }
            TalkInput::RedLine { id } => {
                let text = self.msg_text(id);
                let red = korangar_networking::MessageColor::Rgb { red: 255, green: 0, blue: 0 };
                self.talk_line(text, red, super::ChatChannel::System, 0);
            }
        }
    }

    /// Chat-box prefixes of the original client: `% text` party, `$ text` guild, `/ex name`, `/in name`, `/exall`,
    /// `/inall`. Returns `true` when the line was consumed.
    pub(crate) fn chat_command(&mut self, text: &str) -> bool {
        // w3-r14-cart-vending: `/showshop` (0x8584D1, also "/노점보기") toggles the shop signs (0x781449 -> 0x643EF0).
        if matches!(text.trim_end(), "/showshop" | "/노점보기") {
            let vending = self.client_state.follow_mut(client_state().vending());
            vending.hide_signs = !vending.hide_signs;
            return true;
        }
        // w3-r10-party: `/organize Name` keeps the name for the party setup dialog (social.md section 1).
        if let Some(name) = text.strip_prefix("/organize ") {
            self.handle_party_input(crate::features::party::PartyInput::Organize { name: name.trim().to_owned() });
            return true;
        }
        // `/recruit` and `/booking` of the booking help (party_booking_config.lub `PartyBookingHelp`).
        if let Some(event) = match text.trim_end() {
            "/recruit" => Some(crate::features::party::PartyInput::OpenRecruit),
            "/booking" => Some(crate::features::party::PartyInput::ToggleBookingList),
            _ => None,
        } {
            self.handle_party_input(event);
            return true;
        }
        let input = if let Some(rest) = text.strip_prefix('%') {
            TalkInput::Channel {
                channel: SendChannel::Party,
                text: rest.trim_start().to_owned(),
            }
        } else if let Some(rest) = text.strip_prefix('$') {
            TalkInput::Channel {
                channel: SendChannel::Guild,
                text: rest.trim_start().to_owned(),
            }
        } else if text == "/exall" {
            TalkInput::IgnoreAll { ignore: true }
        } else if text == "/inall" {
            TalkInput::IgnoreAll { ignore: false }
        } else if let Some(name) = text.strip_prefix("/ex ") {
            TalkInput::Ignore {
                name: name.trim().to_owned(),
                ignore: true,
            }
        } else if let Some(name) = text.strip_prefix("/in ") {
            TalkInput::Ignore {
                name: name.trim().to_owned(),
                ignore: false,
            }
        } else {
            // w3-r18-friends-clan: `/cl`, `/clanchat`, `/hi`.
            if self.clan_chat_command(text) || self.friends_chat_command(text) || self.packet_gaps_chat_command(text) || self.achievements_chat_command(text) || self.traits_chat_command(text) || self.companion_ai_chat_command(text) {
                return true;
            }
            // w3-r11-guild: `/guild Name` creates a guild.
            return self.guild_chat_command(text);
        };
        self.handle_chat_input(input);
        true
    }
}
