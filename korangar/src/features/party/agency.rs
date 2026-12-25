//! The Adventurer's Agency web API (kro_c1.exe 0x8B21D0: endpoints add, list, search, del, get, change, info under the
//! `AssistAddr` base; request builders 0x8B51C0.. send `WorldName`, `AuthToken` and `AID` as multipart form fields).
//! rAthena serves it from its web server (`src/web/partybooking_controller.cpp`): every route answers
//! `{ "Type": 1, ["totalPage": n,] ["data": ...] }` or "Error".
//!
//! Requests run on a thread each; [`take_replies`] hands the answers to the frame loop.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::time::Duration;

use korangar_networking::{MessageColor, PartyEvent};
use ragnarok_packets::{AccountId, CharacterId};

use super::PartyInput;
use super::network::{RED, fill};
use super::state::JoinRequest;
use super::windows::{AgencyWindow, ApplyWindow, JoinRequestWindow, RegisterWindow};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_player};

/// One recruitment of the agency (`to_json` of rAthena).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgencyEntry {
    pub account_id: u32,
    pub character_id: u32,
    pub name: String,
    /// Tank, healer, dealer, support (the order of the role toggles).
    pub roles: [bool; 4],
    pub minimum_level: u16,
    pub maximum_level: u16,
    pub memo: String,
    /// 0 entire, 1 quest, 2 field, 3 dungeon, 4 memorial dungeon, 5 paradise, 6 other.
    pub purpose: u8,
}

/// What a request was for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgencyRoute {
    Add,
    Delete,
    /// The own recruitment.
    Get,
    /// The recruitment of one leader, for the join request of UIApplyForPartyWnd.
    Info,
    List,
    Search,
}

impl AgencyRoute {
    fn path(&self) -> &'static str {
        match self {
            AgencyRoute::Add => "/party/add",
            AgencyRoute::Delete => "/party/del",
            AgencyRoute::Get => "/party/get",
            AgencyRoute::Info => "/party/info",
            AgencyRoute::List => "/party/list",
            AgencyRoute::Search => "/party/search",
        }
    }
}

/// What came back: no HTTP answer, a body that is not JSON with a `Type`, or its `Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgencyAnswer {
    Failed,
    Unparsed,
    Type(i64),
}

#[derive(Debug)]
pub struct AgencyReply {
    pub route: AgencyRoute,
    pub answer: AgencyAnswer,
    /// `None`: no answer or not `Type` 1.
    pub entries: Option<Vec<AgencyEntry>>,
}

/// The `Type` of an answer body.
pub fn answer(body: Option<&str>) -> AgencyAnswer {
    match body {
        None => AgencyAnswer::Failed,
        Some(body) => match Json::parse(body).and_then(|value| value.get("Type")?.number()) {
            Some(kind) => AgencyAnswer::Type(kind as i64),
            None => AgencyAnswer::Unparsed,
        },
    }
}

/// The `/party/del` answer (0x8B44F0): no answer or `Type` 2 / 3 -> msgstringtable 3507 (red) for an own delete; an
/// unparsed body nothing; else 3459 (accepted colour) for an own delete, and the recruitment is gone (`true`).
pub fn delete_outcome(answer: AgencyAnswer, own: bool) -> (Option<(u32, bool)>, bool) {
    match answer {
        AgencyAnswer::Failed | AgencyAnswer::Type(2 | 3) => (own.then_some((3507, true)), false),
        AgencyAnswer::Unparsed => (None, false),
        AgencyAnswer::Type(_) => (own.then_some((3459, false)), true),
    }
}

static REPLIES: Mutex<Vec<AgencyReply>> = Mutex::new(Vec::new());

/// Answers received since the last call.
pub fn take_replies() -> Vec<AgencyReply> {
    REPLIES.lock().map(|mut replies| std::mem::take(&mut *replies)).unwrap_or_default()
}

