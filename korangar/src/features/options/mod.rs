//! Options of the original client: Game Settings (original skin), Shortcut Settings (UIHotKeyWnd), Command List
//! (Alt+Y, UICommandListWnd) and Shortcut List (Alt+M). The values are `ClientState::game_settings`
//! ([`crate::settings::GameSettings`]); the tables come from the client's Lua files ([`data`]).
//!
//! - `input.rs`: [`OptionsInput`] and `Client::handle_options_input`.
//! - `windows/`: the four windows.
//! - MCP tools in `mcp/tools/options.rs` (`kg_settings`, `kg_macro`).

pub mod data;
mod input;
mod state;
pub mod windows;

pub use self::input::OptionsInput;
#[allow(unused_imports)]
pub use self::state::{OptionsState, OptionsStatePathExt};
use crate::input::{InputEvent, KeyAction, KeyBinding};
use crate::settings::GameSettings;

/// Shortcut Settings tab position -> hotkey table (exe: Skill Bar HOTKEY_1, Skill Bar 2 HOTKEY_4, Interface
/// HOTKEY_2, Macros HOTKEY_3).
pub const TAB_TABLES: [usize; 4] = [1, 4, 2, 3];

/// Chat line of an ON/OFF command: (command, msgstringtable row when it turns on, row when it turns off). The exe
/// prints them through 0x77EA4A (colour 0x64FFFF = (255, 255, 100)); commands without a row print nothing.
// ponytail: rows read from msgstringtable next to each command's help line and checked to be pushed in the command
// handler 0x77C000..0x785C00; the on/off branch of /notalkmsg and /notalkmsg2 is not traced (first row = ON).
pub const COMMAND_MESSAGES: &[(&str, u32, u32)] = &[
    ("/notrade", 805, 806),
    ("/noshift", 701, 702),
    ("/noctrl", 717, 718),
    ("/skillfail", 730, 731),
    ("/notalkmsg", 733, 734),
    // w3-r11-guild: /notalkmsg2 ON hides chat including guild chat (0x7A7D39 skips the line while [0x1138CAC] is set):
    // turning it on prints 909 "Hide chat messages", off 908 "Show chat messages".
    ("/notalkmsg2", 909, 908),
    ("/showname", 723, 722),
    ("/aura", 711, 712),
    ("/aura2", 2995, 2994),
    ("/window", 850, 851),
    ("/miss", 317, 318),
    ("/bgm", 31, 32),
    ("/sound", 27, 28),
    ("/loginout", 1044, 1045),
    ("/shopping", 1108, 1109),
    ("/stateinfo", 1702, 1703),
    ("/snap", 271, 272),
    ("/skillsnap", 273, 274),
    ("/itemsnap", 276, 277),
    ("/camera", 319, 320),
    ("/monsterhp", 2180, 2181),
    ("/quake", 2805, 2806),
    // w3-r25-minimap: 0x781030 toggles [0x11399F0] (zoom window buttons), then != 0 prints 0xB2E, else 0xB2F.
    ("/minimap", 2862, 2863),
    ("/zoom", 3511, 3512),
    // w3-e1-effect-registry: chat command 0xE3 toggles [0x1138CBC] ("minimise effects"), msgstringtable 687 / 688
    // "Effect Simplification On / Off"; read by the effect registry for the mineffect paths.
    ("/mineffect", 687, 688),
];

/// Short forms of the ON/OFF commands (msgstringtable help lines: /nc, /nt, /nm2, /wi, /li, /sh).
pub const COMMAND_ALIASES: &[(&str, &str)] = &[
    ("/nc", "/noctrl"),
    ("/nt", "/notrade"),
    ("/nm2", "/notalkmsg2"),
    ("/wi", "/window"),
    ("/li", "/loginout"),
    ("/sh", "/shopping"),
    ("/music", "/bgm"),
];

