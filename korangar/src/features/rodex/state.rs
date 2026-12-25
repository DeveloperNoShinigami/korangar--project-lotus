use korangar_interface::element::StateElement;
use korangar_networking::{InventoryItem, InventoryItemDetails, NoMetadata};
use rust_state::RustState;

use crate::features::trade::TradeItem;
use crate::world::ResourceMetadata;

/// One mail record of `CRodexSystemMgr` (the three std::maps by mail id, filled by 0x0AC2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RodexMail {
    /// 0 character (General), 1 account (Notice), 2 returned (Return).
    pub box_type: u8,
    pub mail_id: u64,
    /// Record `+0x18` (0 = unread).
    pub read: bool,
    /// Record `+0x19`: 0x2 zeny, 0x4 items (cleared by 0x09F2 / 0x09F4), 0x8 from an NPC.
    pub flags: u8,
    pub sender: String,
    pub title: String,
    /// `_time32() + value` (0x7F6400): the expiry in seconds since the epoch.
    pub expires_at: i64,
    /// Record `+0x1A8` (set by 0x09F6).
    pub deleted: bool,
    /// Record `+0x1AC`, set at insert (0x7F6040): box != 0, an NPC mail, or a sender who is the player, a friend, a
    /// party or a guild member (0x868330 / 0x8683D0).
    pub trusted: bool,
}

/// An item of the mail being read: the row, its enchant grade (grade icon) and the composed name (the hover text).
#[derive(Clone)]
pub struct RodexItem {
    pub row: TradeItem,
    pub grade: u8,
    pub name: String,
}

/// The mail the contents window shows (0x0B63).
#[derive(Clone, Default)]
pub struct RodexContents {
    pub box_type: u8,
    pub mail_id: u64,
    pub sender: String,
    pub title: String,
    pub text: String,
    pub zeny: u64,
    /// The item rows (OnDraw 0xACCA1A).
    pub items: Vec<RodexItem>,
    /// The title carried `<NR>`: Reply does nothing (this+0xEC).
    pub no_reply: bool,
    /// 0x09F1 / 0x09F3 sent, the button is disabled until the ack.
    pub taking_zeny: bool,
    pub taking_items: bool,
    /// The first body line its scroll bar shows (0 when the mail opens).
    pub body_first: usize,
}

/// An item put into the mail being written (0x0B3F success, session slots 0x1133C50 + 0x5898 via 0x874420): the raw
/// index, the row and the inventory item it came from with the attached amount (0x0A07 / 0x874B70 give it back).
#[derive(Clone)]
pub struct RodexAttachment {
    /// Raw wire index (inventory index + 2).
    pub index: u16,
    pub row: TradeItem,
    pub grade: u8,
    /// The composed name (the hover text of the slot).
    pub name: String,
    pub item: InventoryItem<ResourceMetadata>,
}

impl RodexAttachment {
    /// `amount` of the item as an inventory row (what goes back into the inventory list).
    pub fn back(&self, amount: u16) -> InventoryItem<NoMetadata> {
        let item = &self.item;
        let mut details = item.details.clone();
        if let InventoryItemDetails::Regular { amount: count, .. } = &mut details {
            *count = amount;
        }
        InventoryItem {
            metadata: NoMetadata,
            index: item.index,
            item_id: item.item_id,
            item_type: item.item_type,
            slot: item.slot,
            hire_expiration_date: item.hire_expiration_date,
            details,
        }
    }
}

/// A node of the UIItemTagOnMail list (0x1D0 bytes, filled by 0x569AA0): the name 0x92D720 fitted to half the body
/// width (+0x4C through 0xA94DF0), the payload (+0xCC), the item its UIItemTagButton opens (+0xF8 of the button) and
/// the order index of the last reorder (+0x1CC).
#[derive(Clone, Debug, PartialEq)]
pub struct RodexLink {
    pub fitted: String,
    pub payload: String,
    pub item_id: ragnarok_packets::ItemId,
    pub identified: bool,
    pub order: usize,
}

impl RodexLink {
    /// "<" + the fitted name + ">", the tag the body shows.
    pub fn shown(&self) -> String {
        format!("<{}>", self.fitted)
    }
}

/// What 0x0A51 told about the recipient (the compose balloon).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RodexRecipient {
    pub character_id: u32,
    pub class: u16,
    pub base_level: u16,
    pub name: String,
}

