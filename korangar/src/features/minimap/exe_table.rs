//! The exe-baked tables of the minimap package (kro_c1.exe), read from `data\korangar\exe\minimap.ron` through the game
//! file loader so that any archive layer can override them (coordinator ruling 2026-10-14). The file next to the sources
//! holds the original values and their exe addresses; without a loaded file the same values are built in.

use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use serde::Deserialize;

use crate::loaders::GameFileLoader;

const PATH: &str = "data\\korangar\\exe\\minimap.ron";
const ORIGINAL: &str = include_str!("../../../archive/data/korangar/exe/minimap.ron");

/// A line of the navigation help window: a msgstringtable line or a literal.
#[derive(Debug, Deserialize)]
pub enum HelpLine {
    Msi(u32),
    Text(String),
}

#[derive(Debug, Deserialize)]
pub struct MinimapExe {
    /// Paths below `data\texture` by town info type.
    pub town_icons: Vec<String>,
    /// 0xAARRGGBB by party member index, then the default.
    pub party_colors: Vec<u32>,
    pub party_color_default: u32,
    pub navi_help_lines: Vec<HelpLine>,
    /// (row data, path below `data\texture`).
    pub navi_list_icons: Vec<(i32, String)>,
    /// Paths below `data\texture` by mark icon.
    pub world_mark_images: Vec<String>,
}

impl MinimapExe {
    pub fn party_color(&self, index: usize) -> u32 {
        self.party_colors.get(index).copied().unwrap_or(self.party_color_default)
    }
}

static TABLE: OnceLock<MinimapExe> = OnceLock::new();

/// Loads the table once (startup): the file when it parses, else the original values.
pub fn load(loader: &GameFileLoader) {
    TABLE.get_or_init(|| {
        loader
            .get(PATH)
            .ok()
            .and_then(|bytes| ron::from_str(&String::from_utf8_lossy(&bytes)).ok())
            .unwrap_or_else(original)
    });
}

/// The loaded table, the original values before [`load`].
pub fn table() -> &'static MinimapExe {
    TABLE.get_or_init(original)
}

fn original() -> MinimapExe {
    ron::from_str(ORIGINAL).expect("data/korangar/exe/minimap.ron parses")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped file holds the values of the tables it replaced.
    #[test]
    fn original_values() {
        let table = original();
        let icons = ["Store", "Weaponshop", "ArmorShops", "Smithy", "Guide", "Inn", "kafra", "style", "warp"]
            .map(|name| format!("유저인터페이스\\Information\\{name}.bmp"));
        assert_eq!(table.town_icons[..9], icons);
        assert_eq!(table.town_icons[9], "유저인터페이스\\minimap\\Quest.bmp");
        assert_eq!(table.party_colors, [
            0xFF0A3278, 0xFF007878, 0xFF000000, 0xFF780000, 0xFF007800, 0xFF787800, 0xFF780078, 0xFF783200, 0xFF787878, 0xFF000078, 0xFF003232,
            0xFF320000, 0xFF003200, 0xFF323200, 0xFF320032, 0xFF780000,
        ]);
        assert_eq!((table.party_color(0), table.party_color(15), table.party_color(16)), (0xFF0A3278, 0xFF780000, 0xFF323232));
        let lines: Vec<u32> = table
            .navi_help_lines
            .iter()
            .map(|line| match line {
                HelpLine::Msi(id) => *id,
                HelpLine::Text(text) => {
                    assert_eq!(text, " ");
                    0
                }
            })
            .collect();
        assert_eq!(lines, [
            2241, 0, 2242, 2243, 2244, 0, 2245, 2246, 2247, 0, 2248, 0, 2249, 0, 2250, 0, 2251, 0, 2252, 0, 2253, 2254, 0, 2255, 2256, 0, 3216,
            0, 3217, 3218,
        ]);
        let names = [(1, "map"), (2, "npc"), (3, "mob"), (100, "Start"), (200, "Riute"), (300, "Target")];
        let list: Vec<(i32, String)> =
            names.iter().map(|(data, name)| (*data, format!("유저인터페이스\\navigation_interface3\\icon_list_{name}.bmp"))).collect();
        assert_eq!(table.navi_list_icons, list);
        let suffixes = [
            "Map", "Mob1", "Mob2", "Mob3", "Mob4", "Mob5", "NoImage", "NoImage", "NoImage", "NoImage", "Npc", "Npc_Mob1", "Npc_Mob2", "Npc_Mob3",
            "Npc_Mob4", "Npc_Mob5",
        ];
        assert_eq!(table.world_mark_images, suffixes.map(|suffix| format!("유저인터페이스\\worldview_interface\\wv_Sreach{suffix}.bmp")));
    }
}
