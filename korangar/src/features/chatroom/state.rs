use std::cell::RefCell;

use korangar_interface::element::StateElement;
use korangar_networking::ChatRoomInfo;
use rust_state::RustState;

use crate::graphics::Color;

/// One row of the room window's list box (UIChatHisBox2): text, COLORREF colour and the speaker msg 0x25 found ("" for
/// none; AddItem 0x546440 keeps it in [+0xF0]).
#[derive(Clone)]
pub struct RoomLine {
    pub text: String,
    pub color: Color,
    pub name: String,
    /// The item link buttons of the row (0x552110).
    pub links: Vec<RowLink>,
}

/// An item link button (UIItemTagButton, id 0x1C8) over its "<name>" in a row: `left` is the pixel width of the row
/// text before it.
#[derive(Clone)]
pub struct RowLink {
    pub left: f32,
    pub text: String,
    pub item_id: u32,
    /// The whole parsed item (refine, cards) the click hands to the item info window (0x565DD7 msg 0x18).
    pub item: crate::features::item_name::NameItem,
}

/// List boxes keep at most 240 rows ([+0xEC] 0xF0): AddItem first drops the oldest half (0x5464E2).
pub const ROW_CAP: usize = 240;

/// AddItem 0x546440 of a list box with `count` rows showing `visible` from `first`: the rows it drops first (the
/// oldest half at [`ROW_CAP`]) and the new first row. A view at the bottom (or without a scroll range) before the add
/// (0x546481-0x5464C1: first == count - h / 14 + [+0xA8], [+0xA8] always 0 here: 0x53E9DF, 0x54A617) moves to the new
/// bottom (0x5466A8-0x5466F4). The drop (0x5464E2 -> 0x54D1A0 / 0x54CFD0 / 0x54CE80, count / 2) shifts the rows, their
/// link buttons and colours but leaves first [+0x98] and the selection [+0x94] as they were; only the scroll bar's
/// position is clamped to the new range (0x562FA0 at 0x563069), which [`thumb_top`] does.
///
/// [`thumb_top`]: crate::interface::skin::components::thumb_top
pub fn add_item(first: usize, count: usize, visible: usize) -> (usize, usize) {
    let at_bottom = count <= visible || first + visible == count;
    let dropped = if count >= ROW_CAP { count / 2 } else { 0 };
    let count = count - dropped + 1;
    match at_bottom && count > visible {
        true => (dropped, count - visible),
        false => (dropped, first),
    }
}

/// The list box's scroll (msg 7 / 9 / 0xA, 0x565B00): `first` moved by `rows`, within 0..=count - visible.
pub fn scrolled(first: usize, rows: isize, count: usize, visible: usize) -> usize {
    (first as isize + rows).clamp(0, count.saturating_sub(visible) as isize) as usize
}

/// The fields of the Create / Room Setup window (UIChatRoomMakeWnd / UIChatRoomChangeWnd).
#[derive(Clone, Default, RustState, StateElement)]
pub struct RoomForm {
    pub title: String,
    pub password: String,
    /// `+0xD0`: 20 by default (0x58153A).
    pub limit: u16,
    /// `+0xC8`: the radio index, 0 Public (checked), 1 Private.
    pub private: bool,
    /// `+0xD4`: index of the type list (MSI 130 only).
    pub kind_index: u8,
    /// The open drop-down list (0 limit, 1 type).
    #[hidden_element]
    pub dropdown: Option<u8>,
    /// The open list's first shown row ([+0x98], 0 on opening, 0x564390).
    #[hidden_element]
    pub drop_first: usize,
    /// The open list's highlighted row ([+0x94]): 0 on opening (msg 0x28(0), 0x564C68), then the row under the mouse
    /// (0x55F940, None past the last row), kept when the mouse leaves.
    #[hidden_element]
    pub drop_row: Option<usize>,
    /// The mouse was over the open list during the last layout: a left press anywhere else closes it (0x63FEF0).
    #[hidden_element]
    pub drop_hovered: std::cell::Cell<bool>,
}

