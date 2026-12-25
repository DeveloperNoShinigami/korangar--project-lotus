//! Input events of the party windows.

use ragnarok_packets::{AccountId, PartyId};

use super::network::{CYAN, RED};
use super::state::{Combo, PartyConfirm, PartyMember, PartyStatePathExt, SetupMode};
use super::windows::{PartyConfirmWindow, PartyInviteWindow, PartyMenuWindow, PartySetupWindow};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::graphics::ScreenPosition;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// An event triggered through the party windows, Alt+Z or `/organize` (`InputEvent::Party`).
#[derive(Clone, Debug)]
pub enum PartyInput {
    /// Alt+Z (hotkey.lub MSI_HK_PARTYWND_ONOFF). Only works while playing.
    ToggleWindow,
    /// `/organize Name`: keeps the name and opens the create dialog.
    Organize { name: String },
    /// Toolbar: create (mesbtn_08) opens the create dialog, the gear (mesbtn_04) the leader's options.
    OpenSetup { mode: SetupMode },
    /// Toolbar: Party Invitation (mesbtn_010).
    OpenInvite,
    /// Create dialog OK: `CZ_MAKE_GROUP2` with the `/organize` name (empty without one, as the original).
    Create,
    /// Options dialog OK: `CZ_CHANGE_GROUPTYPE`.
    ApplyOptions,
    /// Create a party with an explicit name (MCP).
    CreateNamed { name: String, item_pickup: u8, item_share: u8 },
    /// Invite a character by name.
    Invite { name: String },
    /// Answer the open invitation.
    Answer { accept: bool },
    /// Toolbar: Leave Party (mesbtn_09). The leader hands the party to another member first (social.md 1).
    Leave,
    Expel { account_id: u32, name: String },
    ChangeLeader { account_id: u32 },
    SetOptions { experience: u32, item_pickup: u8, item_share: u8 },
    /// Refuse (true) or allow party invitations (`CZ_PARTY_CONFIG`).
    RefuseInvites { refuse: bool },
    ToggleLock,
    CloseSetup,
    CloseInvite,
    /// Left click on a row (OnLBtnDown selects it, [0x100]).
    Select { account_id: u32 },
    /// Scroll bar arrows (1 row), the track beside the thumb (a page, LIST_ROWS - 1) and the wheel (3 rows) move the member
    /// list by delta rows (SendMsg 7 / 9 / 0xA, 0x9EA5DD; wheel 0x9E85C0).
    ScrollList { delta: isize },
    /// Right click on a row (OnRBtnDown 0x9E84F0): selects it and opens the member menu at the mouse (SendMsg 0x31).
    OpenMenu { account_id: u32, left: f32, top: f32 },
    /// An entry of the member menu.
    Menu(MenuCommand),
    /// A click outside the member menu.
    CloseMenu,
    /// Toolbar Leave Party (mesbtn_09): asks first (msgstringtable 357).
    AskLeave,
    /// OK (true) or cancel of the confirm box.
    Confirm { accept: bool },
    /// Combo boxes of the booking / agency windows: open or close the list, pick a row, scroll the list.
    ToggleCombo(Combo),
    PickCombo(Combo, usize),
    ScrollCombo(usize),
    /// UISeekPartyListWnd (A9, hotkey MSI_HK_PARTY_BOOKING_LIST, `/booking`): toggle, close (btn_ok 0xC1).
    ToggleBookingList,
    CloseBookingList,
    /// UISeekPartyMBWnd (A8, the "Recruit" link 0x172, hotkey MSI_HK_PARTY_RECRUIT, `/recruit`).
    OpenRecruit,
    /// A8 cancel (0xB1): closes A8 and AA.
    CloseRecruit,
    ToggleNotice,
    /// A9 btn_find (0x165): `CZ_PARTY_BOOKING_REQ_SEARCH` from the level box and the combos.
    BookingSearch,
    /// The "more" row: the next results after the last index.
    BookingMore,
    BookingSelect(usize),
    BookingPage(usize),
    /// A9 direct_chat (0x175): 1:1 chat with the selected leader.
    BookingWhisper,
    /// battle_field\btn_help (0x14F): UIPartyBookingHelpWnd (AD); its close (0xC1).
    OpenBookingHelp,
    CloseBookingHelp,
    ToggleRecruitJob(u16),
    /// A8 OK (0xB0): validates, then `CZ_PARTY_BOOKING_REQ_REGISTER`.
    RecruitOk,
    /// A4 btn_cancel (0xC1): `CZ_PARTY_BOOKING_REQ_DELETE`, closes AA.
    CancelBooking,
    /// A4 btn_rewrite (0x114): UISeekPartyUpdateWnd (AA).
    OpenBookingEdit,
    ToggleEditJob(usize),
    /// AA OK (0xB0): `CZ_PARTY_BOOKING_REQ_UPDATE`; AA close (0xC1).
    EditOk,
    CloseBookingEdit,
    /// Direct requests (MCP): register, search and update without the windows.
    BookingRegister { level: u16, map_id: u16, jobs: [u16; 6] },
    BookingQuery { level: u16, map_id: u16, job: u16 },
    BookingUpdate { jobs: [u16; 6] },
    /// UIAdvenPartyBoardWnd (0x144): the party window's agency button (0x9EA3A2), close (0xC1).
    ToggleAgency,
    CloseAgency,
    AgencyRole(usize),
    /// btn_search (0x165), btn_initialize (0x163), btn_refresh (0x197), page arrows (0xEE / 0xD2).
    AgencySearch,
    AgencyReset,
    AgencyRefresh,
    AgencyPage(usize),
    /// A row of the list (0x173): the own recruitment opens UIRegisterPartyWnd, others UIApplyForPartyWnd.
    AgencyRow(usize),
    /// The recruit banner (0x22C edit / 0x22D new): UIRegisterPartyWnd (0x143).
    OpenRegister,
    CloseRegister,
    /// 3375 "Party recruitment suspended" (0x192): deletes the own recruitment.
    AgencyStop,
    RegisterRole(usize),
    /// Register / Edit (0x22D / 0x22C of UIRegisterPartyWnd): `/party/add`.
    AgencyRegister,
    CloseApply,
    /// PM (0x175) and Join (0x107) of UIApplyForPartyWnd.
    ApplyWhisper,
    ApplyJoin,
    /// UIRequestJoinPartyWnd: Accept (0x215) / Refuse (0x216) -> `CZ_PARTY_REQ_ACK_MASTER_TO_JOIN`.
    JoinAnswer { accept: bool },
    ToggleJoinBlock,
}

