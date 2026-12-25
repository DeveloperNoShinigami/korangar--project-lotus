//! The player right-click menu (UIMenuWnd 0x12, builder 0x773F70, commands mode msg 0x18 at 0x78BA54) and the viewed
//! equipment window (UIEquipWnd 0x8B, 0x02D6 / 0x0B37). Exe facts: work/phase2/exe-facts/player-menu.md.
//!
//! - `state.rs`: [`PlayerMenuState`] (`ClientState::player_menu`).
//! - `input.rs`: [`PlayerMenuInput`], the right button trigger ([`pointer_events`]) and the command dispatch.
//! - `network.rs`: 0x0B37 opens the viewed equipment window.
//! - `windows/`: the viewed equipment window (the menu itself is the shared `party::windows::MenuWindow`).

mod doll;
mod exe_table;
mod input;
mod network;
mod prohibit;
mod state;
pub mod windows;

pub use self::input::{PlayerMenuInput, pointer_events};
// The path extension is only used by the MCP tools (dev build).
#[allow(unused_imports)]
pub use self::state::{PlayerMenuState, PlayerMenuStatePathExt};

/// One text row of the menu: the command id the builder pushes to the vector at mode +0x1CC (0x51E770) and dispatches
/// through the jump table 0x795044 (index `id - 4`, byte table 0x7950C8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCommand {
    Kill,
    ViewEquipment,
    Trade,
    PartyInvite,
    Adoption,
    GuildInvite,
    Alliance,
    Antagonist,
    Whisper,
    Friend,
    Mail,
    Unblock,
    Block,
    RemoveEquipment,
    AlignGood,
    AlignBad,
    BlockRecord,
    CopyGid,
    CCode,
    CloseShop,
}

impl MenuCommand {
    /// The exe's command id.
    pub fn id(self) -> u8 {
        match self {
            MenuCommand::Kill => 0x1C,
            MenuCommand::ViewEquipment => 0x2A,
            MenuCommand::Trade => 0x04,
            MenuCommand::PartyInvite => 0x05,
            MenuCommand::Adoption => 0x24,
            MenuCommand::GuildInvite => 0x16,
            MenuCommand::Alliance => 0x19,
            MenuCommand::Antagonist => 0x1A,
            MenuCommand::Whisper => 0x14,
            MenuCommand::Friend => 0x0A,
            MenuCommand::Mail => 0x3A,
            MenuCommand::Unblock => 0x0D,
            MenuCommand::Block => 0x0C,
            MenuCommand::RemoveEquipment => 0x2C,
            MenuCommand::AlignGood => 0x17,
            MenuCommand::AlignBad => 0x18,
            MenuCommand::BlockRecord => 0x23,
            MenuCommand::CopyGid => 0x22,
            MenuCommand::CCode => 0x39,
            MenuCommand::CloseShop => 0x41,
        }
    }

    /// msgstringtable row of the label (`%s` = target name, `%d` = block record count); `None` for the two rows the
    /// builder formats itself (0xD32F1C, 0xD32F30).
    pub fn label(self) -> Option<u32> {
        Some(match self {
            MenuCommand::Kill => 458,
            MenuCommand::ViewEquipment => 1360,
            MenuCommand::Trade => 391,
            MenuCommand::PartyInvite => 392,
            MenuCommand::Adoption => 887,
            MenuCommand::GuildInvite => 382,
            MenuCommand::Alliance => 399,
            MenuCommand::Antagonist => 403,
            MenuCommand::Whisper => 360,
            MenuCommand::Friend => 358,
            MenuCommand::Mail => 2808,
            MenuCommand::Unblock => 3819,
            MenuCommand::Block => 3820,
            MenuCommand::RemoveEquipment => 1590,
            MenuCommand::AlignGood => 389,
            MenuCommand::AlignBad => 390,
            MenuCommand::BlockRecord => 713,
            MenuCommand::CloseShop => 3493,
            MenuCommand::CopyGid | MenuCommand::CCode => return None,
        })
    }
}

/// What the builder reads for the rows (0x7744CE-0x77509A).
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuContext {
    /// Own account id in the `<aid>` GM list (0xB05DA0 on [0x113520C]).
    pub own_gm: bool,
    /// Own actor option bit 2 (hide, 0x8677C0) or bit 4 (cloak, 0x867930).
    pub hidden: bool,
    /// [0x1138CD0]: own party leader.
    pub party_leader: bool,
    /// Target name in the own party list (0x855A10).
    pub target_in_party: bool,
    /// 0x88DB00(store, GID).
    pub adoption: bool,
    /// [0x1118B68] own guild id, [0x1118B6C] invite right, [0x1118B74] guild master.
    pub guild_id: u32,
    pub invite_right: bool,
    pub guild_master: bool,
    /// Target actor vcall +0xC4.
    pub target_guild: u32,
    /// Target in the `<aid>` GM list (0xB05DA0(GID)).
    pub target_gm: bool,
    /// Target already in the friend list (0x6342B0).
    pub target_friend: bool,
    /// Target name in the whisper block list (0x905650 on [0x113BF28]).
    pub blocked: bool,
    /// Target actor +0x3E4 == 1 (vending shop open).
    pub vending: bool,
    /// The target actor passes the C-Code cast (types 0xECD090 -> 0xECFCF4, 0x774F9A).
    pub c_code: bool,
}

