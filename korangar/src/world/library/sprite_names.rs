use hashbrown::HashMap;
use mlua::Lua;

use super::{fix_encoding, Library, LuaExt, Table};
use crate::loaders::GameFileLoader;

const DATAINFO: &str = "data\\luafiles514\\lua files\\datainfo\\";

/// Sprite name lookups of the original client (R2): headgear view id to sprite name suffix, weapon type to
/// weapon sprite suffix, garment id to garment directory, and the headgear layer priorities.
#[derive(Default)]
pub struct SpriteNames {
    accessory: HashMap<u32, String>,
    weapon: HashMap<u32, String>,
    robe: HashMap<u32, String>,
    expansion_weapon: HashMap<u32, u32>,
    layer_priority: HashMap<u32, [i32; 8]>,
}

pub const DEFAULT_PRIORITY_MID: i32 = 100;
pub const DEFAULT_PRIORITY_TOP: i32 = 200;
pub const DEFAULT_PRIORITY_BOTTOM: i32 = 300;

impl SpriteNames {
    pub fn accessory(&self, view_id: u32) -> Option<&str> {
        self.accessory.get(&view_id).map(String::as_str)
    }

    pub fn weapon(&self, weapon_type: u32) -> Option<&str> {
        self.weapon.get(&weapon_type).map(String::as_str)
    }

    /// Weapon type for a `ClassNum` of the item info (`Expansion_Weapon_IDs` maps the newer class numbers to a type).
    pub fn weapon_type(&self, class_num: u32) -> u32 {
        self.expansion_weapon.get(&class_num).copied().unwrap_or(class_num)
    }

    pub fn robe(&self, robe_id: u32) -> Option<&str> {
        self.robe.get(&robe_id).map(String::as_str)
    }

    /// `TB_Layer_Priority.Items_List[view_id]` per direction (`Direction[d]` where given, else `Default`), if the headgear has an entry.
    pub fn layer_priority(&self, view_id: u32) -> Option<[i32; 8]> {
        self.layer_priority.get(&view_id).copied()
    }
}

fn string_table(table: Option<mlua::Table>) -> HashMap<u32, String> {
    let mut result = HashMap::new();
    if let Some(table) = table {
        for (key, value) in table.pairs::<i64, String>().flatten() {
            if let Ok(key) = u32::try_from(key) {
                result.insert(key, fix_encoding(value));
            }
        }
    }
    result
}

impl Table for SpriteNames {
    type Key<'a> = ();
    type Storage = SpriteNames;

    fn load(game_file_loader: &GameFileLoader) -> mlua::Result<Self::Storage> {
        let path = |name: &str| format!("{DATAINFO}{name}");
        let files = [
            path("accessoryid.lub"),
            path("accname.lub"),
            path("weapontable.lub"),
            path("spriterobeid.lub"),
            path("spriterobename.lub"),
            path("tb_layer_priority.lub"),
        ];
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let state = Lua::load_from_game_files(game_file_loader, &files)?;
        let globals = state.globals();

        let mut layer_priority = HashMap::new();
        if let Ok(priority) = globals.get::<mlua::Table>("TB_Layer_Priority")
            && let Ok(items) = priority.get::<mlua::Table>("Items_List")
        {
            for (key, item) in items.pairs::<i64, mlua::Table>().flatten() {
                if let (Ok(key), Ok(default)) = (u32::try_from(key), item.get::<i32>("Default")) {
                    let mut by_direction = [default; 8];
                    if let Ok(directions) = item.get::<mlua::Table>("Direction") {
                        for (direction, priority) in directions.pairs::<i64, i32>().flatten() {
                            if let Some(slot) = usize::try_from(direction).ok().and_then(|direction| by_direction.get_mut(direction)) {
                                *slot = priority;
                            }
                        }
                    }
                    layer_priority.insert(key, by_direction);
                }
            }
        }

        let mut expansion_weapon = HashMap::new();
        if let Ok(table) = globals.get::<mlua::Table>("Expansion_Weapon_IDs") {
            for (key, value) in table.pairs::<u32, u32>().flatten() {
                expansion_weapon.insert(key, value);
            }
        }

        Ok(SpriteNames {
            accessory: string_table(globals.get("AccNameTable").ok()),
            weapon: string_table(globals.get("WeaponNameTable").ok()),
            robe: string_table(globals.get("RobeNameTable").ok()),
            expansion_weapon,
            layer_priority,
        })
    }

    fn try_get<'a, 'b>(library: &'a Library, _key: Self::Key<'b>) -> Option<&'a Self> {
        Some(&library.sprite_names_table)
    }

    fn get<'a, 'b>(library: &'a Library, _key: Self::Key<'b>) -> &'a Self {
        &library.sprite_names_table
    }
}
