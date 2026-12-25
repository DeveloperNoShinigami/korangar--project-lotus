//! The exe-baked tables of the friend and clan windows (w3-r18-friends-clan), read from
//! `data\korangar\exe\friends_clan.ron` through the game file loader: the shipped file (`archive/data/korangar/exe/`) holds
//! the original values with the address of each entry, and any loose file or archive layer with the same path replaces it.

use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const PATH: &str = "data\\korangar\\exe\\friends_clan.ron";

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct FriendsClanData {
    /// 0x855840: the name colour of a friend node by the position it got when it was appended, as the dword the function
    /// returns (0xFFRRGGBB as OnDraw 0x9E6D7B passes it to the text).
    pub friend_name_colors: Vec<u32>,
    /// The colour above the last entry (0x8558DD).
    pub friend_name_color_default: u32,
    /// UIClanInfoManageWnd OnDraw 0xA44270: the illustration file of a clan id (`%02d` is the id), relative to `data\texture`.
    pub clan_illustration: String,
    /// The file drawn instead when the illustration is missing (0xA44270, string 0xD6D26C).
    pub clan_illustration_fallback: String,
    /// 0xA44940: the emblem file of a clan id.
    pub clan_emblem: String,
    /// The emblem drawn when that file is missing (0xA449B0).
    pub clan_emblem_fallback: String,
}

impl FriendsClanData {
    /// The name colour of the node at `index`, as `(red, green, blue)`.
    pub fn name_color(&self, index: usize) -> (u8, u8, u8) {
        let value = self.friend_name_colors.get(index).copied().unwrap_or(self.friend_name_color_default);
        ((value >> 16) as u8, (value >> 8) as u8, value as u8)
    }
}

/// Replaces the `%02d` of a file name format with the clan id.
pub fn clan_file(format: &str, id: u32) -> String {
    format.replace("%02d", &format!("{id:02}"))
}

/// The clan window images `(illustration, emblem)` of a clan id (0xA44270 / 0xA44940), `load` returning the image of a game
/// file name or `None` when the loader does not find it. Clan id 0 draws the fallback illustration only; any other id formats
/// the file of that id (not only the shipped 1 to 8) and takes the fallback only when `load` does not find it. The emblem is
/// loaded while joined with a clan id.
pub fn clan_images<T>(data: &FriendsClanData, id: u32, joined: bool, load: impl Fn(&str) -> Option<T>) -> (Option<T>, Option<T>) {
    let illustration = match id {
        0 => load(&data.clan_illustration_fallback),
        id => load(&clan_file(&data.clan_illustration, id)).or_else(|| load(&data.clan_illustration_fallback)),
    };
    let emblem = match joined && id != 0 {
        true => load(&clan_file(&data.clan_emblem, id)).or_else(|| load(&data.clan_emblem_fallback)),
        false => None,
    };
    (illustration, emblem)
}

static DATA: OnceLock<FriendsClanData> = OnceLock::new();

/// The tables, loaded on first use; a missing or broken file leaves them empty.
pub fn data(loader: &GameFileLoader) -> &'static FriendsClanData {
    DATA.get_or_init(|| {
        let Ok(bytes) = loader.get(PATH) else {
            return FriendsClanData::default();
        };
        ron::de::from_bytes(&bytes).unwrap_or_default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped file against the exe: the dwords of the 16 `mov eax, imm` of 0x855840 in jump table order (table
    /// 0x8558E8) and the 0x8558DD default.
    #[test]
    fn shipped_file_holds_the_exe_values() {
        let source = include_str!("../../../archive/data/korangar/exe/friends_clan.ron");
        let data: FriendsClanData = ron::de::from_str(source).unwrap();
        assert_eq!(data.friend_name_colors, [
            0xFF0A3278, 0xFF007878, 0xFF000000, 0xFF780000, 0xFF007800, 0xFF787800, 0xFF780078, 0xFF783200, 0xFF787878, 0xFF000078, 0xFF003232,
            0xFF320000, 0xFF003200, 0xFF323200, 0xFF320032, 0xFF780000,
        ]);
        assert_eq!(data.friend_name_color_default, 0xFF323232);
        assert_eq!(data.name_color(0), (0x0A, 0x32, 0x78));
        assert_eq!(data.name_color(15), (0x78, 0x00, 0x00));
        assert_eq!(data.name_color(16), (0x32, 0x32, 0x32));
        assert_eq!(data.clan_illustration, "유저인터페이스\\clan_system\\clan_illust%02d.bmp");
        assert_eq!(data.clan_illustration_fallback, "유저인터페이스\\illust\\펫_포포링.bmp");
        assert_eq!(data.clan_emblem, "유저인터페이스\\clan_system\\clan_emblem%02d.bmp");
        assert_eq!(data.clan_emblem_fallback, "유저인터페이스\\clan_system\\clan_emblem01.bmp");
    }

    /// An id with a file in the game data shows it, an id without one shows the fallback (as 0xA442E5 / 0xA44940), also above 8.
    #[test]
    fn clan_images_fall_back_only_when_the_file_is_missing() {
        let source = include_str!("../../../archive/data/korangar/exe/friends_clan.ron");
        let data: FriendsClanData = ron::de::from_str(source).unwrap();
        // The game files hold the illustration and the emblem of clan 3 and of clan 12 (a mod), nothing for clan 9, 13 or 99.
        let files = [
            clan_file(&data.clan_illustration, 3),
            clan_file(&data.clan_emblem, 3),
            clan_file(&data.clan_illustration, 12),
            clan_file(&data.clan_emblem, 12),
            data.clan_illustration_fallback.clone(),
            data.clan_emblem_fallback.clone(),
        ];
        let load = |name: &str| files.iter().any(|file| file == name).then(|| name.to_owned());
        let images = |id, joined| clan_images(&data, id, joined, load);

        assert_eq!(images(3, true), (Some(files[0].clone()), Some(files[1].clone())));
        assert_eq!(images(12, true), (Some(files[2].clone()), Some(files[3].clone())));
        for id in [9, 13, 99] {
            assert_eq!(images(id, true), (Some(data.clan_illustration_fallback.clone()), Some(data.clan_emblem_fallback.clone())), "id {id}");
        }
        // Clan id 0: the fallback illustration only. Not joined: no emblem.
        assert_eq!(images(0, true), (Some(data.clan_illustration_fallback.clone()), None));
        assert_eq!(images(12, false), (Some(files[2].clone()), None));
        // No game file at all: nothing is drawn.
        assert_eq!(clan_images(&data, 9, true, |_| None::<String>), (None, None));
    }

    #[test]
    fn clan_file_formats_the_id() {
        assert_eq!(clan_file("a\\clan_illust%02d.bmp", 9), "a\\clan_illust09.bmp");
        assert_eq!(clan_file("a\\clan_illust%02d.bmp", 123), "a\\clan_illust123.bmp");
    }
}