/// The rows of the menu in builder order (`None` = separator, SendMsg 0x48). [0x1226954] (server type) is never 3
/// here, so its conditions hold.
pub fn menu_commands(context: &MenuContext) -> Vec<Option<MenuCommand>> {
    use MenuCommand::*;

    // 0x77458F: a vending player gets the single GM row, nothing for others.
    if context.vending {
        return match context.own_gm {
            true => vec![Some(CloseShop)],
            false => Vec::new(),
        };
    }

    let mut rows = Vec::new();
    if context.own_gm {
        rows.push(Some(Kill));
    }
    if !context.hidden {
        rows.extend([Some(ViewEquipment), Some(Trade)]);
    }
    if context.party_leader && !context.target_in_party {
        rows.push(Some(PartyInvite));
    }
    if context.adoption {
        rows.push(Some(Adoption));
    }
    if context.guild_id != 0 && context.invite_right && context.target_guild == 0 {
        rows.push(Some(GuildInvite));
    }
    if context.guild_id != 0 && context.guild_master && context.target_guild != context.guild_id {
        rows.extend([None, Some(Alliance), Some(Antagonist)]);
    }
    rows.extend([None, Some(Whisper)]);
    if !context.target_gm && !context.target_friend {
        rows.push(Some(Friend));
    }
    rows.extend([Some(Mail), None]);
    rows.push(Some(if context.blocked { Unblock } else { Block }));
    if context.own_gm {
        rows.extend([None, Some(RemoveEquipment), Some(AlignGood), Some(AlignBad), Some(BlockRecord), Some(CopyGid)]);
    }
    if context.c_code {
        rows.extend([None, Some(CCode)]);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::MenuCommand::*;
    use super::*;
    use crate::features::party::windows::MenuWindow;
    use crate::input::InputEvent;

    /// Size of the real menu window (`MenuWindow::size()`, layout 0x5A18CB) for these rows with `label` as every text.
    fn menu_size(rows: &[Option<MenuCommand>], label: &str) -> (f32, f32) {
        MenuWindow {
            rows: rows
                .iter()
                .map(|row| row.map(|_| (label.to_owned(), InputEvent::PlayerMenu(PlayerMenuInput::Release))))
                .collect(),
            release: None,
            class: crate::interface::windows::WindowClass::PartyMenu,
        }
        .size()
    }

    fn menu_height(rows: &[Option<MenuCommand>]) -> u32 {
        menu_size(rows, "x").1 as u32
    }

    #[test]
    fn menu_width_follows_the_widest_label() {
        // 0x5A18CB: max(20, widest text) + 6 (the exact rule is tested in party::windows::menu).
        let rows = [Some(Whisper), None, Some(CCode)];
        let width = |label: &str| menu_size(&rows, label).0;
        assert_eq!(width(""), 26.0);
        assert!(width("Open 1:1 Chat") < width("[C-Code] : 813-338"));
    }

    #[test]
    fn friend_target_menu_matches_social_22() {
        // social-22: Check / Request, Open 1:1 Chat, Send a mail, Block Chat, C-Code; 105 px high.
        let context = MenuContext {
            target_friend: true,
            c_code: true,
            ..Default::default()
        };
        let rows = menu_commands(&context);
        assert_eq!(rows, vec![
            Some(ViewEquipment),
            Some(Trade),
            None,
            Some(Whisper),
            Some(Mail),
            None,
            Some(Block),
            None,
            Some(CCode)
        ]);
        assert_eq!(menu_height(&rows), 105);
    }

    #[test]
    fn stranger_gets_the_friend_row_social_15() {
        let context = MenuContext {
            party_leader: true,
            target_in_party: true,
            c_code: true,
            ..Default::default()
        };
        let rows = menu_commands(&context);
        assert_eq!(rows[3..6], [Some(Whisper), Some(Friend), Some(Mail)]);
        assert_eq!(menu_height(&rows), 119);
    }

    #[test]
    fn guild_master_menu_matches_social_37() {
        let context = MenuContext {
            guild_id: 7,
            invite_right: true,
            guild_master: true,
            target_friend: true,
            c_code: true,
            ..Default::default()
        };
        let rows = menu_commands(&context);
        assert_eq!(rows[..7], [
            Some(ViewEquipment),
            Some(Trade),
            Some(GuildInvite),
            None,
            Some(Alliance),
            Some(Antagonist),
            None
        ]);
        // 9 text rows + 4 separators; capture lines at menu y 44 / 79 / 114 / 135, C-Code row ends at 154.
        assert_eq!(menu_height(&rows), 154);
    }

    #[test]
    fn hidden_gm_and_vending_rows() {
        let gm = MenuContext {
            own_gm: true,
            hidden: true,
            blocked: true,
            ..Default::default()
        };
        let rows = menu_commands(&gm);
        assert_eq!(rows[0], Some(Kill));
        assert!(!rows.contains(&Some(ViewEquipment)) && !rows.contains(&Some(Trade)));
        assert!(rows.contains(&Some(Unblock)));
        assert_eq!(rows[rows.len() - 6..], [None, Some(RemoveEquipment), Some(AlignGood), Some(AlignBad), Some(BlockRecord), Some(CopyGid)]);

        let vending = MenuContext { vending: true, ..Default::default() };
        assert!(menu_commands(&vending).is_empty());
        assert_eq!(menu_commands(&MenuContext { own_gm: true, ..vending }), vec![Some(CloseShop)]);
    }
}