/// Everything the client knows about the mail (the fields of `CRodexSystemMgr` and the RODEX windows).
#[derive(Default, RustState, StateElement)]
pub struct RodexState {
    /// 0x09E7 result 1: the mail icon (window 0x106) is up.
    pub unread_notice: bool,
    /// mgr+0x18: unread mails of the lists.
    pub unread_count: u32,
    /// mgr+0x14: mails sent today (EFST_DAILYSENDMAILCNT 0x338 val2, status handler 0x7E69B8), the "%d" of "%d/100".
    pub daily_sent: u32,
    #[hidden_element]
    pub mails: Vec<RodexMail>,
    /// mgr+0x1C: a list with byte +4 = 1 arrived since 0x0AC0 (the inbox shows MSI 3190 / 3191 until then).
    pub loaded: bool,
    /// 0x0AC1 was sent and its list has not ended yet (0xAD2F20(1) disables the buttons).
    pub refreshing: bool,
    /// mgr+0x10: the box of the selected tab (1 Notice, 0 General, 2 Return).
    pub box_type: u8,
    /// The Search tab is selected (the rows are `search_results`).
    pub searching: bool,
    #[hidden_element]
    pub search_results: Vec<(u8, u64)>,
    pub page: usize,
    /// Mail ids whose row check box is ticked.
    #[hidden_element]
    pub checked: Vec<u64>,
    /// The search box and its radio pair (false: Title, true: Sender; Title at creation).
    pub search_text: String,
    pub search_sender: bool,
    #[hidden_element]
    pub contents: Option<RodexContents>,
    /// Compose window: the recipient edit [0x94], the recipient 0x0A51 confirmed (shown in the read-only field [0x98]
    /// and the balloon; it stays until the window closes), the title [0xB0], the body [0xB4] and the zeny edit [0xBC].
    pub receiver: String,
    #[hidden_element]
    pub recipient: Option<RodexRecipient>,
    pub title_text: String,
    pub body_text: String,
    /// A scroll of the compose body: (first line, body length then); `None` or a changed text follows the end.
    #[hidden_element]
    pub body_scroll: Option<(usize, usize)>,
    /// The item links of the body (UIItemTagOnMail [obj+0xE0] list +0x11C, at most 3), in list order.
    #[hidden_element]
    pub links: Vec<RodexLink>,
    /// +0x118: the link count the last reorder (0x54AFB0) saw.
    pub links_seen: usize,
    /// A held body scroll bar thumb (UIScrollBar 0x55E220 part 2): the contents body or not, the press y
    /// ([+0x90], window points) and the lines applied so far ([+0x94]).
    #[hidden_element]
    pub body_thumb: Option<(bool, f32, isize)>,
    pub zeny_text: String,
    #[hidden_element]
    pub attachments: Vec<RodexAttachment>,
    /// `[0x113996C]`: the attached weight the server reports.
    pub attached_weight: u16,
    /// The amount box of a dropped stack and the raw index it is for.
    pub quantity_text: String,
    #[hidden_element]
    pub quantity_index: Option<u16>,
}

impl RodexState {
    /// The first line of the compose body a scroll set: it holds until the text changes (typing clears [+0x158],
    /// 0x527D59).
    pub fn compose_scroll(&self) -> Option<usize> {
        self.body_scroll
            .filter(|(_, length)| *length == self.body_text.len())
            .map(|(first, _)| first)
    }

    pub fn find(&self, box_type: u8, mail_id: u64) -> Option<&RodexMail> {
        self.mails.iter().find(|mail| mail.box_type == box_type && mail.mail_id == mail_id)
    }

    pub fn find_mut(&mut self, box_type: u8, mail_id: u64) -> Option<&mut RodexMail> {
        self.mails
            .iter_mut()
            .find(|mail| mail.box_type == box_type && mail.mail_id == mail_id)
    }

    /// The records the inbox lists right now, in list order (search results or the selected box).
    pub fn rows(&self) -> Vec<&RodexMail> {
        match self.searching {
            true => self
                .search_results
                .iter()
                .filter_map(|(box_type, mail_id)| self.find(*box_type, *mail_id))
                .collect(),
            false => super::sorted(self.mails.iter().filter(|mail| mail.box_type == self.box_type)),
        }
    }
}
