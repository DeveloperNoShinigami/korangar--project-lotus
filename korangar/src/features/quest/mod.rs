//! Quest list (R17, w3-r17-quest) after kro_c1.exe: the quest window `UIRenewQuestWnd` (window 0x141), its detail
//! window `UIRenewDetailQuestInfoWnd` (0x142), the small quest window `UIQuestDisplay` (0xCC), the new quest button
//! `UINotifyQuestWnd` (0x8F) and the quest manager `CRenewQuestMgr` (0x115C1C8). Facts: `work\phase2\exe-facts\quest.md`.
//!
//! - `data.rs`: the quest texts of `OngoingQuestInfoList_True_EN` / `RecommendedQuestInfoList_True` and the two save
//!   files.
//! - `state.rs`: [`QuestState`] (`ClientState::quest`).
//! - `network.rs`: `Client::handle_quest_event` (0x09F8 0x09F9 0x09FA 0x08FE 0x02B4 0x02B7).
//! - `input.rs`: [`QuestInput`] and `Client::handle_quest_input` (0x02B6).
//! - `windows/`: the four windows. MCP tool `kg_quest` in `mcp/tools/quest.rs`.

pub mod data;
mod input;
mod network;
mod state;
pub mod tipbox;
pub mod windows;

pub use self::input::QuestInput;
#[cfg(feature = "mcp")]
pub use self::input::auto_detail_pending;
#[cfg(feature = "mcp")]
pub(crate) use self::input::URL_HOOK;
#[allow(unused_imports)]
pub use self::state::{Objective, QuestRecord, QuestState, QuestStatePathExt};

/// Rows of the quest window (OnCreate 0xAC7620: 9 rows of 46 px).
pub const ROWS: usize = 9;
/// The four tabs (msg 0x16 clamps to 0..3).
pub const TABS: usize = 4;

/// The lists of the four tabs (0xAC84C0): Active, New Quests, Pending, Cooldown.
pub fn tab_lists(state: &QuestState, cool_time: impl Fn(u32) -> bool) -> [Vec<(u32, bool)>; TABS] {
    let mut lists: [Vec<(u32, bool)>; TABS] = Default::default();
    for record in state.quests.values() {
        let tab = match (cool_time(record.quest_id), record.active) {
            (true, _) => 3,
            (false, true) => 0,
            (false, false) => 2,
        };
        lists[tab].push((record.quest_id, false));
    }
    // New Quests: the shown ones (byte 0 == 1) first, then the hidden ones, each in id order.
    lists[1].extend(state.recommended.iter().filter(|(_, shown)| **shown).map(|(id, _)| (*id, true)));
    lists[1].extend(state.recommended.iter().filter(|(_, shown)| !**shown).map(|(id, _)| (*id, true)));
    lists
}

/// The mob id of a condition objective: the detail (0xAC5061), the tracker (0xA684F4) and the hunt chat (0x7D97F0 /
/// 0x7D92xx) name it with 0x91E050 instead of the record name.
pub const CONDITION_MOB: u32 = 0x7CFF;

/// 0x91E050's flag tests in the exe's order: flag, MSI id, and whether the last 2 bytes ("%d") are erased first
/// (0x56DFE0 on the elements, 0x91E168..0x91E972; the sizes and races are appended whole via 0x51FF80).
const CONDITION_FLAGS: [(u32, u32, bool); 23] = [
    (0x0002_0000, 0x8D7, true),
    (0x0004_0000, 0x8DA, true),
    (0x0008_0000, 0x8D8, true),
    (0x0010_0000, 0x8D9, true),
    (0x0020_0000, 0x8DD, true),
    (0x0040_0000, 0x8DC, true),
    (0x0080_0000, 0x8DB, true),
    (0x0100_0000, 0x8DE, true),
    (0x0200_0000, 0x8E0, true),
    (0x0400_0000, 0x8DF, true),
    (0x10, 0x8E3, false),
    (0x20, 0x8E1, false),
    (0x40, 0x8E2, false),
    (0x80, 0x8EA, false),
    (0x100, 0x8E5, false),
    (0x200, 0x8E7, false),
    (0x400, 0x8E8, false),
    (0x800, 0x8E6, false),
    (0x1000, 0x8E9, false),
    (0x2000, 0x8EB, false),
    (0x4000, 0x8E4, false),
    (0x8000, 0x8ED, false),
    (0x1_0000, 0x8EC, false),
];