/// Everything the client knows about chat rooms (the exe's room map `std::map<roomId, owner>`, the signs over the
/// owners, `mode+0x3C0` room info and UIChatRoomWnd).
#[derive(RustState, StateElement)]
pub struct ChatroomState {
    /// Signs of the rooms in view (0x00D7), one per owner.
    #[hidden_element]
    pub signs: Vec<ChatRoomInfo>,
    /// The room the client is in (`mode+0x3C0`), with the room window open.
    #[hidden_element]
    pub current: Option<ChatRoomInfo>,
    /// The info of the last create request (mode + 0x3C0), the room window's info once 0x00D6 says 0.
    #[hidden_element]
    pub requested: Option<ChatRoomInfo>,
    /// The room window title (msg 0x22).
    #[hidden_element]
    pub title: String,
    /// The member list rows (name, role 0 owner / 1 member): appended in arrival order, re-sorted by name on 0x2D / 0x2E.
    #[hidden_element]
    pub members: Vec<(String, u32)>,
    /// The list box rows (wrapped when they arrived).
    #[hidden_element]
    pub lines: Vec<RoomLine>,
    /// The room window's width in exe pixels during the last layout (280 until it is laid out).
    #[hidden_element]
    pub window_width: std::cell::Cell<usize>,
    /// Rows both list boxes show ((h - 38) / 14) during the last layout (5 until it is laid out).
    #[hidden_element]
    pub rows: std::cell::Cell<usize>,
    /// The first shown row of the line list ([+0x98]).
    #[hidden_element]
    pub first: usize,
    /// The first shown row of the member list.
    #[hidden_element]
    pub member_first: usize,
    /// The line list's selection ([+0x94], set by OnLBtnDown 0x55DF60; None is -1).
    #[hidden_element]
    pub line_selected: Option<usize>,
    /// The mouse was over an item link during the last layout (cursor action 2, 0x5301F0).
    #[hidden_element]
    pub link_hovered: std::cell::Cell<bool>,
    pub input: String,
    /// The selected member row (name).
    #[hidden_element]
    pub selected: Option<String>,
    /// The member the right-click menu is for.
    #[hidden_element]
    pub menu: Option<String>,
    /// `mode+0xFC`: a join is waiting for its answer (blocks another 0x00D9 for 1000 ms, 0x78F3BC).
    #[hidden_element]
    pub pending_ms: Option<std::time::Instant>,
    pub form: RoomForm,
    /// UIPasswordWnd: the room it joins ([+0x9C], SendMsg 0x2F) and the masked field.
    #[hidden_element]
    pub password_room: Option<u32>,
    pub password_text: String,
    /// Last frame's sign boxes for the click test: (room id, kind, [left, top, width, height] in screen pixels).
    #[hidden_element]
    pub sign_hits: RefCell<Vec<(u32, u8, [f32; 4])>>,
    /// The sign bitmaps (width, RGBA) in the order of `sign.rs`, loaded with the first sign.
    #[hidden_element]
    pub sign_bitmaps: Option<Vec<(u32, Vec<u8>)>>,
    /// The window manager's PageUp / PageDown target [mgr+0x373C] (0xEE8F04, read at 0x63E40B / 0x63E423) is the room
    /// window: see [`ChatroomState::page_target_after`].
    #[hidden_element]
    pub page_target: bool,
    /// The windows open during the last frame (ids), to see which one was made.
    #[hidden_element]
    pub page_windows: Vec<u64>,
    /// The item a link click last showed in the item info window ([wnd+0xC0..0xF4], 0x59E9F3).
    #[hidden_element]
    pub link_info: Option<crate::features::item_name::NameItem>,
}

impl Default for ChatroomState {
    fn default() -> Self {
        Self {
            signs: Vec::new(),
            current: None,
            requested: None,
            title: String::new(),
            members: Vec::new(),
            lines: Vec::new(),
            window_width: std::cell::Cell::new(280),
            rows: std::cell::Cell::new(5),
            first: 0,
            member_first: 0,
            line_selected: None,
            link_hovered: std::cell::Cell::new(false),
            input: String::new(),
            selected: None,
            menu: None,
            pending_ms: None,
            form: RoomForm::default(),
            password_room: None,
            password_text: String::new(),
            sign_hits: RefCell::new(Vec::new()),
            sign_bitmaps: None,
            page_target: false,
            page_windows: Vec::new(),
            link_info: None,
        }
    }
}

