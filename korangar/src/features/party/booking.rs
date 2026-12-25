//! Party booking data of kro_c1.exe: the wanted job codes of UISeekPartyMBWnd / UISeekPartyListWnd and the region / map
//! lists of `lua files\seekparty\party_booking_config.lub` + `party_booking_function.lub` (`map_list`,
//! `GetPartyBookingHelp`).
//!
//! Job codes: group `g` (1..8, msgstringtable 1755..1762) holds the codes `JOB_BASE[g]..JOB_BASE[g + 1]`; a code `<= 4`
//! is labelled with msgstringtable 1711 + code (roles), every other with 1624 + code (0x670D80). Map ids are
//! `(lua region - 1) << 8 | (lua map - 1)`; region 1 is "All maps" (`ignore_recruit_window`, not offered by the
//! recruitment window).

use std::sync::OnceLock;

use korangar_loaders::FileLoader;
use korangar_networking::PartyEvent;
use mlua::{Lua, Table, Value};
use ragnarok_packets::PartyBookingEntry;

use super::PartyInput;
use super::network::{CYAN, fill};
use super::state::{Combo, OwnBooking, PartyStatePathExt};
use super::windows::{BookingEditWindow, BookingHelpWindow, BookingListWindow, BookingWindow, RecruitWindow};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::interface::windows::{ErrorWindow, WindowClass};
use crate::loaders::GameFileLoader;
use crate::state::{ClientStatePathExt, client_state};

/// First code of each job group (index 0 = "Select All"); the last value ends group 8.
pub const JOB_BASE: [u16; 9] = [0, 1, 5, 11, 24, 30, 37, 43, 56];
const LAST_CODE: u16 = 63;
/// "Select All" of the job group combo (msgstringtable 1766), then the groups 1755..1762.
pub const SELECT_ALL: u32 = 1766;
pub const FIRST_GROUP: u32 = 1755;
/// `MaxLevelTable.BaseLevel3rd` of ExternalSettings (0x86AE2F stores it at [0x113B554], the cap of the booking windows).
const SETTINGS: &str = "data\\luafiles514\\lua files\\service_korea\\ExternalSettings_kr.lub";
/// No wanted job in a slot / no job filter of a search.
pub const NO_JOB: u16 = 0xFFFF;

pub const CONFIG: [&str; 2] = [
    "data\\luafiles514\\lua files\\seekparty\\party_booking_config.lub",
    "data\\lua files\\seekparty\\party_booking_config.lub",
];
pub const FUNCTION: [&str; 2] = [
    "data\\luafiles514\\lua files\\seekparty\\party_booking_function.lub",
    "data\\lua files\\seekparty\\party_booking_function.lub",
];
const MSGSTRING: &str = "data\\luafiles514\\lua files\\msgstring_kr.lub";

/// The codes of job group `group` (1..8).
pub fn group_codes(group: usize) -> std::ops::Range<u16> {
    match group {
        1..=7 => JOB_BASE[group]..JOB_BASE[group + 1],
        8 => JOB_BASE[8]..LAST_CODE + 1,
        _ => 0..0,
    }
}

/// msgstringtable label of a job code.
pub fn job_label(code: u16) -> u32 {
    match code <= 4 {
        true => 1711 + u32::from(code),
        false => 1624 + u32::from(code),
    }
}

/// One map of a region.
#[derive(Clone, Debug, Default)]
pub struct BookingMap {
    pub name: String,
    /// `colorR / G / B` of the row (red dungeons), black otherwise.
    pub color: Option<(u8, u8, u8)>,
}

#[derive(Clone, Debug, Default)]
pub struct BookingRegion {
    pub name: String,
    pub maps: Vec<BookingMap>,
    /// The "All maps" region: listed by the search window only.
    pub ignore_recruit: bool,
}

#[derive(Default)]
pub struct BookingData {
    pub regions: Vec<BookingRegion>,
    /// `GetPartyBookingHelp()`: the help lines joined by "\r\n".
    pub help: String,
    /// [0x113B554]: `MaxLevelTable.BaseLevel3rd` (0 without the file, like the exe's unset global).
    pub maximum_level: u16,
}

