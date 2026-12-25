//! Network events of the RODEX mail (kro_c1.exe dispatcher 0x7A0570, table 0x7AAB40).

use korangar_networking::{InventoryItemDetails, MessageColor, RodexEvent, RodexListedMail};
use ragnarok_packets::{ClientTick, InventoryIndex};

use super::MAX_ATTACHMENTS;
use super::state::{RodexAttachment, RodexContents, RodexItem, RodexMail, RodexRecipient};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::features::item_name::NameItem;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};

/// Every RODEX chat line goes through 0x642FB0(1, text, 0x64FFFF): COLORREF 0x64FFFF = RGB(255, 255, 100).
pub(crate) const YELLOW: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 100 };

/// msgstringtable row of a 0x09ED result (jump table 0x7F8AC0).
pub(crate) fn write_result_message(result: u8) -> Option<u32> {
    match result {
        0 => Some(2587),
        1 => Some(2597),
        2 => Some(2603),
        3 => Some(2598),
        4 => Some(2599),
        _ => None,
    }
}

/// msgstringtable row of a 0x09F2 (`items` false) / 0x09F4 result.
pub(crate) fn take_result_message(items: bool, result: u8) -> Option<u32> {
    match (items, result) {
        (false, 0) => Some(2591),
        (false, 1) => Some(2592),
        (false, 2) => Some(2593),
        (true, 0) => Some(2588),
        (true, 1) => Some(2589),
        (true, 2) => Some(2590),
        _ => None,
    }
}

/// msgstringtable row of a 0x0B3F / 0x0A05 result (jump table 0x7F5DCC).
pub(crate) fn attach_result_message(result: u8) -> Option<u32> {
    match result {
        0 => Some(2594),
        1 => Some(2630),
        2 => Some(2629),
        3 => Some(2697),
        4 => Some(2699),
        _ => None,
    }
}

/// The mail records of a list packet (0x7F6040: the expiry is `_time32()` plus the seconds of the row).
pub(crate) fn mails_of(listed: Vec<RodexListedMail>, now: i64) -> Vec<RodexMail> {
    listed
        .into_iter()
        .map(|mail| RodexMail {
            box_type: mail.box_type,
            mail_id: mail.mail_id,
            read: mail.read,
            flags: mail.flags,
            sender: mail.sender,
            title: mail.title,
            expires_at: now + i64::from(mail.expire_seconds),
            deleted: false,
            trusted: false,
        })
        .collect()
}

pub(crate) fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs() as i64)
}

/// Reports an MCP event (dev build only).
macro_rules! rodex_event {
    ($client:expr, $name:expr, ($($json:tt)+)) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, serde_json::json!($($json)+));
        }
    };
}
pub(crate) use rodex_event;

impl Client {
    /// An attachment row and its composed name (0x579D00 / the slot tooltip).
    pub(crate) fn rodex_item(&mut self, item: NameItem, amount: i32, grade: u8) -> RodexItem {
        use crate::features::item_name::{ItemNameStatePathExt, card_table, item_name};

        let row = self.trade_item(item, amount);
        let sources = self.client_state.follow(client_state().item_name().sources());
        let name = item_name(&row.item, card_table(), sources, true).text();
        RodexItem { row, grade, name }
    }

    pub(crate) fn rodex_chat(&mut self, id: u32, packet: u16) {
        let text = self.msg_text(id);
        self.talk_line(text, YELLOW, ChatChannel::System, packet);
    }