/// Posts `fields` to `route` of `base` ("host:port") on a thread.
pub fn post(base: String, route: AgencyRoute, fields: Vec<(&'static str, String)>) {
    std::thread::spawn(move || {
        let body = request(&base, route.path(), &fields);
        let answer = answer(body.as_deref());
        let entries = body.and_then(|body| parse_reply(&body));
        if let Ok(mut replies) = REPLIES.lock() {
            replies.push(AgencyReply { route, answer, entries });
        }
    });
}

pub(crate) fn request(base: &str, path: &str, fields: &[(&'static str, String)]) -> Option<String> {
    const BOUNDARY: &str = "----korangarAgencyBoundary";
    let mut body = String::new();
    for (name, value) in fields {
        body.push_str(&format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"));
    }
    body.push_str(&format!("--{BOUNDARY}--\r\n"));
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: {base}\r\nContent-Type: multipart/form-data; boundary={BOUNDARY}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );

    let address = base.to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(3)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(body.as_bytes()).ok()?;
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    let response = String::from_utf8_lossy(&response);
    let (status, rest) = response.split_once("\r\n")?;
    if !status.contains(" 200 ") {
        return None;
    }
    Some(rest.split_once("\r\n\r\n")?.1.to_owned())
}

/// The entries of an answer (`data` as an object or an array; none for `{ "Type": 1 }`).
pub fn parse_reply(body: &str) -> Option<Vec<AgencyEntry>> {
    let value = Json::parse(body)?;
    if value.get("Type")?.number()? != 1.0 {
        return None;
    }
    let entries = match value.get("data") {
        None => Vec::new(),
        Some(Json::Array(items)) => items.iter().filter_map(entry).collect(),
        Some(object) => entry(object).into_iter().collect(),
    };
    Some(entries)
}

fn entry(value: &Json) -> Option<AgencyEntry> {
    let number = |key: &str| value.get(key).and_then(Json::number).unwrap_or(0.0);
    let text = |key: &str| value.get(key).and_then(Json::text).unwrap_or_default().to_owned();
    Some(AgencyEntry {
        account_id: value.get("AID")?.number()? as u32,
        character_id: number("GID") as u32,
        name: text("CharName"),
        roles: [number("Tanker") != 0.0, number("Healer") != 0.0, number("Dealer") != 0.0, number("Assist") != 0.0],
        minimum_level: number("MinLV") as u16,
        maximum_level: number("MaxLV") as u16,
        memo: text("Memo"),
        purpose: number("Type") as u8,
    })
}

/// A minimal JSON value (the agency answers only).
#[derive(Debug, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub(crate) fn parse(text: &str) -> Option<Json> {
        let mut parser = Parser {
            chars: text.chars().collect(),
            position: 0,
        };
        parser.value()
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    pub(crate) fn number(&self) -> Option<f64> {
        match self {
            Json::Number(number) => Some(*number),
            Json::Bool(value) => Some(f64::from(u8::from(*value))),
            _ => None,
        }
    }

    pub(crate) fn text(&self) -> Option<&str> {
        match self {
            Json::Text(text) => Some(text),
            _ => None,
        }
    }
}

struct Parser {
    chars: Vec<char>,
    position: usize,
}

impl Parser {
    fn skip(&mut self) {
        while self.chars.get(self.position).is_some_and(|ch| ch.is_whitespace()) {
            self.position += 1;
        }
    }

    fn eat(&mut self, expected: char) -> Option<()> {
        self.skip();
        (self.chars.get(self.position) == Some(&expected)).then(|| self.position += 1)
    }

    fn value(&mut self) -> Option<Json> {
        self.skip();
        match *self.chars.get(self.position)? {
            '{' => {
                self.position += 1;
                let mut fields = Vec::new();
                if self.eat('}').is_some() {
                    return Some(Json::Object(fields));
                }
                loop {
                    self.skip();
                    let Json::Text(key) = self.value()? else { return None };
                    self.eat(':')?;
                    fields.push((key, self.value()?));
                    if self.eat(',').is_none() {
                        self.eat('}')?;
                        return Some(Json::Object(fields));
                    }
                }
            }
            '[' => {
                self.position += 1;
                let mut items = Vec::new();
                if self.eat(']').is_some() {
                    return Some(Json::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    if self.eat(',').is_none() {
                        self.eat(']')?;
                        return Some(Json::Array(items));
                    }
                }
            }
            '"' => {
                self.position += 1;
                let mut text = String::new();
                loop {
                    let ch = *self.chars.get(self.position)?;
                    self.position += 1;
                    match ch {
                        '"' => return Some(Json::Text(text)),
                        '\\' => {
                            let escaped = *self.chars.get(self.position)?;
                            self.position += 1;
                            match escaped {
                                'n' => text.push('\n'),
                                'r' => text.push('\r'),
                                't' => text.push('\t'),
                                'u' => {
                                    let code: String = self.chars.get(self.position..self.position + 4)?.iter().collect();
                                    self.position += 4;
                                    text.push(char::from_u32(u32::from_str_radix(&code, 16).ok()?).unwrap_or('?'));
                                }
                                other => text.push(other),
                            }
                        }
                        other => text.push(other),
                    }
                }
            }
            't' | 'f' | 'n' => {
                let rest: String = self.chars[self.position..].iter().take(5).collect();
                for (word, value) in [("true", Json::Bool(true)), ("false", Json::Bool(false)), ("null", Json::Null)] {
                    if rest.starts_with(word) {
                        self.position += word.len();
                        return Some(value);
                    }
                }
                None
            }
            _ => {
                let start = self.position;
                while self
                    .chars
                    .get(self.position)
                    .is_some_and(|ch| ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.' | 'e' | 'E'))
                {
                    self.position += 1;
                }
                let number: String = self.chars[start..self.position].iter().collect();
                number.parse().ok().map(Json::Number)
            }
        }
    }
}

/// Purposes 0..6: entire, quest, field, dungeon, memorial dungeon, paradise, other.
const PURPOSES: [u32; 7] = [3377, 3360, 3361, 3362, 3363, 3364, 3365];

/// Rows of the board list (btn_list at (1, 73 + 24 i)).
pub const PAGE_ROWS: usize = 10;

impl Client {
    /// `AssistAddr` of the original; here the web server next to the login server (rAthena `web_port` 8888), or
    /// `KORANGAR_ASSIST_ADDR` ("host:port").
    fn agency_base(&self) -> Option<String> {
        if let Ok(address) = std::env::var("KORANGAR_ASSIST_ADDR") {
            return Some(address);
        }
        self.saved_login_server_address.map(|address| format!("{}:8888", address.ip()))
    }

    /// `AuthToken`, `AID` and `WorldName` (0xD3F944 / 0xD3F7BC) plus `fields`.
    fn agency_post(&self, route: AgencyRoute, mut fields: Vec<(&'static str, String)>) {
        let Some((base, token, account_id, world)) = self.agency_identity() else {
            return;
        };
        fields.insert(0, ("AuthToken", token));
        fields.insert(1, ("AID", account_id.to_string()));
        fields.insert(2, ("WorldName", world));
        post(base, route, fields);
    }

    /// The `AssistAddr` base, `AuthToken`, AID and `WorldName` of the web requests.
    pub(crate) fn agency_identity(&self) -> Option<(String, String, u32, String)> {
        let (base, login) = (self.agency_base()?, self.saved_login_data.as_ref()?);
        let token = login.auth_token.0.iter().take_while(|byte| **byte != 0).map(|byte| *byte as char).collect::<String>();
        let world = self.saved_character_server.as_ref().map(|server| server.server_name.clone()).unwrap_or_default();
        Some((base, token, login.account_id.0, world))
    }

    fn own_base_level(&self) -> u16 {
        self.client_state.try_follow(this_player()).map_or(1, |player| player.base_level as u16)
    }

    /// Defaults of the board (btn_initialize 0x163 at 0xA3273B): level - 5 (at least 1) .. level + 5, purpose 0, roles
    /// off, no search text.
    fn reset_agency_filters(&mut self) {
        let level = self.own_base_level();
        let party = self.client_state.follow_mut(client_state().party());
        party.agency_minimum = level.saturating_sub(5).max(1).to_string();
        party.agency_maximum = (level + 5).to_string();
        party.agency_search.clear();
        party.agency.purpose = 0;
        party.agency.roles = [false; 4];
        party.agency.searching = false;
    }

    fn agency_list(&mut self) {
        let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
        agency.page = 1;
        agency.searching = false;
        self.agency_post(AgencyRoute::List, Vec::new());
    }

    fn agency_texts(&self, ids: &[u32]) -> Vec<String> {
        ids.iter().map(|id| self.msg_text(*id)).collect()
    }

    fn open_register(&mut self) {
        self.interface.close_window_with_class(WindowClass::PartyApply);
        self.interface.close_window_with_class(WindowClass::PartyRegister);
        let level = self.own_base_level();
        let party = self.client_state.follow_mut(client_state().party());
        let edit = party.agency.own.is_some();
        match party.agency.own.clone() {
            // 0xA33DE0: the own recruitment fills the window.
            Some(own) => {
                party.register_minimum = own.minimum_level.to_string();
                party.register_maximum = own.maximum_level.to_string();
                party.register_memo = own.memo;
                party.agency.register_purpose = own.purpose;
                party.agency.register_roles = own.roles;
            }
            None => {
                party.register_minimum = level.saturating_sub(5).max(1).to_string();
                party.register_maximum = (level + 5).to_string();
                party.register_memo.clear();
                party.agency.register_purpose = 0;
                party.agency.register_roles = [false; 4];
            }
        }
        let name = self.client_state.follow(client_state().player_name()).clone();
        let mut texts = self.agency_texts(&[3356, 3415, 408, 3369, 504, 3359, if edit { 3376 } else { 3371 }, 3370, 3045]);
        texts.push(name);
        texts.extend(self.agency_texts(&PURPOSES));
        self.interface.open_window(RegisterWindow { texts, edit });
    }

    fn open_join_request(&mut self) {
        if self.interface.is_window_with_class_open(WindowClass::PartyJoinRequest) {
            return;
        }
        // 0xA2E960: queued requests of accounts blocked meanwhile are dropped.
        let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
        while agency.requests.first().is_some_and(|request| agency.blocked.contains(&request.account_id)) {
            agency.requests.remove(0);
        }
        let Some(request) = agency.requests.first().cloned() else {
            return;
        };
        let message = fill(&self.msg_text(3378).replace("% s", "%s"), &[&request.name]);
        let texts = vec![message, self.msg_text(3489), self.msg_text(3490), self.msg_text(3518), self.msg_text(3505)];
        self.client_state.follow_mut(client_state().party()).agency.block = false;
        self.interface.open_window(JoinRequestWindow {
            texts,
            job: request.job,
            level: request.level,
        });
    }

    /// Handles the agency events of [`PartyInput`].
    pub(crate) fn handle_agency_input(&mut self, event: PartyInput) {
        match event {
            PartyInput::ToggleAgency => {
                if self.interface.is_window_with_class_open(WindowClass::PartyAgency) {
                    return self.interface.close_window_with_class(WindowClass::PartyAgency);
                }
                self.reset_agency_filters();
                let mut texts = self.agency_texts(&[3504, 3377, 3360, 3361, 3362, 3363, 3364, 3365, 3420, 3491, 3444, 3508]);
                texts.extend(self.agency_texts(&[3419, 3366, 3367, 3357, 3045, 3375]));
                self.interface.open_window(AgencyWindow { texts });
                self.agency_post(AgencyRoute::Get, Vec::new());
                self.agency_list();
            }
            PartyInput::CloseAgency => self.interface.close_window_with_class(WindowClass::PartyAgency),
            PartyInput::AgencyRole(index) => {
                let roles = &mut self.client_state.follow_mut(client_state().party()).agency.roles;
                roles[index] = !roles[index];
            }
            PartyInput::AgencySearch => {
                let level = self.own_base_level();
                let party = self.client_state.follow_mut(client_state().party());
                // Invalid levels are written back as the defaults ("%d" at 0xA32969).
                let minimum = party.agency_minimum.trim().parse::<u16>().unwrap_or_else(|_| level.saturating_sub(5).max(1));
                let maximum = party.agency_maximum.trim().parse::<u16>().unwrap_or(level + 5);
                party.agency_minimum = minimum.to_string();
                party.agency_maximum = maximum.to_string();
                party.agency.page = 1;
                party.agency.searching = true;
                let mut fields = vec![("MinLV", minimum.to_string()), ("MaxLV", maximum.to_string())];
                if party.agency.purpose != 0 {
                    fields.push(("Type", party.agency.purpose.to_string()));
                }
                for (role, name) in party.agency.roles.iter().zip(["Tanker", "Healer", "Dealer", "Assist"]) {
                    if *role {
                        fields.push((name, String::from("1")));
                    }
                }
                let memo = party.agency_search.trim().to_owned();
                if !memo.is_empty() {
                    fields.push(("Memo", memo));
                }
                self.agency_post(AgencyRoute::Search, fields);
            }
            PartyInput::AgencyReset => self.reset_agency_filters(),
            PartyInput::AgencyRefresh => self.agency_list(),
            PartyInput::AgencyPage(page) => self.client_state.follow_mut(client_state().party()).agency.page = page,
            PartyInput::AgencyRow(row) => {
                let own = self.own_account_id();
                let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                let Some(entry) = agency.entries.get((agency.page.max(1) - 1) * PAGE_ROWS + row).cloned() else {
                    return;
                };
                match entry.account_id == own {
                    true => {
                        agency.own = Some(entry);
                        self.open_register();
                    }
                    false => {
                        agency.apply = Some(entry);
                        self.interface.close_window_with_class(WindowClass::PartyRegister);
                        self.interface.close_window_with_class(WindowClass::PartyApply);
                        let mut texts = self.agency_texts(&[3368, 3415, 408, 3369, 504, 3359, 3374, 3373, 3045, 3370]);
                        texts.extend(self.agency_texts(&PURPOSES));
                        self.interface.open_window(ApplyWindow { texts });
                    }
                }
            }
            PartyInput::OpenRegister => self.open_register(),
            PartyInput::CloseRegister => self.interface.close_window_with_class(WindowClass::PartyRegister),
            PartyInput::AgencyStop => {
                // 0x8B4830: mgr [+8] = the own account.
                let own = self.own_account_id();
                self.client_state.follow_mut(client_state().party()).agency.deleting = Some(own);
                self.agency_post(AgencyRoute::Delete, Vec::new());
            }
            PartyInput::RegisterRole(index) => {
                let roles = &mut self.client_state.follow_mut(client_state().party()).agency.register_roles;
                roles[index] = !roles[index];
            }
            PartyInput::AgencyRegister => {
                let own = self.own_account_id();
                let name = self.client_state.follow(client_state().player_name()).clone();
                let party = self.client_state.follow(client_state().party());
                let character_id = party.member(own).map_or(0, |member| member.character_id);
                let (Ok(minimum), Ok(maximum)) = (party.register_minimum.trim().parse::<u16>(), party.register_maximum.trim().parse::<u16>())
                else {
                    return;
                };
                let roles = party.agency.register_roles;
                let flag = |on: bool| String::from(if on { "1" } else { "0" });
                let fields = vec![
                    ("GID", character_id.to_string()),
                    ("CharName", name),
                    ("Type", party.agency.register_purpose.to_string()),
                    ("Assist", flag(roles[3])),
                    ("Dealer", flag(roles[2])),
                    ("Healer", flag(roles[1])),
                    ("Tanker", flag(roles[0])),
                    ("MinLV", minimum.to_string()),
                    ("MaxLV", maximum.to_string()),
                    ("Memo", party.register_memo.trim().to_owned()),
                ];
                self.agency_post(AgencyRoute::Add, fields);
            }
            PartyInput::CloseApply => self.interface.close_window_with_class(WindowClass::PartyApply),
            PartyInput::ApplyWhisper => {
                if let Some(name) = self.client_state.follow(client_state().party()).agency.apply.as_ref().map(|entry| entry.name.clone()) {
                    self.open_whisper_window(&name, 0);
                }
            }
            PartyInput::ApplyJoin => {
                // 0x8B37F0: `/party/info` of the leader, then 0x0AE6 with its character id.
                let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                let Some(account_id) = agency.apply.as_ref().map(|entry| entry.account_id) else { return };
                agency.joining = Some(account_id);
                self.agency_post(AgencyRoute::Info, vec![("QueryAID", account_id.to_string())]);
            }
            PartyInput::JoinAnswer { accept } => {
                let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                if agency.requests.is_empty() {
                    return;
                }
                let request = agency.requests.remove(0);
                // 0xA338EE: Refuse with the checkbox appends the account to the block list (std::list insert 0x625AC0).
                if agency.block && !accept {
                    agency.blocked.push(request.account_id);
                }
                self.interface.close_window_with_class(WindowClass::PartyJoinRequest);
                let _ = self
                    .networking_system
                    .answer_party_join(CharacterId(request.character_id), AccountId(request.account_id), accept);
                self.open_join_request();
            }
            PartyInput::ToggleJoinBlock => {
                let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                agency.block = !agency.block;
            }
            _ => {}
        }
    }

    /// Answers of the web API (called every frame).
    pub(crate) fn poll_agency(&mut self) {
        for reply in take_replies() {
            #[cfg(feature = "mcp")]
            if let Some(mcp) = self.mcp.as_ref() {
                mcp.push_event(
                    "agency_reply",
                    serde_json::json!({ "route": format!("{:?}", reply.route), "ok": reply.entries.is_some(),
                        "count": reply.entries.as_ref().map_or(0, Vec::len) }),
                );
            }
            if reply.route == AgencyRoute::Delete {
                let own = self.own_account_id();
                let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                let deleting = agency.deleting.take();
                let (line, gone) = delete_outcome(reply.answer, deleting == Some(own));
                if gone {
                    agency.own = None;
                }
                if let Some((id, red)) = line {
                    let text = self.msg_text(id);
                    self.talk_line(text, if red { RED } else { ACCEPTED }, ChatChannel::Normal, 0x0AFA);
                }
                if gone && self.interface.is_window_with_class_open(WindowClass::PartyAgency) {
                    self.agency_list();
                }
                continue;
            }
            let Some(entries) = reply.entries else { continue };
            match reply.route {
                AgencyRoute::List | AgencyRoute::Search => {
                    let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                    agency.entries = entries;
                    agency.page = agency.page.clamp(1, agency.entries.len().div_ceil(PAGE_ROWS).max(1));
                }
                AgencyRoute::Get => self.client_state.follow_mut(client_state().party()).agency.own = entries.into_iter().next(),
                AgencyRoute::Add => {
                    self.interface.close_window_with_class(WindowClass::PartyRegister);
                    self.agency_post(AgencyRoute::Get, Vec::new());
                    self.agency_list();
                }
                AgencyRoute::Delete => {}

                AgencyRoute::Info => {
                    let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                    let Some(account_id) = agency.joining.take() else { continue };
                    if let Some(entry) = entries.iter().find(|entry| entry.account_id == account_id) {
                        let _ = self
                            .networking_system
                            .request_party_join(CharacterId(entry.character_id), AccountId(entry.account_id));
                    }
                }
            }
        }
    }

    /// 0x0AE7 and 0x0AFA.
    pub(crate) fn handle_agency_event(&mut self, event: PartyEvent) {
        match event {
            // UIRequestJoinPartyMgr 0xA320C0: a blocked account is dropped without an answer; one window at a time.
            PartyEvent::JoinRequested(packet) => {
                let agency = &mut self.client_state.follow_mut(client_state().party()).agency;
                if agency.blocked.contains(&packet.account_id.0) {
                    return;
                }
                agency.requests.push(JoinRequest {
                    character_id: packet.character_id.0,
                    account_id: packet.account_id.0,
                    name: packet.name,
                    job: packet.job,
                    level: packet.level,
                });
                self.open_join_request();
            }
            // 0x7CE590: category 1 lines (switch table 0x7CE83C); 0 in 0xFFFF64, the rest red.
            PartyEvent::JoinResult(packet) => {
                let own = self.own_account_id();
                let leader = self.client_state.follow(client_state().party()).member(own).is_some_and(|member| member.leader);
                let player = packet.player_name.as_str();
                let party = packet.party_name.as_str();
                let (text, color) = match packet.refused {
                    0 if leader => (fill(&self.msg_text(3501), &[player]), ACCEPTED),
                    0 => (fill(&self.msg_text(3498), &[party]), ACCEPTED),
                    1 if leader => (fill(&self.msg_text(3502), &[player]), RED),
                    1 => (fill(&self.msg_text(3499), &[party]), RED),
                    2 => (self.msg_text(3497), RED),
                    3 => (self.msg_text(3442), RED),
                    4 => (self.msg_text(3496), RED),
                    5 | 6 => (self.msg_text(3492), RED),
                    7 => (fill(&self.msg_text(3500), &[player]), RED),
                    8 => (fill(&self.msg_text(3503), &[player]), RED),
                    9 => (self.msg_text(3494), RED),
                    10 => (self.msg_text(3443), RED),
                    11 => (self.msg_text(3495), RED),
                    12 => (fill(&self.msg_text(608), &[player]), RED),
                    13 => (self.msg_text(1816), RED),
                    _ => return,
                };
                #[cfg(feature = "mcp")]
                if let Some(mcp) = self.mcp.as_ref() {
                    mcp.push_event("party_join_result", serde_json::json!({ "refused": packet.refused, "text": text }));
                }
                self.talk_line(text, color, ChatChannel::Normal, 0x0AFA);
                // 0x7CE5E9: 9 also deletes the own recruitment (0x8B4740, mgr [+8] = the packet's account).
                if packet.refused == 9 {
                    self.client_state.follow_mut(client_state().party()).agency.deleting = Some(packet.account_id.0);
                    self.agency_post(AgencyRoute::Delete, Vec::new());
                }
            }
            _ => {}
        }
    }
}

/// 0xFFFF64 (COLORREF) of an accepted join.
const ACCEPTED: MessageColor = MessageColor::Rgb { red: 100, green: 255, blue: 255 };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rathena_answers() {
        assert_eq!(parse_reply("{ \"Type\": 1 }"), Some(Vec::new()));
        assert_eq!(parse_reply("Error"), None);
        let list = "{ \"Type\": 1, \"totalPage\": 1, \"data\": [{ \"AID\": 2000001, \"GID\": 150001, \"CharName\": \"okbot1\", \
                    \"WorldName\": \"rAthena\", \"Tanker\": 1, \"Healer\": 0, \"Dealer\": 1, \"Assist\": 0, \"MinLV\": 10, \
                    \"MaxLV\": 50, \"Memo\": \"hi \\\"all\\\"\", \"Type\": 3}] }";
        let entries = parse_reply(list).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "okbot1");
        assert_eq!(entries[0].roles, [true, false, true, false]);
        assert_eq!(entries[0].memo, "hi \"all\"");
        assert_eq!((entries[0].minimum_level, entries[0].maximum_level, entries[0].purpose), (10, 50, 3));
        let own = "{ \"Type\": 1, \"data\": { \"AID\": 5, \"GID\": 6, \"CharName\": \"x\", \"MinLV\": 1, \"MaxLV\": 2, \"Type\": 0 } }";
        assert_eq!(parse_reply(own).unwrap()[0].character_id, 6);
    }

    #[test]
    fn delete_answers() {
        assert_eq!(answer(None), AgencyAnswer::Failed);
        assert_eq!(answer(Some("Error")), AgencyAnswer::Unparsed);
        assert_eq!(answer(Some("{ \"Type\": 3 }")), AgencyAnswer::Type(3));
        // 0x8B44F0: own stop -> 3507 red on failure, 3459 on success; a 0x0AFA 9 delete (other account) stays silent.
        assert_eq!(delete_outcome(AgencyAnswer::Failed, true), (Some((3507, true)), false));
        assert_eq!(delete_outcome(AgencyAnswer::Type(2), true), (Some((3507, true)), false));
        assert_eq!(delete_outcome(AgencyAnswer::Unparsed, true), (None, false));
        assert_eq!(delete_outcome(AgencyAnswer::Type(1), true), (Some((3459, false)), true));
        assert_eq!(delete_outcome(AgencyAnswer::Type(1), false), (None, true));
        assert_eq!(delete_outcome(AgencyAnswer::Failed, false), (None, false));
    }
}