/// What a hotkey.lub `EXE` name does in Korangar; `None` for behaviours whose window is not built yet.
pub fn action(name: &str) -> Option<KeyAction> {
    let name = name.strip_prefix("MSI_HK_")?;
    // SKILLBAR<digit> only: SKILLBAR_ONOFF (F12) is an exact name below.
    if let Some(slot) = name.strip_prefix("SKILLBAR").filter(|slot| slot.starts_with(|c: char| c.is_ascii_digit())) {
        // HOTKEY_1 SKILLBAR<row>_<column>; HOTKEY_4 SKILLBAR2_<row>_<column> is the second shortcut bar (not built).
        let mut parts = slot.split('_').map(str::parse::<usize>);
        let (Some(Ok(row)), Some(Ok(column)), None) = (parts.next(), parts.next(), parts.next()) else { return None };
        let (row, column) = (row.checked_sub(1)?, column.checked_sub(1)?);
        return Some(KeyAction::Hotbar { row: (row > 0).then_some(row), column });
    }
    if let Some(index) = name.strip_prefix("MACRO_") {
        let index = index.parse::<usize>().ok()?.checked_sub(1)?;
        return Some(KeyAction::Event(InputEvent::Options(OptionsInput::RunMacro { index })));
    }
    Some(KeyAction::Event(match name {
        // w3-r11-guild: Alt+G (hotkey.lub MSI_HK_GUILDWND_ONOFF).
        "GUILDWND_ONOFF" => InputEvent::Guild(crate::features::guild::GuildInput::ToggleWindow),
        // w3-r17-quest: Alt+U (hotkey.lub MSI_HK_QUESTWND_ONOFF).
        "QUESTWND_ONOFF" => InputEvent::Quest(crate::features::quest::QuestInput::Toggle),
        "BASICINFOWND_MINI" => InputEvent::ToggleBasicInfoMini,
        "EQUIPWND_ONOFF" => InputEvent::ToggleEquipmentWindow,
        "SKILLWND_ONOFF" => InputEvent::ToggleSkillTreeWindow,
        "FRIENDWND_ONOFF" => InputEvent::ToggleFriendListWindow,
        // w3-r18-friends-clan: MsgStrID 0x80 (0x63EF32), the clan window and the reputation window.
        "FRIEND_OPTIONWND" => InputEvent::Friends(crate::features::friends::FriendsInput::ToggleOptions),
        // w4-r21-merc-elemental: Ctrl+R (MSI_HK_MERWND_ONOFF, dispatch 0x63E620 case 0x63EDEE).
        "MERWND_ONOFF" => InputEvent::Mercenary(crate::features::mercenary::MercenaryInput::ToggleWindow),
        "CLANWND_ONOFF" => InputEvent::Clan(crate::features::clan::ClanInput::ToggleWindow),
        "REPUTE" => InputEvent::Reputation(crate::features::reputation::ReputationInput::ToggleWindow),
        "ITEMWND_ONOFF" => InputEvent::ToggleInventoryWindow,
        "EMOTIONWND_ONOFF" => InputEvent::ToggleEmotionListWindow,
        "SITORSTAND" => InputEvent::Combat(crate::features::combat::CombatInput::ToggleSit),
        "MACROWND_ONOFF" => InputEvent::Options(OptionsInput::ToggleShortcutList),
        "EXEWND_ONOFF" => InputEvent::Options(OptionsInput::ToggleCommandList),
        "ALLWND_OFF" => InputEvent::ToggleShowInterface,
        "SKILLBAR_ONOFF" => InputEvent::StepHotbarRows,
        "CHATWND_ONOFF" => InputEvent::ToggleChatWindow,
        "CHATWND_ZOOM" => InputEvent::CycleChatHeight,
        "BASICINFOWND_BTN_ONOFF" => InputEvent::ToggleBasicInfoMenuTray,
        "STATUSWND_ONOFF" => InputEvent::ToggleStatsWindow,
        "SHORTCUTWND_ROTATE" => InputEvent::CycleHotbarRow,
        "PARTYWND_ONOFF" => InputEvent::Party(crate::features::party::PartyInput::ToggleWindow),
        "PARTY_RECRUIT" => InputEvent::Party(crate::features::party::PartyInput::OpenRecruit),
        "PARTY_BOOKING_LIST" => InputEvent::Party(crate::features::party::PartyInput::ToggleBookingList),
        "PARTYBOARDWND_ONOFF" => InputEvent::Party(crate::features::party::PartyInput::ToggleAgency),
        // w3-r14-cart-vending: Alt+W (hotkey.lub MSI_HK_CARTWND_ONOFF, 0xAFA253).
        "CARTWND_ONOFF" => InputEvent::Cart(crate::features::cart::CartInput::ToggleWindow),
        // w4-r20-homunculus: Alt+R info window (MSI_HK_HOMUNWND_ONOFF) and the move to master (MSI_HK_HOMUN_FOLLOW).
        "HOMUNWND_ONOFF" => InputEvent::Homunculus(crate::features::homunculus::HomunculusInput::ToggleWindow),
        "HOMUN_FOLLOW" => InputEvent::Homunculus(crate::features::homunculus::HomunculusInput::Follow),
        // w3-r15-chatroom: Alt+C (MSI_HK_CHATWND_MAKE, dispatch 0x63E8E6 -> 0xAFA3A2).
        "CHATWND_MAKE" => InputEvent::Chatroom(crate::features::chatroom::ChatroomInput::ToggleMake),
        // w3-r16-rodex: hotkey.lub [51] MSI_HK_MAIL_ONOFF, the same toggle as the mail icon.
        "MAIL_ONOFF" => InputEvent::Rodex(crate::features::rodex::RodexInput::ToggleInbox),
        // w3-r25-minimap: Ctrl+Tab, Ctrl+`, the big minimap and the navigation window.
        "MINIMAP_ONOFF" => InputEvent::Minimap(crate::features::minimap::MinimapInput::CycleOpacity),
        "MAPWND_ONOFF" => InputEvent::Minimap(crate::features::minimap::MinimapInput::ToggleWorldMap),
        "SINGLEMAP_ONOFF" => InputEvent::Minimap(crate::features::minimap::MinimapInput::ToggleBigMap),
        "NAVIGATION_ONOFF" => InputEvent::Minimap(crate::features::minimap::MinimapInput::ToggleNavigation),
        _ => return None,
    }))
}