    /// Handles one `NetworkEvent::Rodex`.
    pub(crate) fn handle_rodex_event(&mut self, event: RodexEvent, _client_tick: ClientTick) {
        match event {
            RodexEvent::Unread { unread } => {
                // 0x803710: 1 makes the icon window 0x106 and lights the tray icon (window 0x133 message 0x116);
                // anything else closes the icon (the tray badge stays until the unread count reaches 0).
                if unread {
                    self.client_state.follow_mut(client_state().rodex()).unread_notice = true;
                }
                match unread {
                    true => self.rodex_open_icon(),
                    false => self.interface.close_window_with_class(WindowClass::RodexIcon),
                }
                rodex_event!(self, "rodex_unread", ({ "unread": unread }));
            }
            RodexEvent::DailyCount { account_id, count } => {
                if account_id == self.own_account_id() {
                    self.client_state.follow_mut(client_state().rodex()).daily_sent = count;
                }
            }
            RodexEvent::WriteResult { result } => {
                // 0x7F89A0: never closes the compose window (Send closed it already); results 1..4 cancel the write
                // (mode message 0x125 at 0x792BE3: 0x0A03, 0x874B70, 0x874C70), then the inbox redraws.
                if (1..=4).contains(&result) {
                    let _ = self.networking_system.rodex_cancel_write();
                    rodex_event!(self, "rodex_sent", ({ "opcode": 0x0A03 }));
                    self.rodex_restore_attachments();
                }
                if let Some(id) = write_result_message(result) {
                    self.rodex_chat(id, 0x09ED);
                }
                rodex_event!(self, "rodex_write_result", ({ "result": result }));
            }
            RodexEvent::ItemConsumed => {
                // 0x07FA case 0x7A8F1F: with the compose window up, MSI 0xAAE in yellow, mode message 0x125 and the
                // window closes.
                if self.interface.is_window_with_class_open(WindowClass::RodexCompose) {
                    self.rodex_chat(2734, 0x07FA);
                    self.rodex_close_compose();
                }
            }
            RodexEvent::MailList {
                mails,
                is_end,
                select_box,
                replace,
            } => {
                let now = now_seconds();
                let mut mails = mails_of(mails, now);
                // 0x0A7D's builder never computes trust (its temp record keeps [ebp-0x14] = 0xFFFFFFFF): all trusted.
                for mail in &mut mails {
                    mail.trusted = replace || super::trusted(mail.box_type, mail.flags, self.rodex_known_sender(&mail.sender));
                }
                let rodex = self.client_state.follow_mut(client_state().rodex());
                // 0x0A7D first empties the box of its header (0x7FC879).
                if let (true, Some(box_type)) = (replace, select_box) {
                    rodex.mails.retain(|mail| mail.box_type != box_type);
                }
                // Insert-if-absent by id; only 0x0AC2 counts a new unread record (0x7F659A), the old lists never do.
                for mail in mails {
                    if rodex.find(mail.box_type, mail.mail_id).is_none() {
                        rodex.unread_count += u32::from(!mail.read && select_box.is_none());
                        rodex.mails.push(mail);
                    }
                }
                match select_box {
                    // 0x09F0 / 0x0A7D: mgr+0x10 = byte +4, mgr+0x1C = byte +6, then the view is rebuilt and the
                    // buttons enabled (0xAD2F20(0)); 0x0A7D also goes back to page 0 (0xAD1930).
                    Some(box_type) => {
                        rodex.box_type = box_type;
                        rodex.loaded = is_end;
                        rodex.refreshing = false;
                        if replace {
                            rodex.page = 0;
                        }
                    }
                    // 0x0AC2 byte +4 == 1: loaded, and SendMsg 0x17 rebuilds the inbox: page 0, nothing checked, the
                    // buttons enabled again.
                    None if is_end => {
                        rodex.loaded = true;
                        rodex.refreshing = false;
                        rodex.page = 0;
                        rodex.checked.clear();
                    }
                    None => {}
                }
                rodex_event!(self, "rodex_list", ({ "is_end": is_end }));
            }
            RodexEvent::Returned { mail_id, result } => {
                // 0x7F4FB0 (0x0B99): result 0 closes the contents window (msg 6 id 0xC1), drops the record of box 0
                // (an unread one lowers the counter, at 0 the tray badge goes dark) and shows MSI 0xF19; else MSI
                // 0xF1A. Both as a message box and a chat line.
                let id = match result {
                    0 => {
                        self.handle_rodex_input(super::RodexInput::CloseContents);
                        let rodex = self.client_state.follow_mut(client_state().rodex());
                        let key = i64::from(mail_id as i32) as u64;
                        if let Some(position) = rodex.mails.iter().position(|mail| mail.box_type == 0 && mail.mail_id == key) {
                            let mail = rodex.mails.remove(position);
                            if !mail.read {
                                rodex.unread_count = rodex.unread_count.saturating_sub(1);
                                rodex.unread_notice &= rodex.unread_count > 0;
                            }
                            rodex.checked.retain(|id| *id != key);
                        }
                        3865
                    }
                    _ => 3866,
                };
                let text = self.msg_text(id);
                self.interface.open_window(crate::interface::windows::ErrorWindow::new(text));
                self.rodex_chat(id, 0x0B99);
                rodex_event!(self, "rodex_returned", ({ "mail_id": mail_id, "result": result }));
            }
            RodexEvent::ZenyResult { mail_id, box_type, result } => self.rodex_take_result(false, mail_id, box_type, result),
            RodexEvent::ItemsResult { mail_id, box_type, result } => self.rodex_take_result(true, mail_id, box_type, result),
            RodexEvent::Deleted { box_type, mail_id } => {
                // 0x7F6CD0: the record is marked deleted; an unread one lowers the counter and at 0 the tray icon goes
                // dark (window 0x133 message 0x116).
                let rodex = self.client_state.follow_mut(client_state().rodex());
                if let Some(mail) = rodex.find_mut(box_type, mail_id) {
                    mail.deleted = true;
                    if !mail.read {
                        rodex.unread_count = rodex.unread_count.saturating_sub(1);
                        rodex.unread_notice &= rodex.unread_count > 0;
                    }
                }
                // The contents window is not touched (the Delete click closed it already).
                rodex.checked.retain(|id| *id != mail_id);
                rodex_event!(self, "rodex_deleted", ({ "mail_id": mail_id, "box": box_type }));
            }
            RodexEvent::AddItemResult { result, item, weight } => {
                if result == 0 {
                    // 0x7F5CE1: the item goes into the mail (0x874420), out of the inventory (0x850B40) and the
                    // attached weight is the packet's.
                    let index = InventoryIndex(item.index.saturating_sub(2));
                    let inventory = self.client_state.follow(client_state().inventory().items());
                    let source = inventory.iter().find(|entry| entry.index == index).cloned();
                    let name_item = NameItem {
                        item_id: item.item_id.0,
                        item_type: item.item_type,
                        identified: item.identified,
                        damaged: item.damaged,
                        refine: item.refine,
                        cards: item.cards,
                        name: String::new(),
                        slots: 0,
                    };
                    let RodexItem { row, name, .. } = self.rodex_item(name_item, i32::from(item.amount), item.grade);
                    if let Some(mut attached) = source {
                        if let InventoryItemDetails::Regular { amount, .. } = &mut attached.details {
                            *amount = item.amount;
                        }
                        self.client_state
                            .follow_mut(client_state().inventory())
                            .remove_item(index, item.amount);
                        let attachments = &mut self.client_state.follow_mut(client_state().rodex()).attachments;
                        let full = attachments.len() >= MAX_ATTACHMENTS;
                        match attachments.iter_mut().find(|attachment| attachment.index == item.index) {
                            Some(existing) => {
                                existing.row.amount += i32::from(item.amount);
                                if let InventoryItemDetails::Regular { amount, .. } = &mut existing.item.details {
                                    *amount += item.amount;
                                }
                            }
                            None if !full => attachments.push(RodexAttachment {
                                index: item.index,
                                row,
                                grade: item.grade,
                                name,
                                item: attached,
                            }),
                            None => {}
                        }
                    }
                    self.client_state.follow_mut(client_state().rodex()).attached_weight = weight;
                }
                if let Some(id) = attach_result_message(result) {
                    self.rodex_chat(id, 0x0B3F);
                }
                rodex_event!(self, "rodex_attach_result", ({ "result": result, "item_id": item.item_id.0, "amount": item.amount }));
            }
            RodexEvent::RemoveItemResult { result, index, amount, weight } => {
                if result != 1 {
                    self.rodex_chat(2602, 0x0A07);
                    return;
                }
                // 0x88AFA0: the slot of `index` gives `amount` back to the inventory (0x84DFD0) and keeps the rest.
                let rodex = self.client_state.follow_mut(client_state().rodex());
                rodex.attached_weight = weight;
                let Some(position) = rodex.attachments.iter().position(|attachment| attachment.index == index) else {
                    return;
                };
                let attachment = &mut rodex.attachments[position];
                let back = attachment.back(amount);
                attachment.row.amount -= i32::from(amount);
                if let InventoryItemDetails::Regular { amount: left, .. } = &mut attachment.item.details {
                    *left = left.saturating_sub(amount);
                }
                if attachment.row.amount <= 0 {
                    rodex.attachments.remove(position);
                }
                self.client_state
                    .follow_mut(client_state().inventory())
                    .add_item(&self.async_loader, back);
                rodex_event!(self, "rodex_detached", ({ "index": index, "amount": amount }));
            }
            RodexEvent::OpenWriteResult { name, result } => {
                if result != 1 {
                    self.rodex_chat(2604, 0x0A12);
                    return;
                }
                // 0x7F7EB0: only without a compose window: the old mail is cleared (0x874B70 / 0x874C70), the window
                // made (edits "", "TITLE", "", "0") and the name set (0xACC100). No name check is sent.
                if self.interface.is_window_with_class_open(WindowClass::RodexCompose) {
                    return;
                }
                self.rodex_restore_attachments();
                let rodex = self.client_state.follow_mut(client_state().rodex());
                rodex.receiver = name.clone();
                rodex.recipient = None;
                rodex.title_text = "TITLE".to_owned();
                rodex.body_text.clear();
                rodex.body_scroll = None;
                rodex.links.clear();
                rodex.links_seen = 0;
                rodex.zeny_text = "0".to_owned();
                self.rodex_open_compose();
                rodex_event!(self, "rodex_compose", ({ "name": name }));
            }
            RodexEvent::CheckNameResult {
                character_id,
                class,
                base_level,
                name,
            } => {
                if !self.interface.is_window_with_class_open(WindowClass::RodexCompose) {
                    return;
                }
                // 0x7FA830: id 0 only prints MSI 0xA37; else 0xAC9C40 fills the balloon and locks the name (the edit
                // and the Validate button hide, the read-only field shows it until the window closes).
                if character_id == 0 {
                    self.rodex_chat(2615, 0x0A51);
                } else {
                    self.client_state.follow_mut(client_state().rodex()).recipient = Some(RodexRecipient {
                        character_id,
                        class,
                        base_level,
                        name: name.clone(),
                    });
                }
                rodex_event!(self, "rodex_name", ({ "character_id": character_id, "class": class, "level": base_level, "name": name }));
            }
            RodexEvent::Read {
                box_type,
                mail_id,
                text,
                zeny,
                items,
            } => {
                // 0x7EA900: nothing opens for a mail the lists do not hold.
                let rodex = self.client_state.follow_mut(client_state().rodex());
                let Some(mail) = rodex.find_mut(box_type, mail_id) else {
                    return;
                };
                let was_unread = !mail.read;
                mail.read = true;
                let (sender, title) = (mail.sender.clone(), mail.title.clone());
                if was_unread {
                    rodex.unread_count = rodex.unread_count.saturating_sub(1);
                    rodex.unread_notice &= rodex.unread_count > 0;
                }
                // A second 0x0B63 while the window is up closes it (0x62B6C0(0x109) returns 1).
                if self.rodex_close_contents() {
                    self.client_state.follow_mut(client_state().rodex()).contents = None;
                    return;
                }
                // Msg 0x17 lists the slots whose count is above 0.
                let rows = items
                    .iter()
                    .filter(|item| item.amount > 0)
                    .map(|item| {
                        let name_item = NameItem {
                            item_id: item.item_id.0,
                            item_type: item.item_type,
                            identified: item.identified != 0,
                            damaged: item.damaged != 0,
                            refine: item.refine,
                            cards: item.cards,
                            name: String::new(),
                            slots: 0,
                        };
                        self.rodex_item(name_item, i32::from(item.amount), item.grade)
                    })
                    .collect();
                // 0xACD4E1: the `<NR>` marker is cut out of the title and disables Reply.
                let (title, no_reply) = super::strip_no_reply(&title);
                self.client_state.follow_mut(client_state().rodex()).contents = Some(RodexContents {
                    box_type,
                    mail_id,
                    sender,
                    title,
                    text: text.trim_end_matches('\0').to_owned(),
                    zeny,
                    items: rows,
                    no_reply,
                    taking_zeny: false,
                    taking_items: false,
                    body_first: 0,
                });
                self.rodex_open_contents();
                rodex_event!(self, "rodex_read", ({ "mail_id": mail_id, "box": box_type, "zeny": zeny, "items": items.len(), "was_unread": was_unread,
                    // The tray state right after 0x09EB (the server's next 0x09E7 may light it again).
                    "notice": self.client_state.follow(client_state().rodex()).unread_notice }));
            }
        }
    }