static DATA: OnceLock<BookingData> = OnceLock::new();

pub fn data() -> &'static BookingData {
    DATA.get_or_init(BookingData::default)
}

/// Reads the Lua tables (first call wins).
pub fn load(loader: &GameFileLoader) {
    DATA.get_or_init(|| {
        let mut data = read_data(loader).unwrap_or_default();
        data.maximum_level = read_maximum_level(loader).unwrap_or(0);
        data
    });
}

/// The level cap of the booking windows.
pub fn maximum_level() -> u16 {
    data().maximum_level
}

fn read_maximum_level(loader: &GameFileLoader) -> Option<u16> {
    let state = Lua::new();
    state.load(&loader.get(SETTINGS).ok()?).exec().ok()?;
    state.globals().get::<Table>("MaxLevelTable").ok()?.get::<u16>("BaseLevel3rd").ok()
}

fn read_first(loader: &GameFileLoader, state: &Lua, files: [&str; 2]) -> mlua::Result<()> {
    let data = files
        .iter()
        .find_map(|file| loader.get(file).ok())
        .ok_or_else(|| mlua::Error::runtime(format!("missing {}", files[0])))?;
    state.load(&data).exec()
}

fn read_data(loader: &GameFileLoader) -> mlua::Result<BookingData> {
    let state = Lua::new();
    // MsgStrID labels (English data set); unknown keys stay their own name.
    if let Ok(data) = loader.get(MSGSTRING) {
        let _ = state.load(&data).exec();
    }
    state
        .load("MsgStrID = setmetatable(MsgStrID or {}, { __index = function(_, key) return key end })")
        .exec()?;
    read_first(loader, &state, CONFIG)?;
    read_first(loader, &state, FUNCTION)?;

    let messages = crate::features::chat::msg_table(loader);
    let text = |value: Value| -> String {
        match value {
            Value::String(text) => text.to_string_lossy(),
            Value::Integer(id) => messages.0.get(id as usize).cloned().unwrap_or_default(),
            Value::Number(id) => messages.0.get(id as usize).cloned().unwrap_or_default(),
            _ => String::new(),
        }
    };

    let mut regions = Vec::new();
    for region in state.globals().get::<Table>("map_list")?.sequence_values::<Table>() {
        let region = region?;
        let mut maps = Vec::new();
        for map in region.get::<Table>("list")?.sequence_values::<Table>() {
            let map = map?;
            let color = match (map.get::<Option<u8>>("colorR")?, map.get::<Option<u8>>("colorG")?, map.get::<Option<u8>>("colorB")?) {
                (Some(red), Some(green), Some(blue)) => Some((red, green, blue)),
                _ => None,
            };
            maps.push(BookingMap {
                name: text(map.get("name")?),
                color,
            });
        }
        regions.push(BookingRegion {
            name: text(region.get("name")?),
            maps,
            ignore_recruit: region.get::<Option<bool>>("ignore_recruit_window")?.unwrap_or(false),
        });
    }
    // `GetPartyBookingHelp()` joins `PartyBookingHelp` (MsgStrID lines) with "\r\n".
    let help = match state.globals().get::<Table>("PartyBookingHelp") {
        Ok(lines) => lines.sequence_values::<Value>().filter_map(Result::ok).map(|line| text(line) + "\r\n").collect(),
        Err(_) => String::new(),
    };
    Ok(BookingData {
        regions,
        help,
        maximum_level: 0,
    })
}

impl BookingData {
    /// Regions of the recruitment window (UISeekPartyMBWnd): `ignore_recruit_window` left out.
    pub fn recruit_regions(&self) -> impl Iterator<Item = (usize, &BookingRegion)> {
        self.regions.iter().enumerate().filter(|(_, region)| !region.ignore_recruit)
    }

