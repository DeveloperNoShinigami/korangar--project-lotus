//! Input events of the clan: the window toggle and the clan chat send (kro_c1.exe mode message 0x121).

use korangar_networking::SendChannel;

use super::windows::ClanWindow;
use crate::Client;
use crate::features::friends::data::{clan_images, data};
use crate::features::guild::manner;
use crate::interface::windows::WindowClass;
use crate::loaders::ImageType;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// EFST_BERSERK: no clan chat while it is on (0x883B10 looks it up in the own status list).
const BERSERK: u16 = 107;

/// An event triggered by the user for the clan (`InputEvent::Clan`).
#[derive(Clone, Debug)]
pub enum ClanInput {
    /// Open or close the clan window (CLANWND_ONOFF; only while playing).
    ToggleWindow,
    /// Send a clan chat line. `public` is the chat window's send target "clan": outside a clan the line goes to the
    /// public chat instead (msg 6); `/cl` and `/clanchat` drop it.
    Chat { text: String, public: bool },
}

impl Client {
    /// Handles one `InputEvent::Clan`.
    pub(crate) fn handle_clan_input(&mut self, event: ClanInput) {
        match event {
            ClanInput::ToggleWindow => {
                if self.client_state.try_follow(this_entity()).is_none() {
                    return;
                }
                if self.interface.is_window_with_class_open(WindowClass::Clan) {
                    self.interface.close_window_with_class(WindowClass::Clan);
                    return;
                }
                // OnCreate 0xA43E94: "Clan Level" becomes 1 while in a clan.
                let clan = self.client_state.follow_mut(client_state().clan());
                if clan.joined {
                    clan.level = 1;
                }
                self.clan_load_images();
                let labels = [2357, 2356, 2362, 2363, 2364, 2358, 2359, 2360].map(|id| self.msg_text(id));
                self.interface.open_window(ClanWindow {
                    title: self.msg_text(2355),
                    labels,
                });
            }
            ClanInput::Chat { text, public } => {
                if text.is_empty() {
                    return;
                }
                // 0x793C8D: outside a clan the /cl line is dropped; the chat window's clan target sends it publicly.
                if !self.client_state.follow(client_state().clan()).joined {
                    if public {
                        let name = self.client_state.follow(client_state().player_name()).clone();
                        let _ = self.networking_system.send_chat_message(&name, &text);
                    }
                    return;
                }
                use crate::features::status::StatusStatePathExt;
                let own = self.own_account_id();
                let berserk = self
                    .client_state
                    .follow(client_state().status().entities())
                    .get(&own)
                    .is_some_and(|status| status.effects.iter().any(|effect| effect.index == BERSERK));
                if berserk {
                    return;
                }
                // 0x793CA0: at most 0x16A bytes, the manner.txt replace; the repeat guard 0x7899D0 always passes
                // (its first branch jumps to `xor al, al`). "%s : %s%s" (no language prefix), dropped past 0xDC bytes.
                let mut bytes = encoding_rs::EUC_KR.encode(&text).0.into_owned();
                bytes.truncate(0x16A);
                let text = encoding_rs::EUC_KR.decode(&bytes).0.into_owned();
                let text = manner::filter_chat(&text, manner::words(&self.game_file_loader));
                let line = format!("{} : {}", self.client_state.follow(client_state().player_name()), text);
                if encoding_rs::EUC_KR.encode(&line).0.len() > 0xDC {
                    return;
                }
                // 0x098D; no local echo, the server sends the line back as 0x098E.
                let _ = self.networking_system.send_channel_chat(SendChannel::Clan, line);
            }
        }
    }

    /// The illustration and the emblem of the clan window from the game files (UIClanInfoManageWnd 0xA44270 / 0xA44940), the
    /// file names from `friends_clan.ron` and the fallback only when the loader does not find the file (`clan_images`).
    pub(crate) fn clan_load_images(&mut self) {
        let data = data(&self.game_file_loader);
        let (id, joined) = {
            let clan = self.client_state.follow(client_state().clan());
            (clan.id, clan.joined)
        };
        let (illustration, emblem) = clan_images(data, id, joined, |path| self.texture_loader.get_or_load(path, ImageType::Color).ok());
        let clan = self.client_state.follow_mut(client_state().clan());
        clan.illustration = illustration;
        clan.emblem = emblem;
    }
    /// `/cl text` and `/clanchat text` (two words at least, parser 0x858085). Returns `true` when consumed.
    pub(crate) fn clan_chat_command(&mut self, text: &str) -> bool {
        let Some(rest) = text.strip_prefix("/cl ").or_else(|| text.strip_prefix("/clanchat ")) else {
            return false;
        };
        // Fewer than two words falls through to the other commands; the argument keeps its leading blanks.
        if rest.trim().is_empty() {
            return false;
        }
        self.handle_clan_input(ClanInput::Chat {
            text: rest.to_owned(),
            public: false,
        });
        true
    }
}