/// The key of row `index` of hotkey table `table`: the user's key, else the hotkey.lub default.
pub fn key_of(settings: &GameSettings, table: usize, index: usize) -> (u16, u16) {
    settings.hotkeys.get(&format!("{table}-{index}")).copied().unwrap_or_else(|| {
        data::data()
            .hotkeys
            .get(table - 1)
            .and_then(|entries| entries.get(index))
            .map_or((0, 0), |entry| entry.key)
    })
}

/// The bindings of every hotkey row that has a key and an action. Without battle mode a letter or digit without a
/// modifier does nothing (it belongs to the chat line).
pub fn bindings(settings: &GameSettings) -> Vec<KeyBinding> {
    let data = data::data();
    let mut bindings = Vec::new();
    for table in 1..=data.hotkeys.len() {
        for (index, entry) in data.hotkeys[table - 1].iter().enumerate() {
            let (key, modifier) = key_of(settings, table, index);
            if !settings.battle_mode && modifier == 0 && (48..=90).contains(&key) {
                continue;
            }
            let (Some(code), Some(action)) = (crate::input::key_code(key), action(&entry.name)) else { continue };
            bindings.push(KeyBinding { key: code, modifier, action });
        }
    }
    bindings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions() {
        assert!(matches!(action("MSI_HK_SKILLBAR1_1"), Some(KeyAction::Hotbar { row: None, column: 0 })));
        assert!(matches!(action("MSI_HK_SKILLBAR3_9"), Some(KeyAction::Hotbar { row: Some(2), column: 8 })));
        assert!(action("MSI_HK_SKILLBAR2_1_1").is_none());
        assert!(matches!(
            action("MSI_HK_MACRO_10"),
            Some(KeyAction::Event(InputEvent::Options(OptionsInput::RunMacro { index: 9 })))
        ));
        assert!(matches!(
            action("MSI_HK_SKILLBAR_ONOFF"),
            Some(KeyAction::Event(InputEvent::StepHotbarRows))
        ));
        // Every HOTKEY_2 behaviour the hard-coded keys handled before hotkey.lub has an action.
        for name in [
            "BASICINFOWND_MINI", "EQUIPWND_ONOFF", "SKILLWND_ONOFF", "FRIENDWND_ONOFF", "ITEMWND_ONOFF",
            "EMOTIONWND_ONOFF", "STATUSWND_ONOFF", "SITORSTAND", "ALLWND_OFF", "SKILLBAR_ONOFF", "CHATWND_ONOFF",
            "CHATWND_ZOOM", "BASICINFOWND_BTN_ONOFF", "SHORTCUTWND_ROTATE", "MACROWND_ONOFF", "EXEWND_ONOFF",
            "PARTYWND_ONOFF", "MINIMAP_ONOFF", "MAPWND_ONOFF", "SINGLEMAP_ONOFF", "NAVIGATION_ONOFF",
        ] {
            assert!(action(&format!("MSI_HK_{name}")).is_some(), "{name}");
        }
    }
}