    /// "region map" of a map id (0x670D80), empty for an unknown id.
    pub fn map_text(&self, map_id: u16) -> String {
        let region = usize::from(map_id >> 8);
        let map = usize::from(map_id & 0xFF);
        let Some(region) = self.regions.get(region) else { return String::new() };
        match region.maps.get(map) {
            Some(map) => format!("{} {}", region.name, map.name),
            None => region.name.clone(),
        }
    }
}

/// `" %02d : %02d "` of the local time of `expire_time` (0x670D80).
pub fn entry_time(expire_time: u32) -> String {
    use chrono::{Local, TimeZone, Timelike};
    match Local.timestamp_opt(i64::from(expire_time), 0).single() {
        Some(time) => format!(" {:02} : {:02} ", time.hour(), time.minute()),
        None => String::from(" 00 : 00 "),
    }
}

/// `"%02d~%02d"`: the level and the level + 15 (at most `cap`).
pub fn level_range(level: u16, cap: u16) -> String {
    format!("{:02}~{:02}", level, (level + 15).min(cap))
}

/// The list title after a search (0x5DA517): msgstringtable 1765, then " Level: n" for a level above 0, " Map: region
/// map" with a region and " Job: job" with a job group.
pub fn search_title(searching: &str, level: u16, map: Option<&str>, job: Option<&str>) -> String {
    let mut title = searching.to_owned();
    if level > 0 {
        title.push_str(&format!(" Level: {level}"));
    }
    if let Some(map) = map {
        title.push_str(&format!(" Map: {map}"));
    }
    if let Some(job) = job {
        title.push_str(&format!(" Job: {job}"));
    }
    title
}

/// The wanted jobs of an entry, labelled (by code) and joined with ",".
pub fn jobs_text(jobs: &[u16; 6], label: impl Fn(u16) -> String) -> String {
    jobs.iter()
        .filter(|code| **code != NO_JOB)
        .map(|code| label(*code))
        .collect::<Vec<_>>()
        .join(",")
}

/// The last search of UISeekPartyListWnd ([0x11393F4] +0x38 / +0x3C / +0x40): does `entry` match (0x6714D0)? A
/// criterion of 0 or less is no filter; the level matches `level ..= level + 15`.
pub fn matches(entry: &PartyBookingEntry, level: u16, map_id: u16, job: u16) -> bool {
    let level_ok = level == 0 || (level <= entry.level && entry.level <= level + 15);
    let map_ok = map_id == 0 || entry.map_id == map_id;
    let job_ok = job == 0 || job == NO_JOB || entry.jobs.contains(&job);
    level_ok && map_ok && job_ok
}

/// The jobs of a request: `codes` then [`NO_JOB`].
pub fn job_slots(codes: &[u16]) -> [u16; 6] {
    let mut jobs = [NO_JOB; 6];
    for (slot, code) in jobs.iter_mut().zip(codes) {
        *slot = *code;
    }
    jobs
}

impl Client {
    fn booking_box(&mut self, id: u32) {
        let text = self.msg_text(id);
        self.interface.open_window(ErrorWindow::new(text));
    }

    fn booking_window_texts(&self, ids: &[u32]) -> Vec<String> {
        ids.iter().map(|id| self.msg_text(*id)).collect()
    }

    /// Labels of the job codes 0..=63, then "Select All" and the groups 1..8.
    fn job_labels(&self) -> Vec<String> {
        let codes = (0..=LAST_CODE).map(job_label);
        let groups = std::iter::once(SELECT_ALL).chain((0..8).map(|group| FIRST_GROUP + group));
        codes.chain(groups).map(|id| self.msg_text(id)).collect()
    }

    fn open_booking_list(&mut self) {
        self.interface.close_window_with_class(WindowClass::PartyBookingList);
        let texts = self.booking_window_texts(&[1689, 408, 1698, 504, 1694, 1697, 407, 1834, 1763, 1764, SELECT_ALL]);
        let labels = self.job_labels();
        let party = self.client_state.follow_mut(client_state().party());
        party.booking_title = texts[0].clone();
        party.booking.query = None;
        self.interface.open_window(BookingListWindow { texts, labels });
    }

