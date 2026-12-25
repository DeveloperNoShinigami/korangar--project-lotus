//! Input events of the RODEX windows: icon 0x106 (SendMsg 0xA6AB20), inbox 0x107 (0xAD1AE0), compose 0x108
//! (0xACB7F0), contents 0x109 (0xACCDD0).

use korangar_networking::{InventoryItemDetails, RodexOutgoingMail};
use ragnarok_packets::InventoryIndex;

use super::network::YELLOW;
use super::state::{RodexLink, RodexStatePathExt};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::input::InputEvent;
use crate::interface::windows::{AmountBox, ErrorWindow, WindowClass};
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state, this_player};

/// The body edit [0xB4] takes 500 bytes ([0xEBB7AC], the "/ %d" of the counter).
pub(crate) const BODY_LIMIT: usize = 500;

/// An event triggered by the user through the RODEX windows (`InputEvent::Rodex`).
#[derive(Clone, Debug)]
pub enum RodexInput {
    /// The mail icon (button 0xB8) or the tray "Mail" icon: closes the inbox when it is up, else opens it.
    ToggleInbox,
    /// The close button (0xC1) of the inbox.
    CloseInbox,
    /// Refresh (id 0x197): 0x0AC1.
    Refresh,
    /// A tab: `Some(box)` (Notice 1, General 0, Return 2) or `None` for Search.
    Tab { box_type: Option<u8> },
    /// Prev (0x134) / Next (0x135).
    Page { next: bool },
    /// The check box of a row.
    Check { mail_id: u64 },
    /// The title of a row (id 0x13B); `confirmed` after the warning box of an untrusted sender.
    Read { mail_id: u64, confirmed: bool },
    /// Mode message 0x10C (0x0A08): Reply of the contents window and "Send a mail" of the name menus (the inbox
    /// controls below end here too once the inbox lets them through).
    Write { name: String },
    /// Return of the contents window: 0x0B98.
    Return { mail_id: u64 },
    /// The inbox's own controls (SendMsg 0xAD1AE0, gated like 0xAD1B13): Write (0x129, an empty name), the sender of
    /// a row (0x13A) and the Return button of a row (0x12E).
    WriteNew,
    RowSender { mail_id: u64 },
    RowReturn { mail_id: u64 },
    /// Delete all / Delete selected; `confirmed` after the box.
    Delete { confirmed: bool },
    /// Retrieve all / Retrieve selected; `confirmed` after the box.
    Retrieve { confirmed: bool },
    /// The radio pair of the search box (Title / Sender).
    SearchBy { sender: bool },
    /// The search button (0x139) or Enter in the search box.
    Search,
    /// The contents window: close (0xC1), take items (0xB5), take zeny (0xB6), Delete (0xCB), Reply (0x129).
    CloseContents,
    TakeItems,
    TakeZeny,
    DeleteRead { confirmed: bool },
    Reply,
    /// The compose window: Validate name (id 0xCD, 0x0B97), an inventory item dropped on it (0x0A04), the amount box,
    /// a slot dragged onto the inventory (0x0A06), Enter in the body, Send (id 0x151, 0x0A6E) and close (0xC1, 0x0A03).
    CheckName,
    Drop { index: InventoryIndex },
    QuantityConfirm,
    Detach { index: InventoryIndex },
    BodyNewline,
    /// The scroll bar or the wheel of a body edit (compose 0x1E3, or the contents 0x1F0): the first line to show.
    BodyScroll { contents: bool, first: usize },
    /// The left button down on the thumb of a body scroll bar (UIScrollBar 0x55E220, part 2: the capture, [+0x90] = y,
    /// [+0x94] = 0) at window y `y`, the mouse moving while it is held (0x55FAB0) and its release.
    BodyThumb { contents: bool, y: f32 },
    BodyThumbMove { y: f32 },
    BodyThumbEnd,
    /// A click on the UIItemTagButton of a link (0x55DFF0: msg 0x62 id 0x1C8 to UIItemTagOnMail 0x5341B0, which opens
    /// the item window 0xC with the item, 0x53495E).
    TagInfo { item_id: ragnarok_packets::ItemId, identified: bool },
    /// Shift + left click on an inventory item (UIItemWnd 0x611310 -> 0x6114B0) while the compose body has the focus:
    /// the item link of 0xACA0A0.
    LinkItem { index: InventoryIndex },
    Send,
    CloseCompose,
}

/// The MSI row of a tab name (0xDDA Notice, 0xDDB General, 0xDDC Return, 0xDDD Search).
pub(crate) fn tab_name_message(box_type: u8, searching: bool) -> u32 {
    match (searching, box_type) {
        (true, _) => 3549,
        (false, 1) => 3546,
        (false, 2) => 3548,
        _ => 3547,
    }
}

/// Whether the inbox SendMsg 0xAD1AE0 takes a message (0xAD1B13-0xAD1B63): nothing while the compose [0xEE8BE4] or the
/// contents [0xEE8BE8] window exists; while the list loads (mgr+0x1C == 0) only the close button 0xC1 (`close`).
pub(crate) fn inbox_takes(compose_open: bool, contents_open: bool, loaded: bool, close: bool) -> bool {
    !compose_open && !contents_open && (loaded || close)
}

/// The fee of a mail (0xACAFB2, stored at [obj+0xD8]): 2 % of the zeny plus 2500 per occupied slot (0x875850).
pub(crate) fn compose_tax(zeny: i64, items: usize) -> i64 {
    zeny * 2 / 100 + items as i64 * 2500
}

