//! RODEX mail packets (w3-r16-rodex). Layouts are the kro_c1.exe build sites / handlers (work/phase2/exe-facts/rodex.md).
//! The box type byte is 0 (character), 1 (account) or 2 (returned). S2C inventory indices are raw wire values (index + 2,
//! all zero on a failure), so they are plain `u16`.

use crate::*;

/// CZ_REQ_READ_MAIL 0x09EA (exe mode msg 0xC2, build site 0x792C59).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09EA)]
pub struct RodexReadPacket {
    pub box_type: u8,
    pub mail_id: u64,
}

/// CZ_REQ_DELETE_MAIL 0x09F5 (msg 0xC4, 0x792D7B).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09F5)]
pub struct RodexDeletePacket {
    pub box_type: u8,
    pub mail_id: u64,
}

/// CZ_REQ_ZENY_FROM_MAIL 0x09F1 (contents 0xACD070, inbox 0xAD17C8).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09F1)]
pub struct RodexTakeZenyPacket {
    pub mail_id: u64,
    pub box_type: u8,
}

/// CZ_REQ_ITEM_FROM_MAIL 0x09F3 (contents 0xACCFC6, inbox 0xAD178D).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09F3)]
pub struct RodexTakeItemsPacket {
    pub mail_id: u64,
    pub box_type: u8,
}

/// CZ_REQ_CANCEL_WRITE_MAIL 0x0A03 (msg 0x125, 0x792BE3).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A03)]
pub struct RodexCancelWritePacket {}

/// CZ_CLOSE_RODEXBOX 0x09E9: every close of the inbox 0x107 (UIWindowMgr close case 0x62D280, length row 0x47E74E).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09E9)]
pub struct RodexCloseMailboxPacket {}

/// CZ_REQ_ADD_ITEM_TO_MAIL 0x0A04 (msg 0xC3, 0x792C8F).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A04)]
pub struct RodexAddItemPacket {
    pub index: InventoryIndex,
    pub amount: u16,
}

/// CZ_REQ_REMOVE_ITEM_MAIL 0x0A06 (msg 0x126, 0x792CEB).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A06)]
pub struct RodexRemoveItemPacket {
    pub index: InventoryIndex,
    pub amount: u16,
}

/// CZ_REQ_OPEN_WRITE_MAIL 0x0A08 (msg 0x10C, 0x793E73): the recipient name ("" from the write button).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A08)]
pub struct RodexOpenWritePacket {
    #[length(24)]
    pub name: String,
}

/// CZ_REQ_WRITE_MAIL2 0x0A6E (msg 0xC0, 0x7929EB). Both lengths count the NUL.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A6E)]
#[variable_length]
pub struct RodexSendPacket {
    #[length(24)]
    pub receiver: String,
    #[length(24)]
    pub sender: String,
    pub zeny: u64,
    pub title_length: u16,
    pub body_length: u16,
    pub receiver_character_id: u32,
    #[length(title_length)]
    pub title: String,
    #[length(body_length)]
    pub body: String,
}

/// CZ_OPEN_MAILBOX2 0x0AC0 (inbox ctor 0xACEF80, site 0xACF14C): one mail id per box (character, returned, account).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AC0)]
pub struct RodexOpenMailboxPacket {
    pub mail_ids: [u64; 3],
}

/// CZ_REQ_REFRESH_MAIL_LIST2 0x0AC1 (0xAD1AE0, site 0xAD1E23).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AC1)]
pub struct RodexRefreshMailboxPacket {
    pub mail_ids: [u64; 3],
}

/// CZ_CHECKNAME2 0x0B97 (compose 0xACBCB8, the Validate button only): the recipient name and byte +0x1A, 1 when the
/// player knows the name (0x868330, else 0x8683D0).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B97)]
pub struct RodexCheckNamePacket {
    #[length(24)]
    pub name: String,
    pub known: u8,
}

