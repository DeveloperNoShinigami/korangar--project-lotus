//! RODEX mail (R16, w3-r16-rodex) after kro_c1.exe: the mail icon (window 0x106), the inbox (0x107), the compose
//! window (0x108) and the contents window (0x109) of `CRodexSystemMgr` ([0x122621C]). Facts: work/phase2/exe-facts/rodex.md.
//!
//! - `state.rs`: [`RodexState`] (`ClientState::rodex`).
//! - `network.rs`: `Client::handle_rodex_event` (0x09E7 0x09ED 0x0AC2 0x09F0 0x0A7D 0x09F2 0x09F4 0x09F6 0x0B3F 0x0A05
//!   0x0A07 0x0A12 0x0A51 0x0B63; 0x09EB 0x0260 0x0274 0x0A14 0x0A32 are ignored as in the exe).
//! - `input.rs`: [`RodexInput`] and `Client::handle_rodex_input` (0x0AC0 0x0AC1 0x09EA 0x09F5 0x09F1 0x09F3 0x0B98
//!   0x0A08 0x0A03 0x0B97 0x0A04 0x0A06 0x0A6E).
//! - `windows/`: the four windows. MCP tool `kg_mail` in `mcp/tools/rodex.rs`.

mod input;
mod network;
mod state;
pub mod windows;

pub use self::input::RodexInput;
#[cfg(feature = "mcp")]
pub(crate) use self::network::now_seconds;
#[allow(unused_imports)]
pub use self::state::{RodexAttachment, RodexContents, RodexItem, RodexLink, RodexMail, RodexRecipient, RodexState, RodexStatePathExt};
use self::windows::{RodexComposeWindow, RodexContentsWindow, RodexIconWindow, RodexInboxWindow};
use crate::Client;
use crate::state::{ClientStatePathExt, client_state};

/// Mail slots of the mail being written (session 0x1133C50 + 0x5898, 5 x 0xE8).
pub const MAX_ATTACHMENTS: usize = 5;
/// Rows of an inbox page (y = 121 + 44 k, k = 0..5).
pub const ROWS: usize = 6;

/// The windows that stop both RODEX openers (icon button 0xB8 at 0xA6AB41, tray button 0x1D4 at 0x5D589C), in the exe's
/// order, each with its red chat line (0x642FB0(1, MSI, 0xFF)): refine 0x127 MSI 0xBB0, upgrade 0x157 MSI 0xE83,
/// enchant 0x15B MSI 0xF03.
pub(crate) const OPEN_BLOCKERS: [(u16, u32); 3] = [(0x127, 2992), (0x157, 3715), (0x15B, 3843)];

/// The MSI row of the first open window of [`OPEN_BLOCKERS`] (the opener prints it and toggles nothing).
pub(crate) fn open_blocker(is_open: impl Fn(u16) -> bool) -> Option<u32> {
    OPEN_BLOCKERS.iter().find(|(window, _)| is_open(*window)).map(|(_, id)| *id)
}

/// The list order of the inbox (std::sort 0xACEDC0 from 0xAD38B7 / 0xAD392F / 0xAD39AF, comparator 0xACDDF2-0xACDE0C):
/// unread (node+0x18) first, then the signed dword node+0x34 descending. node+0x34 is record+0x1C, which no record
/// builder writes (0x7F6606 / 0x7FCC7C / 0x7E5728 copy the uninitialised [ebp-0x18C]): one packet gives every record
/// the same value, so the pre-sort order decides, and the mail maps are std::greater<int64> (0x817480): descending id.
// ponytail: equal keys across packets or >32 mails per box (introsort) depend on that uninitialised stack value; the
// descending-id order of one packet is the deterministic part.
pub(crate) fn sorted<'a>(mails: impl Iterator<Item = &'a RodexMail>) -> Vec<&'a RodexMail> {
    let mut mails: Vec<&RodexMail> = mails.collect();
    mails.sort_by(|a, b| a.read.cmp(&b.read).then(b.mail_id.cmp(&a.mail_id)));
    mails
}

/// The age text of a row (0xAD3530): `None` once the mail has expired (the exe erases the row), else the MSI row and
/// the number for "%d day" / "%d hour" / "%d minute".
pub(crate) fn age_text(remaining_seconds: i64) -> Option<(u32, i64)> {
    match remaining_seconds {
        ..=0 => None,
        86400.. => Some((2852, remaining_seconds / 86400)),
        3600.. => Some((2851, remaining_seconds / 3600)),
        _ => Some((2850, remaining_seconds / 60)),
    }
}

/// The ids 0x0AC0 / 0x0AC1 carry: the largest mail id of box 0, box 2 and box 1 (0 for an empty box).
pub(crate) fn newest_ids(mails: &[RodexMail]) -> [u64; 3] {
    [0u8, 2, 1].map(|box_type| {
        mails
            .iter()
            .filter(|mail| mail.box_type == box_type)
            .map(|mail| mail.mail_id)
            .max()
            .unwrap_or(0)
    })
}