/// Entries of the member menu (case 0x31 at 0x9E9412), with their msgstringtable labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCommand {
    /// 2808, cmd 0x3A.
    Mail,
    /// 96, cmd 9 (own row).
    Leave,
    /// 360, cmd 7.
    Chat,
    /// 97, cmd 0 (leader, other rows).
    Expel,
    /// 1532, cmd 0x2B (leader, other rows).
    Leader,
    /// 3101, cmd 0x3C (online rows).
    AddMini,
    /// 3102, cmd 0x3D (online rows).
    RemoveMini,
}

impl MenuCommand {
    pub fn label(self) -> u32 {
        match self {
            MenuCommand::Mail => 2808,
            MenuCommand::Leave => 96,
            MenuCommand::Chat => 360,
            MenuCommand::Expel => 97,
            MenuCommand::Leader => 1532,
            MenuCommand::AddMini => 3101,
            MenuCommand::RemoveMini => 3102,
        }
    }
}

/// The member menu of `row` in the exe's order: mail; leave (own row) or 1:1 chat; expel and leader for the leader on
/// other rows; the small party window entries for online members.
pub fn menu_commands(row: &PartyMember, own: u32, own_leader: bool) -> Vec<MenuCommand> {
    let is_own = row.account_id == own;
    let mut commands = vec![MenuCommand::Mail, if is_own { MenuCommand::Leave } else { MenuCommand::Chat }];
    if !is_own && own_leader {
        commands.extend([MenuCommand::Expel, MenuCommand::Leader]);
    }
    if row.online {
        commands.extend([MenuCommand::AddMini, MenuCommand::RemoveMini]);
    }
    commands
}

