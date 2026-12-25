use hashbrown::{HashMap, HashSet};
use korangar_loaders::FileLoader;
use mlua::{Lua, Table as LuaTable};
use ragnarok_packets::JobId;

use super::{Library, Table};
use crate::loaders::GameFileLoader;

const LUA_FILES: &str = "data\\luafiles514\\lua files\\";

/// Draw order and offset tables of the original client's sprite editing data (R2), evaluated once at start:
///
/// - `spreditinfo\_new_2dlayerdir_f.lub` + `_new_biglayerdir_{male,female}.lub`: for a garment (robe) the motions of
///   every job and action in which the garment is drawn BEHIND the body (`DrawOnTop` is false). Everywhere else the
///   garment is drawn in front of the body.
/// - `spreditinfo\2dlayerdir_f.lub` (`GetSpriteInheriteJob`): the job whose weapon, shield and garment files an
///   advanced job uses (Lord Knight uses the Knight files).
/// - `offsetitempos\offsetitempos(_f).lub`: extra offsets of headgear on Doram bodies, per headgear view id and direction.
#[derive(Default)]
pub struct SpriteLayers {
    /// `GetSpriteInherite2Job`: job used as key of the layer direction tables.
    layer_job: HashMap<u16, u16>,
    /// `GetSpriteInheriteJob`: job whose equipment files are used.
    equipment_job: HashMap<u16, u16>,
    /// `[female as usize][job][action]` = motions in which the garment is drawn behind the body.
    robe_under: [HashMap<u16, HashMap<u16, HashSet<u16>>>; 2],
    /// `(view id, direction, female)` -> `(x, y)`.
    doram_offsets: HashMap<(u32, u8, bool), (i32, i32)>,
}

impl SpriteLayers {
    /// Job whose equipment files an advanced job also uses, when the tables name one.
    pub fn equipment_job(&self, job_id: JobId) -> Option<JobId> {
        self.equipment_job.get(&job_id.0).filter(|job| **job != job_id.0).map(|job| JobId(*job))
    }

