//! The enchant tables of the client lua, read like the exe's one state does (kro_c1.exe `GetEnchantInfo` of
//! `lua files\Enchant\EnchantList_f.lub` over `EnchantList.lub`, names resolved through `ItemDBNameTbl.lub`): `Table[group]`
//! with the target items, the minimum refine / grade, the reset cost, the caution text and, per slot, the normal cost and
//! rates, the perfect enchants and the upgrades. The rows of the UIEnchantWnd option list come from here.
// ponytail: the two files are read as the plain Lua the exe's loose English set ships; `C_GetSlotCount` (a check of the
// authoring tool) answers 0, so the tables load without it.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use korangar_loaders::FileLoader;
use mlua::{Lua, Table};

use crate::loaders::GameFileLoader;

/// Zeny and `(aegis name, amount)` materials of one step.
#[derive(Clone, Debug, Default)]
pub struct Cost {
    pub zeny: i64,
    pub materials: Vec<(String, u32)>,
}

#[derive(Clone, Debug, Default)]
pub struct Perfect {
    pub item: String,
    pub cost: Cost,
}

#[derive(Clone, Debug, Default)]
pub struct Upgrade {
    pub from: String,
    pub to: String,
    pub cost: Cost,
}

#[derive(Clone, Debug, Default)]
pub struct SlotData {
    pub require: Cost,
    /// 100000 = 100 %.
    pub success: u32,
    /// `(grade, aegis name, rate)` of the normal enchant, rates of a grade add up to 100000.
    pub enchants: Vec<(u32, String, u32)>,
    pub perfect: Vec<Perfect>,
    pub upgrade: Vec<Upgrade>,
}

#[derive(Clone, Debug, Default)]
pub struct EnchantGroup {
    pub order: Vec<u8>,
    pub targets: Vec<String>,
    pub min_refine: u8,
    pub min_grade: u8,
    /// `(rate, cost)` when the reset is offered.
    pub reset: Option<(u32, Cost)>,
    pub caution: String,
    pub slots: BTreeMap<u8, SlotData>,
    /// Aegis name to item id, for every name the group uses.
    pub ids: BTreeMap<String, u32>,
    /// Aegis name to the display name (filled by the client when the window opens).
    pub names: BTreeMap<String, String>,
}

const FILES: [&str; 3] = [
    "data\\luafiles514\\lua files\\enchant\\enchantlist_f.lub",
    "data\\luafiles514\\lua files\\enchant\\enchantlist.lub",
    "data\\luafiles514\\lua files\\itemdbnametbl.lub",
];

/// The exe's constants and the host calls the files use (`MessageBox`, `C_GetSlotCount`).
const PRELUDE: &str = "MAX_SLOT_NUM=4 MAX_REFINE_LEVEL=20 MAX_GRADE_LEVEL=4 MAX_MATERIAL_NUM=8 Table={} \
                       MessageBox=function() end C_GetSlotCount=function() return 0 end";

thread_local! {
    static STATE: OnceCell<Option<Lua>> = const { OnceCell::new() };
}

fn text(value: &mlua::String) -> String {
    let bytes = value.as_bytes();
    match std::str::from_utf8(&bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::EUC_KR.decode(&bytes).0.into_owned(),
    }
}

/// The loose lua ships EUC-KR text that went through a Latin-1 to UTF-8 pass; this undoes it for display (lookups keep the raw key).
fn display(text: &str) -> String {
    if text.is_ascii() || !text.chars().all(|c| (c as u32) < 0x100) {
        return text.to_owned();
    }
    let raw: Vec<u8> = text.chars().map(|c| c as u8).collect();
    match encoding_rs::EUC_KR.decode_without_bom_handling_and_without_replacement(&raw) {
        Some(korean) => korean.into_owned(),
        None => text.to_owned(),
    }
}

fn load_state(loader: &GameFileLoader) -> Option<Lua> {
    let lua = Lua::new();
    lua.load(PRELUDE).exec().ok()?;
    for file in FILES {
        let data = loader.get(file).ok()?;
        lua.load(&data[..]).exec().ok()?;
    }
    Some(lua)
}

fn materials(table: Option<Table>) -> Vec<(String, u32)> {
    let mut rows: Vec<(String, u32)> = table
        .map(|table| table.pairs::<mlua::String, u32>().flatten().map(|(name, amount)| (text(&name), amount)).collect())
        .unwrap_or_default();
    rows.sort();
    rows
}

fn cost(zeny: Option<i64>, table: Option<Table>) -> Cost {
    Cost {
        zeny: zeny.unwrap_or(0),
        materials: materials(table),
    }
}

