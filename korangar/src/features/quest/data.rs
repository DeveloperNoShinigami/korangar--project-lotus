//! The quest texts of the client data: `system\OngoingQuestInfoList_True_EN` (0xB9DF7F, the English list of the
//! patched exe) and `system\RecommendedQuestInfoList_True` (0x948D60, Korean like capture nn-41), read the way
//! questinfo_f.lub's accessors read them (`GetOngoingQuestInfoByID`, `GetOngoingDescription`,
//! `GetOngoingRewardInfo`, the recommended list). Both files are read from the client folder's `System\`.

use std::collections::BTreeMap;
use std::sync::OnceLock;

#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, print_debug};
use korangar_loaders::FileLoader;
use mlua::{Lua, Table, Value};

use crate::loaders::GameFileLoader;

pub const ONGOING_FILE: &str = "data\\system\\ongoingquestinfolist_true_en.lub";
pub const RECOMMENDED_FILE: &str = "data\\system\\recommendedquestinfolist_true.lub";

/// One `QuestInfoList[id]` entry (the record fields of 0x920100).
#[derive(Clone, Debug, Default)]
pub struct QuestInfo {
    pub title: String,
    pub description: Vec<String>,
    pub summary: String,
    /// `IconName` (with ".bmp"); empty draws `ico_nq`.
    pub icon: String,
    pub npc_sprite: String,
    /// `NpcNavi` / `NpcPosX` / `NpcPosY`: the navigation target of the detail's NPC view (read by `kg_quest`; the navi
    /// button 0xAC4B30 hands it to the navigation of w3-r25-minimap).
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub npc_navi: String,
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub npc_x: i64,
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub npc_y: i64,
    /// `RewardEXP` / `RewardJEXP` are strings in the data (format "d>bsssssssddd" of 0x920100).
    pub reward_exp: String,
    pub reward_job_exp: String,
    /// `RewardItemList`: item id, amount.
    pub reward_items: Vec<(u32, u32)>,
    /// `CoolTimeQuest` == 1 (default 0): the Cooldown tab, and the quest starts hidden from the small window.
    pub cool_time: bool,
}

/// One `RecommendedQuestInfoList[id]` entry.
#[derive(Clone, Debug, Default)]
pub struct RecommendedInfo {
    pub title: String,
    pub icon: String,
    pub summary: String,
    pub npc_sprite: String,
    /// `NpcNavi` / `NpcPosX` / `NpcPosY`: the navigation target of the detail's NPC view (read by `kg_quest`; the navi
    /// button 0xAC4B30 hands it to the navigation of w3-r25-minimap).
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub npc_navi: String,
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub npc_x: i64,
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub npc_y: i64,
    /// `renew_questui\<BgName>` at (3, 64) of the detail window.
    pub background: String,
    /// `QuestInfo1..3`: the lines of the three text boxes of `UIRecommededQuestScrollWnd` (0xAC6610).
    pub info: [Vec<String>; 3],
}

#[derive(Default)]
pub struct QuestTexts {
    pub ongoing: BTreeMap<u32, QuestInfo>,
    pub recommended: BTreeMap<u32, RecommendedInfo>,
    /// The msgstringtable for the MSG tag of the text boxes (MsgStr 0x477530 in 0xAEF520).
    pub messages: &'static [String],
}

static TEXTS: OnceLock<QuestTexts> = OnceLock::new();

/// The quest texts (loaded once; a missing or broken file gives empty lists).
pub fn texts(loader: &GameFileLoader) -> &'static QuestTexts {
    TEXTS.get_or_init(|| QuestTexts {
        ongoing: load_table(loader, ONGOING_FILE, "QuestInfoList").map(|table| parse_ongoing(&table)).unwrap_or_default(),
        recommended: load_table(loader, RECOMMENDED_FILE, "RecommendedQuestInfoList")
            .map(|table| parse_recommended(&table))
            .unwrap_or_default(),
        messages: &crate::features::chat::msg_table(loader).0,
    })
}

/// The texts once they are loaded (windows draw from it; `None` before the first quest packet).
pub fn loaded() -> Option<&'static QuestTexts> {
    TEXTS.get()
}