    /// Motions of a garment that are drawn behind the body, as `action:motion.motion,action:motion` for the part encoding.
    pub fn robe_under_encoded(&self, female: bool, job_id: JobId) -> String {
        let job = self.layer_job.get(&job_id.0).copied().unwrap_or(job_id.0);
        let Some(actions) = self.robe_under[usize::from(female)].get(&job) else {
            return String::new();
        };
        let mut actions: Vec<_> = actions.iter().collect();
        actions.sort_by_key(|(action, _)| **action);
        actions
            .into_iter()
            .map(|(action, motions)| {
                let mut motions: Vec<_> = motions.iter().map(u16::to_string).collect();
                motions.sort();
                format!("{action}:{}", motions.join("."))
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Extra offset of a headgear on a Doram body for all 8 directions as `x.y;x.y;...` (empty when there is none).
    pub fn doram_offsets_encoded(&self, view_id: u32, female: bool) -> String {
        let offsets: Vec<(i32, i32)> = (0..8u8)
            .map(|direction| self.doram_offsets.get(&(view_id, direction, female)).copied().unwrap_or((0, 0)))
            .collect();
        if offsets.iter().all(|offset| *offset == (0, 0)) {
            return String::new();
        }
        offsets.iter().map(|(x, y)| format!("{x}.{y}")).collect::<Vec<_>>().join(";")
    }
}

/// Runs a file in the state. A missing or broken file leaves the state as it is: the caller falls back to empty tables.
fn run(state: &Lua, game_file_loader: &GameFileLoader, file: &str) -> bool {
    match game_file_loader.get(&format!("{LUA_FILES}{file}")) {
        Ok(data) => state.load(&super::lua_source(data)).exec().is_ok(),
        Err(_) => false,
    }
}

fn read_layer_table(table: Option<LuaTable>) -> HashMap<u16, HashMap<u16, HashSet<u16>>> {
    let mut result = HashMap::new();
    let Some(table) = table else {
        return result;
    };
    for (job, actions) in table.pairs::<u16, LuaTable>().flatten() {
        let mut by_action = HashMap::new();
        for (action, motions) in actions.pairs::<u16, LuaTable>().flatten() {
            by_action.insert(action, motions.sequence_values::<u16>().flatten().collect());
        }
        result.insert(job, by_action);
    }
    result
}

impl Table for SpriteLayers {
    type Key<'a> = ();
    type Storage = SpriteLayers;

    fn load(game_file_loader: &GameFileLoader) -> mlua::Result<Self::Storage> {
        let state = Lua::new();
        let mut layers = SpriteLayers::default();

        // `JOBID` of the layer files is the job table of the job identity file plus the constants of the job inherit
        // list. Jobs that the tables name but no file defines (hanbok, summer, ...) must not be a nil table index, which
        // would abort the layer files half way: they get -1.
        run(&state, game_file_loader, "datainfo\\jobidentity.lub");
        run(&state, game_file_loader, "newskillinfo\\jobinheritlist.lub");
        let _ = state
            .load(
                "JOBID = JOBID or {}\n\
                 for key, value in pairs(JTtbl or {}) do if JOBID[key] == nil then JOBID[key] = value end end\n\
                 setmetatable(JOBID, {__index = function() return -1 end})",
            )
            .exec();

        run(&state, game_file_loader, "datainfo\\spriterobeid.lub");
        run(&state, game_file_loader, "spreditinfo\\2dlayerdir_f.lub");
        run(&state, game_file_loader, "spreditinfo\\_new_2dlayerdir_f.lub");
        run(&state, game_file_loader, "spreditinfo\\_new_biglayerdir_male.lub");
        run(&state, game_file_loader, "spreditinfo\\_new_biglayerdir_female.lub");

        let globals = state.globals();
        layers.robe_under[0] = read_layer_table(globals.get("_New_BigLayerDir_M").ok());
        layers.robe_under[1] = read_layer_table(globals.get("_New_BigLayerDir_F").ok());

        let layer_job_function = globals.get::<mlua::Function>("GetSpriteInherite2Job").ok();
        let equipment_job_function = globals.get::<mlua::Function>("GetSpriteInheriteJob").ok();
        if let Ok(job_table) = globals.get::<LuaTable>("JTtbl") {
            for (_, job) in job_table.pairs::<String, u16>().flatten() {
                if let Some(function) = &layer_job_function
                    && let Ok(inherited) = function.call::<u16>(job)
                {
                    layers.layer_job.insert(job, inherited);
                }
                if let Some(function) = &equipment_job_function
                    && let Ok(inherited) = function.call::<u16>(job)
                {
                    layers.equipment_job.insert(job, inherited);
                }
            }
        }

        // Doram headgear offsets.
        let offsets = Lua::new();
        if run(&offsets, game_file_loader, "offsetitempos\\offsetitempos_f.lub") && run(&offsets, game_file_loader, "offsetitempos\\offsetitempos.lub") {
            if let Ok(table) = offsets.globals().get::<LuaTable>("OffsetItemPos")
                && let Ok(doram) = table.get::<LuaTable>("Doram")
            {
                for entry in doram.sequence_values::<LuaTable>().flatten() {
                    let (Ok(class_num), Ok(direction), Ok(sex), Ok(offset)) = (
                        entry.get::<u32>("ClassNum"),
                        entry.get::<u8>("Direction"),
                        entry.get::<u8>("Sex"),
                        entry.get::<LuaTable>("Offset"),
                    ) else {
                        continue;
                    };
                    let (x, y) = (offset.get::<i32>("x").unwrap_or(0), offset.get::<i32>("y").unwrap_or(0));
                    // `Sex`: 1 male, 2 female.
                    layers.doram_offsets.insert((class_num, direction, sex == 2), (x, y));
                }
            }
        }

        Ok(layers)
    }

    fn try_get<'a, 'b>(library: &'a Library, _key: Self::Key<'b>) -> Option<&'a Self> {
        Some(&library.sprite_layers_table)
    }

    fn get<'a, 'b>(library: &'a Library, _key: Self::Key<'b>) -> &'a Self {
        &library.sprite_layers_table
    }
}
