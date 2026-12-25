use korangar_interface::element::StateElement;
use rust_state::RustState;

/// One party member (0x0AE5 / 0x0AE4, kept up to date by 0x080E 0x0107 0x0AB2 0x0ABD 0x07FC).
#[derive(Clone, Debug, Default)]
pub struct PartyMember {
    pub account_id: u32,
    pub character_id: u32,
    pub name: String,
    pub map_name: String,
    pub leader: bool,
    pub online: bool,
    pub job: u16,
    pub level: u16,
    pub hp: u32,
    pub max_hp: u32,
    pub dead: bool,
    /// Tile position from 0x0107 on the same map (`None` after -1/-1); the minimap (w3-r25-minimap) draws the dots.
    pub position: Option<(i16, i16)>,
}

/// Which dialog the Party Setup window shows: create (items only, 130x180) or the leader's options (130x245).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SetupMode {
    #[default]
    Create,
    Options,
}

/// What the open confirm box (UIMessageBox, OK = 0xB3) does on OK.
#[derive(Clone, Debug)]
pub enum PartyConfirm {
    /// msgstringtable 357, then `CZ_REQ_LEAVE_GROUP` (0x9EA0C5).
    Leave,
    /// msgstringtable 363, then `CZ_REQ_EXPEL_GROUP_MEMBER` (0x9E9FE3).
    Expel { account_id: u32, name: String },
    /// msgstringtable 1533, then `CZ_CHANGE_GROUP_MASTER` (0x9E9AB7).
    Leader { account_id: u32 },
}

/// The combo boxes of the booking and agency windows (one list is open at a time).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combo {
    SearchRegion,
    SearchMap,
    SearchGroup,
    SearchJob,
    RecruitRegion,
    RecruitMap,
    RecruitGroup,
    BoardPurpose,
    RegisterPurpose,
}

/// The own recruitment shown by UISeekPartyWnd (0x0803 result 0).
#[derive(Clone, Debug)]
pub struct OwnBooking {
    pub level: u16,
    pub map_id: u16,
    pub jobs: [u16; 6],
    /// GetTickCount of the registration ([0x1139428]): the elapsed time is drawn from it.
    pub since: std::time::Instant,
    /// Animation type rand() % 5 ([esi+0xA8]).
    pub kind: usize,
}

/// Party booking (UISeekPartyListWnd A9, UISeekPartyMBWnd A8, UISeekPartyWnd A4, UISeekPartyUpdateWnd AA).
#[derive(Clone, Debug, Default)]
pub struct BookingState {
    /// Search combos: region (0 = all maps), map, job group (0 = select all), job.
    pub search: [usize; 4],
    /// Notice checkbox of A9 ([0x11393F8]).
    pub notice: bool,
    /// A search was answered ([0x11393F9]); only then 0x0809 is filtered by the last criteria.
    pub searched: bool,
    /// Level, map id and job of the last search ([0x11393F4], the notice filter).
    pub criteria: Option<(u16, u16, u16)>,
    /// The query of the open list window ([edi+0x1A4..0x1A8], sentinels until its first search): an equal new search is
    /// not sent again.
    pub query: Option<(u16, u16, u16)>,
    pub results: Vec<ragnarok_packets::PartyBookingEntry>,
    /// 0x0805 `more_results`: the "more" row (more_info.bmp) asks for the next results.
    pub more: bool,
    pub page: usize,
    pub selected: Option<usize>,
    /// Recruitment combos: region (index in the recruit regions), map, job group (0..8 = 1755..1762).
    pub recruit: [usize; 3],
    /// Checked job codes of A8 (the order of the clicks).
    pub recruit_jobs: Vec<u16>,
    pub own: Option<OwnBooking>,
    /// Checkboxes of AA (one per wanted job of `own`).
    pub edit_jobs: [bool; 6],
    pub combo: Option<Combo>,
    /// First visible row of the open combo list.
    pub combo_scroll: usize,
    /// Level and map id of a direct (MCP) registration waiting for 0x0803.
    pub pending: Option<(u16, u16)>,
}

/// One 0x0AE7 request in UIRequestJoinPartyMgr (0xA320C0; blocked accounts are dropped).
#[derive(Clone, Debug)]
pub struct JoinRequest {
    pub character_id: u32,
    pub account_id: u32,
    pub name: String,
    pub job: u16,
    pub level: u16,
}

/// Adventurer's Agency (UIAdvenPartyBoardWnd 0x144, UIRegisterPartyWnd 0x143, UIApplyForPartyWnd 0x159,
/// UIRequestJoinPartyWnd 0x146).
#[derive(Clone, Debug, Default)]
pub struct AgencyState {
    /// Board filter: purpose combo and the tank / healer / dealer / support toggles.
    pub purpose: u8,
    pub roles: [bool; 4],
    /// Current page (1-based, [edi+0xEC]) and whether the list is a search ([edi+0x130]).
    pub page: usize,
    pub searching: bool,
    pub entries: Vec<super::agency::AgencyEntry>,
    /// The own recruitment (`/party/get`).
    pub own: Option<super::agency::AgencyEntry>,
    pub register_purpose: u8,
    pub register_roles: [bool; 4],
    /// The recruitment UIApplyForPartyWnd shows.
    pub apply: Option<super::agency::AgencyEntry>,
    /// Account id whose join request waits for `/party/info`.
    pub joining: Option<u32>,
    pub requests: Vec<JoinRequest>,
    /// "Block party request from this player." of the open request, and the blocked accounts ([0x121FFC4] +0x10).
    pub block: bool,
    pub blocked: Vec<u32>,
    /// The account of the pending `/party/del` (mgr [+8]): the own one (stop) or a vanished leader (0x0AFA 9).
    pub deleting: Option<u32>,
}