fn load_table(loader: &GameFileLoader, file: &str, name: &str) -> Option<(Lua, Table)> {
    let state = Lua::new();
    let result = loader
        .get(file)
        .map_err(|error| format!("{error:?}"))
        .and_then(|data| state.load(&unify(data)).exec().map_err(|error| error.to_string()))
        .and_then(|_| state.globals().get::<Table>(name).map_err(|error| error.to_string()));
    match result {
        Ok(table) => Some((state, table)),
        Err(_error) => {
            #[cfg(feature = "debug")]
            print_debug!("[{}] quest list {} not loaded: {}", "error".red(), file.magenta(), _error);
            None
        }
    }
}

/// The recommended list is 32-bit Lua 5.1 bytecode (the exe's own Lua); lunify makes it loadable here, the way
/// `GameFileLoader::patch_lua_files` does for the archives. A source file comes back unchanged.
fn unify(data: Vec<u8>) -> Vec<u8> {
    lunify::unify(&data, &lunify::Format::default(), &lunify::Settings::default()).unwrap_or(data)
}

/// The client data is EUC-KR (CP949). Strings of the patched (cached) Lua files come back as the Latin-1 chars of
/// those bytes in UTF-8 (like `fix_encoding` of the library); they are narrowed back to the bytes first.
fn euc_kr(bytes: &[u8]) -> String {
    let narrowed = std::str::from_utf8(bytes)
        .ok()
        .filter(|text| text.chars().any(|char| char as u32 >= 0x80) && text.chars().all(|char| (char as u32) < 0x100))
        .map(|text| text.chars().map(|char| char as u8).collect::<Vec<u8>>());
    encoding_rs::EUC_KR.decode(narrowed.as_deref().unwrap_or(bytes)).0.into_owned()
}

/// A text field of a quest entry.
fn text(table: &Table, key: &str) -> String {
    match table.get::<Value>(key) {
        Ok(Value::String(value)) => euc_kr(&value.as_bytes()),
        Ok(Value::Integer(value)) => value.to_string(),
        Ok(Value::Number(value)) => value.to_string(),
        _ => String::new(),
    }
}

fn number(table: &Table, key: &str) -> i64 {
    match table.get::<Value>(key) {
        Ok(Value::Integer(value)) => value,
        Ok(Value::Number(value)) => value as i64,
        Ok(Value::String(value)) => value.to_str().ok().and_then(|value| value.trim().parse().ok()).unwrap_or(0),
        _ => 0,
    }
}

fn lines(table: &Table, key: &str) -> Vec<String> {
    let Ok(list) = table.get::<Table>(key) else { return Vec::new() };
    list.sequence_values::<mlua::String>()
        .flatten()
        .map(|line| euc_kr(&line.as_bytes()))
        .collect()
}

fn parse_ongoing((_state, table): &(Lua, Table)) -> BTreeMap<u32, QuestInfo> {
    let mut result = BTreeMap::new();
    for (id, entry) in table.pairs::<i64, Table>().flatten() {
        let reward_items = entry
            .get::<Table>("RewardItemList")
            .map(|list| {
                list.sequence_values::<Table>()
                    .flatten()
                    .map(|item| (number(&item, "ItemID") as u32, number(&item, "ItemNum") as u32))
                    .collect()
            })
            .unwrap_or_default();
        result.insert(id as u32, QuestInfo {
            title: text(&entry, "Title"),
            description: lines(&entry, "Description"),
            summary: text(&entry, "Summary"),
            icon: text(&entry, "IconName"),
            npc_sprite: text(&entry, "NpcSpr"),
            npc_navi: text(&entry, "NpcNavi"),
            npc_x: number(&entry, "NpcPosX"),
            npc_y: number(&entry, "NpcPosY"),
            reward_exp: text(&entry, "RewardEXP"),
            reward_job_exp: text(&entry, "RewardJEXP"),
            reward_items,
            cool_time: number(&entry, "CoolTimeQuest") == 1,
        });
    }
    result
}