    /// 0x5DA1A0 cases 0x165 (search) and 0x174 (more): validate the level, read the combos, then the title and the
    /// request. A search equal to the last one of the window is dropped; "more" without more results does nothing.
    fn booking_search(&mut self, more: bool) {
        let cap = maximum_level();
        let text = self.client_state.follow(client_state().party().seek_level()).trim().to_owned();
        if !text.chars().all(|ch| ch.is_ascii_digit()) {
            return self.booking_box(1770);
        }
        let level: u32 = text.parse().unwrap_or(0);
        if level > u32::from(cap) {
            let text = fill(&self.msg_text(2601), &[&cap.to_string()]);
            return self.interface.open_window(ErrorWindow::new(text));
        }
        let [region, map, group, job] = self.client_state.follow(client_state().party()).booking.search;
        let map_id = match region {
            0 => 0,
            region => ((region as u16) << 8) | map as u16,
        };
        let code = match group {
            0 => None,
            group => group_codes(group).nth(job),
        };
        let criteria = (level as u16, map_id, code.unwrap_or(NO_JOB));
        let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
        let start = match more {
            false if booking.query == Some(criteria) => return,
            false => {
                booking.results.clear();
                0
            }
            true if !booking.more => return,
            true => booking.results.last().map_or(0, |last| last.index),
        };

        let map_text = (region != 0).then(|| {
            let region = data().regions.get(region);
            let name = region.map_or("", |region| region.name.as_str());
            let map = region.and_then(|region| region.maps.get(map)).map_or("", |map| map.name.as_str());
            format!("{name} {map}")
        });
        let job_text = (group != 0).then(|| code.map(|code| self.msg_text(job_label(code))).unwrap_or_default());
        let title = search_title(&self.msg_text(1765), criteria.0, map_text.as_deref(), job_text.as_deref());
        let party = self.client_state.follow_mut(client_state().party());
        party.booking_title = title;
        party.booking.query = Some(criteria);
        party.booking.criteria = Some(criteria);
        let _ = self.networking_system.search_party_booking(criteria.0, criteria.1, criteria.2, start, 10);
    }

    fn open_recruit(&mut self) {
        self.interface.close_window_with_class(WindowClass::PartyRecruit);
        let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
        booking.recruit_jobs.clear();
        booking.combo = None;
        let texts = self.booking_window_texts(&[1688, 408, 1698, 504, 1949]);
        let labels = self.job_labels();
        self.interface.open_window(RecruitWindow { texts, labels });
    }

    fn open_own_booking(&mut self) {
        self.interface.close_window_with_class(WindowClass::PartyBooking);
        let Some(level) = self.client_state.follow(client_state().party()).booking.own.as_ref().map(|own| own.level) else {
            return;
        };
        // "%s - %d~%d" of msgstringtable 1754 and the level range (0x5C9DB4).
        let title = format!("{} - {}~{}", self.msg_text(1754), level, (level + 15).min(maximum_level()));
        self.interface.open_window(BookingWindow { title });
    }

