//! Events of the RODEX mail (`NetworkEvent::Rodex`).

use ragnarok_packets::{ItemId, RodexMailItem};

/// One row of a mail list (0x0AC2, or 0x09F0 / 0x0A7D with the box type from the header).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RodexListedMail {
    pub box_type: u8,
    pub mail_id: u64,
    pub read: bool,
    /// 0x2 zeny, 0x4 items, 0x8 from an NPC.
    pub flags: u8,
    pub sender: String,
    pub expire_seconds: u32,
    pub title: String,
}

/// An item put into the mail being written (0x0B3F / 0x0A05 on success).
#[derive(Debug, Clone)]
pub struct RodexAttachedItem {
    /// Raw wire index (inventory index + 2).
    pub index: u16,
    pub amount: u16,
    pub item_id: ItemId,
    pub item_type: u8,
    pub identified: bool,
    pub damaged: bool,
    pub refine: u8,
    pub cards: [u32; 4],
    pub grade: u8,
}

/// The text of a mail to send (0x0A6E).
#[derive(Debug, Clone)]
pub struct RodexOutgoingMail {
    pub receiver: String,
    pub sender: String,
    pub zeny: u64,
    pub receiver_character_id: u32,
    pub title: String,
    pub body: String,
}

#[derive(Debug)]
pub enum RodexEvent {
    /// 0x09E7: unread mail exists (shows / hides the mail icon).
    Unread { unread: bool },
    /// 0x0983 for EFST_DAILYSENDMAILCNT (0x338): `count` is val2, the mails sent today (status handler 0x7E69B8).
    DailyCount { account_id: u32, count: u32 },
    /// 0x09ED: 0 sent, 1..4 failures.
    WriteResult { result: u8 },
    /// 0x0AC2 / 0x09F0 / 0x0A7D. `select_box`: the box byte of the old lists (they set mgr+0x10 to it); `replace`:
    /// 0x0A7D empties that box first.
    MailList {
        mails: Vec<RodexListedMail>,
        is_end: bool,
        select_box: Option<u8>,
        replace: bool,
    },
    /// 0x0B99: the return ack (result 0 returned).
    Returned { mail_id: u32, result: u32 },
    /// 0x07FA (before its `InventoryItemRemoved`): an inventory item was used up, which closes the compose window.
    ItemConsumed,
    /// 0x09F2: 0 ok, 1 failed, 2 zeny limit.
    ZenyResult { mail_id: u64, box_type: u8, result: u8 },
    /// 0x09F4: 0 ok, 1 failed, 2 inventory full.
    ItemsResult { mail_id: u64, box_type: u8, result: u8 },
    /// 0x09F6.
    Deleted { box_type: u8, mail_id: u64 },
    /// 0x0B3F / 0x0A05: result 0 attaches `item`, 1..4 failures. `weight` is the attached weight.
    AddItemResult { result: u8, item: RodexAttachedItem, weight: u16 },
    /// 0x0A07: result 1 gives the item back.
    RemoveItemResult { result: u8, index: u16, amount: u16, weight: u16 },
    /// 0x0A12: result 1 opens the compose window.
    OpenWriteResult { name: String, result: u8 },
    /// 0x0A51: character id 0 = unknown name.
    CheckNameResult { character_id: u32, class: u16, base_level: u16, name: String },
    /// 0x0B63.
    Read {
        box_type: u8,
        mail_id: u64,
        text: String,
        zeny: u64,
        items: Vec<RodexMailItem>,
    },
}