/// 0x91E050(flags, min, max): every set flag's MSI text + " " (0xD139E4), then " Lv.max▼" (min 0, max > 0),
/// " Lv.min▲" (min > 0, max 0) or " Lv.min~Lv.max" (0 < min < max).
pub fn condition_name(flags: u32, minimum: i16, maximum: i16, msg: impl Fn(u32) -> String) -> String {
    let mut name = String::new();
    for (flag, id, erase) in CONDITION_FLAGS {
        if flags & flag != 0 {
            let mut text = msg(id);
            if erase {
                let mut end = text.len().saturating_sub(2);
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                text.truncate(end);
            }
            name.push_str(&text);
            name.push(' ');
        }
    }
    match (minimum, maximum) {
        (0, maximum) if maximum > 0 => format!("{name} Lv.{maximum}\u{25BC}"),
        (minimum, 0) if minimum > 0 => format!("{name} Lv.{minimum}\u{25B2}"),
        (minimum, maximum) if minimum > 0 && minimum < maximum => format!("{name} Lv.{minimum}~Lv.{maximum}"),
        _ => name,
    }
}

/// The objective line of 0xAC4F90 (the tracker 0xA684F4 has the same rules): a condition objective's 0x91E050 name,
/// else the name with the level range (a level <= -1 keeps the plain name, 0xAC5075 / 0xAC5082); then, when the
/// signed total is > 0 (0xAC52B9), "( Complete )" (MSI 2030) for count == total (0xAC52CC), else "( count / total )".
pub fn hunt_text(objective: &Objective, complete: &str) -> String {
    let (minimum, maximum, name) = (objective.minimum_level, objective.maximum_level, &objective.name);
    let base = match (minimum, maximum) {
        _ if objective.mob_id == CONDITION_MOB => objective.condition.clone(),
        (minimum, maximum) if minimum <= -1 || maximum <= -1 => name.clone(),
        (0, 0) => name.clone(),
        (0, maximum) => format!("{name} Lv.{maximum}\u{25BC}"),
        (minimum, 0) => format!("{name} Lv.{minimum}\u{25B2}"),
        (minimum, maximum) => format!("{name} Lv.{minimum}~Lv.{maximum}"),
    };
    match objective.total as i16 {
        total if total <= 0 => base,
        _ if objective.count == objective.total => format!("{base} ( {complete} )"),
        total => format!("{base} ( {} / {total} )", objective.count as i16),
    }
}

/// The monster name of the hunt chat line (0x7D971F / 0x7D9824): the record name (0x7890E0 falls back to 0x91E050
/// when it is empty), 0x91E050 for a condition objective.
pub fn chat_name(objective: &Objective) -> &str {
    match objective.mob_id == CONDITION_MOB || objective.name.is_empty() {
        true => &objective.condition,
        false => &objective.name,
    }
}

/// The objective name rule of 0x7F9160 / 0x7B5EB0: a server mob id keeps the packet name, 0x1099 / 0x109A are
/// MSI 3558 / 3559, 0x287B is the display name of map "<name>.rsw" (0xD33688 + 0x8540D0; a map without an entry gives
/// the empty default string of the table, 0x929624); anything else uses the client's own monster name. The record
/// keeps 50 bytes of it (0x478440 into 0x33 bytes).
pub fn objective_name(
    mob_id: u32,
    packet_name: &str,
    client_name: impl FnOnce() -> String,
    msg: impl Fn(u32) -> String,
    map_name: impl FnOnce(&str) -> Option<String>,
) -> String {
    let name = match mob_id {
        1001..=3998 | 20021..=31999 => packet_name.to_owned(),
        0x1099 => msg(3558),
        0x109A => msg(3559),
        0x287B => map_name(&format!("{packet_name}.rsw")).unwrap_or_default(),
        _ => client_name(),
    };
    let mut bytes = 0;
    name.chars()
        .take_while(|char| {
            bytes += if char.is_ascii() { 1 } else { 2 };
            bytes <= 50
        })
        .collect()
}

/// The deadline of a record (0x7B5F3C: localtime of the expire time; hour and minute only with an expire time).
pub fn deadline(expire_time: u32) -> Option<[i32; 5]> {
    use chrono::{Datelike, TimeZone, Timelike};
    if expire_time == 0 {
        return None;
    }
    let time = chrono::Local.timestamp_opt(i64::from(expire_time), 0).single()?;
    Some([time.year(), time.month() as i32, time.day() as i32, time.hour() as i32, time.minute() as i32])
}

/// The deadline line of the detail window (0xAC6F80, MSI 2195 + "%s [%02d/%02d/%02d %02d:%02d]", only after 1970).
pub fn deadline_text(deadline: Option<[i32; 5]>, label: &str) -> Option<String> {
    let [year, month, day, hour, minute] = deadline.filter(|deadline| deadline[0] > 1970)?;
    Some(format!("{label} [{year:02}/{month:02}/{day:02} {hour:02}:{minute:02}]"))
}