impl Client {
    /// Handles one `InputEvent::Party`.
    pub(crate) fn handle_party_input(&mut self, event: PartyInput) {
        match event {
            PartyInput::ToggleWindow => {
                if self.client_state.try_follow(this_entity()).is_some() {
                    self.refresh_party_title();
                    // Alt+Z (0x63E8C7) and the Party radio: the friend mode closes, the party mode opens in its place.
                    match self.interface.is_window_with_class_open(WindowClass::Party) {
                        true => self.interface.close_window_with_class(WindowClass::Party),
                        false => self.open_messenger(false),
                    }
                }
            }
            PartyInput::Organize { name } => {
                *self.client_state.follow_mut(client_state().party().organize_name()) = name;
                self.handle_party_input(PartyInput::OpenSetup { mode: SetupMode::Create });
            }
            PartyInput::OpenSetup { mode } => {
                let party = self.client_state.follow_mut(client_state().party());
                party.setup_mode = mode;
                party.draft = [party.experience.min(1) as u8, party.item_pickup, party.item_share];
                if mode == SetupMode::Create {
                    party.draft = [0, 0, 0];
                }
                self.interface.close_window_with_class(WindowClass::PartySetup);
                let texts = [101, 292, 289, 288, 293, 289, 290, 738, 739, 740].map(|id| self.msg_text(id));
                self.interface.open_window(PartySetupWindow { mode, texts });
            }
            PartyInput::OpenInvite => {
                self.client_state.follow_mut(client_state().party().invite_name()).clear();
                if !self.interface.is_window_with_class_open(WindowClass::PartyInvite) {
                    let texts = [2056, 2058].map(|id| self.msg_text(id));
                    self.interface.open_window(PartyInviteWindow { texts });
                }
            }
            PartyInput::Create => {
                let party = self.client_state.follow_mut(client_state().party());
                let name = std::mem::take(&mut party.organize_name);
                let [_, pickup, share] = party.draft;
                self.interface.close_window_with_class(WindowClass::PartySetup);
                let _ = self.networking_system.create_party(name, pickup, share);
            }
            PartyInput::ApplyOptions => {
                let [experience, pickup, share] = self.client_state.follow(client_state().party()).draft;
                self.interface.close_window_with_class(WindowClass::PartySetup);
                let _ = self.networking_system.change_party_options(experience as u32, pickup, share);
            }
            PartyInput::CreateNamed { name, item_pickup, item_share } => {
                let _ = self.networking_system.create_party(name, item_pickup, item_share);
            }
            PartyInput::Invite { name } => {
                self.interface.close_window_with_class(WindowClass::PartyInvite);
                let _ = self.networking_system.invite_to_party(name.clone());
                // 0x78FA1D: the leader ([0x1138CD0], set by 0x07FC) sees the name as typed + msgstringtable 2059, cyan,
                // category 0.
                let own = self.own_account_id();
                if self.client_state.follow(client_state().party()).member(own).is_some_and(|member| member.leader) {
                    let text = format!("{name}{}", self.msg_text(2059));
                    self.talk_line(text, CYAN, ChatChannel::Normal, 0x02C4);
                }
            }
            PartyInput::Answer { accept } => {
                self.interface.close_window_with_class(WindowClass::PartyAccept);
                if let Some((party_id, _)) = self.client_state.follow_mut(client_state().party().invite()).take() {
                    let _ = self.networking_system.answer_party_invite(PartyId(party_id), accept);
                }
            }
            PartyInput::Leave => {
                let own = self.own_account_id();
                let party = self.client_state.follow(client_state().party());
                let leader = party.member(own).is_some_and(|member| member.leader);
                let heir = party
                    .members
                    .iter()
                    .find(|member| member.account_id != own && member.online)
                    .map(|member| member.account_id);
                if leader && let Some(heir) = heir {
                    let _ = self.networking_system.change_party_leader(AccountId(heir));
                }
                let _ = self.networking_system.leave_party();
            }
            PartyInput::Expel { account_id, name } => {
                let _ = self.networking_system.expel_party_member(AccountId(account_id), name);
            }
            PartyInput::ChangeLeader { account_id } => {
                let _ = self.networking_system.change_party_leader(AccountId(account_id));
            }
            PartyInput::SetOptions {
                experience,
                item_pickup,
                item_share,
            } => {
                let _ = self.networking_system.change_party_options(experience, item_pickup, item_share);
            }
            PartyInput::RefuseInvites { refuse } => {
                let _ = self.networking_system.set_party_invite_refusal(refuse);
            }
            PartyInput::CloseSetup => self.interface.close_window_with_class(WindowClass::PartySetup),
            PartyInput::CloseInvite => self.interface.close_window_with_class(WindowClass::PartyInvite),
            PartyInput::ToggleLock => {
                let locked = self.client_state.follow_mut(client_state().party().locked());
                *locked = !*locked;
            }
            PartyInput::ScrollList { delta } => {
                let party = self.client_state.follow_mut(client_state().party());
                party.list_scroll = super::state::clamp_list_scroll(party.list_scroll, delta, party.members.len());
            }
            PartyInput::Select { account_id } => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                *self.client_state.follow_mut(client_state().party().selected()) = Some(account_id);
            }
            PartyInput::OpenMenu { account_id, left, top } => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                let own = self.own_account_id();
                let party = self.client_state.follow_mut(client_state().party());
                party.selected = Some(account_id);
                party.menu = Some(account_id);
                let own_leader = party.member(own).is_some_and(|member| member.leader);
                let Some(row) = party.member(account_id) else {
                    return;
                };
                let commands = menu_commands(row, own, own_leader);
                let items = commands
                    .into_iter()
                    .map(|command| (self.msg_text(command.label()), crate::input::InputEvent::Party(PartyInput::Menu(command))))
                    .collect();
                self.interface.open_window_at(PartyMenuWindow { items }, ScreenPosition { left, top });
            }
            PartyInput::Menu(command) => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                let party = self.client_state.follow(client_state().party());
                let Some(row) = party.menu.and_then(|id| party.member(id)).cloned() else {
                    return;
                };
                match command {
                    // Mode message 0x10C with the member name (0x0A08, w3-r16-rodex).
                    MenuCommand::Mail => self.handle_rodex_input(crate::features::rodex::RodexInput::Write { name: row.name.clone() }),
                    // The small party window is not built: the entries only close the menu.
                    MenuCommand::AddMini | MenuCommand::RemoveMini => {}
                    MenuCommand::Chat => self.open_whisper_window(&row.name, 0),
                    MenuCommand::Leave => self.ask_party(357, PartyConfirm::Leave),
                    MenuCommand::Expel => self.ask_party(363, PartyConfirm::Expel {
                        account_id: row.account_id,
                        name: row.name,
                    }),
                    MenuCommand::Leader => match row.online {
                        true => self.ask_party(1533, PartyConfirm::Leader { account_id: row.account_id }),
                        // ponytail: the exe also calls 0x642FB0(3, ...) here (not traced); only the line is shown.
                        false => {
                            let text = self.msg_text(1534);
                            self.talk_line(text, RED, ChatChannel::Party, 0x07FC);
                        }
                    },
                }
            }
            PartyInput::CloseMenu => self.interface.close_window_with_class(WindowClass::PartyMenu),
            PartyInput::AskLeave => self.ask_party(357, PartyConfirm::Leave),
            PartyInput::ToggleCombo(_)
            | PartyInput::PickCombo(..)
            | PartyInput::ScrollCombo(_)
            | PartyInput::ToggleBookingList
            | PartyInput::CloseBookingList
            | PartyInput::OpenRecruit
            | PartyInput::CloseRecruit
            | PartyInput::ToggleNotice
            | PartyInput::BookingSearch
            | PartyInput::BookingMore
            | PartyInput::BookingSelect(_)
            | PartyInput::BookingPage(_)
            | PartyInput::BookingWhisper
            | PartyInput::OpenBookingHelp
            | PartyInput::CloseBookingHelp
            | PartyInput::ToggleRecruitJob(_)
            | PartyInput::RecruitOk
            | PartyInput::CancelBooking
            | PartyInput::OpenBookingEdit
            | PartyInput::ToggleEditJob(_)
            | PartyInput::EditOk
            | PartyInput::CloseBookingEdit
            | PartyInput::BookingRegister { .. }
            | PartyInput::BookingQuery { .. }
            | PartyInput::BookingUpdate { .. } => self.handle_booking_input(event),
            PartyInput::ToggleAgency
            | PartyInput::CloseAgency
            | PartyInput::AgencyRole(_)
            | PartyInput::AgencySearch
            | PartyInput::AgencyReset
            | PartyInput::AgencyRefresh
            | PartyInput::AgencyPage(_)
            | PartyInput::AgencyRow(_)
            | PartyInput::OpenRegister
            | PartyInput::CloseRegister
            | PartyInput::AgencyStop
            | PartyInput::RegisterRole(_)
            | PartyInput::AgencyRegister
            | PartyInput::CloseApply
            | PartyInput::ApplyWhisper
            | PartyInput::ApplyJoin
            | PartyInput::JoinAnswer { .. }
            | PartyInput::ToggleJoinBlock => self.handle_agency_input(event),
            PartyInput::Confirm { accept } => {
                self.interface.close_window_with_class(WindowClass::PartyConfirm);
                let pending = self.client_state.follow_mut(client_state().party().confirm()).take();
                match pending.filter(|_| accept) {
                    Some(PartyConfirm::Leave) => self.handle_party_input(PartyInput::Leave),
                    Some(PartyConfirm::Expel { account_id, name }) => self.handle_party_input(PartyInput::Expel { account_id, name }),
                    Some(PartyConfirm::Leader { account_id }) => self.handle_party_input(PartyInput::ChangeLeader { account_id }),
                    None => {}
                }
            }
        }
    }

    /// Opens the modal confirm box (UIMessageBox 280x120) with msgstringtable `text`; OK runs `action`.
    fn ask_party(&mut self, text: u32, action: PartyConfirm) {
        *self.client_state.follow_mut(client_state().party().confirm()) = Some(action);
        self.interface.close_window_with_class(WindowClass::PartyConfirm);
        let text = self.msg_text(text);
        self.interface.open_window(PartyConfirmWindow { text });
    }
}