/// The local search (0xAD3E20 title / 0xAD3B10 sender): a substring match over all three boxes, in list order.
pub(crate) fn search(mails: &[RodexMail], text: &str, by_sender: bool) -> Vec<(u8, u64)> {
    sorted(mails.iter().filter(|mail| {
        let field = if by_sender { &mail.sender } else { &mail.title };
        !mail.deleted && field.contains(text)
    }))
    .into_iter()
    .map(|mail| (mail.box_type, mail.mail_id))
    .collect()
}

/// Record +0x1AC (0x7F63C4): mails of the other boxes and NPC mails, and senders the player knows.
pub(crate) fn trusted(box_type: u8, flags: u8, known_sender: bool) -> bool {
    box_type != 0 || flags & 0x8 != 0 || known_sender
}

/// The title of a mail without the `<NR>` (no reply) marker (0xAF02A0, global 0xEBD640), and whether it had one.
pub(crate) fn strip_no_reply(title: &str) -> (String, bool) {
    match title.find("<NR>") {
        Some(_) => (title.replacen("<NR>", "", 1), true),
        None => (title.to_owned(), false),
    }
}

impl Client {
    /// 0x868330: a character of the player's own account (vector session+0x7ABC, the char-select names copied at
    /// 0x02EB by 0x825180). Exact, case-sensitive compares (0x51D210).
    pub(crate) fn rodex_own_account_character(&self, name: &str) -> bool {
        self.client_state.follow(client_state().character_slots()).with_name(name).is_some()
    }

    /// 0x8683D0: the player's own name (0x875550), a friend (session+0x1784), a guild member (0x66C010 on the guild
    /// list 0x1118B9C), or a sender containing the static "</MSG>" (0xE95E88). No party data is used.
    pub(crate) fn rodex_known_name(&self, name: &str) -> bool {
        *self.client_state.follow(client_state().player_name()) == name
            || self.client_state.follow(client_state().friends()).list.iter().any(|friend| friend.name == name)
            || self.client_state.follow(client_state().guild()).members.iter().any(|member| member.name == name)
            || name.contains("</MSG>")
    }

    /// The sender trust of record +0x1AC (0x7F63C4) and byte +0x1A of 0x0B97 (0xACBD2F-0xACBD8B): 0x868330 or 0x8683D0.
    pub(crate) fn rodex_known_sender(&self, sender: &str) -> bool {
        self.rodex_own_account_character(sender) || self.rodex_known_name(sender)
    }

    /// Staging hook (batch2-staging-notes "RODEX open gate"): whether exe window `window` (refine 0x127, upgrade 0x157,
    /// enchant 0x15B) is up. Korangar has none of them yet, so this is false until those packages wire it.
    pub(crate) fn rodex_blocking_window_open(&self, _window: u16) -> bool {
        false
    }

    /// [0xEE87C8+0x19C]: a modal message box (0x62E260, every confirm / notice box) is up. UIWindowMgr::CloseWindow
    /// 0x62B6C0 then returns at 0x62B7DA before its close cases: no window closes and no 0x09E9 / 0x0A03 goes out.
    pub(crate) fn rodex_modal_open(&self) -> bool {
        self.interface.is_window_with_class_open(crate::interface::windows::WindowClass::Error)
    }

    /// CloseWindow(0x109) through the modal check; true when the window was up and closed.
    pub(crate) fn rodex_close_contents(&mut self) -> bool {
        use crate::interface::windows::WindowClass;

        if !self.interface.is_window_with_class_open(WindowClass::RodexContents) || self.rodex_modal_open() {
            return false;
        }
        self.interface.close_window_with_class(WindowClass::RodexContents);
        true
    }

    /// Staging hook: precheck 0x6343B0, a barter window (0x14E / 0x14F / 0x155 / 0x156, cells mgr+0x37D0..+0x37DC) is
    /// up; the inbox Write (0x129, 0xAD1ED5) then does nothing. Korangar has no barter windows yet.
    pub(crate) fn rodex_barter_open(&self) -> bool {
        false
    }

    /// 0x789970, a Lapine box / upgrade (0x122 / 0x12E), reform (0x15C) or enchant (0x15B) window is up; 0x09F1, 0x09F3
    /// and 0x0A04 are then dropped without a message. The one copy of the check is cart-vending's.
    pub(crate) fn rodex_item_window_open(&self) -> bool {
        self.cart_item_window_busy()
    }

    /// 0x09E7 result 1: the mail icon (MakeWindow 0x106).
    pub(crate) fn rodex_open_icon(&mut self) {
        self.interface.open_window(RodexIconWindow);
    }