fn parse_recommended((_state, table): &(Lua, Table)) -> BTreeMap<u32, RecommendedInfo> {
    let mut result = BTreeMap::new();
    for (id, entry) in table.pairs::<i64, Table>().flatten() {
        result.insert(id as u32, RecommendedInfo {
            title: text(&entry, "Title"),
            icon: text(&entry, "IconName"),
            summary: text(&entry, "Summary"),
            npc_sprite: text(&entry, "NpcSpr"),
            npc_navi: text(&entry, "NpcNavi"),
            npc_x: number(&entry, "NpcPosX"),
            npc_y: number(&entry, "NpcPosY"),
            background: text(&entry, "BgName"),
            info: [lines(&entry, "QuestInfo1"), lines(&entry, "QuestInfo2"), lines(&entry, "QuestInfo3")],
        });
    }
    result
}

/// Parses a save file of 0x921130 / 0x921540 (`Name = \r\n{\r\n\t<id>,\r\n...}`): the listed ids.
pub fn parse_save_list(text: &str) -> Vec<u32> {
    let Some(start) = text.rfind('{') else { return Vec::new() };
    text[start + 1..]
        .split(|character: char| !character.is_ascii_digit())
        .filter_map(|number| number.parse().ok())
        .collect()
}

/// The text 0x921130 / 0x921540 write: an empty table first, then the table with one id per line.
pub fn save_list_text(name: &str, ids: &[u32]) -> String {
    let mut text = format!("{name} = {{}}\r\n\r\n{name} = \r\n{{\r\n");
    for id in ids {
        text.push_str(&format!("\t{id},\r\n"));
    }
    text.push('}');
    text
}

/// The two lists of the client's `System` folder (tests); None without a client folder.
#[cfg(test)]
pub fn archive_texts() -> Option<QuestTexts> {
    use crate::loaders::Archive;
    let client = crate::loaders::test_archive()?;
    let read = |name: &str, global: &str| {
        let data = client.get_file_by_path(&format!("data\\system\\{name}")).unwrap();
        let state = Lua::new();
        state.load(&unify(data)).exec().unwrap();
        let table = state.globals().get::<Table>(global).unwrap();
        (state, table)
    };
    Some(QuestTexts {
        ongoing: parse_ongoing(&read("ongoingquestinfolist_true_en.lub", "QuestInfoList")),
        recommended: parse_recommended(&read("recommendedquestinfolist_true.lub", "RecommendedQuestInfoList")),
        messages: &[],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_lists_round_trip() {
        let text = save_list_text("OngoingSimpleViewList", &[8269, 11339]);
        assert_eq!(text, "OngoingSimpleViewList = {}\r\n\r\nOngoingSimpleViewList = \r\n{\r\n\t8269,\r\n\t11339,\r\n}");
        assert_eq!(parse_save_list(&text), vec![8269, 11339]);
        assert_eq!(parse_save_list(&save_list_text("RecommendedActiveList", &[])), Vec::<u32>::new());
        assert_eq!(parse_save_list(""), Vec::<u32>::new());
    }

    #[test]
    fn reads_the_archive_lists() {
        let Some(QuestTexts { ongoing, recommended, .. }) = archive_texts() else {
            return;
        };
        let coco = &ongoing[&8269];
        assert_eq!(coco.title, "Hunting Coco");
        assert_eq!(coco.npc_sprite, "4W_M_03");
        assert_eq!((coco.npc_navi.as_str(), coco.npc_x, coco.npc_y), ("geffen", 104, 42));
        assert_eq!((coco.reward_exp.as_str(), coco.reward_job_exp.as_str()), ("1000", "200"));
        assert_eq!(coco.reward_items, vec![(569, 150)]);
        assert!(!coco.cool_time);
        assert_eq!(ongoing[&11339].summary, "Porings(10), Jellopy(5)");
        assert!(recommended.len() >= 10, "{} recommended quests", recommended.len());
        assert!(recommended.values().any(|info| info.background == "reco_01.bmp" && info.icon == "ico_gq.bmp"));
        // gaps-10: the first New Quests row.
        assert!(recommended.values().any(|info| info.title.contains("라그나로크의 세계에!")));
    }

    #[test]
    fn narrows_latin1_strings() {
        let bytes = encoding_rs::EUC_KR.encode("어서오세요").0.into_owned();
        let widened: String = bytes.iter().map(|byte| *byte as char).collect();
        assert_eq!(euc_kr(&bytes), "어서오세요");
        assert_eq!(euc_kr(widened.as_bytes()), "어서오세요");
        assert_eq!(euc_kr(b"Hunting Coco"), "Hunting Coco");
    }
}
