use std::borrow::Cow;
use std::fmt::{Display, Formatter};

use hashbrown::HashMap;
use mlua::Lua;
use ragnarok_packets::JobId;

use super::{HashMapExt, Library, LuaExt, Table, fix_encoding};
use crate::loaders::GameFileLoader;

pub struct JobIdentity(Cow<'static, str>);

impl Display for JobIdentity {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Table for JobIdentity {
    type Key<'a> = JobId;
    type Storage = HashMap<JobId, Self>;

    fn load(game_file_loader: &GameFileLoader) -> mlua::Result<Self::Storage> {
        let state = Lua::load_from_game_files(game_file_loader, &[
            "data\\luafiles514\\lua files\\datainfo\\jobidentity.lub",
            "data\\luafiles514\\lua files\\datainfo\\npcidentity.lub",
            "data\\luafiles514\\lua files\\datainfo\\jobname.lub",
        ])?;

        let globals = state.globals();
        let mut result = HashMap::new();

        if let Ok(jobtbl) = globals.get::<mlua::Table>("jobtbl") {
            for (key, value) in jobtbl.pairs::<String, u16>().flatten() {
                let cleaned_key = if let Some(end) = key.strip_prefix("JT_G_") {
                    end.to_string()
                } else {
                    key[3..].to_string()
                };

                result.insert(JobId(value), JobIdentity(cleaned_key.into()));
            }
        }

        if let Ok(jttbl) = globals.get::<mlua::Table>("JTtbl") {
            for (key, value) in jttbl.pairs::<String, u16>().flatten() {
                let cleaned_key = if let Some(end) = key.strip_prefix("JT_G_") {
                    end.to_string()
                } else if key.starts_with("JT_C1_")
                    || key.starts_with("JT_C2_")
                    || key.starts_with("JT_C3_")
                    || key.starts_with("JT_C4_")
                    || key.starts_with("JT_C5_")
                {
                    key[6..].to_string()
                } else {
                    key[3..].to_string()
                };

                let cleaned_key = cleaned_key.replace("CHONCHON", "chocho");

                result.insert(JobId(value), JobIdentity(cleaned_key.into()));
            }
        }

        // The original client names NPC/monster sprites through JobNameTable, so it wins over the key name.
        if let Ok(job_names) = globals.get::<mlua::Table>("JobNameTable") {
            for (key, value) in job_names.pairs::<u16, String>().flatten() {
                result.insert(JobId(key), JobIdentity(fix_encoding(value).into()));
            }
        }

        Ok(result.compact())
    }

    fn try_get<'a, 'b>(library: &'a Library, key: Self::Key<'b>) -> Option<&'a Self> {
        library.job_identity_table.get(&key)
    }

    fn get<'a, 'b>(library: &'a Library, key: Self::Key<'b>) -> &'a Self {
        // The exe (CSession::GetJobSpriteName 0x853FB0) hands out an empty name for a job id that is in none of its
        // tables, so no sprite is found and nothing is drawn. There is no default sprite such as `1_f_maria`.
        static DEFAULT: JobIdentity = JobIdentity(Cow::Borrowed(""));
        Self::try_get(library, key).unwrap_or(&DEFAULT)
    }
}