    /// The inbox (MakeWindow 0x107): the ctor purges the deleted records and asks for the lists (0x0AC0).
    pub(crate) fn rodex_open_inbox(&mut self) {
        let rodex = self.client_state.follow_mut(client_state().rodex());
        rodex.mails.retain(|mail| !mail.deleted);
        rodex.checked.clear();
        rodex.loaded = false;
        rodex.refreshing = false;
        rodex.page = 0;
        let ids = newest_ids(&rodex.mails);
        let _ = self.networking_system.rodex_open_mailbox(ids, false);
        network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x0AC0, "ids": ids }));
        let texts = windows::Texts::of(windows::INBOX_TEXT_IDS, |id| self.msg_text(id));
        self.interface.open_window(RodexInboxWindow { texts });
    }

    /// Every close of window 0x107 (UIWindowMgr close case 0x62D273-0x62D2D8): 0x09E9, the window, then the mail icon
    /// 0x106 when it is up (0x62B6C0(0x106)).
    pub(crate) fn rodex_close_inbox(&mut self) {
        use crate::interface::windows::WindowClass;

        if !self.interface.is_window_with_class_open(WindowClass::RodexInbox) || self.rodex_modal_open() {
            return;
        }
        let _ = self.networking_system.rodex_close_mailbox();
        network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x09E9 }));
        self.interface.close_window_with_class(WindowClass::RodexInbox);
        self.interface.close_window_with_class(WindowClass::RodexIcon);
    }

    pub(crate) fn rodex_open_compose(&mut self) {
        let texts = windows::Texts::of(windows::COMPOSE_TEXT_IDS, |id| self.msg_text(id));
        self.interface.open_window(RodexComposeWindow { texts });
    }

    pub(crate) fn rodex_open_contents(&mut self) {
        let texts = windows::Texts::of(windows::CONTENTS_TEXT_IDS, |id| self.msg_text(id));
        self.interface.open_window(RodexContentsWindow { texts });
    }
}

#[cfg(test)]
mod tests {
    use super::network::{attach_result_message, take_result_message, write_result_message};
    use super::*;

    fn mail(box_type: u8, mail_id: u64, read: bool) -> RodexMail {
        RodexMail {
            box_type,
            mail_id,
            read,
            flags: 0,
            sender: format!("sender{mail_id}"),
            title: format!("title{mail_id}"),
            expires_at: 0,
            deleted: false,
            trusted: true,
        }
    }

    #[test]
    fn messages() {
        assert_eq!(write_result_message(0), Some(2587));
        assert_eq!(write_result_message(4), Some(2599));
        assert_eq!(write_result_message(5), None);
        assert_eq!(take_result_message(false, 0), Some(2591));
        assert_eq!(take_result_message(true, 2), Some(2590));
        assert_eq!(attach_result_message(0), Some(2594));
        assert_eq!(attach_result_message(1), Some(2630));
        assert_eq!(attach_result_message(3), Some(2697));
    }

    #[test]
    fn list_order_ids_and_search() {
        let mails = vec![mail(0, 5, true), mail(0, 7, false), mail(0, 9, true), mail(2, 3, false), mail(1, 4, true)];
        let order: Vec<u64> = sorted(mails.iter().filter(|mail| mail.box_type == 0)).iter().map(|mail| mail.mail_id).collect();
        assert_eq!(order, [7, 9, 5]);
        assert_eq!(newest_ids(&mails), [9, 3, 4]);
        assert_eq!(newest_ids(&[]), [0, 0, 0]);
        assert_eq!(search(&mails, "title", false), vec![(0, 7), (2, 3), (0, 9), (0, 5), (1, 4)]);
        assert_eq!(search(&mails, "sender9", true), vec![(0, 9)]);
        assert!(search(&mails, "sender9", false).is_empty());
    }

    #[test]
    fn open_gate() {
        // Nothing open: the opener toggles; else the first open window of the exe's order names the red line.
        assert_eq!(open_blocker(|_| false), None);
        assert_eq!(open_blocker(|window| window == 0x127), Some(2992));
        assert_eq!(open_blocker(|window| window == 0x157), Some(3715));
        assert_eq!(open_blocker(|window| window == 0x15B), Some(3843));
        assert_eq!(open_blocker(|window| window == 0x157 || window == 0x15B), Some(3715));
        assert_eq!(open_blocker(|_| true), Some(2992));
    }

    #[test]
    fn inbox_gate() {
        use super::input::inbox_takes;
        // (compose, contents, loaded, close) -> taken
        assert!(inbox_takes(false, false, true, false));
        assert!(!inbox_takes(true, false, true, false) && !inbox_takes(false, true, true, false));
        assert!(!inbox_takes(true, false, true, true), "close is ignored too while compose is up");
        assert!(!inbox_takes(false, false, false, false), "loading: only close");
        assert!(inbox_takes(false, false, false, true));
    }

    #[test]
    fn ages_trust_and_markers() {
        assert_eq!(age_text(0), None);
        assert_eq!(age_text(59), Some((2850, 0)));
        assert_eq!(age_text(3599), Some((2850, 59)));
        assert_eq!(age_text(3600), Some((2851, 1)));
        assert_eq!(age_text(86400 * 30 + 5), Some((2852, 30)));
        assert!(trusted(1, 0, false) && trusted(0, 0x8, false) && trusted(0, 0, true) && !trusted(0, 0x6, false));
        assert_eq!(strip_no_reply("Hi<NR>"), ("Hi".to_owned(), true));
        assert_eq!(strip_no_reply("Hi"), ("Hi".to_owned(), false));
    }
}