impl ChatroomState {
    /// The sign of `owner_id`, if any.
    pub fn sign_of_owner(&self, owner_id: u32) -> Option<&ChatRoomInfo> {
        self.signs.iter().find(|sign| sign.owner_id == owner_id)
    }

    /// Room window message 0x2C (0xA5A692): the list box appends the row (0x546440), so the rows keep packet order.
    pub fn add_member(&mut self, name: &str, role: u32) {
        let (_, first) = add_item(self.member_first, self.members.len(), self.rows.get());
        self.members.push((name.to_owned(), role));
        self.member_first = first;
    }

    /// Msg 0x25's AddItem (0x546440) of one row of the line list.
    pub fn push_line(&mut self, line: RoomLine) {
        let (dropped, first) = add_item(self.first, self.lines.len(), self.rows.get());
        self.lines.drain(..dropped);
        self.lines.push(line);
        self.first = first;
    }

    /// The list boxes after a resize (0x5645D0): each shows its bottom page, or its top without a scroll range.
    pub fn resized(&mut self, rows: usize) {
        self.rows.set(rows);
        self.first = self.lines.len().saturating_sub(rows);
        self.member_first = self.members.len().saturating_sub(rows);
    }

    /// Room window message 0x2E (0xA5A47B): sets the role of a known `name`, then rebuilds the rows.
    pub fn set_member(&mut self, name: &str, role: u32) {
        self.members.iter_mut().filter(|(member, _)| member == name).for_each(|(_, old)| *old = role);
        self.rebuild_members();
    }

    /// Room window message 0x2D (0xA5A57A): removes a known `name` and rebuilds the rows (an unknown one changes nothing).
    pub fn remove_member(&mut self, name: &str) {
        if self.role_of(name).is_some() {
            self.members.retain(|(member, _)| member != name);
            self.rebuild_members();
        }
    }

    /// 0x2D / 0x2E clear the list box (+0xC8 0x54A3F0, which drops the selection [+0x94] = -1 and shows the top) and
    /// re-add every row from the `std::map`, i.e. sorted by the names' bytes (compare 0x48C970), each through AddItem.
    fn rebuild_members(&mut self) {
        let mut members = std::mem::take(&mut self.members);
        members.sort_by(|(a, _), (b, _)| a.as_bytes().cmp(b.as_bytes()));
        self.member_first = 0;
        for (name, role) in members {
            self.add_member(&name, role);
        }
        self.selected = None;
    }

    /// Once a frame with the open windows from bottom to top (is the room window, id): a window made since the last
    /// frame becomes the PageUp / PageDown target (MakeWindow's common tail 0x63C7DA-0x63C843, also on a reshow
    /// 0x635595; the newest one wins), and closing the target clears it (0x62B80C), so the room stops being the
    /// target when no room window is open.
    pub fn page_target_after(&mut self, windows: &[(bool, u64)]) {
        if let Some((room, _)) = windows.iter().rev().find(|(_, id)| !self.page_windows.contains(id)) {
            self.page_target = *room;
        }
        if !windows.iter().any(|(room, _)| *room) {
            self.page_target = false;
        }
        self.page_windows = windows.iter().map(|(_, id)| *id).collect();
    }

    pub fn role_of(&self, name: &str) -> Option<u32> {
        self.members.iter().find(|(member, _)| member == name).map(|(_, role)| *role)
    }
}

#[cfg(test)]
mod tests {
    use super::{ChatroomState, RoomLine, add_item, scrolled};
    use crate::graphics::Color;

