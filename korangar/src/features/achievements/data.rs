//! The achievement table of the client: `system\Achievement_list.lub` (`achievement_tbl`, loaded by CAchievementMgr
//! [0x115C1C0], vtable 0xD49C58; the patched client ships the English variant) and the title names of
//! `datainfo\titletable.lub` (`title_tbl`, read by GetTitleString 0x87EFF0). Both are Lua source, only data is read.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use mlua::{Lua, Table, Value};

use crate::loaders::GameFileLoader;

const ACHIEVEMENT_FILE: &str = "data\\system\\achievement_list_en.lub";
const TITLE_FILE: &str = "data\\system\\titletable_en.lub";

/// The tabs of the window (UIAchTab): Summary and the `major` value 1..=6 of an entry.
pub const MAJORS: usize = 6;

/// One objective line of an entry (`resource[n]`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resource {
    pub text: String,
    /// The count that completes the objective (1 when the table has none).
    pub count: u32,
}

/// One `achievement_tbl` entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AchievementInfo {
    pub id: u32,
    pub ui_type: u8,
    /// Selects `achievement_re\icon_<group>.bmp`.
    pub group: String,
    /// 1 General, 2 Adventure, 3 Battle, 4 Quest, 5 Memorial, 6 Feat.
    pub major: u8,
    pub minor: u8,
    pub title: String,
    pub summary: String,
    pub details: String,
    pub resources: Vec<Resource>,
    pub reward_item: u32,
    pub reward_title: u32,
    pub reward_buff: u32,
    pub score: u32,
}

#[derive(Default, Debug)]
pub struct AchievementData {
    /// In id order (the exe walks a std::map).
    pub achievements: Vec<AchievementInfo>,
    pub titles: BTreeMap<u32, String>,
}

impl AchievementData {
    pub fn info(&self, id: u32) -> Option<&AchievementInfo> {
        self.achievements.binary_search_by_key(&id, |info| info.id).ok().map(|index| &self.achievements[index])
    }

    pub fn title(&self, id: u32) -> Option<&str> {
        self.titles.get(&id).map(String::as_str)
    }
}

static DATA: OnceLock<AchievementData> = OnceLock::new();

/// The tables, loaded on first use; a missing or broken file leaves its part empty.
pub fn data(loader: &GameFileLoader) -> &'static AchievementData {
    DATA.get_or_init(|| AchievementData {
        achievements: load(loader, ACHIEVEMENT_FILE, "achievement_tbl").map(|(_state, table)| parse_achievements(&table)).unwrap_or_default(),
        titles: load(loader, TITLE_FILE, "title_tbl").map(|(_state, table)| parse_titles(&table)).unwrap_or_default(),
    })
}

/// The tables once loaded.
pub fn loaded() -> Option<&'static AchievementData> {
    DATA.get()
}

fn load(loader: &GameFileLoader, file: &str, name: &str) -> Option<(Lua, Table)> {
    let state = Lua::new();
    let data = loader.get(file).ok()?;
    let data = lunify::unify(&data, &lunify::Format::default(), &lunify::Settings::default()).unwrap_or(data);
    state.load(&data).exec().ok()?;
    let table = state.globals().get::<Table>(name).ok()?;
    Some((state, table))
}

fn text(table: &Table, key: &str) -> String {
    match table.get::<Value>(key) {
        Ok(Value::String(value)) => String::from_utf8_lossy(&value.as_bytes()).into_owned(),
        Ok(Value::Integer(value)) => value.to_string(),
        _ => String::new(),
    }
}

fn number(table: &Table, key: &str) -> u32 {
    match table.get::<Value>(key) {
        Ok(Value::Integer(value)) => u32::try_from(value).unwrap_or(0),
        Ok(Value::Number(value)) => value as u32,
        _ => 0,
    }
}

fn parse_titles(table: &Table) -> BTreeMap<u32, String> {
    table
        .pairs::<i64, mlua::String>()
        .flatten()
        .filter_map(|(id, name)| Some((u32::try_from(id).ok()?, String::from_utf8_lossy(&name.as_bytes()).into_owned())))
        .collect()
}

fn parse_achievements(table: &Table) -> Vec<AchievementInfo> {
    let mut list: Vec<AchievementInfo> = table
        .pairs::<i64, Table>()
        .flatten()
        .filter_map(|(id, entry)| {
            let content = entry.get::<Table>("content").ok();
            let reward = entry.get::<Table>("reward").ok();
            let resources = entry
                .get::<Table>("resource")
                .map(|resources| {
                    resources
                        .pairs::<i64, Table>()
                        .flatten()
                        .map(|(index, resource)| (index, Resource {
                            text: text(&resource, "text"),
                            count: Some(number(&resource, "count")).filter(|count| *count != 0).unwrap_or(1),
                        }))
                        .collect::<BTreeMap<_, _>>()
                        .into_values()
                        .collect()
                })
                .unwrap_or_default();
            Some(AchievementInfo {
                id: u32::try_from(id).ok()?,
                ui_type: number(&entry, "UI_Type") as u8,
                group: text(&entry, "group"),
                major: number(&entry, "major") as u8,
                minor: number(&entry, "minor") as u8,
                title: text(&entry, "title"),
                summary: content.as_ref().map(|content| text(content, "summary")).unwrap_or_default(),
                details: content.as_ref().map(|content| text(content, "details")).unwrap_or_default(),
                resources,
                reward_item: reward.as_ref().map_or(0, |reward| number(reward, "item")),
                reward_title: reward.as_ref().map_or(0, |reward| number(reward, "title")),
                reward_buff: reward.as_ref().map_or(0, |reward| number(reward, "buff")),
                score: number(&entry, "score"),
            })
        })
        .collect();
    list.sort_by_key(|info| info.id);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_table_shape() {
        let state = Lua::new();
        state
            .load(
                r#"achievement_tbl = {
                [120001] = { UI_Type = 0, group = "ADVENTURE", major = 2, minor = 0, title = "T", content = { summary = "S", details = "D" },
                  resource = { [1] = { text = "a", count = 5 } }, reward = { item = 22876, title = 1000 }, score = 10 },
                [110000] = { UI_Type = 1, group = "EAT", major = 4, minor = 0, title = "E", content = {}, resource = {}, reward = {}, score = 1 } }"#,
            )
            .exec()
            .unwrap();
        let list = parse_achievements(&state.globals().get::<Table>("achievement_tbl").unwrap());
        assert_eq!(list.iter().map(|info| info.id).collect::<Vec<_>>(), vec![110000, 120001]);
        assert_eq!(list[1].resources, vec![Resource { text: "a".into(), count: 5 }]);
        assert_eq!((list[1].reward_item, list[1].reward_title, list[1].score), (22876, 1000, 10));
    }
}