/// Everything the client knows about the own party.
#[derive(Default, RustState, StateElement)]
pub struct PartyState {
    /// Party name; empty while not in a party.
    pub name: String,
    /// Party window title: "%s(%s)" (0xD67140) of msgstringtable 103 and the name, or 103 alone.
    pub title: String,
    #[hidden_element]
    pub members: Vec<PartyMember>,
    /// 0x07D8: exp 0 each take / 1 even share (2 even share blocked by the level gap), pickup and share 0/1.
    pub experience: u32,
    pub item_pickup: u8,
    pub item_share: u8,
    /// The open invitation (0x02C6): party id and party name.
    #[hidden_element]
    pub invite: Option<(u32, String)>,
    /// 0x02C9: invitations are refused.
    pub refuse_invites: bool,
    /// Name given with `/organize`, sent by the create dialog's OK.
    pub organize_name: String,
    /// Radio choices of the setup dialog: exp, pickup, share.
    #[hidden_element]
    pub draft: [u8; 3],
    #[hidden_element]
    pub setup_mode: SetupMode,
    /// Text of the invitation window's name box.
    pub invite_name: String,
    /// Toolbar lock toggle (msgstringtable 1626 / 1627, mesbtn_06 / mesbtn_07); only the icon follows it here.
    pub locked: bool,
    /// Account id of the selected row (UIMessengerGroupWnd [0x100]); its name is drawn in colorchip (6, 2).
    #[hidden_element]
    pub selected: Option<u32>,
    /// Account id of the row the open member menu belongs to.
    #[hidden_element]
    pub menu: Option<u32>,
    /// First member row shown in the list (UIMessengerGroupWnd [0xF4]); see [clamp_list_scroll].
    #[hidden_element]
    pub list_scroll: usize,
    #[hidden_element]
    pub confirm: Option<PartyConfirm>,
    #[hidden_element]
    pub booking: BookingState,
    #[hidden_element]
    pub agency: AgencyState,
    /// Title of the booking list (A9 [edi+0x94]): msgstringtable 1689, then the search status (0x5DA517).
    pub booking_title: String,
    /// Level boxes of the booking search (A9) and the recruitment (A8).
    pub seek_level: String,
    pub recruit_level: String,
    /// Agency board: level range and search text.
    pub agency_minimum: String,
    pub agency_maximum: String,
    pub agency_search: String,
    /// Agency registration: level range and note.
    pub register_minimum: String,
    pub register_maximum: String,
    pub register_memo: String,
}

/// Rows of the party tab that fit the 273 x 326 window: the scroll bar is height - 0x3A high and the rows 34 (SendMsg 7 at
/// 0x9EA6EA..0x9EA72C: [0xFC] = bar height / row height) = (326 - 58) / 34.
pub const LIST_ROWS: usize = (326 - 0x3A) / 34;

/// The wheel moves the list by 3 rows a notch (0x9E85C0; one row fewer than shown when 3 or fewer are shown).
pub const LIST_WHEEL: isize = 3;

/// The first row shown after moving the list by delta rows: kro_c1.exe 0x9EA5DD adds the delta to [0xF4], and 0x9E8610
/// keeps it between 0 and 	otal - visible (nothing to scroll when everyone fits).
pub fn clamp_list_scroll(scroll: usize, delta: isize, total: usize) -> usize {
    scroll.saturating_add_signed(delta).min(total.saturating_sub(LIST_ROWS))
}

impl PartyState {
    pub fn member(&self, account_id: u32) -> Option<&PartyMember> {
        self.members.iter().find(|member| member.account_id == account_id)
    }

    pub fn member_mut(&mut self, account_id: u32) -> Option<&mut PartyMember> {
        self.members.iter_mut().find(|member| member.account_id == account_id)
    }
}

#[cfg(test)]
mod tests {
    use super::{LIST_ROWS, clamp_list_scroll};

    // UIMessengerGroupWnd SendMsg 7 (0x9EA6EA): (326 - 0x3A) / 34 rows fit the default window.
    #[test]
    fn the_default_window_shows_seven_rows() {
        assert_eq!(LIST_ROWS, 7);
    }

    // 0x9E8610 keeps [0xF4] in 0 ..= total - visible; nothing scrolls while everyone fits.
    #[test]
    fn the_list_scrolls_between_the_first_row_and_the_last_page() {
        assert_eq!(clamp_list_scroll(0, 3, 12), 3);
        assert_eq!(clamp_list_scroll(3, 3, 12), 5);
        assert_eq!(clamp_list_scroll(5, 1, 12), 5);
        assert_eq!(clamp_list_scroll(2, -3, 12), 0);
        assert_eq!(clamp_list_scroll(4, -(LIST_ROWS as isize - 1), 12), 0);
        assert_eq!(clamp_list_scroll(0, 3, LIST_ROWS), 0);
        assert_eq!(clamp_list_scroll(9, 0, 8), 1);
    }
}
