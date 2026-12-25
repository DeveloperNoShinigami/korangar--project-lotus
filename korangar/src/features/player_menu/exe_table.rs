//! The exe-baked text of the player menu (kro_c1.exe .rdata), read from `data\korangar\exe\player_menu.ron` through the
//! game file loader so that any archive layer can override it (coordinator ruling 2026-10-14). The file next to the
//! sources holds the original values and their exe addresses; without a loaded file the same text is built in.

use std::fmt::Display;
use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const PATH: &str = "data\\korangar\\exe\\player_menu.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/player_menu.ron");

/// One string of the exe with the address it sits at.
#[derive(Debug, Deserialize)]
pub struct ExeString {
    /// The exe address (documentation for modders; the text is what the client uses).
    #[allow(dead_code)]
    pub address: u32,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub struct PlayerMenuExe {
    pub masked_name: ExeString,
    pub gid_row: ExeString,
    pub c_code_row: ExeString,
    pub gid_input: ExeString,
    pub c_code_copied: ExeString,
    pub guild_member_tag: ExeString,
    pub prohibit_file: ExeString,
    pub message_title: ExeString,
    pub erase_missing: ExeString,
    pub erase_shorter: ExeString,
    pub erase_done: ExeString,
    pub prohibit_header: ExeString,
    pub prohibit_server: ExeString,
    pub prohibit_row: ExeString,
    /// The arrow's tooltip; the generic tooltip draw (0x539130) is not traced, so it is not shown.
    #[allow(dead_code)]
    pub prohibit_tooltip: ExeString,
}

static TABLE: OnceLock<PlayerMenuExe> = OnceLock::new();

/// The table on first use (later calls ignore `loader`): the loaded file when it parses, else the original values.
pub fn table(loader: &GameFileLoader) -> &'static PlayerMenuExe {
    TABLE.get_or_init(|| {
        loader
            .get(PATH)
            .ok()
            .and_then(|bytes| ron::from_str(&String::from_utf8_lossy(&bytes)).ok())
            .unwrap_or_else(original)
    })
}

fn original() -> PlayerMenuExe {
    ron::from_str(ORIGINAL).expect("data/korangar/exe/player_menu.ron parses")
}

/// The original values as a `'static` table for the unit tests (no archive is loaded there).
#[cfg(test)]
pub fn original_static() -> &'static PlayerMenuExe {
    static ORIGINAL_TABLE: OnceLock<PlayerMenuExe> = OnceLock::new();
    ORIGINAL_TABLE.get_or_init(original)
}

/// The exe's sprintf for `%s` and `%d`: the arguments fill the placeholders in order, `%%` is one percent sign.
pub fn sprintf(template: &str, arguments: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut arguments = arguments.iter();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('%', Some('s' | 'd')) => {
                chars.next();
                if let Some(argument) = arguments.next() {
                    out.push_str(&argument.to_string());
                }
            }
            ('%', Some('%')) => {
                chars.next();
                out.push('%');
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_values_and_addresses() {
        let table = original();
        for (entry, address, text) in [
            (&table.masked_name, 0xD32E9C, "??????"),
            (&table.gid_row, 0xD32F1C, "%s : %d (GID) : %s"),
            (&table.c_code_row, 0xD32F30, "[C-Code] : "),
            (&table.gid_input, 0xD33318, "%s : %d (GID)"),
            (&table.c_code_copied, 0xD218B4, "C-Code copied to clipboard"),
            (&table.guild_member_tag, 0xD25830, "GuildMember"),
            (&table.prohibit_file, 0xD3D9CC, "\\ProhibitionLog.gd"),
            (&table.message_title, 0xCFD700, "Message"),
            (&table.erase_missing, 0xD3DA84, "채팅 로그 삭제 실패 : 채팅 금지를 준 기록이 없습니다."),
            (&table.erase_shorter, 0xD3DA20, "채팅 로그 삭제 안함 : 마이너스 된 시간이 기존의 채팅 금지 시간보다 짧습니다."),
            (&table.erase_done, 0xD3DA70, "채팅 로그 삭제 성공"),
            (&table.prohibit_header, 0xD21A7C, "AID : %d        CharacterName : %s"),
            (&table.prohibit_server, 0xD21AA0, "ServerName : %s"),
            (&table.prohibit_row, 0xD21AB0, "ProhibitTime : %d분   LogTime : %d년 %d월 %d일   %d시 %d분 %d초"),
            (&table.prohibit_tooltip, 0xD21A74, "Command"),
        ] {
            assert_eq!((entry.address, entry.text.as_str()), (address, text));
        }
    }

    #[test]
    fn sprintf_fills_in_order() {
        assert_eq!(sprintf("%s : %d (GID) : %s", &[&"Own", &2000001, &"okbot1"]), "Own : 2000001 (GID) : okbot1");
        assert_eq!(sprintf("%d%%", &[&5]), "5%");
        assert_eq!(sprintf("no placeholders", &[&1]), "no placeholders");
    }
}
