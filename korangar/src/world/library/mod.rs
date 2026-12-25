mod baby_job;
mod emotion_list;
mod item_info;
mod item_name;
mod item_resource;
mod job_identity;
mod map_sky_data;
mod skill_information;
mod skill_requirements;
mod sprite_layers;
mod sprite_names;
mod skill_tree;
mod state_icon;
mod state_icon_fallback;

use std::hash::Hash;

use encoding_rs::EUC_KR;
use hashbrown::HashMap;
use korangar_loaders::FileLoader;
use mlua::Lua;

pub use self::baby_job::IsBabyJob;
pub use self::emotion_list::EmotionEntry;
pub use self::item_info::ItemInfo;
pub use self::item_name::{ItemName, ItemNameKey};
pub use self::item_resource::{ItemResource, ItemResourceKey};
pub use self::job_identity::JobIdentity;
pub use self::map_sky_data::MapSkyData;
pub use self::skill_tree::SkillTreeLayout;
pub use self::sprite_layers::SpriteLayers;
pub use self::state_icon::StateIcon;
pub use self::sprite_names::{DEFAULT_PRIORITY_BOTTOM, DEFAULT_PRIORITY_MID, DEFAULT_PRIORITY_TOP, SpriteNames};
use crate::loaders::GameFileLoader;
pub use crate::world::library::skill_information::SkillListInformation;
pub use crate::world::library::skill_requirements::{SkillListKey, SkillListRequirements};

pub struct Library {
    job_identity_table: <JobIdentity as Table>::Storage,
    item_info_table: <ItemInfo as Table>::Storage,
    map_sky_data_table: <MapSkyData as Table>::Storage,
    skill_information_table: <SkillListInformation as Table>::Storage,
    skill_requirements_table: <SkillListRequirements as Table>::Storage,
    skill_tree_table: <SkillTreeLayout as Table>::Storage,
    baby_job_table: <IsBabyJob as Table>::Storage,
    sprite_names_table: <SpriteNames as Table>::Storage,
    sprite_layers_table: <SpriteLayers as Table>::Storage,
    state_icon_table: <StateIcon as Table>::Storage,
    emotion_list: Vec<EmotionEntry>,
}

impl Library {
    pub fn new(game_file_loader: &GameFileLoader) -> mlua::Result<Self> {
        let job_identity_table = tolerant::<JobIdentity>(game_file_loader)?;
        let item_info_table = tolerant::<ItemInfo>(game_file_loader)?;
        let map_sky_data_table = tolerant::<MapSkyData>(game_file_loader)?;
        let skill_information_table = tolerant::<SkillListInformation>(game_file_loader)?;
        let skill_requirements_table = tolerant::<SkillListRequirements>(game_file_loader)?;
        let skill_tree_table = tolerant::<SkillTreeLayout>(game_file_loader)?;
        let baby_job_table = tolerant::<IsBabyJob>(game_file_loader)?;
        let sprite_names_table = tolerant::<SpriteNames>(game_file_loader)?;
        let sprite_layers_table = tolerant::<SpriteLayers>(game_file_loader)?;
        let state_icon_table = tolerant::<StateIcon>(game_file_loader)?;
        let emotion_list = emotion_list::load(game_file_loader);
        crate::world::facing::load(game_file_loader);
        crate::world::equipment_folder::load(game_file_loader);
        crate::world::cart::load(game_file_loader);

        Ok(Self {
            state_icon_table,
            job_identity_table,
            item_info_table,
            map_sky_data_table,
            skill_information_table,
            skill_requirements_table,
            skill_tree_table,
            baby_job_table,
            sprite_names_table,
            sprite_layers_table,
            emotion_list,
        })
    }

    /// The Emoji List entries in window order.
    pub fn emotion_list(&self) -> &[EmotionEntry] {
        &self.emotion_list
    }

    /// Every item id with its identified name in ascending id order: the walk of the item map [0x115C60C] (a
    /// `std::map`, mapped `+4` is the identified name of item.txt, 0x92F29C) that the store search lookup 0x930130 does.
    pub fn identified_names(&self) -> Vec<(u32, String)> {
        let mut names: Vec<(u32, String)> = self
            .item_info_table
            .iter()
            .map(|(id, info)| (id.0, info.identified_name.to_string()))
            .collect();
        names.sort_unstable_by_key(|(id, _)| *id);
        names
    }