    /// 0x7F8AE0 (zeny) / 0x7F7390 (items): the take button works again (0xACDA90 / 0xACDA60); a success clears the
    /// mail's zeny (0x2) or item (0x4) flag and that part of the contents window.
    fn rodex_take_result(&mut self, items: bool, mail_id: u64, box_type: u8, result: u8) {
        let rodex = self.client_state.follow_mut(client_state().rodex());
        if let Some(contents) = rodex.contents.as_mut() {
            match items {
                true => contents.taking_items = false,
                false => contents.taking_zeny = false,
            }
        }
        if result == 0 {
            if let Some(mail) = rodex.find_mut(box_type, mail_id) {
                mail.flags &= if items { !0x4 } else { !0x2 };
            }
            if let Some(contents) = rodex.contents.as_mut() {
                match items {
                    true => contents.items.clear(),
                    false => contents.zeny = 0,
                }
            }
        }
        if let Some(id) = take_result_message(items, result) {
            self.rodex_chat(id, if items { 0x09F4 } else { 0x09F2 });
        }
        rodex_event!(self, "rodex_take_result", ({ "items": items, "mail_id": mail_id, "result": result }));
    }

    /// 0x874B70 + 0x874C70: the attached items go back into the inventory list, the slots and the weight are zeroed
    /// (the server never moved them: rAthena takes them at send and reports that with 0x07FA).
    pub(crate) fn rodex_restore_attachments(&mut self) {
        let rodex = self.client_state.follow_mut(client_state().rodex());
        let attachments = std::mem::take(&mut rodex.attachments);
        rodex.attached_weight = 0;
        for attachment in attachments {
            let back = attachment.back(attachment.row.amount.max(0) as u16);
            self.client_state.follow_mut(client_state().inventory()).add_item(&self.async_loader, back);
        }
    }

    /// Closing window 0x108 (case 0x62D2E2): 0x0A03, the attachments back, the window and its amount box gone.
    pub(crate) fn rodex_close_compose(&mut self) {
        if self.rodex_modal_open() {
            return;
        }
        let _ = self.networking_system.rodex_cancel_write();
        rodex_event!(self, "rodex_sent", ({ "opcode": 0x0A03 }));
        self.rodex_restore_attachments();
        self.interface.close_window_with_class(WindowClass::RodexCompose);
        self.interface.close_window_with_class(WindowClass::RodexQuantity);
        self.client_state.follow_mut(client_state().rodex()).recipient = None;
    }
}