    /// Handles the booking events of [`PartyInput`].
    pub(crate) fn handle_booking_input(&mut self, event: PartyInput) {
        match event {
            PartyInput::ToggleCombo(combo) => {
                let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
                booking.combo = (booking.combo != Some(combo)).then_some(combo);
                booking.combo_scroll = 0;
            }
            PartyInput::PickCombo(combo, index) => {
                let party = self.client_state.follow_mut(client_state().party());
                party.booking.combo = None;
                let (booking, agency) = (&mut party.booking, &mut party.agency);
                match combo {
                    Combo::SearchRegion => booking.search = [index, 0, booking.search[2], booking.search[3]],
                    Combo::SearchMap => booking.search[1] = index,
                    Combo::SearchGroup => booking.search = [booking.search[0], booking.search[1], index, 0],
                    Combo::SearchJob => booking.search[3] = index,
                    Combo::RecruitRegion => booking.recruit = [index, 0, booking.recruit[2]],
                    Combo::RecruitMap => booking.recruit[1] = index,
                    Combo::RecruitGroup => booking.recruit[2] = index,
                    Combo::BoardPurpose => agency.purpose = index as u8,
                    Combo::RegisterPurpose => agency.register_purpose = index as u8,
                }
            }
            PartyInput::ScrollCombo(scroll) => self.client_state.follow_mut(client_state().party()).booking.combo_scroll = scroll,
            PartyInput::ToggleBookingList => match self.interface.is_window_with_class_open(WindowClass::PartyBookingList) {
                true => self.interface.close_window_with_class(WindowClass::PartyBookingList),
                false => self.open_booking_list(),
            },
            PartyInput::CloseBookingList => self.interface.close_window_with_class(WindowClass::PartyBookingList),
            PartyInput::OpenRecruit => self.open_recruit(),
            PartyInput::CloseRecruit => {
                self.interface.close_window_with_class(WindowClass::PartyRecruit);
                self.interface.close_window_with_class(WindowClass::PartyBookingEdit);
            }
            PartyInput::ToggleNotice => {
                let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
                booking.notice = !booking.notice;
            }
            PartyInput::BookingSearch => self.booking_search(false),
            PartyInput::BookingMore => self.booking_search(true),
            PartyInput::BookingSelect(index) => self.client_state.follow_mut(client_state().party()).booking.selected = Some(index),
            PartyInput::BookingPage(page) => self.client_state.follow_mut(client_state().party()).booking.page = page,
            PartyInput::BookingWhisper => {
                let booking = &self.client_state.follow(client_state().party()).booking;
                if let Some(name) = booking.selected.and_then(|index| booking.results.get(index)).map(|entry| entry.name.clone()) {
                    self.open_whisper_window(&name, 0);
                }
            }
            PartyInput::OpenBookingHelp => {
                if !self.interface.is_window_with_class_open(WindowClass::PartyBookingHelp) {
                    let title = self.msg_text(1716);
                    self.interface.open_window(BookingHelpWindow { title });
                }
            }
            PartyInput::CloseBookingHelp => self.interface.close_window_with_class(WindowClass::PartyBookingHelp),
            PartyInput::ToggleRecruitJob(code) => {
                let jobs = &mut self.client_state.follow_mut(client_state().party()).booking.recruit_jobs;
                match jobs.iter().position(|job| *job == code) {
                    Some(index) => {
                        jobs.remove(index);
                    }
                    None => jobs.push(code),
                }
            }
            PartyInput::RecruitOk => {
                // 0x5DACA0 case 0xB0: jobs 1..6 (1768 / 1769), digits (1770), 1..cap (2601).
                let party = self.client_state.follow(client_state().party());
                let jobs = party.booking.recruit_jobs.clone();
                let text = party.recruit_level.trim().to_owned();
                let [region, map, _] = party.booking.recruit;
                if jobs.is_empty() {
                    return self.booking_box(1768);
                }
                if jobs.len() > 6 {
                    let text = fill(&self.msg_text(1769), &[&jobs.len().to_string()]);
                    return self.interface.open_window(ErrorWindow::new(text));
                }
                if text.is_empty() || !text.chars().all(|ch| ch.is_ascii_digit()) {
                    return self.booking_box(1770);
                }
                let level: u32 = text.parse().unwrap_or(0);
                if !(1..=u32::from(maximum_level())).contains(&level) {
                    let text = fill(&self.msg_text(2601), &[&maximum_level().to_string()]);
                    return self.interface.open_window(ErrorWindow::new(text));
                }
                let Some(lua_region) = data().recruit_regions().nth(region).map(|(index, _)| index) else {
                    return;
                };
                let map_id = ((lua_region as u16) << 8) | map as u16;
                // A registration that is already shown (A4 open) is not sent again.
                if !self.interface.is_window_with_class_open(WindowClass::PartyBooking) {
                    let _ = self.networking_system.register_party_booking(level as u16, map_id, job_slots(&jobs));
                }
            }
            PartyInput::CancelBooking => {
                let _ = self.networking_system.delete_party_booking();
                self.interface.close_window_with_class(WindowClass::PartyBookingEdit);
            }
            PartyInput::OpenBookingEdit => {
                if !self.interface.is_window_with_class_open(WindowClass::PartyBookingEdit) {
                    let title = String::from("Job List");
                    let labels = self.job_labels();
                    self.interface.open_window(BookingEditWindow { title, labels });
                }
            }
            PartyInput::ToggleEditJob(index) => {
                let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
                booking.edit_jobs[index] = !booking.edit_jobs[index];
            }
            PartyInput::EditOk => {
                // 0x5D6660 case 0xB0: the checked jobs, the others -1; none checked -> 1767.
                let booking = &self.client_state.follow(client_state().party()).booking;
                let Some(own) = booking.own.as_ref() else { return };
                let mut jobs = [NO_JOB; 6];
                for (slot, (code, checked)) in jobs.iter_mut().zip(own.jobs.iter().zip(booking.edit_jobs)) {
                    if checked && *code != NO_JOB {
                        *slot = *code;
                    }
                }
                if jobs.iter().all(|job| *job == NO_JOB) {
                    return self.booking_box(1767);
                }
                let _ = self.networking_system.update_party_booking(jobs);
                self.interface.close_window_with_class(WindowClass::PartyBookingEdit);
            }
            PartyInput::CloseBookingEdit => self.interface.close_window_with_class(WindowClass::PartyBookingEdit),
            PartyInput::BookingRegister { level, map_id, jobs } => {
                let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
                booking.recruit_jobs = jobs.iter().copied().filter(|job| *job != NO_JOB).collect();
                booking.pending = Some((level, map_id));
                let _ = self.networking_system.register_party_booking(level, map_id, jobs);
            }
            PartyInput::BookingQuery { level, map_id, job } => {
                self.client_state.follow_mut(client_state().party()).booking.criteria = Some((level, map_id, job));
                let _ = self.networking_system.search_party_booking(level, map_id, job, 0, 10);
            }
            PartyInput::BookingUpdate { jobs } => {
                let _ = self.networking_system.update_party_booking(jobs);
            }
            _ => {}
        }
    }