/// CZ_RODEX_RETURN 0x0B98 (contents 0xACD344, inbox 0xAD24B9).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B98)]
pub struct RodexReturnPacket {
    pub mail_id: u32,
}

/// The return ack 0x0B99 (10 bytes, dispatcher 0x7AAA96 -> 0x7F4FB0(dword +2, dword +6)): result 0 returned.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B99)]
pub struct RodexReturnResultPacket {
    pub mail_id: u32,
    pub result: u32,
}

/// ZC_ACK_WRITE_MAIL 0x09ED (0x7F89A0): 0 sent, 1..4 failures.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09ED)]
pub struct RodexWriteResultPacket {
    pub result: u8,
}

/// One row of ZC_MAIL_LIST3 0x0AC2 (parser 0x7F60A0).
#[derive(Debug, Clone, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct RodexMailEntry {
    pub box_type: u8,
    pub mail_id: u64,
    /// 0 = unread.
    pub read: u8,
    /// 0x2 zeny, 0x4 items, 0x8 from an NPC.
    pub flags: u8,
    #[length(24)]
    pub sender: String,
    /// Seconds until the mail expires.
    pub expire_seconds: u32,
    pub title_length: u16,
    #[length(title_length)]
    pub title: String,
}

/// ZC_MAIL_LIST3 0x0AC2 (0x7F6040): the whole mailbox.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AC2)]
#[variable_length]
pub struct RodexMailListPacket {
    pub is_end: u8,
    #[length_remaining]
    pub mails: Vec<RodexMailEntry>,
}

/// One row of the older lists 0x09F0 / 0x0A7D (no box type byte; the box is in the header).
#[derive(Debug, Clone, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct RodexOldMailEntry {
    pub mail_id: u64,
    pub read: u8,
    pub flags: u8,
    #[length(24)]
    pub sender: String,
    pub received_seconds: u32,
    pub expire_seconds: u32,
    pub title_length: u16,
    #[length(title_length)]
    pub title: String,
}

/// ZC_ACK_MAIL_LIST 0x09F0 (0x7F74F0).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09F0)]
#[variable_length]
pub struct RodexOldMailListPacket {
    pub box_type: u8,
    pub count: u8,
    pub is_end: u8,
    #[length_remaining]
    pub mails: Vec<RodexOldMailEntry>,
}

/// ZC_ACK_MAIL_LIST2 0x0A7D (0x7FC7F0), same layout as 0x09F0.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A7D)]
#[variable_length]
pub struct RodexOldMailList2Packet {
    pub box_type: u8,
    pub count: u8,
    pub is_end: u8,
    #[length_remaining]
    pub mails: Vec<RodexOldMailEntry>,
}

/// ZC_ACK_ZENY_FROM_MAIL 0x09F2 (0x7F8AE0): 0 ok, 1 failed, 2 zeny limit.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09F2)]
pub struct RodexZenyResultPacket {
    pub mail_id: u64,
    pub box_type: u8,
    pub result: u8,
}

/// ZC_ACK_ITEM_FROM_MAIL 0x09F4 (0x7F7390): 0 ok, 1 failed, 2 inventory full.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09F4)]
pub struct RodexItemsResultPacket {
    pub mail_id: u64,
    pub box_type: u8,
    pub result: u8,
}

/// ZC_ACK_DELETE_MAIL 0x09F6 (0x7F6CD0).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09F6)]
pub struct RodexDeletedPacket {
    pub box_type: u8,
    pub mail_id: u64,
}

/// ZC_ACK_ADD_ITEM_TO_MAIL 0x0A05 (0x7F5DE0, older item layout: refine after damaged, no grade).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A05)]
pub struct RodexAddItemOldResultPacket {
    pub result: u8,
    pub index: u16,
    pub amount: u16,
    pub item_id: ItemId,
    pub item_type: u8,
    pub identified: u8,
    pub damaged: u8,
    pub refine: u8,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
    pub weight: u16,
    pub favorite: u8,
    pub location: u32,
}