    #[test]
    fn list_boxes_follow_the_bottom_and_keep_240_rows() {
        // 5 rows show: the view follows new rows while it is at the bottom, and stays where it was scrolled to.
        assert_eq!(add_item(0, 4, 5), (0, 0));
        assert_eq!(add_item(0, 5, 5), (0, 1));
        assert_eq!(add_item(3, 8, 5), (0, 4));
        assert_eq!(add_item(1, 8, 5), (0, 1));
        // At 240 rows the oldest 120 go first.
        assert_eq!(add_item(235, 240, 5), (120, 116));
        assert_eq!(scrolled(2, -3, 10, 5), 0);
        assert_eq!(scrolled(2, 9, 10, 5), 5);
        assert_eq!(scrolled(0, 3, 4, 5), 0);

        let mut room = ChatroomState::default();
        let line = |text: &str| RoomLine {
            text: text.to_owned(),
            color: Color::BLACK,
            name: String::new(),
            links: Vec::new(),
        };
        for index in 0..240 {
            room.push_line(line(&index.to_string()));
        }
        assert_eq!((room.lines.len(), room.first), (240, 235));
        room.push_line(line("new"));
        assert_eq!((room.lines.len(), room.first), (121, 116));
        assert_eq!(room.lines[0].text, "120");
        // Not at the bottom: the drop leaves first [+0x98] and the selection [+0x94] untouched (0x5464E2), so both now
        // name rows 120 later; first past the new range shows no rows, the thumb sits at the end (0x562FA0).
        let mut scrolled_up = ChatroomState::default();
        for index in 0..240 {
            scrolled_up.push_line(line(&index.to_string()));
        }
        scrolled_up.first = 200;
        scrolled_up.line_selected = Some(100);
        scrolled_up.push_line(line("new"));
        let kept = (scrolled_up.lines.len(), scrolled_up.first, scrolled_up.line_selected);
        assert_eq!(kept, (121, 200, Some(100)));
        assert_eq!(scrolled_up.lines[100].text, "220");
        use crate::interface::skin::components::thumb_top;
        assert_eq!(thumb_top(44.0, 121, 5, 200), thumb_top(44.0, 121, 5, 116));
        // Every member is reachable: 8 members in 5 rows scroll to rows 3..8.
        for name in ["a", "b", "c", "d", "e", "f", "g", "h"] {
            room.add_member(name, 1);
        }
        assert_eq!(room.member_first, 3);
        room.resized(7);
        assert_eq!((room.first, room.member_first), (114, 1));
    }

    #[test]
    fn page_target_follows_0x373c() {
        let mut room = ChatroomState::default();
        room.page_target_after(&[(false, 1), (false, 2)]);
        assert!(!room.page_target);
        // The room window is made: it is the target.
        room.page_target_after(&[(false, 1), (false, 2), (true, 3)]);
        assert!(room.page_target);
        // A press on the world (lib.rs) clears it; nothing new is made, so it stays clear.
        room.page_target = false;
        room.page_target_after(&[(false, 1), (false, 2), (true, 3)]);
        assert!(!room.page_target);
        // A press on the room sets it again; another window made over it takes it.
        room.page_target = true;
        room.page_target_after(&[(false, 1), (false, 2), (true, 3), (false, 4)]);
        assert!(!room.page_target);
        // The room as target closes: cleared, also when another window is still on top.
        room.page_target = true;
        room.page_target_after(&[(false, 1), (false, 2), (false, 4)]);
        assert!(!room.page_target);
    }

    #[test]
    fn rows_keep_arrival_order_until_a_remove_or_role_change() {
        let mut room = ChatroomState::default();
        room.add_member("OkbotOne", 0);
        room.add_member("KroCliA", 1);
        room.add_member("Bravo", 1);
        room.selected = Some("Bravo".to_owned());
        let names = |room: &ChatroomState| room.members.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&room), ["OkbotOne", "KroCliA", "Bravo"]);

        room.remove_member("Nobody");
        assert_eq!(names(&room), ["OkbotOne", "KroCliA", "Bravo"]);
        assert!(room.selected.is_some());

        room.set_member("KroCliA", 0);
        assert_eq!(names(&room), ["Bravo", "KroCliA", "OkbotOne"]);
        assert_eq!(room.role_of("KroCliA"), Some(0));
        assert!(room.selected.is_none());

        room.add_member("Alpha", 1);
        room.remove_member("Bravo");
        assert_eq!(names(&room), ["Alpha", "KroCliA", "OkbotOne"]);
    }
}