    /// The level and map id of the open recruitment window (A8), for 0x0803.
    fn recruit_request(&self) -> Option<(u16, u16)> {
        let party = self.client_state.follow(client_state().party());
        if let Some(pending) = party.booking.pending {
            return Some(pending);
        }
        let level = party.recruit_level.trim().parse().ok()?;
        let [region, map, _] = party.booking.recruit;
        let lua_region = data().recruit_regions().nth(region)?.0;
        Some((level, ((lua_region as u16) << 8) | map as u16))
    }

    /// Booking packets 0x0803 .. 0x080B.
    pub(crate) fn handle_booking_event(&mut self, event: PartyEvent) {
        match event {
            // 0x7CE2E0: 0 -> A4 always; with A8 open it takes the A8 data (0x5E57E0) and A8 closes; 2 -> 1941; else
            // 1826.
            PartyEvent::BookingRegisterResult(packet) => match packet.result {
                0 => {
                    let recruit_open = self.interface.is_window_with_class_open(WindowClass::PartyRecruit);
                    let request = self.recruit_request().filter(|_| recruit_open || self.client_state.follow(client_state().party()).booking.pending.is_some());
                    let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
                    booking.pending = None;
                    // Without A8 the window keeps the last booking globals ([0x1139438]..).
                    let (level, map_id) = request.or(booking.own.as_ref().map(|own| (own.level, own.map_id))).unwrap_or((0, 0));
                    let jobs = job_slots(&booking.recruit_jobs);
                    booking.edit_jobs = jobs.map(|job| job != NO_JOB);
                    let kind = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |time| time.subsec_nanos() as usize % 5);
                    booking.own = Some(OwnBooking {
                        level,
                        map_id,
                        jobs,
                        since: std::time::Instant::now(),
                        kind,
                    });
                    self.interface.close_window_with_class(WindowClass::PartyRecruit);
                    self.open_own_booking();
                }
                2 => self.booking_box(1941),
                _ => self.booking_box(1826),
            },
            // 0x7CE3A0: an open list window takes the results; none -> 1827.
            PartyEvent::BookingSearchResult(packet) => {
                let open = self.interface.is_window_with_class_open(WindowClass::PartyBookingList);
                let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
                booking.searched = true;
                if !open {
                    return;
                }
                if packet.entries.is_empty() {
                    return self.booking_box(1827);
                }
                booking.results = packet.entries;
                booking.more = packet.more_results != 0;
                booking.page = 0;
                booking.selected = None;
            }
            // 0x7CE240: 0 / 1 close A4; 2 -> 1828; 3 -> 1829 and close.
            PartyEvent::BookingDeleteResult(packet) => match packet.result {
                0 | 1 => self.close_own_booking(),
                2 => self.booking_box(1828),
                3 => {
                    self.booking_box(1829);
                    self.close_own_booking();
                }
                _ => {}
            },
            // 0x7CE4C0 -> 0x6714D0.
            PartyEvent::BookingInsert(packet) => {
                let open = self.interface.is_window_with_class_open(WindowClass::PartyBookingList);
                let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
                let (level, map_id, job) = booking.criteria.unwrap_or((0, 0, NO_JOB));
                let matching = matches(&packet.entry, level, map_id, job);
                if open {
                    if matching {
                        booking.results.insert(0, packet.entry);
                    }
                    return;
                }
                if (!booking.searched || matching) && booking.notice {
                    // party_alarm.wav, then msgstringtable 1753 in 0xFFFF00 (cyan), category 1.
                    let sound = self.audio_engine.load("party_alarm.wav");
                    self.audio_engine.play_sound_effect(sound);
                    let text = self.msg_text(1753);
                    self.talk_line(text, CYAN, ChatChannel::Normal, 0x0809);
                }
            }
            // 0x7CE510 -> 0x671F40.
            PartyEvent::BookingUpdate(packet) => {
                let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
                if let Some(entry) = booking.results.iter_mut().find(|entry| entry.index == packet.index) {
                    entry.jobs = packet.jobs;
                }
            }
            // 0x7CE480 -> 0x670B50.
            PartyEvent::BookingDelete(packet) => {
                let booking = &mut self.client_state.follow_mut(client_state().party()).booking;
                booking.results.retain(|entry| entry.index != packet.index);
            }
            _ => {}
        }
    }

    fn close_own_booking(&mut self) {
        self.client_state.follow_mut(client_state().party()).booking.own = None;
        self.interface.close_window_with_class(WindowClass::PartyBooking);
        self.interface.close_window_with_class(WindowClass::PartyBookingEdit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_codes_and_labels() {
        assert_eq!(group_codes(1), 1..5);
        assert_eq!(group_codes(2).len(), 6);
        assert_eq!(group_codes(3).len(), 13);
        assert_eq!(group_codes(8), 56..64);
        assert_eq!(job_label(1), 1712);
        assert_eq!(job_label(4), 1715);
        assert_eq!(job_label(5), 1629);
        assert_eq!(job_label(63), 1687);
    }

    #[test]
    fn texts() {
        assert_eq!(level_range(5, 200), "05~20");
        assert_eq!(level_range(195, 200), "195~200");
        assert_eq!(search_title("Searching - ", 0, None, None), "Searching - ");
        assert_eq!(
            search_title("Searching - ", 50, Some("Prontera prt_fild08"), Some("Knight")),
            "Searching -  Level: 50 Map: Prontera prt_fild08 Job: Knight"
        );
        let jobs = [1, 5, NO_JOB, NO_JOB, NO_JOB, NO_JOB];
        assert_eq!(jobs_text(&jobs, |code| job_label(code).to_string()), "1712,1629");
    }
}