/// Row height of a quest in the small quest window (0xA67620): 40 without objectives, 50 with one, 80 with two or
/// three.
pub fn tracker_height(objectives: usize) -> f32 {
    match objectives {
        0 => 40.0,
        1 => 50.0,
        _ => 80.0,
    }
}

/// The summary line of the small quest window: cut to 30 characters + "..." (0xA67620).
pub fn tracker_summary(summary: &str) -> String {
    match summary.chars().count() > 30 {
        true => format!("{}...", summary.chars().take(30).collect::<String>()),
        false => summary.to_owned(),
    }
}

/// The thumb of the quest scroll bars (UIScrollBar 0x550950 / 0x5508F0 with 3 px arrows): length and top in the track.
pub fn thumb(height: f32, visible: usize, total: usize, position: usize) -> Option<(f32, f32)> {
    let range = total.checked_sub(visible).filter(|range| *range > 0)?;
    let track = height - 6.0;
    let length = (track * visible as f32 / total as f32).floor().max(8.0);
    let top = (position.min(range) as f32 * (track - length) / range as f32).floor();
    Some((length, top))
}

/// The held thumb (UIScrollBar 0x55FAB0): the row change (y - press y) * (range + 1) / travel, truncated.
pub fn thumb_rows(moved: i32, height: f32, visible: usize, total: usize) -> isize {
    let Some((length, _)) = thumb(height, visible, total, 0) else { return 0 };
    let travel = (height - 6.0 - length) as i32;
    let range = (total - visible) as i32;
    if travel <= 0 { 0 } else { (moved * (range + 1) / travel) as isize }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn objective(minimum_level: i16, maximum_level: i16, count: u16, total: u16) -> Objective {
        Objective {
            minimum_level,
            maximum_level,
            count,
            total,
            name: "Poring".to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn hunt_lines() {
        assert_eq!(hunt_text(&objective(0, 0, 3, 0), "Complete"), "Poring");
        assert_eq!(hunt_text(&objective(0, 0, 3, 10), "Complete"), "Poring ( 3 / 10 )");
        assert_eq!(hunt_text(&objective(0, 0, 10, 10), "Complete"), "Poring ( Complete )");
        assert_eq!(hunt_text(&objective(0, 50, 0, 0), "Complete"), "Poring Lv.50\u{25BC}");
        assert_eq!(hunt_text(&objective(20, 0, 0, 0), "Complete"), "Poring Lv.20\u{25B2}");
        assert_eq!(hunt_text(&objective(20, 50, 1, 2), "Complete"), "Poring Lv.20~Lv.50 ( 1 / 2 )");
        // 0xAC5075 / 0xAC5082: a level <= -1 keeps the plain name; the detail has no min < max test.
        assert_eq!(hunt_text(&objective(-1, 50, 0, 0), "Complete"), "Poring");
        assert_eq!(hunt_text(&objective(20, -5, 0, 0), "Complete"), "Poring");
        assert_eq!(hunt_text(&objective(50, 20, 0, 0), "Complete"), "Poring Lv.50~Lv.20");
        // 0xAC52B9 / 0xAC52CC: count > total is a count, a total >= 0x8000 is negative (no count), %d is signed.
        assert_eq!(hunt_text(&objective(0, 0, 12, 10), "Complete"), "Poring ( 12 / 10 )");
        assert_eq!(hunt_text(&objective(0, 0, 3, 0x8000), "Complete"), "Poring");
        assert_eq!(hunt_text(&objective(0, 0, 0x8001, 0x7FFF), "Complete"), "Poring ( -32767 / 32767 )");
        // A condition objective takes its 0x91E050 name (levels included) and keeps the count rule.
        let mut condition = objective(10, 0, 1, 2);
        condition.mob_id = CONDITION_MOB;
        condition.condition = "Water  Small  Lv.10\u{25B2}".to_owned();
        assert_eq!(hunt_text(&condition, "Complete"), "Water  Small  Lv.10\u{25B2} ( 1 / 2 )");
        assert_eq!(chat_name(&condition), "Water  Small  Lv.10\u{25B2}");
        assert_eq!(chat_name(&objective(0, 0, 0, 0)), "Poring");

        let msg = |id: u32| format!("msg{id}");
        let maps = |map: &str| (map == "prontera.rsw").then(|| "Prontera".to_owned());
        assert_eq!(objective_name(1002, "Poring", || "client".into(), msg, maps), "Poring");
        assert_eq!(objective_name(CONDITION_MOB, "Water Small", || "client".into(), msg, maps), "Water Small");
        assert_eq!(objective_name(0x1099, "x", || "client".into(), msg, maps), "msg3558");
        assert_eq!(objective_name(0x109A, "x", || "client".into(), msg, maps), "msg3559");
        assert_eq!(objective_name(5000, "x", || "client".into(), msg, maps), "client");
        // 0x287B: "<name>.rsw" in the map name table; no entry gives the table's empty default.
        assert_eq!(objective_name(0x287B, "prontera", || "client".into(), msg, maps), "Prontera");
        assert_eq!(objective_name(0x287B, "nowhere", || "client".into(), msg, maps), "");
        // 0x478440 keeps 50 bytes.
        assert_eq!(objective_name(5000, "x", || "a".repeat(60), msg, maps), "a".repeat(50));
    }

    #[test]
    fn condition_names() {
        let msg = |id: u32| match id {
            0x8D7 => "Water %d".to_owned(),
            0x8E3 => "Small".to_owned(),
            _ => format!("m{id:X}"),
        };
        assert_eq!(condition_name(0, 0, 0, msg), "");
        assert_eq!(condition_name(0x2_0000, 0, 0, msg), "Water  ");
        assert_eq!(condition_name(0x2_0010, 10, 0, msg), "Water  Small  Lv.10\u{25B2}");
        assert_eq!(condition_name(0x10, 0, 30, msg), "Small  Lv.30\u{25BC}");
        assert_eq!(condition_name(0x10, 10, 30, msg), "Small  Lv.10~Lv.30");
        assert_eq!(condition_name(0, 10, 30, msg), " Lv.10~Lv.30");
        // 0x91F794: min >= max, a negative min or a max <= 0 with min 0 add nothing.
        assert_eq!(condition_name(0x10, 30, 10, msg), "Small ");
        assert_eq!(condition_name(0x10, 30, 30, msg), "Small ");
        assert_eq!(condition_name(0x10, -1, 30, msg), "Small ");
        assert_eq!(condition_name(0x10, 0, -3, msg), "Small ");
        assert_eq!(condition_name(0x10, 5, -3, msg), "Small ");
        // Every flag in the exe's order; the ten elements lose their "%d".
        let all = condition_name(0x07FF_FFF0, 0, 0, |id| format!("<{id:X}>%d"));
        let elements = "<8D7> <8DA> <8D8> <8D9> <8DD> <8DC> <8DB> <8DE> <8E0> <8DF> ";
        let rest = "<8E3>%d <8E1>%d <8E2>%d <8EA>%d <8E5>%d <8E7>%d <8E8>%d <8E6>%d <8E9>%d <8EB>%d <8E4>%d <8ED>%d <8EC>%d ";
        assert_eq!(all, format!("{elements}{rest}"));
        // Bits 0..3 and 27..31 name nothing.
        assert_eq!(condition_name(0xF800_000F, 0, 0, msg), "");
    }

    #[test]
    fn deadline_and_tracker() {
        assert_eq!(deadline(0), None);
        assert_eq!(deadline_text(Some([2026, 10, 12, 9, 5]), "Deadline").as_deref(), Some("Deadline [2026/10/12 09:05]"));
        assert_eq!(deadline_text(Some([1970, 1, 1, 0, 0]), "Deadline"), None);
        assert_eq!(deadline_text(None, "Deadline"), None);
        assert_eq!((tracker_height(0), tracker_height(1), tracker_height(2), tracker_height(3)), (40.0, 50.0, 80.0, 80.0));
        assert_eq!(tracker_summary("Porings(10), Jellopy(5)"), "Porings(10), Jellopy(5)");
        assert_eq!(tracker_summary(&"a".repeat(31)), format!("{}...", "a".repeat(30)));
    }

    #[test]
    fn lists_and_scroll_bar() {
        let mut state = QuestState::default();
        for (id, active) in [(1, true), (2, false), (3, true)] {
            state.quests.insert(id, QuestRecord { quest_id: id, active, ..Default::default() });
        }
        state.recommended.insert(10, false);
        state.recommended.insert(11, true);
        let lists = tab_lists(&state, |id| id == 3);
        assert_eq!(lists[0], vec![(1, false)]);
        assert_eq!(lists[1], vec![(11, true), (10, true)]);
        assert_eq!(lists[2], vec![(2, false)]);
        assert_eq!(lists[3], vec![(3, false)]);
        // 7x422 bar, 9 rows: no thumb without a range; 18 rows -> half the 416 px track.
        assert_eq!(thumb(422.0, 9, 9, 0), None);
        assert_eq!(thumb(422.0, 9, 18, 0), Some((208.0, 0.0)));
        assert_eq!(thumb(422.0, 9, 18, 9), Some((208.0, 208.0)));
        assert_eq!(thumb_rows(104, 422.0, 9, 18), 5);
        assert_eq!(thumb_rows(10, 422.0, 9, 9), 0);
    }
}