/// The zeny edit as 0xAC9E70 reads it (0x851540 drops the separators, then `_atoi64`).
pub(crate) fn zeny_value(text: &str) -> i64 {
    let digits: String = text.chars().filter(|ch| *ch != ',').take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

/// The byte length the exe's edits report (0x52A3D0: the std::string size of the CP949 text).
pub(crate) fn cp949_len(text: &str) -> usize {
    encoding_rs::EUC_KR.encode(text).0.len()
}

/// Base 62 of 0x54AD00 (alphabet "0-9a-zA-Z", 0xD18568): a do-while over the remainder that also writes the last
/// quotient, so every value has at least two digits (0 "00", 5 "05", 62 "10", 501 "85"). The same digits as the NAVIL
/// encoder 0xAEE3A0, so one copy (staging).
pub(crate) use crate::features::minimap::navi_list::base62;

/// The payload 0x569AA0 builds for a linked item: the location padded to 5, the equip flag (0x92FE60), the id,
/// `%` refine (only when non-zero), `&` view, `'` grade, `)` per card (4 unless the item has slots and no card,
/// 0x92EF00) and `+` id `,` parameter `-` value per random option.
pub(crate) fn item_link_payload(item: &korangar_networking::InventoryItem<crate::world::ResourceMetadata>) -> String {
    let empty = [];
    let (location, equip, refine, view, grade, options) = match &item.details {
        InventoryItemDetails::Regular { grade, .. } => (0, false, 0, 0, *grade, &empty[..]),
        InventoryItemDetails::Equippable {
            equip_position,
            w_item_sprite_number,
            refinement_level,
            enchantment_level,
            option_count,
            option_data,
            ..
        } => (
            equip_position.bits(),
            true,
            *refinement_level,
            *w_item_sprite_number,
            *enchantment_level,
            &option_data[..usize::from(*option_count).min(option_data.len())],
        ),
    };
    let mut payload = format!("{:0>5}{}{}", base62(location), u8::from(equip), base62(item.item_id.0));
    if refine != 0 {
        payload += &format!("%{}", base62(u32::from(refine)));
    }
    payload += &format!("&{}'{}", base62(u32::from(view)), base62(u32::from(grade)));
    let slots = item.metadata.slot_count;
    let cards = match slots == 0 || item.slot.iter().any(|card| *card != 0) {
        true => 4,
        false => usize::from(slots),
    };
    for index in 0..cards {
        payload += &format!("){}", base62(item.slot.get(index).copied().unwrap_or(0)));
    }
    for option in options {
        payload += &format!("+{},{}-{}", base62(u32::from(option.index)), base62(u32::from(option.parameter)), base62(u32::from(option.value)));
    }
    payload
}

/// The body as sent (+0x13C of UIItemTagOnMail, rebuilt every compose frame by 0x563390 and taken by Send at 0xACBAC5):
/// the nodes in list order each find their "<name>" in the rest of the body (after the previous node's tag) and it
/// becomes `<ITEML>payload</ITEML>`; a node without one is skipped. Also returns, per node, the prefix 0x553BD0 places
/// its button by: the body up to the tag while an edit has the focus, else only the text since the previous tag
/// (0x563647-0x563711: [ebp-0xB8] stays the last segment when 0x62F3F0 returns no edit).
// ponytail: a focused edit with id 0x1E2 / 0x1E4..0x1E6 (other link edits, not the compose ones) takes the prefix from
// its [+0xB0]; korangar has no such edit next to the compose window.
pub(crate) fn expand_links(body: &str, links: &[RodexLink], focused: bool) -> (String, Vec<Option<std::ops::Range<usize>>>) {
    let mut out = String::new();
    let mut rest = 0;
    let places = links
        .iter()
        .map(|link| {
            let shown = link.shown();
            let start = rest + body[rest..].find(&shown)?;
            out += &body[rest..start];
            out += &format!("<ITEML>{}</ITEML>", link.payload);
            let prefix = if focused { 0..start } else { rest..start };
            rest = start + shown.len();
            Some(prefix)
        })
        .collect();
    out += &body[rest..];
    (out, places)
}

/// 0x54AFB0, run by 0x563390 when the node count differs from +0x118: the body is walked token by token, a token being
/// the text from the first "<" to the first ">" after it, the walk then going on after the first ">" of the remaining
/// text (a "<" without a ">" after it is stepped over). A token takes the first node left whose fitted name it holds,
/// which gets the new list's length as its order (+0x1CC); nodes no token takes are destroyed (0x54A7F0).
pub(crate) fn reorder_links(body: &str, mut old: Vec<RodexLink>) -> Vec<RodexLink> {
    let mut new = Vec::new();
    let mut text = body;
    while let Some(start) = text.find('<') {
        let Some(close) = text[start..].find('>') else {
            text = &text[start + 1..];
            continue;
        };
        let token = &text[start..=start + close];
        if let Some(index) = old.iter().position(|link| token.contains(link.fitted.as_str())) {
            let mut link = old.remove(index);
            link.order = new.len();
            new.push(link);
        }
        let end = text.find('>').unwrap_or(start + close);
        text = &text[end + 1..];
    }
    new
}

/// What 0x54D370 does with a node.
#[derive(Debug, PartialEq)]
pub(crate) enum LinkCheck {
    Keep,
    /// Destroy the button and the node.
    Drop,
    /// The body without the broken tag, and drop the node.
    Cut(String),
}

/// 0x54D370 with the caret at the end of the body (korangar's body edit appends and deletes at the end only, so the
/// caret move 0x527440 after a link is the edit's own): a node whose fitted name is not in the body is dropped. Else its
/// occurrences are walked: "<name" without ">" with the caret right after it (a Backspace on the ">") cuts "<name" when
/// the body has the focus; "name>" with the caret before it cuts "name>"; a whole "<name>" counts, and the node stays
/// once the count passes its order; any other occurrence keeps a node of order 0 and is passed over otherwise. The node
/// stays when no occurrence is left.
pub(crate) fn check_link(body: &str, link: &RodexLink, focused: bool) -> LinkCheck {
    let fitted = link.fitted.as_str();
    let Some(mut position) = body.find(fitted) else {
        return LinkCheck::Drop;
    };
    if fitted.is_empty() {
        return LinkCheck::Keep;
    }
    let (bytes, length, caret) = (body.as_bytes(), fitted.len(), body.len());
    let mut whole = 0;
    loop {
        let open = position > 0 && bytes[position - 1] == b'<';
        let close = bytes.get(position + length) == Some(&b'>');
        match (open, close) {
            (true, false) if focused && caret == position + length => {
                return LinkCheck::Cut(format!("{}{}", &body[..position - 1], &body[position + length..]));
            }
            (false, true) if focused && caret == position => {
                return LinkCheck::Cut(format!("{}{}", &body[..position], &body[position + length + 1..]));
            }
            (true, true) => {
                whole += 1;
                if whole > link.order {
                    return LinkCheck::Keep;
                }
            }
            (false, false) => {}
            _ if link.order == 0 => return LinkCheck::Keep,
            _ => {}
        }
        match body[position + length..].find(fitted) {
            Some(next) => position += length + next,
            None => return LinkCheck::Keep,
        }
    }
}

/// UIScrollBar mouse move 0x55FAB0 with the thumb held: the line (y - press y) * (range + 1) / travel, truncated like
/// idiv (travel 0x5507D0: the track less the thumb). None without a travel.
pub(crate) fn thumb_target(moved: i32, range: usize, travel: usize) -> Option<isize> {
    (travel != 0).then(|| (moved * (range as i32 + 1) / travel as i32) as isize)
}

/// 0xA94DF0 at size 12: the name as it is when it fits `max`, else chars dropped from the end until it fits with
/// "..." (0xD1220C) appended.
pub(crate) fn fit_name(name: &str, max: f32) -> String {
    use crate::features::party::windows::{FONT, text_width};
    if text_width(name, FONT) <= max {
        return name.to_owned();
    }
    let mut chars: Vec<char> = name.chars().collect();
    while chars.len() > 1 {
        chars.pop();
        let fitted = format!("{}...", chars.iter().collect::<String>());
        if text_width(&fitted, FONT) <= max {
            return fitted;
        }
    }
    format!("{}...", chars.iter().collect::<String>())
}

/// The link check 0x549F90 (vcall +0xCC of UIItemTagOnMail): at most 3 links, the shown tag must fit the 500 bytes.
pub(crate) fn link_fits(links: usize, body: &str, shown: &str) -> bool {
    links <= 2 && cp949_len(body) + cp949_len(shown) <= BODY_LIMIT
}

/// 0xAED970: a name or a body holding one of the link tags (exact, case-sensitive byte search, `this` unused).
pub(crate) fn has_link_tag(text: &str) -> bool {
    ["<NAVIL>", "</NAVIL>", "<ITEML>", "</ITEML>"].iter().any(|tag| text.contains(tag))
}

/// Validate name (id 0xCD, 0xACBC2C): the yellow lines it prints, or `None` when 0x0B97 goes out. An empty name or one
/// of 24 bytes or more never sends: 24+ prints MSI 0xA27 first (0xACBDC7), then both run the tag filter: MSI 0xAFC on
/// a tag, else MSI 0xA23 (0xACBE21). A name of 1..=23 bytes with a tag prints MSI 0xAFC only (0xACBC97).
pub(crate) fn name_check_lines(name: &str) -> Option<Vec<u32>> {
    let tag = if has_link_tag(name) { 2812 } else { 2595 };
    match cp949_len(name) {
        0 => Some(vec![tag]),
        24.. => Some(vec![2599, tag]),
        _ if has_link_tag(name) => Some(vec![2812]),
        _ => None,
    }
}

/// The checks of Send (0xACB86E) in order, each a yellow chat line: no recipient (MSI 0xA23), a title outside 4..=51
/// bytes (0xA24), a body over 1001 bytes (0xA44), more zeny than owned (0xA35), zeny plus fee or the fee alone over the
/// own zeny (0xA53), the name not validated (C-CODE row empty, 0xA33); then a link tag in the body (0xAED970 at
/// 0xACBA29): MSI 0xBE2 in red and the body edit cleared (0xACBA32-0xACBA81).
pub(crate) fn compose_error(receiver: &str, validated: bool, title: &str, body: &str, zeny: i64, own: i64, items: usize) -> Option<u32> {
    let tax = compose_tax(zeny, items);
    match () {
        _ if receiver.is_empty() && !validated => Some(2595),
        _ if !(4..=51).contains(&cp949_len(title)) => Some(2596),
        _ if cp949_len(body) > 1001 => Some(2628),
        _ if zeny > 0 && zeny > own => Some(2613),
        _ if zeny + tax > own || (tax > 0 && tax > own) => Some(2643),
        _ if !validated => Some(2611),
        _ if has_link_tag(body) => Some(BODY_TAG),
        _ => None,
    }
}

/// MSI 0xBE2 ("The message contains unrecognizable character"), printed in red (0x642FB0(1, text, 0xFF)).
pub(crate) const BODY_TAG: u32 = 3042;

impl Client {
    /// Every frame with the compose window up (its OnDraw 0xACABE0: 0x550EC0 hands UIItemTagOnMail the body, then
    /// 0x563390): the reorder 0x54AFB0 when the node count differs from the one it saw, then 0x54D370 on each node
    /// until one is dropped.
    pub(crate) fn rodex_tick(&mut self) {
        if !self.interface.is_window_with_class_open(WindowClass::RodexCompose) {
            return;
        }
        let focused = super::windows::BODY_FOCUSED.load(std::sync::atomic::Ordering::Relaxed);
        super::windows::EDIT_FOCUSED.store(self.interface.has_focus(), std::sync::atomic::Ordering::Relaxed);
        let rodex = self.client_state.follow_mut(client_state().rodex());
        let count = rodex.links.len();
        if count != rodex.links_seen {
            rodex.links = reorder_links(&rodex.body_text, std::mem::take(&mut rodex.links));
            rodex.links_seen = count;
        }
        for index in 0..rodex.links.len() {
            match check_link(&rodex.body_text, &rodex.links[index], focused) {
                LinkCheck::Keep => continue,
                LinkCheck::Drop => {}
                LinkCheck::Cut(body) => rodex.body_text = body,
            }
            rodex.links.remove(index);
            break;
        }
    }

    fn rodex_line(&mut self, id: u32, color: korangar_networking::MessageColor) {
        let text = self.msg_text(id);
        self.talk_line(text, color, ChatChannel::System, 0);
    }

    /// The mails a Delete / Retrieve button works on: the checked rows, or every row of the tab.
    fn rodex_targets(&self) -> Vec<(u8, u64, u8, bool)> {
        let rodex = self.client_state.follow(client_state().rodex());
        rodex
            .rows()
            .into_iter()
            .filter(|mail| !mail.deleted && (rodex.checked.is_empty() || rodex.checked.contains(&mail.mail_id)))
            .map(|mail| (mail.box_type, mail.mail_id, mail.flags, mail.trusted))
            .collect()
    }

    /// The inbox ignores its buttons while the compose or the contents window is up (0xAD1AE0) and, but for close,
    /// while the list loads.
    fn rodex_inbox_blocked(&self) -> bool {
        !inbox_takes(
            self.interface.is_window_with_class_open(WindowClass::RodexCompose),
            self.interface.is_window_with_class_open(WindowClass::RodexContents),
            self.client_state.follow(client_state().rodex()).loaded,
            false,
        )
    }

    /// Handles one `InputEvent::Rodex`.
    pub(crate) fn handle_rodex_input(&mut self, event: RodexInput) {
        match event {
            RodexInput::ToggleInbox => {
                // 0xA6AB41 / 0x5D589C: a refine / upgrade / enchant window stops the opener with a red line.
                if let Some(id) = super::open_blocker(|window| self.rodex_blocking_window_open(window)) {
                    self.rodex_line(id, korangar_networking::MessageColor::Rgb { red: 255, green: 0, blue: 0 });
                    return;
                }
                match self.interface.is_window_with_class_open(WindowClass::RodexInbox) {
                    true => self.rodex_close_inbox(),
                    false => self.rodex_open_inbox(),
                }
            }
            RodexInput::CloseInbox => {
                // 0xAD1B13: with the compose or contents window up the inbox takes no message, close included.
                let compose = self.interface.is_window_with_class_open(WindowClass::RodexCompose);
                let contents = self.interface.is_window_with_class_open(WindowClass::RodexContents);
                if !inbox_takes(compose, contents, false, true) {
                    return;
                }
                self.rodex_close_inbox();
            }
            RodexInput::WriteNew => {
                // Write (0x129): disabled while refreshing (0xAD2F20(1)); nothing while a barter window is up (0x6343B0).
                if self.rodex_inbox_blocked() || self.client_state.follow(client_state().rodex()).refreshing || self.rodex_barter_open() {
                    return;
                }
                self.handle_rodex_input(RodexInput::Write { name: String::new() });
            }
            RodexInput::RowSender { mail_id } => {
                // 0x13A: General only, not an NPC mail, a sender, no `<NR>` marker.
                if self.rodex_inbox_blocked() {
                    return;
                }
                let rodex = self.client_state.follow(client_state().rodex());
                let Some(mail) = rodex.find(rodex.box_type, mail_id) else { return };
                if rodex.box_type != 0 || mail.flags & 0x8 != 0 || mail.sender.is_empty() || super::strip_no_reply(&mail.title).1 {
                    return;
                }
                let name = mail.sender.clone();
                self.handle_rodex_input(RodexInput::Write { name });
            }
            RodexInput::RowReturn { mail_id } => {
                // 0x12E: the button of an untrusted row works in General only.
                if self.rodex_inbox_blocked() {
                    return;
                }
                let rodex = self.client_state.follow(client_state().rodex());
                if rodex.box_type != 0 || rodex.searching || rodex.find(0, mail_id).is_none_or(|mail| mail.trusted) {
                    return;
                }
                self.handle_rodex_input(RodexInput::Return { mail_id });
            }
            RodexInput::Refresh => {
                if self.rodex_inbox_blocked() || self.client_state.follow(client_state().rodex()).refreshing {
                    return;
                }
                let rodex = self.client_state.follow_mut(client_state().rodex());
                rodex.mails.retain(|mail| !mail.deleted);
                rodex.checked.clear();
                rodex.refreshing = true;
                let ids = super::newest_ids(&rodex.mails);
                let _ = self.networking_system.rodex_open_mailbox(ids, true);
                super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x0AC1, "ids": ids }));
            }
            RodexInput::Tab { box_type } => {
                if self.rodex_inbox_blocked() {
                    return;
                }
                let rodex = self.client_state.follow_mut(client_state().rodex());
                match box_type {
                    Some(box_type) => {
                        rodex.box_type = box_type;
                        rodex.searching = false;
                    }
                    None => rodex.searching = true,
                }
                rodex.checked.clear();
                rodex.page = 0;
            }
            RodexInput::Page { next } => {
                if self.rodex_inbox_blocked() || self.client_state.follow(client_state().rodex()).refreshing {
                    return;
                }
                let rodex = self.client_state.follow_mut(client_state().rodex());
                let pages = rodex.rows().len().div_ceil(super::ROWS).max(1);
                rodex.page = match next {
                    true => (rodex.page + 1).min(pages - 1),
                    false => rodex.page.saturating_sub(1),
                };
            }
            RodexInput::Check { mail_id } => {
                if self.rodex_inbox_blocked() {
                    return;
                }
                let rodex = self.client_state.follow_mut(client_state().rodex());
                match rodex.checked.iter().position(|id| *id == mail_id) {
                    Some(position) => {
                        rodex.checked.remove(position);
                    }
                    None => rodex.checked.push(mail_id),
                }
            }
            RodexInput::Read { mail_id, confirmed } => {
                if !confirmed && self.rodex_inbox_blocked() {
                    return;
                }
                // Msg 0x62 id 0x13B (0xAD2A46): a mail of box 0 from an untrusted sender gets a red chat line (MSI
                // 0xF1B) and the box first; then 0x09EA with the box of the selected tab (mgr+0x10).
                let rodex = self.client_state.follow(client_state().rodex());
                let box_type = rodex.box_type;
                let untrusted = rodex.find(0, mail_id).is_some_and(|mail| !mail.trusted);
                if !confirmed && untrusted {
                    self.rodex_line(3867, korangar_networking::MessageColor::Rgb { red: 255, green: 0, blue: 0 });
                    let text = self.msg_text(3867);
                    let event = InputEvent::Rodex(RodexInput::Read { mail_id, confirmed: true });
                    self.interface.open_window(ErrorWindow::confirm(text, event));
                    return;
                }
                let _ = self.networking_system.rodex_read(box_type, mail_id);
                super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x09EA, "box": box_type, "mail_id": mail_id }));
            }
            RodexInput::Write { name } => {
                // 0x793E73: a name of 24 bytes or more is refused with MSI 0x213.
                if cp949_len(&name) >= 24 {
                    let text = self.msg_text(531);
                    self.interface.open_window(ErrorWindow::new(text));
                    return;
                }
                let _ = self.networking_system.rodex_open_write(name);
                super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x0A08 }));
            }
            RodexInput::Return { mail_id } => {
                // 0xAD24B9 / 0xACD344: the low dword of the id, no confirmation.
                let _ = self.networking_system.rodex_return(mail_id as u32);
                super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x0B98, "mail_id": mail_id }));
                // rAthena answers 0x0B98 with nothing, so the event is the only trace of the request.
                super::network::rodex_event!(self, "rodex_return_sent", ({ "mail_id": mail_id }));
            }
            RodexInput::Delete { confirmed } => {
                if !confirmed {
                    if self.rodex_inbox_blocked() || self.client_state.follow(client_state().rodex()).refreshing {
                        return;
                    }
                    let rodex = self.client_state.follow(client_state().rodex());
                    let text = match rodex.checked.is_empty() {
                        true => {
                            let tab = self.msg_text(tab_name_message(rodex.box_type, rodex.searching));
                            self.msg_text(3590).replacen("%s", &tab, 1)
                        }
                        false => self.msg_text(2854),
                    };
                    self.interface
                        .open_window(ErrorWindow::confirm(text, InputEvent::Rodex(RodexInput::Delete { confirmed: true })));
                    return;
                }
                // Delete all (id 0x21A, 0xACF800): every record of the box / search result, deleted flag +0x1A8 not
                // checked. Delete selected (id 0xCB, 0xAD1F10): the checked rows, all unchecked on yes; 0xACF760 each.
                let rodex = self.client_state.follow_mut(client_state().rodex());
                let all = rodex.checked.is_empty();
                let targets: Vec<(u8, u64, u8)> = rodex
                    .rows()
                    .into_iter()
                    .filter(|mail| all || rodex.checked.contains(&mail.mail_id))
                    .map(|mail| (mail.box_type, mail.mail_id, mail.flags))
                    .collect();
                rodex.checked.clear();
                let (mut sent, mut skipped) = (false, false);
                for (box_type, mail_id, flags) in targets {
                    if flags & 0x6 != 0 {
                        skipped = true;
                        continue;
                    }
                    let _ = self.networking_system.rodex_delete(box_type, mail_id);
                    super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x09F5, "box": box_type, "mail_id": mail_id }));
                    sent = true;
                }
                // 0xACF98D / 0xACF7D0: the contents window 0x109 closes once anything was sent; then MSI 0xA34 in
                // yellow prints once per action (0xACF9A5 / 0xAD203D), not once per skipped mail.
                if sent {
                    self.rodex_close_contents();
                }
                if skipped {
                    self.rodex_line(2612, YELLOW);
                }
            }
            RodexInput::Retrieve { confirmed } => {
                if !confirmed {
                    if self.rodex_inbox_blocked() || self.client_state.follow(client_state().rodex()).refreshing {
                        return;
                    }
                    let rodex = self.client_state.follow(client_state().rodex());
                    let text = match rodex.checked.is_empty() {
                        true => {
                            let tab = self.msg_text(tab_name_message(rodex.box_type, rodex.searching));
                            self.msg_text(3594).replacen("%s", &tab, 1)
                        }
                        false => self.msg_text(3593),
                    };
                    self.interface
                        .open_window(ErrorWindow::confirm(text, InputEvent::Rodex(RodexInput::Retrieve { confirmed: true })));
                    return;
                }
                let rodex = self.client_state.follow(client_state().rodex());
                let (all, selected_box) = (rodex.checked.is_empty(), rodex.box_type);
                for (box_type, mail_id, flags, trusted) in self.rodex_targets() {
                    // Retrieve all takes only trusted General mails.
                    if all && box_type == 0 && !trusted {
                        continue;
                    }
                    // 0xAD16F0: items first, then zeny; the packets carry the box of the selected tab (mgr+0x10); both
                    // are dropped while 0x789970 reports a Lapine / reform / enchant window.
                    if self.rodex_item_window_open() {
                        continue;
                    }
                    if flags & 0x4 != 0 {
                        let _ = self.networking_system.rodex_take(mail_id, selected_box, true);
                        super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x09F3, "box": selected_box, "mail_id": mail_id }));
                    }
                    if flags & 0x2 != 0 {
                        let _ = self.networking_system.rodex_take(mail_id, selected_box, false);
                        super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x09F1, "box": selected_box, "mail_id": mail_id }));
                    }
                }
            }
            RodexInput::SearchBy { sender } => {
                if self.rodex_inbox_blocked() {
                    return;
                }
                self.client_state.follow_mut(client_state().rodex()).search_sender = sender;
            }
            RodexInput::Search => {
                if self.rodex_inbox_blocked() {
                    return;
                }
                let rodex = self.client_state.follow_mut(client_state().rodex());
                rodex.search_results = super::search(&rodex.mails, &rodex.search_text, rodex.search_sender);
                rodex.searching = true;
                rodex.checked.clear();
                rodex.page = 0;
            }
            RodexInput::CloseContents => {
                if self.rodex_close_contents() {
                    self.client_state.follow_mut(client_state().rodex()).contents = None;
                }
            }
            RodexInput::TakeItems | RodexInput::TakeZeny => {
                let items = matches!(event, RodexInput::TakeItems);
                // 0xACCF8C / 0xACD027: skipped without a message, the button stays enabled, while 0x789970 is 1.
                let dropped = self.rodex_item_window_open();
                let rodex = self.client_state.follow_mut(client_state().rodex());
                let Some(contents) = rodex.contents.as_mut() else { return };
                let (busy, empty) = match items {
                    true => (contents.taking_items, contents.items.is_empty()),
                    false => (contents.taking_zeny, contents.zeny == 0),
                };
                if busy || empty || dropped {
                    return;
                }
                match items {
                    true => contents.taking_items = true,
                    false => contents.taking_zeny = true,
                }
                let (mail_id, box_type) = (contents.mail_id, contents.box_type);
                let _ = self.networking_system.rodex_take(mail_id, box_type, items);
                super::network::rodex_event!(self, "rodex_sent", ({ "opcode": if items { 0x09F3 } else { 0x09F1 }, "box": box_type, "mail_id": mail_id }));
            }
            RodexInput::DeleteRead { confirmed } => {
                let rodex = self.client_state.follow(client_state().rodex());
                let Some(contents) = rodex.contents.as_ref() else { return };
                let (box_type, mail_id) = (contents.box_type, contents.mail_id);
                let Some(mail) = rodex.find(box_type, mail_id) else { return };
                if mail.flags & 0x6 != 0 {
                    self.rodex_line(2612, YELLOW);
                    return;
                }
                if !confirmed {
                    let text = self.msg_text(356);
                    self.interface
                        .open_window(ErrorWindow::confirm(text, InputEvent::Rodex(RodexInput::DeleteRead { confirmed: true })));
                    return;
                }
                let _ = self.networking_system.rodex_delete(box_type, mail_id);
                super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x09F5, "box": box_type, "mail_id": mail_id }));
                self.handle_rodex_input(RodexInput::CloseContents);
            }
            RodexInput::Reply => {
                let rodex = self.client_state.follow(client_state().rodex());
                let Some(contents) = rodex.contents.as_ref().filter(|contents| !contents.no_reply) else { return };
                let name = contents.sender.clone();
                self.handle_rodex_input(RodexInput::Write { name });
            }
            RodexInput::CheckName => {
                let rodex = self.client_state.follow(client_state().rodex());
                if rodex.recipient.is_some() {
                    return;
                }
                let name = rodex.receiver.clone();
                match name_check_lines(&name) {
                    Some(lines) => {
                        for id in lines {
                            self.rodex_line(id, YELLOW);
                        }
                    }
                    None => {
                        let known = self.rodex_known_sender(&name);
                        let _ = self.networking_system.rodex_check_name(name, known);
                        super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x0B97, "known": known }));
                    }
                }
            }
            RodexInput::Drop { index } => {
                // 0xAC9DD0: inventory items only, anywhere on the window, no client count or weight check.
                if !self.interface.is_window_with_class_open(WindowClass::RodexCompose) {
                    return;
                }
                let inventory = self.client_state.follow(client_state().inventory().items());
                let Some(item) = inventory.iter().find(|item| item.index == index) else { return };
                match &item.details {
                    InventoryItemDetails::Regular { amount, .. } if *amount > 1 => {
                        let (name, amount) = (item.metadata.name.clone(), *amount);
                        let rodex = self.client_state.follow_mut(client_state().rodex());
                        rodex.quantity_index = Some(index.0 + 2);
                        rodex.quantity_text = amount.to_string();
                        AmountBox {
                            name,
                            text: client_state().rodex().quantity_text(),
                            confirm: InputEvent::Rodex(RodexInput::QuantityConfirm),
                            class: WindowClass::RodexQuantity,
                        }
                        .open(&mut self.interface);
                    }
                    _ if self.rodex_item_window_open() => {}
                    _ => {
                        let _ = self.networking_system.rodex_attach_item(index, 1, false);
                        super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x0A04, "index": index.0, "amount": 1 }));
                    }
                }
            }
            RodexInput::QuantityConfirm => {
                // UIItemDropCntWnd OK (0x6173F8): min(entered, stack), sent as it is.
                self.interface.close_window_with_class(WindowClass::RodexQuantity);
                let rodex = self.client_state.follow_mut(client_state().rodex());
                let Some(raw) = rodex.quantity_index.take() else { return };
                let entered = zeny_value(&rodex.quantity_text);
                let index = InventoryIndex(raw - 2);
                let inventory = self.client_state.follow(client_state().inventory().items());
                let stack = inventory.iter().find(|item| item.index == index).map_or(0, |item| match &item.details {
                    InventoryItemDetails::Regular { amount, .. } => i64::from(*amount),
                    _ => 1,
                });
                if self.rodex_item_window_open() {
                    return;
                }
                let _ = self.networking_system.rodex_attach_item(index, entered.min(stack) as u16, false);
                super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x0A04, "index": index.0, "amount": entered.min(stack) }));
            }
            RodexInput::Detach { index } => {
                // A slot dropped on the inventory (0x61BABC -> compose msg 0x68): 0x0A06 with the whole attached amount.
                let rodex = self.client_state.follow(client_state().rodex());
                let Some(attachment) = rodex.attachments.iter().find(|attachment| attachment.index == index.0 + 2) else {
                    return;
                };
                let amount = attachment.row.amount.max(0) as u16;
                let _ = self.networking_system.rodex_attach_item(index, amount, true);
                super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x0A06, "index": index.0, "amount": amount }));
            }
            RodexInput::BodyNewline => {
                let rodex = self.client_state.follow_mut(client_state().rodex());
                if rodex.body_text.len() < BODY_LIMIT {
                    rodex.body_text.push('\n');
                }
            }
            RodexInput::BodyScroll { contents: true, first } => {
                if let Some(contents) = self.client_state.follow_mut(client_state().rodex()).contents.as_mut() {
                    contents.body_first = first;
                }
            }
            RodexInput::BodyScroll { contents: false, first } => {
                let rodex = self.client_state.follow_mut(client_state().rodex());
                rodex.body_scroll = Some((first, rodex.body_text.len()));
            }
            RodexInput::BodyThumb { contents, y } => {
                self.client_state.follow_mut(client_state().rodex()).body_thumb = Some((contents, y, 0));
            }
            RodexInput::BodyThumbMove { y } => {
                // 0x55FAB0: the change to the target line goes out as msg 7, which returns the lines it applied after
                // the clamp (0x533C71-0x533D1B: new first - old first); [+0x94] adds them.
                use super::windows::BodyView;
                use crate::features::party::windows::FONT;

                let rodex = self.client_state.follow(client_state().rodex());
                let Some((contents, grab, applied)) = rodex.body_thumb else { return };
                let view = match contents {
                    true => match rodex.contents.as_ref() {
                        Some(mail) => BodyView::new(&mail.text, FONT, true, Some(mail.body_first)),
                        None => return,
                    },
                    false => BodyView::new(&rodex.body_text, FONT, false, rodex.compose_scroll()),
                };
                let moved = y.floor() as i32 - grab.floor() as i32;
                let Some(target) = thumb_target(moved, view.range, view.travel()).filter(|target| *target != applied) else {
                    return;
                };
                let first = view.scrolled(target - applied);
                self.client_state.follow_mut(client_state().rodex()).body_thumb =
                    Some((contents, grab, applied + first as isize - view.first as isize));
                self.handle_rodex_input(RodexInput::BodyScroll { contents, first });
            }
            RodexInput::BodyThumbEnd => self.client_state.follow_mut(client_state().rodex()).body_thumb = None,
            RodexInput::TagInfo { item_id, identified } => self.items_open_info_window(item_id, identified),
            RodexInput::LinkItem { index } => {
                // 0x6113F9: shift held, the focused edit is the compose body (id 0x1E3), the item identified (+0x5C).
                if !self.input_system.shift_down()
                    || !self.interface.is_window_with_class_open(WindowClass::RodexCompose)
                    || !super::windows::BODY_FOCUSED.load(std::sync::atomic::Ordering::Relaxed)
                {
                    return;
                }
                // The item window takes no edit focus in the exe: the body keeps it (korangar unfocuses on every click).
                self.interface.focus_element(super::windows::BodyField);
                let inventory = self.client_state.follow(client_state().inventory().items());
                let Some(item) = inventory.iter().find(|item| item.index == index).filter(|item| item.is_identified()) else {
                    return;
                };
                // The name is 0x92D720 (refine, cards, slots: the shared composer); 0x549F90 / 0x54AAD0: "<" + that name
                // fitted to half the body width (267 / 2) + ">"; a failure says nothing.
                use crate::features::item_name::{ItemNameStatePathExt, NameItem, card_table, full_name};
                let sources = self.client_state.follow(client_state().item_name().sources());
                let name = full_name(&NameItem::of(item), card_table(), sources);
                let link = RodexLink {
                    fitted: fit_name(&name, 133.0),
                    payload: item_link_payload(item),
                    item_id: item.item_id,
                    identified: item.is_identified(),
                    order: 0,
                };
                let shown = link.shown();
                let rodex = self.client_state.follow_mut(client_state().rodex());
                if !link_fits(rodex.links.len(), &rodex.body_text, &shown) {
                    return;
                }
                // SetText, then 0x527440 puts the caret at the end (korangar's caret is always there); 0x569AA0 appends
                // the node.
                rodex.body_text.push_str(&shown);
                super::network::rodex_event!(self, "rodex_link", ({ "name": name, "shown": shown, "payload": link.payload }));
                self.client_state.follow_mut(client_state().rodex()).links.push(link);
            }
            RodexInput::Send => {
                let own = self.client_state.try_follow(this_player()).map_or(0, |player| i64::from(player.zeny));
                let rodex = self.client_state.follow(client_state().rodex());
                let zeny = zeny_value(&rodex.zeny_text);
                let validated = rodex.recipient.is_some();
                let items = rodex.attachments.len();
                if let Some(id) = compose_error(&rodex.receiver, validated, &rodex.title_text, &rodex.body_text, zeny, own, items) {
                    if id == BODY_TAG {
                        self.client_state.follow_mut(client_state().rodex()).body_text.clear();
                        self.rodex_line(id, korangar_networking::MessageColor::Rgb { red: 255, green: 0, blue: 0 });
                    } else {
                        self.rodex_line(id, YELLOW);
                    }
                    return;
                }
                // 0xACBAC5: with links the body sent is the one 0x563390 rebuilt, each "<name>" as <ITEML>payload</ITEML>.
                let body = expand_links(&rodex.body_text, &rodex.links, true).0;
                // Mode msg 0xC0 (0x7929EB): the title, then the body through the manner.txt filter (0x66EBE0); a hit is
                // the "Message" box MSI 0xBD4 (280x120) and nothing is sent; the window stays.
                let words = crate::features::guild::manner::words(&self.game_file_loader);
                if crate::features::guild::manner::notice_has_bad_word(&rodex.title_text, &body, words) {
                    let text = self.msg_text(3028);
                    self.guild_message(text, "Message", (280.0, 120.0));
                    super::network::rodex_event!(self, "rodex_profanity", ({}));
                    return;
                }
                let rodex = self.client_state.follow(client_state().rodex());
                let Some(recipient) = rodex.recipient.as_ref() else { return };
                // 0x0A6E (0x7929EB): the confirmed name [0x98], the char id of 0x0A51, the zeny as a dword
                // sign-extended (cdq).
                let mail = RodexOutgoingMail {
                    receiver: recipient.name.clone(),
                    sender: self.client_state.follow(client_state().player_name()).clone(),
                    zeny: i64::from(zeny as i32) as u64,
                    receiver_character_id: recipient.character_id,
                    title: rodex.title_text.clone(),
                    body,
                };
                // 0x874B70 / 0x874C70 before the packet, then the window closes at once (0x792BBB), which sends 0x0A03.
                self.rodex_restore_attachments();
                #[cfg(feature = "mcp")]
                let mail_body = mail.body.clone();
                let _ = self.networking_system.rodex_send(mail);
                super::network::rodex_event!(self, "rodex_sent", ({ "opcode": 0x0A6E, "body": mail_body }));
                self.rodex_close_compose();
            }
            RodexInput::CloseCompose => self.rodex_close_compose(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_checks_and_tabs() {
        let check = |receiver: &str, validated: bool, title: &str, body: &str, zeny: i64, own: i64, items: usize| {
            compose_error(receiver, validated, title, body, zeny, own, items)
        };
        assert_eq!(check("", false, "Hello", "", 0, 0, 0), Some(2595));
        assert_eq!(check("Bob", false, "Hey", "", 0, 0, 0), Some(2596));
        assert_eq!(check("Bob", false, "Heya", "", 0, 0, 0), Some(2611));
        assert_eq!(check("", true, "Heya", "", 0, 0, 0), None);
        assert_eq!(check("Bob", true, &"a".repeat(51), &"b".repeat(1001), 0, 0, 0), None);
        assert_eq!(check("Bob", true, &"a".repeat(52), "", 0, 0, 0), Some(2596));
        assert_eq!(check("Bob", true, "Heya", &"b".repeat(1002), 0, 0, 0), Some(2628));
        assert_eq!(check("Bob", true, "Heya", "", 101, 100, 0), Some(2613));
        assert_eq!(check("Bob", true, "Heya", "", 100, 100, 0), Some(2643));
        assert_eq!(check("Bob", true, "Heya", "", 0, 2499, 1), Some(2643));
        assert_eq!(check("Bob", true, "Heya", "", 100, 2602, 1), None);
        // The body filter runs after every other check (0xACB9E2).
        assert_eq!(check("Bob", true, "Heya", "x<ITEML>y", 0, 0, 0), Some(BODY_TAG));
        assert_eq!(check("Bob", false, "Heya", "x<ITEML>y", 0, 0, 0), Some(2611));
        assert_eq!(check("Bob", true, "Heya", "x<iteml>y", 0, 0, 0), None);
        // Lengths are CP949 bytes: 2 Hangul syllables are 4 bytes.
        assert_eq!(check("Bob", true, "\u{AC00}\u{AC01}", "", 0, 0, 0), None);
        assert_eq!(check("Bob", true, "\u{AC00}a", "", 0, 0, 0), Some(2596));
        assert_eq!(compose_tax(20, 0), 0);
        assert_eq!(compose_tax(1000, 2), 5020);
        assert_eq!(zeny_value("1,234x"), 1234);
        assert_eq!(zeny_value(""), 0);
        assert_eq!(tab_name_message(0, false), 3547);
        assert_eq!(tab_name_message(1, false), 3546);
        assert_eq!(tab_name_message(2, false), 3548);
        assert_eq!(tab_name_message(2, true), 3549);
    }

    #[test]
    fn item_links() {
        assert_eq!(base62(0), "00");
        assert_eq!(base62(5), "05");
        assert_eq!(base62(62), "10");
        assert_eq!(base62(501), "85");
        assert_eq!(base62(62 * 62), "100");
        let link = |fitted: &str, order: usize| RodexLink {
            fitted: fitted.to_owned(),
            payload: format!("p{fitted}"),
            item_id: ragnarok_packets::ItemId(501),
            identified: true,
            order,
        };
        let potion = vec![RodexLink { payload: "00000085&00'00)00)00)00)00".to_owned(), ..link("Red Potion", 0) }];
        assert_eq!(expand_links("hi <Red Potion>!", &potion, true).0, "hi <ITEML>00000085&00'00)00)00)00)00</ITEML>!");
        assert_eq!(expand_links("gone", &potion, true).0, "gone");
        // Nodes in list order over the rest; the button prefix is the whole head while an edit has the focus, else the
        // text since the previous tag.
        let two = vec![link("A", 0), link("B", 1)];
        assert_eq!(expand_links("x<A>y<B>z", &two, true), ("x<ITEML>pA</ITEML>y<ITEML>pB</ITEML>z".to_owned(), vec![Some(0..1), Some(0..5)]));
        assert_eq!(expand_links("x<A>y<B>z", &two, false).1, vec![Some(0..1), Some(4..5)]);
        assert_eq!(expand_links("<B><A>", &two, true).0, "<B><ITEML>pA</ITEML>");
        // 0x54AFB0: body order, nodes without a token destroyed.
        let reordered = reorder_links("<B> and <A>", vec![link("A", 0), link("B", 1), link("C", 2)]);
        assert_eq!(reordered, vec![link("B", 0), link("A", 1)]);
        assert_eq!(reorder_links("<A", vec![link("A", 0)]), vec![]);
        // 0x54D370 with the caret at the end: Backspace on ">" cuts the whole tag; a gone name drops; others stay.
        assert_eq!(check_link("hi <Red Potion", &potion[0], true), LinkCheck::Cut("hi ".to_owned()));
        assert_eq!(check_link("hi <Red Potion", &potion[0], false), LinkCheck::Keep);
        assert_eq!(check_link("hi <Red Pot", &potion[0], true), LinkCheck::Drop);
        assert_eq!(check_link("<Red Potion>x", &potion[0], true), LinkCheck::Keep);
        assert_eq!(check_link("<A><A", &link("A", 1), true), LinkCheck::Cut("<A>".to_owned()));
        assert_eq!(check_link("<A><A", &link("A", 0), true), LinkCheck::Keep);
        // 0x55FAB0: (y - press y) * (range + 1) / travel, truncated.
        assert_eq!(thumb_target(10, 7, 64), Some(1));
        assert_eq!(thumb_target(-9, 7, 64), Some(-1));
        assert_eq!(thumb_target(7, 7, 64), Some(0));
        assert_eq!(thumb_target(5, 7, 0), None);
        assert!(link_fits(2, "", "<a>") && !link_fits(3, "", "<a>"));
        assert!(link_fits(0, &"a".repeat(497), "<a>") && !link_fits(0, &"a".repeat(498), "<a>"));
        assert_eq!(fit_name("Red Potion", 133.0), "Red Potion");
        let long = fit_name(&"W".repeat(40), 133.0);
        assert!(long.ends_with("...") && crate::features::party::windows::text_width(&long, 9) <= 133.0);
        assert!(crate::features::party::windows::text_width(&format!("W{long}"), 9) > 133.0);
    }

    #[test]
    fn name_check() {
        assert_eq!(name_check_lines(""), Some(vec![2595]));
        assert_eq!(name_check_lines("Bob"), None);
        assert_eq!(name_check_lines(&"a".repeat(23)), None);
        assert_eq!(name_check_lines(&"a".repeat(24)), Some(vec![2599, 2595]));
        assert_eq!(name_check_lines(&format!("{}<NAVIL>", "a".repeat(20))), Some(vec![2599, 2812]));
        assert_eq!(name_check_lines("a</ITEML>"), Some(vec![2812]));
        assert_eq!(name_check_lines("a<navil>"), None);
        // 12 Hangul syllables are 24 CP949 bytes.
        assert_eq!(name_check_lines(&"\u{AC00}".repeat(12)), Some(vec![2599, 2595]));
        assert!(has_link_tag("<NAVIL>") && has_link_tag("</NAVIL>") && has_link_tag("<ITEML>") && !has_link_tag("<ITEM>"));
    }
}