/// ZC_ACK_ADD_ITEM_RODEX 0x0B3F (0x7F5B30: result +2, index +3, count +5, id +7, type +0xB, cards +0xE, options +0x1E,
/// weight +0x37, favorite +0x39, location +0x3A, refine +0x3E, grade +0x3F).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B3F)]
pub struct RodexAddItemResultPacket {
    pub result: u8,
    pub index: u16,
    pub amount: u16,
    pub item_id: ItemId,
    pub item_type: u8,
    pub identified: u8,
    pub damaged: u8,
    pub cards: [u32; 4],
    pub options: [ItemOptions; 5],
    pub weight: u16,
    pub favorite: u8,
    pub location: u32,
    pub refine: u8,
    pub grade: u8,
}

/// ZC_ACK_REMOVE_ITEM_MAIL 0x0A07 (0x7F8700): result 1 = removed.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A07)]
pub struct RodexRemoveItemResultPacket {
    pub result: u8,
    pub index: u16,
    pub amount: u16,
    pub weight: u16,
}

/// ZC_ACK_OPEN_WRITE_MAIL 0x0A12 (0x7F7EB0): result 1 opens the compose window.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A12)]
pub struct RodexOpenWriteResultPacket {
    #[length(24)]
    pub name: String,
    pub result: u8,
}

/// ZC_CHECK_RECEIVE_CHARACTER_NAME2 0x0A51 (0x7FA830): character id 0 = unknown name.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A51)]
pub struct RodexCheckNameResultPacket {
    pub character_id: u32,
    pub class: u16,
    pub base_level: u16,
    #[length(24)]
    pub name: String,
}

/// One attached item of ZC_ACK_READ_RODEX (60 bytes).
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct RodexMailItem {
    pub amount: u16,
    pub item_id: ItemId,
    pub identified: u8,
    pub damaged: u8,
    pub cards: [u32; 4],
    pub location: u32,
    pub item_type: u8,
    pub view_sprite: u16,
    pub bind_on_equip: u16,
    pub options: [ItemOptions; 5],
    pub refine: u8,
    pub grade: u8,
}

/// ZC_ACK_READ_RODEX 0x0B63 (0x7F81F0): box +4, id +5, text length +0xD, zeny +0xF, item count +0x17, text +0x18.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B63)]
#[variable_length]
pub struct RodexReadResultPacket {
    pub box_type: u8,
    pub mail_id: u64,
    pub text_length: u16,
    pub zeny: u64,
    pub item_count: u8,
    #[length(text_length)]
    pub text: String,
    #[repeating(item_count)]
    pub items: Vec<RodexMailItem>,
}

/// ZC_ACK_READ_MAIL 0x09EB (ignored by the exe: the dispatcher entry is the loop top 0x7A0818).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x09EB)]
#[variable_length]
pub struct RodexOldReadResultPacket {
    #[repeating_remaining]
    pub data: Vec<u8>,
}

/// ZC_MAIL_WINDOWS 0x0260 (ignored by the exe: default case 0x7AAB1F). rAthena sends it for @mail.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0260)]
pub struct MailWindowPacket {
    pub flag: u32,
}

/// ZC_ACK_MAIL_RETURN 0x0274 (ignored by the exe: default case). rAthena sends it when a read mail is missing.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0274)]
pub struct MailReturnResultPacket {
    pub mail_id: u32,
    pub result: u16,
}

/// ZC_CHECK_RECEIVE_CHARACTER_NAME 0x0A14 (ignored by the exe: default case).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A14)]
pub struct RodexOldCheckNameResultPacket {
    pub character_id: u32,
    pub class: u16,
    pub base_level: u16,
}

/// 0x0A32 (2 bytes, ignored by the exe: default case).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0A32)]
pub struct RodexOpenFailedPacket {}