    #[inline(always)]
    pub fn get<T: Table>(&self, key: T::Key<'_>) -> &T {
        T::get(self, key)
    }
}

/// Trait for compacting a hash map after it is completely populated.
trait HashMapExt {
    /// Compact the hash map, possibly by creating a second one.
    fn compact(self) -> Self;
}

impl<K, V> HashMapExt for HashMap<K, V>
where
    K: Eq + Hash,
{
    fn compact(self) -> Self {
        HashMap::from_iter(self)
    }
}

const LUA_FILE_FAILED: &str = "lua file failed: ";

/// Loads a table whose scripts a mod or the install folder may replace. kro_c1.exe 0x4AD260 reports a failing script and
/// goes on with its globals unset, so a missing global, a malformed entry or a panic in the table code (data from a loose
/// file) leaves that table empty instead of ending the start. An error of the script itself (cache or GRF, marked by
/// `LUA_FILE_FAILED`) is still returned so the caller can rebuild the Lua cache.
fn tolerant<T: Table>(game_file_loader: &GameFileLoader) -> mlua::Result<T::Storage>
where
    T::Storage: Default,
{
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| T::load(game_file_loader)));
    let error = match result {
        Ok(Ok(storage)) => return Ok(storage),
        Ok(Err(error)) if error.to_string().contains(LUA_FILE_FAILED) => return Err(error),
        Ok(Err(error)) => error.to_string(),
        Err(_) => "panic while reading the table".to_owned(),
    };
    #[cfg(feature = "debug")]
    korangar_debug::logging::print_debug!("[warning] lua table {} left empty: {}", std::any::type_name::<T>(), error);
    let _ = error;
    Ok(T::Storage::default())
}

trait LuaExt: Sized {
    fn load_from_game_files(game_file_loader: &GameFileLoader, files: &[&str]) -> mlua::Result<Self>;
}

impl LuaExt for Lua {
    fn load_from_game_files(game_file_loader: &GameFileLoader, files: &[&str]) -> mlua::Result<Self> {
        let state = Lua::new();

        for file in files {
            let data = game_file_loader
                .get(file)
                .unwrap_or_else(|_| panic!("failed to open lua file {}", file));

            let data = lua_source(data);
            if let Err(error) = state.load(&data).set_name(*file).exec() {
                // kro_c1.exe 0x4AD260: a lua file that fails to load or run is reported and skipped, never fatal.
                // A broken loose file (user mod, install folder) is skipped the same way. A broken file from the
                // patched cache or the GRFs still fails the library, so the caller can rebuild the cache.
                if game_file_loader.is_loose_file(file) {
                    #[cfg(feature = "debug")]
                    korangar_debug::logging::print_debug!("[warning] skipping loose lua file {}: {}", file, error);
                    continue;
                }
                return Err(mlua::Error::runtime(format!(
                    "{LUA_FILE_FAILED}{file} ({} bytes, starts {:02x?}): {error}",
                    data.len(),
                    &data[..data.len().min(16)]
                )));
            }
        }

        Ok(state)
    }
}

/// Trait for data that can be stored in a table and retrieved using a key.
pub trait Table {
    type Key<'a>;
    type Storage;

    fn load(game_file_loader: &GameFileLoader) -> mlua::Result<Self::Storage>;

    fn try_get<'a, 'b>(library: &'a Library, key: Self::Key<'b>) -> Option<&'a Self>
    where
        Self: Sized;

    fn get<'a, 'b>(library: &'a Library, key: Self::Key<'b>) -> &'a Self
    where
        Self: Sized;
}

/// Lua strings are byte strings. A loose text script (the install folder, a mod) may hold raw EUC-KR bytes, which
/// `mlua::String -> String` rejects as invalid UTF-8. Such a script is re-encoded byte by byte (Latin-1 chars), the form
/// `fix_encoding` turns back into the EUC-KR text. Bytecode and valid UTF-8 are left as they are.
fn lua_source(data: Vec<u8>) -> Vec<u8> {
    if data.first() == Some(&0x1b) || std::str::from_utf8(&data).is_ok() {
        return data;
    }
    data.iter().map(|&byte| char::from(byte)).collect::<String>().into_bytes()
}

fn fix_encoding(broken: String) -> String {
    let bytes: Vec<u8> = broken.chars().map(|char| char as u8).collect();
    match EUC_KR.decode_without_bom_handling_and_without_replacement(&bytes) {
        None => broken.to_string(),
        Some(char) => char.to_string(),
    }
}