fn read_group(lua: &Lua, group: u64) -> Option<EnchantGroup> {
    let all: Table = lua.globals().get("Table").ok()?;
    let entry: Table = all.get(group as i64).ok()?;
    let mut data = EnchantGroup {
        order: entry.get::<Table>("SlotOrder").ok()?.sequence_values::<u8>().flatten().collect(),
        targets: entry
            .get::<Table>("TargetItemTbl")
            .ok()?
            .sequence_values::<mlua::String>()
            .flatten()
            .map(|name| text(&name))
            .collect(),
        caution: entry.get::<mlua::String>("CautionMsg").map(|value| display(&text(&value))).unwrap_or_default(),
        ..EnchantGroup::default()
    };
    if let Ok(condition) = entry.get::<Table>("Condition") {
        data.min_refine = condition.get("MinRefine").unwrap_or(0);
        data.min_grade = condition.get("MinGrade").unwrap_or(0);
    }
    if let Ok(reset) = entry.get::<Table>("Reset")
        && reset.get::<bool>("bReset").unwrap_or(false)
    {
        data.reset = Some((reset.get("Rate").unwrap_or(0), cost(reset.get("Zeny").ok(), reset.get("MatTbl").ok())));
    }
    let slots: Table = entry.get("Slot").ok()?;
    for (number, slot) in slots.pairs::<u8, Table>().flatten() {
        let mut row = SlotData {
            success: slot.get("SuccessRate").unwrap_or(0),
            ..SlotData::default()
        };
        if let Ok(require) = slot.get::<Table>("RequireTbl") {
            row.require = cost(require.get("Zeny").ok(), require.get("MatTbl").ok());
        }
        if let Ok(grades) = slot.get::<Table>("EnchantRateTbl") {
            for (grade, rates) in grades.pairs::<u32, Table>().flatten() {
                for (name, rate) in rates.pairs::<mlua::String, u32>().flatten() {
                    row.enchants.push((grade, text(&name), rate));
                }
            }
            row.enchants.sort_by(|a, b| a.0.cmp(&b.0).then(b.2.cmp(&a.2)).then(a.1.cmp(&b.1)));
        }
        if let Ok(perfect) = slot.get::<Table>("PerfectECTbl") {
            for (name, info) in perfect.pairs::<mlua::String, Table>().flatten() {
                row.perfect.push(Perfect {
                    item: text(&name),
                    cost: cost(info.get("Zeny").ok(), info.get("MatTbl").ok()),
                });
            }
            row.perfect.sort_by(|a, b| a.item.cmp(&b.item));
        }
        if let Ok(upgrade) = slot.get::<Table>("UpgradeECTbl") {
            for (name, info) in upgrade.pairs::<mlua::String, Table>().flatten() {
                row.upgrade.push(Upgrade {
                    from: text(&name),
                    to: info.get::<mlua::String>("ResultItemDB").map(|value| text(&value)).unwrap_or_default(),
                    cost: cost(info.get("Zeny").ok(), info.get("MatTbl").ok()),
                });
            }
            row.upgrade.sort_by(|a, b| a.from.cmp(&b.from));
        }
        data.slots.insert(number, row);
    }
    // Aegis names to ids (ItemDBNameTbl).
    let ids: Table = lua.globals().get("ItemDBNameTbl").ok()?;
    let mut names: Vec<&String> = data.targets.iter().collect();
    let mut owned: Vec<String> = Vec::new();
    for slot in data.slots.values() {
        owned.extend(slot.enchants.iter().map(|row| row.1.clone()));
        owned.extend(slot.perfect.iter().map(|row| row.item.clone()));
        owned.extend(slot.upgrade.iter().flat_map(|row| [row.from.clone(), row.to.clone()]));
        owned.extend(slot.require.materials.iter().map(|row| row.0.clone()));
        owned.extend(slot.perfect.iter().flat_map(|row| row.cost.materials.iter().map(|row| row.0.clone())));
        owned.extend(slot.upgrade.iter().flat_map(|row| row.cost.materials.iter().map(|row| row.0.clone())));
    }
    if let Some((_, reset)) = &data.reset {
        owned.extend(reset.materials.iter().map(|row| row.0.clone()));
    }
    names.extend(owned.iter());
    for name in names {
        if let Ok(id) = ids.get::<u32>(name.as_str()) {
            data.ids.insert(name.clone(), id);
        }
    }
    Some(data)
}

/// `Table[group]` of the exe's enchant lua, `None` when the files or the group are missing.
pub(crate) fn load_enchant_group(loader: &GameFileLoader, group: u64) -> Option<EnchantGroup> {
    STATE.with(|cell| {
        let state = cell.get_or_init(|| load_state(loader));
        state.as_ref().and_then(|lua| read_group(lua, group))
    })
}
