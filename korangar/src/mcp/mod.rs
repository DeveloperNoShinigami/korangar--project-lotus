//! MCP (Model Context Protocol) interface of the Korangar **dev client**.
//!
//! This whole module only exists when Korangar is built with the `mcp` Cargo
//! feature (`cargo build --release --features "debug mcp"`). The default
//! (player) build does not compile any of it and opens no extra ports.
//!
//! # Design
//!
//! - [`server`] runs a small Streamable-HTTP MCP server (HTTP/1.1 + JSON-RPC)
//!   on the loopback interface in its own threads. It never touches game state
//!   directly.
//! - Every tool that needs the game sends an [`Op`] through a channel to the
//!   main thread and waits for the reply. The main loop drains that channel
//!   once per frame in [`Client::mcp_process_commands`](crate::Client) (see
//!   [`game`]) and turns most operations into the same
//!   [`InputEvent`](crate::input::InputEvent)s that the user interface emits
//!   when a player clicks a button, so agents drive the real client logic.
//! - The render/game loop never waits for the MCP server. The only
//!   synchronous work on the main thread is building a state snapshot and, for
//!   screenshots, reading back one rendered frame from the GPU.
//!
//! Environment variables (dev build only):
//! - `KORANGAR_MCP=0` disables the server.
//! - `KORANGAR_MCP_PORT=<port>` changes the preferred port (default 17424).
//! - `KORANGAR_MCP_PORT_STRICT=1` uses exactly that port: no scan of the next
//!   ports, and the client exits with a message when it cannot bind it (several
//!   clients on one machine must never end up on each other's port).
//! - `KORANGAR_MCP_DISCOVERY=<file>` writes the discovery file there instead of
//!   `%LOCALAPPDATA%\Korangar\mcp.json` (one file per client).
//! - `KORANGAR_MCP_WRITE_ROOTS=<dir>;<dir>` adds folders that `kg_screenshot`
//!   may write into (next to the defaults, see [`write_roots`]).
//!
//! While running, the discovery file (`%LOCALAPPDATA%\Korangar\mcp.json` unless
//! overridden) holds the actual URL, and the window title shows the port.

mod efst;
mod events;
mod features;
mod game;
mod server;
mod tools;
mod ui;

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU16, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use korangar_networking::NetworkEvent;
use ragnarok_packets::{EntityId, StatType};
use serde_json::{Value, json};

use self::events::EventLog;
use crate::graphics::{PickerTarget, ScreenPosition};
use crate::world::EntityType;

thread_local! {
    static HOVER_LABEL: std::cell::RefCell<Option<(String, Instant)>> = const { std::cell::RefCell::new(None) };
}

/// The hover name balloon drew this text (called from the draw site; read back as `label` of the hover report).
pub(crate) fn hover_label_drawn(text: &str) {
    HOVER_LABEL.with(|label| *label.borrow_mut() = Some((text.to_owned(), Instant::now())));
}

/// The text the hover name balloon drew in the last 300 ms.
fn hover_label() -> Option<String> {
    HOVER_LABEL.with(|label| label.borrow().clone()).filter(|(_, at)| at.elapsed() < Duration::from_millis(300)).map(|(text, _)| text)
}

/// Preferred port of the Korangar dev client MCP server.
pub const DEFAULT_PORT: u16 = 17424;
/// How many consecutive ports are tried if the preferred one is taken.
const PORT_ATTEMPTS: u16 = 10;
/// An agent counts as connected while it holds a connection open or sent a
/// request within this time.
const CONNECTED_IDLE: Duration = Duration::from_secs(60);
/// Name reported in `initialize`.
pub const SERVER_NAME: &str = "korangar-dev";
/// How many packet problems are kept for `kg_get_state`.
const MAX_PACKET_PROBLEMS: usize = 20;
/// How many emotions are kept for `kg_get_state`.
const MAX_EMOTES: usize = 20;

/// Recent incoming packets the client could not parse (filled by the debug
/// packet callback). An unknown packet makes the client drop the rest of the
/// received data, so these explain "the server stopped answering" situations.
static PACKET_PROBLEMS: Mutex<std::collections::VecDeque<String>> = Mutex::new(std::collections::VecDeque::new());

/// Records an incoming packet that could not be handled.
#[cfg_attr(not(feature = "debug"), allow(dead_code))]
pub fn record_packet_problem(kind: &str, bytes: &[u8]) {
    let header = match bytes {
        [low, high, ..] => format!("0x{:04X}", u16::from_le_bytes([*low, *high])),
        _ => "?".to_owned(),
    };
    let preview: Vec<String> = bytes.iter().take(16).map(|byte| format!("{byte:02X}")).collect();
    let entry = format!("{kind} packet {header}, {} bytes buffered: {}", bytes.len(), preview.join(" "));

    let mut problems = PACKET_PROBLEMS.lock().unwrap();
    if problems.len() >= MAX_PACKET_PROBLEMS {
        problems.pop_front();
    }
    problems.push_back(entry);
}

/// Snapshot of the recorded packet problems.
pub fn packet_problems() -> Vec<String> {
    PACKET_PROBLEMS.lock().unwrap().iter().cloned().collect()
}

/// Incoming packets without a handler that the client stepped over by their length (header -> count, length).
/// Unlike [`PACKET_PROBLEMS`] they cost nothing (the rest of the read is processed), but they show which
/// server packets the client does not act on yet.
static PACKET_SKIPS: Mutex<BTreeMap<u16, (u64, usize)>> = Mutex::new(BTreeMap::new());

/// Records a packet that was skipped by its length.
#[cfg_attr(not(feature = "debug"), allow(dead_code))]
pub fn record_packet_skip(header: u16, length: usize) {
    let mut skips = PACKET_SKIPS.lock().unwrap();
    skips.entry(header).or_insert((0, length)).0 += 1;
}

/// Snapshot of the skipped packets for `kg_get_state.packet_skips`.
pub fn packet_skips() -> Vec<Value> {
    PACKET_SKIPS
        .lock()
        .unwrap()
        .iter()
        .map(|(header, (count, length))| json!({ "header": format!("0x{header:04X}"), "count": count, "length": length }))
        .collect()
}

/// An operation that must run on the main (game) thread.
#[derive(Debug)]
pub enum Op {
    /// Build a snapshot of the game state.
    State { chat_lines: usize, windows: bool, head_probe: Option<u32> },
    /// Fill in the login window and press "Log in".
    Login {
        username: String,
        password: String,
        service: Option<String>,
        auto_select_server: bool,
    },
    /// Pick a character server from the server selection window.
    SelectServer { index: usize },
    /// Create a character in a free slot.
    CreateCharacter {
        slot: usize,
        name: String,
        female: bool,
        doram: bool,
        hair_style: u16,
        hair_color: u16,
    },
    /// Start playing the character in a slot.
    SelectCharacter { slot: usize },
    /// Send a chat line (also used for GM `@commands`).
    Chat { text: String },
    /// Walk to a tile.
    MoveTo { x: u16, y: u16 },
    /// Interact with an entity like a left click would (talk, attack, walk
    /// into a warp). `expect` restricts which entity types are accepted.
    Interact { entity_id: u32, expect: InteractKind },
    /// Pick up a ground item.
    PickUp { entity_id: u32 },
    /// Press the "Next" button of the NPC dialog.
    DialogNext,
    /// Press a choice button of the NPC dialog (1-based), or cancel the menu.
    DialogChoose { option: i8 },
    /// Press the "Close" button of the NPC dialog.
    DialogClose,
    /// Press "Respawn" after dying.
    Respawn,
    /// Log out of the map server (back to the character selection).
    LogOut,
    /// Leave the character selection (back to the login window).
    LogOutCharacter,
    /// Capture the next rendered frame, optionally without the interface.
    Screenshot { hide_interface: bool, annotate: bool },
    /// Equip an inventory item (same request as dragging it into the
    /// equipment window). `position` overrides the item's own slot.
    Equip { item: ItemSelector, position: Option<String> },
    /// Take off an equipped item (same request as dragging it out of the
    /// equipment window).
    Unequip { item: ItemSelector },
    /// List the learned skills (skill tree).
    SkillList,
    /// Spend skill points (same request as the "+" buttons of the skill tree).
    SkillLevelUp { skill_id: u16, points: u16 },
    /// Cast a skill.
    CastSkill {
        skill_id: u16,
        level: Option<u16>,
        target: SkillTarget,
    },
    /// Spend stat points (same request as the "+" buttons of the stats window).
    StatUp { stat: String, amount: u8 },
    /// Bind a skill (id or name) to a hotbar slot (0-based), or clear it (None);
    /// the same path as a drag from the skill tree.
    HotbarSet { slot: u16, skill: Option<String> },
    /// Test hook: the client's active hotbar row changes, the server is not told (no 0x0B22).
    HotbarLocalRow { row: usize },
    /// Show an emotion above the character.
    Emote { emotion: u8 },
    /// Describe the open shop (buy list, sell list, prompt).
    ShopList,
    /// Answer the buy/sell prompt of a shop NPC.
    ShopSelect { buy: bool },
    /// Buy items from the open buy list, as `(item_id, amount)` pairs.
    ShopBuy { items: Vec<(u32, u32)> },
    /// Sell items from the open sell list, as `(inventory index, amount)` pairs.
    ShopSell { items: Vec<(u16, u16)> },
    /// Close the shop windows.
    ShopClose,
    /// Open, close or toggle a window by name (same events as the menu buttons
    /// and keyboard shortcuts).
    Window { window: String, action: WindowAction },
    /// Render a supplied message through the real message window for UI regression captures.
    ShowMessage {
        message: String,
    },
    /// Close the most recently opened or clicked closable window.
    CloseTopWindow,
    /// Show, hide or toggle the whole user interface.
    Interface { visible: Option<bool> },
    /// Read or move the player camera.
    Camera(CameraAction),
    /// Walk into a warp portal (the given one, or the nearest in sight).
    UseWarp { entity_id: Option<u32> },
    /// Click an entity like the mouse would (talk, attack, walk into a warp,
    /// pick up).
    ClickEntity { entity_id: u32 },
    /// Choose a player as the current target (`None` for both clears it).
    TargetPlayer { entity_id: Option<u32>, name: Option<String> },
    /// Move the mouse to a window pixel and click (or only hover), then report
    /// what is under the cursor.
    ClickScreen {
        x: f32,
        y: f32,
        button: ScreenButton,
        double: bool,
    },
    /// Delete the character in a slot (same request as the character
    /// selection's delete button).
    DeleteCharacter { slot: usize },
    /// Exchange the characters of two slots.
    SwitchSlot { from: usize, to: usize },
    /// `kg_window_tree`: what the interface drew (see `tools/window_tree.rs`).
    WindowTree(crate::mcp::tools::window_tree::WindowTreeOp),
    /// `kg_key` / `kg_mouse`: raw input scripts (see `tools/input.rs`).
    Input(crate::mcp::tools::input::InputOp),
    // Operations of the feature slices, one variant per feature (see plan.md section 2.1).
    // @@FEATURE-OPS-BEGIN (generated by work/phase2/tools/wt/regen-registrations.ps1 - do not edit)
    Achievements(crate::mcp::tools::achievements::AchievementsOp),
    Attendance(crate::mcp::tools::attendance::AttendanceOp),
    Bank(crate::mcp::tools::bank::BankOp),
    BgInstanceGm(crate::mcp::tools::bg_instance_gm::BgInstanceGmOp),
    Cart(crate::mcp::tools::cart::CartOp),
    CashShop(crate::mcp::tools::cash_shop::CashShopOp),
    CharServer(crate::mcp::tools::char_server::CharServerOp),
    Talk(crate::mcp::tools::chat::TalkOp),
    Chatroom(crate::mcp::tools::chatroom::ChatroomOp),
    Clan(crate::mcp::tools::clan::ClanOp),
    Combat(crate::mcp::tools::combat::CombatOp),
    CompanionAi(crate::mcp::tools::companion_ai::CompanionAiOp),
    EffectRegistry(crate::mcp::tools::effect_registry::EffectRegistryOp),
    Friends(crate::mcp::tools::friends::FriendsOp),
    Guild(crate::mcp::tools::guild::GuildOp),
    Homunculus(crate::mcp::tools::homunculus::HomunculusOp),
    Items(crate::mcp::tools::items::ItemsOp),
    Mercenary(crate::mcp::tools::mercenary::MercenaryOp),
    Minimap(crate::mcp::tools::minimap::MinimapOp),
    Npc(crate::mcp::tools::npc::NpcOp),
    Options(crate::mcp::tools::options::OptionsOp),
    PacketGaps(crate::mcp::tools::packet_gaps::PacketGapsOp),
    Party(crate::mcp::tools::party::PartyOp),
    Pets(crate::mcp::tools::pets::PetsOp),
    PlayerMenu(crate::mcp::tools::player_menu::PlayerMenuOp),
    Quest(crate::mcp::tools::quest::QuestOp),
    Refine(crate::mcp::tools::refine::RefineOp),
    Reputation(crate::mcp::tools::reputation::ReputationOp),
    Rodex(crate::mcp::tools::rodex::RodexOp),
    Roulette(crate::mcp::tools::roulette::RouletteOp),
    SearchStore(crate::mcp::tools::search_store::SearchStoreOp),
    Status(crate::mcp::tools::status::StatusOp),
    Storage(crate::mcp::tools::storage::StorageOp),
    Stylist(crate::mcp::tools::stylist::StylistOp),
    Trade(crate::mcp::tools::trade::TradeOp),
    Vending(crate::mcp::tools::vending::VendingOp),
    // @@FEATURE-OPS-END
}

/// What [`Op::Window`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Open,
    Close,
    Toggle,
}

/// What [`Op::Camera`] does.
#[derive(Debug, Clone, PartialEq)]
pub enum CameraAction {
    /// Only report the camera.
    Get,
    /// Change the camera distance by this many world units (negative zooms in).
    Zoom(f32),
    /// Turn the camera by this many degrees.
    Rotate(f32),
    /// Turn the camera back to its default angle.
    Reset,
    /// Set the distance and/or angle (degrees) directly.
    Set { distance: Option<f32>, angle: Option<f32> },
    /// Center the camera on another entity (`None`: back on the player).
    Follow(Option<u32>),
    /// Center the camera on the player with this name (kept across map changes, `None`: stop).
    FollowName(Option<String>),
    /// Keep the camera framing all these players (lower-case names; empty: stop).
    Watch(Vec<String>),
}

/// Mouse button of [`Op::ClickScreen`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenButton {
    /// Only move the mouse.
    None,
    Left,
    Right,
}

/// Selects an inventory item. The first given field that matches is used.
#[derive(Debug, Clone, Default)]
pub struct ItemSelector {
    /// Inventory index (`index` in `kg_get_state.inventory`).
    pub index: Option<u16>,
    /// Item id from the item database.
    pub item_id: Option<u32>,
    /// Item name (exact first, then a case-insensitive substring).
    pub name: Option<String>,
    /// Equipment slot name, for unequipping (for example `right_hand`).
    pub slot: Option<String>,
}

/// Where a skill is cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillTarget {
    /// Yourself for self/support skills; attack and ground skills need a target.
    Auto,
    /// The given entity.
    Entity(u32),
    /// A ground tile.
    Ground { x: u16, y: u16 },
    /// Start a channeled skill (on the given entity, or yourself).
    ChannelStart(Option<u32>),
    /// Stop a channeled skill.
    ChannelStop,
}

/// Which entity types an [`Op::Interact`] accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractKind {
    Npc,
    Monster,
}

/// Reply from the main thread.
pub enum MainReply {
    Json(serde_json::Value),
    Image(image::RgbaImage),
}

/// A request from an MCP connection thread to the main thread.
pub struct MainCall {
    pub op: Op,
    pub reply: Sender<Result<MainReply, String>>,
}

/// Connection bookkeeping shared between the server threads and the main
/// thread (for the window title status).
#[derive(Default)]
pub struct McpShared {
    open_connections: AtomicUsize,
    last_activity: Mutex<Option<Instant>>,
    client_name: Mutex<Option<String>>,
    request_count: AtomicU64,
    /// Port the server listens on (shown in the window title).
    port: AtomicU16,
    /// Game events for `kg_events` / `kg_wait_for`.
    events: Mutex<EventLog>,
}

impl McpShared {
    fn touch(&self) {
        *self.last_activity.lock().unwrap() = Some(Instant::now());
        self.request_count.fetch_add(1, Ordering::Relaxed);
    }

    fn is_connected(&self) -> bool {
        self.open_connections.load(Ordering::Relaxed) > 0
            || self
                .last_activity
                .lock()
                .unwrap()
                .is_some_and(|instant| instant.elapsed() < CONNECTED_IDLE)
    }

    /// Status tag shown in the window title.
    pub fn status_tag(&self) -> String {
        let port = self.port.load(Ordering::Relaxed);

        if self.is_connected() {
            let name = self.client_name.lock().unwrap().clone();
            format!("[MCP: connected - {} | port {port}]", name.unwrap_or_else(|| "unknown client".to_owned()))
        } else {
            format!("[MCP: not connected | port {port}]")
        }
    }
}

/// Mirror of the NPC dialog. The dialog window only stores UI elements, so the
/// text and buttons are recorded from the same network events that build it.
#[derive(Default, Debug, Clone)]
pub struct DialogMirror {
    pub npc_id: u32,
    pub text: Vec<String>,
    pub has_next: bool,
    pub has_close: bool,
    pub choices: Vec<String>,
    clear_next: bool,
}

impl DialogMirror {
    fn add_text(&mut self, npc_id: u32, text: &str) {
        self.npc_id = npc_id;
        if self.clear_next {
            self.text.clear();
            self.choices.clear();
            self.has_close = false;
            self.clear_next = false;
        }
        self.text.push(text.to_owned());
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// What an entity is, for event descriptions (looked up before the client
/// handles the network event that removes or changes it).
pub struct EntityInfo {
    pub name: Option<String>,
    pub kind: EntityType,
    pub job_id: u16,
    pub is_own: bool,
}

/// Name, type and ownership of an entity in the list of entities (the first
/// entity is the player's own character).
pub fn lookup_entity(entities: &[crate::world::Entity], entity_id: EntityId) -> Option<EntityInfo> {
    let own_id = entities.first().map(crate::world::Entity::get_entity_id);
    entities.iter().find(|entity| entity.get_entity_id() == entity_id).map(|entity| EntityInfo {
        name: entity.get_details().cloned(),
        kind: entity.get_entity_type(),
        job_id: entity.get_job_id().0,
        is_own: own_id == Some(entity_id),
    })
}

/// A `kg_click_screen` that is being carried out over several frames.
pub struct PendingClick {
    pub reply: Sender<Result<MainReply, String>>,
    pub button: ScreenButton,
    pub double: bool,
    /// Step of the click sequence, see `Client::mcp_click_step`.
    pub step: u8,
    /// Frames to wait before the next step.
    pub wait_frames: u32,
    /// What was under the cursor when the button was pressed.
    pub hover: Option<Value>,
    pub clicked: bool,
    /// Input counters at the start, to report what happened while the click was pending.
    pub diag_start: crate::input::InputDiag,
    /// What the frame that reported the click saw (set by `Client::update_and_render`), `None` if no frame reported one.
    pub press_frame: Option<Value>,
}

/// Everything the dev client keeps for MCP on the main thread.
pub struct McpRuntime {
    receiver: Receiver<MainCall>,
    shared: Arc<McpShared>,
    discovery_path: Option<PathBuf>,
    /// Window title without the MCP status tag.
    base_title: Option<String>,
    /// Last title that was set, to avoid calling `set_title` every frame.
    shown_title: String,
    last_title_check: Option<Instant>,

    // Game-side mirrors that the client does not store in a readable form.
    pub dialog: DialogMirror,
    pub map_name: Option<String>,
    pub last_error: Option<(u64, String)>,
    /// The last few errors (the error window of the client has no class, so this is how
    /// its message is found in `kg_get_state.ui.errors`).
    pub recent_errors: VecDeque<(u64, String)>,
    error_sequence: u64,
    pub auto_select_server: bool,
    pub pending_screenshots: Vec<Sender<Result<MainReply, String>>>,
    /// `show_interface` to restore after a screenshot without interface.
    pub restore_show_interface: Option<bool>,
    /// Set while a character selection request is waiting for the server's
    /// answer. rAthena must receive `CH_SELECT_CHAR` only once per selection
    /// (a quick duplicate crashed the local char-server), so a second
    /// `kg_select_character` is refused until the answer arrives.
    pub character_select_pending: Option<Instant>,
    /// Character stats that the client does not keep in a readable form
    /// (weight, zeny, experience, combat values), from `UpdateStat` events.
    pub stats: BTreeMap<&'static str, i64>,
    /// Active status effects, from the status change packets.
    pub statuses: Vec<StatusMirror>,
    /// Shop id of the last buy/sell prompt.
    pub buy_or_sell_shop: Option<u32>,
    /// Latest emotions seen nearby: (sequence, entity id, emotion).
    pub emotes: VecDeque<(u64, u32, u8)>,
    emote_sequence: u64,
    /// Result of the last buy/sell: (sequence, text).
    pub shop_result: Option<(u64, String)>,
    shop_result_sequence: u64,
    /// Player chosen with `kg_target_player`.
    pub target: Option<u32>,
    /// Entity the camera follows instead of the player (`kg_camera follow`).
    pub follow: Option<u32>,
    /// Lower-case name of the player the camera follows (`kg_follow_entity name`), found again after a map change.
    pub follow_name: Option<String>,
    /// Lower-case names of the players the camera keeps in frame (`kg_watch`).
    pub watch: Vec<String>,
    /// Per pending screenshot: burn the name plates into the image.
    pub pending_annotate: Vec<bool>,
    /// Last base and job level seen in stat updates (for level-up events).
    base_level: Option<i64>,
    job_level: Option<i64>,
    /// What was under the mouse in the last frame: position, picker result,
    /// whether a window was hovered.
    pub last_hover: Option<(ScreenPosition, PickerTarget, bool)>,
    /// The `kg_click_screen` that is in progress.
    pub pending_click: Option<PendingClick>,
    /// Dev-only GPU albedo swatch of the head texture used by the live world frame.
    pub head_probe: Option<u32>,
    /// Frames rendered since start (`kg_get_state.frames`, for frame-rate measurements).
    pub frames: u64,
}

/// One active status effect of an entity.
#[derive(Debug, Clone)]
pub struct StatusMirror {
    pub entity_id: u32,
    pub index: u16,
    pub duration_ms: u32,
    pub remaining_ms: u32,
    pub since: Instant,
}

impl McpRuntime {
    /// Starts the MCP server unless `KORANGAR_MCP=0`. A failure is logged and
    /// never prevents the client from running.
    pub fn start() -> Option<Self> {
        if std::env::var("KORANGAR_MCP").is_ok_and(|value| value.trim() == "0") {
            println!("[mcp] disabled by KORANGAR_MCP=0");
            return None;
        }

        let preferred_port = std::env::var("KORANGAR_MCP_PORT")
            .ok()
            .and_then(|value| value.trim().parse::<u16>().ok())
            .unwrap_or(DEFAULT_PORT);

        let strict = std::env::var("KORANGAR_MCP_PORT_STRICT").is_ok_and(|value| matches!(value.trim(), "1" | "true"));
        let attempts = if strict { 1 } else { PORT_ATTEMPTS };

        let shared = Arc::new(McpShared::default());
        let (sender, receiver) = std::sync::mpsc::channel();

        let port = match server::start(preferred_port, attempts, shared.clone(), sender) {
            Ok(port) => port,
            Err(error) if strict => {
                // Strict mode is used by test harnesses that start several clients: running without the
                // requested port would silently break the test setup, so fail loudly.
                eprintln!("[mcp] KORANGAR_MCP_PORT_STRICT: cannot listen on port {preferred_port}: {error}");
                std::process::exit(3);
            }
            Err(error) => {
                println!("[mcp] failed to start MCP server: {error}");
                return None;
            }
        };
        shared.port.store(port, Ordering::Relaxed);

        let url = format!("http://127.0.0.1:{port}/mcp");
        println!("[mcp] MCP server listening on {url}");

        let discovery_path = write_discovery_file(&url, port);

        Some(Self {
            receiver,
            shared,
            discovery_path,
            base_title: None,
            shown_title: String::new(),
            last_title_check: None,
            dialog: DialogMirror::default(),
            map_name: None,
            last_error: None,
            recent_errors: VecDeque::new(),
            error_sequence: 0,
            auto_select_server: false,
            pending_screenshots: Vec::new(),
            restore_show_interface: None,
            character_select_pending: None,
            stats: BTreeMap::new(),
            statuses: Vec::new(),
            buy_or_sell_shop: None,
            emotes: VecDeque::new(),
            emote_sequence: 0,
            shop_result: None,
            shop_result_sequence: 0,
            target: None,
            follow: None,
            follow_name: None,
            watch: Vec::new(),
            pending_annotate: Vec::new(),
            base_level: None,
            job_level: None,
            last_hover: None,
            pending_click: None,
            head_probe: None,
            frames: 0,
        })
    }

    /// Records a game event for `kg_events`.
    pub fn push_event(&self, kind: &str, data: Value) {
        self.shared.events.lock().unwrap().push(kind, data);
    }

    /// Remembers what the mouse points at in this frame.
    pub fn record_hover(&mut self, position: ScreenPosition, target: PickerTarget, interface_hovered: bool) {
        self.last_hover = Some((position, target, interface_hovered));
    }

    /// Drains all pending calls from the server threads without blocking.
    pub fn take_calls(&mut self) -> Vec<MainCall> {
        self.receiver.try_iter().collect()
    }

    pub fn set_base_title(&mut self, title: String) {
        self.base_title = Some(title);
        self.shown_title.clear();
    }

    /// Returns a new window title if the MCP status changed. Checked at most
    /// twice per second.
    pub fn title_update(&mut self) -> Option<String> {
        let base = self.base_title.as_ref()?;

        if self
            .last_title_check
            .is_some_and(|instant| instant.elapsed() < Duration::from_millis(500))
        {
            return None;
        }
        self.last_title_check = Some(Instant::now());

        let title = format!("{base} {}", self.shared.status_tag());
        if title != self.shown_title {
            self.shown_title = title.clone();
            return Some(title);
        }
        None
    }

    fn record_shop_result(&mut self, text: String) {
        self.shop_result_sequence += 1;
        self.shop_result = Some((self.shop_result_sequence, text));
    }

    /// Stores the stats that the client itself does not keep.
    fn record_stat(&mut self, stat: &StatType) {
        // Level-ups are found by comparing with the last level the server sent.
        let level_up = |previous: &mut Option<i64>, level: u32| {
            let level = i64::from(level);
            let before = previous.replace(level);
            before.filter(|before| level > *before)
        };
        match stat {
            StatType::BaseLevel(level) => {
                if let Some(before) = level_up(&mut self.base_level, *level) {
                    self.push_event("level_up", json!({ "kind": "base", "level": level, "previous": before }));
                }
                return;
            }
            StatType::JobLevel(level) => {
                if let Some(before) = level_up(&mut self.job_level, *level) {
                    self.push_event("level_up", json!({ "kind": "job", "level": level, "previous": before }));
                }
                return;
            }
            StatType::StatPoints(points) => {
                self.push_event("stat_change", json!({ "stat": "stat_points", "value": points }));
                return;
            }
            StatType::SkillPoints(points) => {
                self.push_event("stat_change", json!({ "stat": "skill_points", "value": points }));
                return;
            }
            _ => {}
        }

        let (name, value): (&'static str, i64) = match stat {
            StatType::Weight(value) => ("weight", i64::from(*value)),
            StatType::MaximumWeight(value) => ("max_weight", i64::from(*value)),
            StatType::MovementSpeed(value) => ("movement_speed", i64::from(*value)),
            StatType::Karma(value) => ("karma", i64::from(*value)),
            StatType::Manner(value) => ("manner", i64::from(*value)),
            StatType::Hit(value) => ("hit", i64::from(*value)),
            StatType::Flee1(value) => ("flee", i64::from(*value)),
            StatType::Flee2(value) => ("perfect_dodge", i64::from(*value)),
            StatType::AttackSpeed(value) => ("aspd", i64::from(*value)),
            StatType::Attack1(value) => ("atk", i64::from(*value)),
            StatType::Attack2(value) => ("atk2", i64::from(*value)),
            StatType::Defense1(value) => ("def", i64::from(*value)),
            StatType::Defense2(value) => ("def2", i64::from(*value)),
            StatType::MagicDefense1(value) => ("mdef", i64::from(*value)),
            StatType::MagicDefense2(value) => ("mdef2", i64::from(*value)),
            StatType::Critical(value) => ("critical", i64::from(*value)),
            StatType::MagicAttack1(value) => ("matk_max", i64::from(*value)),
            StatType::MagicAttack2(value) => ("matk_min", i64::from(*value)),
            StatType::Zeny(value) => ("zeny", i64::from(*value)),
            StatType::BaseExperience(value) => ("base_exp", *value as i64),
            StatType::JobExperience(value) => ("job_exp", *value as i64),
            StatType::NextBaseExperience(value) => ("next_base_exp", *value as i64),
            StatType::NextJobExperience(value) => ("next_job_exp", *value as i64),
            StatType::CartInfo(count, weight, max_weight) => {
                self.stats.insert("cart_items", i64::from(*count));
                self.stats.insert("cart_weight", i64::from(*weight));
                self.stats.insert("cart_max_weight", i64::from(*max_weight));
                return;
            }
            _ => return,
        };

        let previous = self.stats.insert(name, value);
        match name {
            "zeny" => self.push_event(
                "stat_change",
                json!({ "stat": "zeny", "value": value, "previous": previous, "change": previous.map(|previous| value - previous) }),
            ),
            "base_exp" | "job_exp" => {
                if let Some(previous) = previous.filter(|previous| value > *previous) {
                    let kind = if name == "base_exp" { "base" } else { "job" };
                    self.push_event("exp_gain", json!({ "kind": kind, "gained": value - previous, "total": value }));
                }
            }
            _ => {}
        }
    }

    fn record_error(&mut self, message: &str) {
        self.error_sequence += 1;
        self.last_error = Some((self.error_sequence, message.to_owned()));
        if self.recent_errors.len() >= 10 {
            self.recent_errors.pop_front();
        }
        self.recent_errors.push_back((self.error_sequence, message.to_owned()));
    }

    /// Observes network events before the client handles them, to mirror
    /// information that is otherwise only stored as UI elements and to record
    /// the event log. `lookup` describes entities (it runs before the client
    /// removes or changes them).
    pub fn observe_network_event(&mut self, event: &NetworkEvent, lookup: &dyn Fn(EntityId) -> Option<EntityInfo>) {
        self.record_event(event, lookup);

        match event {
            NetworkEvent::LoginServerConnectionFailed { message, .. } => self.record_error(&format!("login failed: {message}")),
            NetworkEvent::CharacterServerConnectionFailed { message, .. } => {
                self.record_error(&format!("character server login failed: {message}"))
            }
            NetworkEvent::CharacterSelectionFailed { message, .. } => {
                self.character_select_pending = None;
                self.record_error(&format!("character selection failed: {message}"));
            }
            NetworkEvent::CharacterCreationFailed { message, .. } => self.record_error(&format!("character creation failed: {message}")),
            NetworkEvent::CharacterDeletionFailed { message, .. } => self.record_error(&format!("character deletion failed: {message}")),
            NetworkEvent::CharacterSlotSwitchFailed => self.record_error("character slot switch failed (the character server refused it)"),
            NetworkEvent::CharacterSelected { .. } => {
                self.character_select_pending = None;
                self.map_name = None;
                self.dialog.reset();
                self.stats.clear();
                self.statuses.clear();
                self.buy_or_sell_shop = None;
                self.emotes.clear();
                self.shop_result = None;
                self.target = None;
                self.follow = None;
                self.follow_name = None;
                self.watch.clear();
                self.base_level = None;
                self.job_level = None;
            }
            NetworkEvent::ChangeMap { map_name, .. } => {
                self.map_name = Some(map_name.clone());
                self.dialog.reset();
                // The map server sends the active status effects again after a map change.
                self.statuses.clear();
                self.target = None;
            }
            NetworkEvent::MapServerDisconnected { .. } => {
                self.map_name = None;
                self.dialog.reset();
            }
            NetworkEvent::OpenDialog { text, npc_id } => self.dialog.add_text(npc_id.0, text),
            NetworkEvent::AddNextButton { npc_id } => {
                self.dialog.npc_id = npc_id.0;
                self.dialog.has_next = true;
                self.dialog.clear_next = true;
            }
            NetworkEvent::AddCloseButton { npc_id } => {
                self.dialog.npc_id = npc_id.0;
                self.dialog.has_next = false;
                self.dialog.has_close = true;
            }
            NetworkEvent::AddChoiceButtons { choices, npc_id } => {
                // #314: a menu that follows `next` (or another menu) replaces the old page instead of appending to it.
                if self.dialog.clear_next {
                    self.dialog.text.clear();
                    self.dialog.has_close = false;
                    self.dialog.clear_next = false;
                }
                self.dialog.npc_id = npc_id.0;
                self.dialog.has_next = false;
                self.dialog.choices = choices.clone();
            }
            NetworkEvent::Npc(korangar_networking::NpcEvent::ClearDialog { npc_id }) => {
                self.dialog.npc_id = npc_id.0;
                self.dialog.text.clear();
                self.dialog.choices.clear();
                self.dialog.has_next = false;
                self.dialog.has_close = false;
                self.dialog.clear_next = false;
            }
            NetworkEvent::OpenShop { .. } | NetworkEvent::SellItemList { .. } => self.dialog.reset(),
            NetworkEvent::AskBuyOrSell { shop_id } => {
                self.buy_or_sell_shop = Some(shop_id.0);
                self.dialog.reset();
            }
            NetworkEvent::BuyingCompleted { result } => {
                self.record_shop_result(format!("buy: {result:?}"));
            }
            NetworkEvent::SellingCompleted { result } => {
                self.record_shop_result(format!("sell: {result:?}"));
            }
            NetworkEvent::UpdateStat { stat_type } => self.record_stat(stat_type),
            NetworkEvent::SkillUseResult { skill_id, success, cause, .. } => {
                if !success {
                    self.record_error(&format!("skill {} refused by the server: {}", skill_id.0, skill_failure_text(*cause)));
                }
            }
            NetworkEvent::DisplayEmotion { entity_id, emotion } => {
                self.emote_sequence += 1;
                if self.emotes.len() >= MAX_EMOTES {
                    self.emotes.pop_front();
                }
                self.emotes.push_back((self.emote_sequence, entity_id.0, *emotion));
            }
            NetworkEvent::StatusChange {
                entity_id,
                index,
                active,
                duration_in_milliseconds,
                remaining_in_milliseconds,
            } => {
                self.statuses
                    .retain(|status| !(status.entity_id == entity_id.0 && status.index == *index));
                if *active {
                    self.statuses.push(StatusMirror {
                        entity_id: entity_id.0,
                        index: *index,
                        duration_ms: *duration_in_milliseconds,
                        remaining_ms: *remaining_in_milliseconds,
                        since: Instant::now(),
                    });
                }
            }
            _ => {}
        }
    }

    /// Adds the game event for a network event to the event log.
    fn record_event(&mut self, event: &NetworkEvent, lookup: &dyn Fn(EntityId) -> Option<EntityInfo>) {
        // An entity as it appears in event data.
        let entity = |entity_id: EntityId| -> Value {
            match lookup(entity_id) {
                Some(info) => json!({
                    "id": entity_id.0,
                    "name": info.name,
                    "type": game::entity_type_name(info.kind),
                    "job_id": info.job_id,
                    "is_player": info.is_own,
                }),
                None => json!({ "id": entity_id.0 }),
            }
        };
        let is_own = |entity_id: EntityId| lookup(entity_id).is_some_and(|info| info.is_own);

        match event {
            NetworkEvent::DamageEffect {
                source_entity_id,
                destination_entity_id,
                damage_amount,
                is_critical,
                ..
            } => self.push_event(
                "damage",
                json!({
                    "source": entity(*source_entity_id),
                    "target": entity(*destination_entity_id),
                    "amount": damage_amount,
                    "miss": damage_amount.is_none(),
                    "critical": is_critical,
                    "by_player": is_own(*source_entity_id),
                    "on_player": is_own(*destination_entity_id),
                }),
            ),
            NetworkEvent::HealEffect { entity_id, heal_amount } => {
                self.push_event("heal", json!({ "target": entity(*entity_id), "amount": heal_amount, "on_player": is_own(*entity_id) }))
            }
            NetworkEvent::RemoveEntity { entity_id, reason } => {
                let reason_name = format!("{reason:?}");
                let info = entity(*entity_id);
                match reason {
                    ragnarok_packets::DisappearanceReason::Died => {
                        self.push_event("death", json!({ "entity": info, "is_player": is_own(*entity_id) }));
                        if is_own(*entity_id) {
                            self.push_event("player_died", json!({}));
                        }
                    }
                    _ => self.push_event("entity_left", json!({ "entity": info, "reason": reason_name })),
                }
            }
            NetworkEvent::ResurrectPlayer { entity_id } => {
                self.push_event("respawned", json!({ "entity": entity(*entity_id), "is_player": is_own(*entity_id) }))
            }
            NetworkEvent::AddEntity { entity_data } => {
                let kind = EntityType::new(entity_data.job_id, entity_data.look.object_type);
                let pick = crate::world::exe_table::table().pick(entity_data.job_id, entity_data.look.object_type);
                self.push_event(
                    "entity_appeared",
                    json!({
                        "entity": {
                            "id": entity_data.entity_id.0,
                            "type": game::entity_type_name(kind),
                            "pick": game::pick_name(pick),
                            "object_type": entity_data.look.object_type,
                            "job_id": entity_data.job_id.0,
                        },
                        "position": { "x": entity_data.position.x, "y": entity_data.position.y },
                        "hp": entity_data.health_points,
                        "max_hp": entity_data.maximum_health_points,
                    }),
                );
            }
            NetworkEvent::ItemObtained {
                item_id,
                quantity,
                is_identified,
            } => self.push_event(
                "item_gained",
                json!({ "item_id": item_id.0, "quantity": quantity, "identified": is_identified }),
            ),
            NetworkEvent::IventoryItemAdded { item } => self.push_event("item_added", json!({ "index": item.index.0, "item_id": item.item_id.0 })),
            NetworkEvent::InventoryItemRemoved { reason, index, amount } => self.push_event(
                "item_removed",
                json!({ "index": index.0, "amount": amount, "reason": format!("{reason:?}") }),
            ),
            NetworkEvent::AddGroundItem {
                entity_id,
                item_id,
                quantity,
                position,
                ..
            } => self.push_event(
                "ground_item",
                json!({ "id": entity_id.0, "item_id": item_id.0, "quantity": quantity, "position": { "x": position.x, "y": position.y } }),
            ),
            NetworkEvent::RemoveGroundItem { entity_id } => self.push_event("ground_item_removed", json!({ "id": entity_id.0 })),
            NetworkEvent::ChangeMap { map_name, position } => self.push_event(
                "map_change",
                json!({ "map": map_name.trim_end_matches(".gat"), "position": { "x": position.x, "y": position.y } }),
            ),
            NetworkEvent::ChatMessage { text, color } => self.push_event("server_message", json!({ "text": text, "color": game::color_name(color) })),
            NetworkEvent::OpenDialog { text, npc_id } => self.push_event("npc_dialog", json!({ "npc_id": npc_id.0, "text": text })),
            NetworkEvent::BuyingCompleted { result } => self.push_event("shop_result", json!({ "kind": "buy", "result": format!("{result:?}") })),
            NetworkEvent::SellingCompleted { result } => self.push_event("shop_result", json!({ "kind": "sell", "result": format!("{result:?}") })),
            // `skill_fail` (with the chat lines) is pushed by features::combat::network.
            NetworkEvent::SkillUseResult { skill_id, success, cause, .. } if !success => self.push_event(
                "skill_failed",
                json!({ "skill_id": skill_id.0, "cause": cause, "reason": skill_failure_text(*cause) }),
            ),
            NetworkEvent::StatusChange {
                entity_id,
                index,
                active,
                duration_in_milliseconds,
                ..
            } => self.push_event(
                "status_change",
                json!({
                    "entity": entity(*entity_id),
                    "index": index,
                    "name": efst::efst_name(*index),
                    "active": active,
                    "duration_ms": duration_in_milliseconds,
                    "on_player": is_own(*entity_id),
                }),
            ),
            NetworkEvent::DisplayEmotion { entity_id, emotion } => self.push_event(
                "emote",
                json!({ "entity": entity(*entity_id), "emotion": emotion, "name": features::emotion_name(*emotion) }),
            ),
            NetworkEvent::AttackFailed { target_entity_id, .. } => self.push_event("attack_failed", json!({ "target": entity(*target_entity_id) })),
            NetworkEvent::ChangeJob { account_id, job_id } => self.push_event("job_change", json!({ "account_id": account_id.0, "job_id": job_id.0 })),
            NetworkEvent::Sprites(korangar_networking::SpritesEvent::Look {
                account_id,
                sprite_type,
                value,
                value2,
            }) => match sprite_type {
                ragnarok_packets::SpriteChangeType::Base => self.push_event("job_change", json!({ "account_id": account_id.0, "job_id": value })),
                other => self.push_event(
                    "sprite_look",
                    json!({ "account_id": account_id.0, "type": format!("{other:?}"), "value": value, "value2": value2 }),
                ),
            },
            NetworkEvent::LoginServerDisconnected { reason } => self.push_event("disconnected", json!({ "server": "login", "reason": format!("{reason:?}") })),
            NetworkEvent::CharacterServerDisconnected { reason } => {
                self.push_event("disconnected", json!({ "server": "character", "reason": format!("{reason:?}") }))
            }
            NetworkEvent::MapServerDisconnected { reason } => self.push_event("disconnected", json!({ "server": "map", "reason": format!("{reason:?}") })),
            NetworkEvent::LoggedOut => self.push_event("logged_out", json!({})),
            NetworkEvent::CharacterList { characters } => self.push_event(
                "character_list",
                json!({ "characters": characters.iter().map(|character| json!({ "slot": character.character_number, "name": character.name })).collect::<Vec<Value>>() }),
            ),
            NetworkEvent::CharacterCreated { character_information } => self.push_event(
                "character_created",
                json!({ "slot": character_information.character_number, "name": character_information.name }),
            ),
            NetworkEvent::CharacterDeleted => self.push_event("character_deleted", json!({})),
            NetworkEvent::CharacterSlotSwitched => self.push_event("slot_switched", json!({})),
            NetworkEvent::CharacterSelectionFailed { message, .. } => {
                self.push_event("error", json!({ "message": format!("character selection failed: {message}") }))
            }
            NetworkEvent::CharacterCreationFailed { message, .. } => {
                self.push_event("error", json!({ "message": format!("character creation failed: {message}") }))
            }
            NetworkEvent::CharacterDeletionFailed { message, .. } => {
                self.push_event("error", json!({ "message": format!("character deletion failed: {message}") }))
            }
            NetworkEvent::CharacterSlotSwitchFailed => self.push_event("error", json!({ "message": "character slot switch failed" })),
            NetworkEvent::LoginServerConnectionFailed { message, .. } => {
                self.push_event("error", json!({ "message": format!("login failed: {message}") }))
            }
            NetworkEvent::CharacterServerConnectionFailed { message, .. } => {
                self.push_event("error", json!({ "message": format!("character server login failed: {message}") }))
            }
            _ => {}
        }
    }
}

impl Drop for McpRuntime {
    fn drop(&mut self) {
        // Only remove the discovery file if it still describes this process; a
        // second dev client may have replaced it.
        if let Some(path) = self.discovery_path.take()
            && let Ok(content) = std::fs::read_to_string(&path)
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&content)
            && value.get("pid").and_then(serde_json::Value::as_u64) == Some(std::process::id() as u64)
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Text for the server's skill failure cause (`e_skill_use_fail`).
fn skill_failure_text(cause: u8) -> String {
    match cause {
        0 => "skill level or job requirement not met".to_owned(),
        1 => "not enough SP".to_owned(),
        2 => "not enough HP".to_owned(),
        3 => "missing required item".to_owned(),
        4 => "skill on cooldown or delay".to_owned(),
        5 => "not enough zeny".to_owned(),
        6 => "wrong weapon type".to_owned(),
        7 => "missing red gemstone".to_owned(),
        8 => "missing blue gemstone".to_owned(),
        9 => "overweight".to_owned(),
        10 => "not allowed here".to_owned(),
        other => format!("cause code {other}"),
    }
}

/// Folders that `kg_screenshot.save_to` may write into: the Korangar
/// `screenshots` folder in `%LOCALAPPDATA%`, the system temp folder and every
/// folder listed in `KORANGAR_MCP_WRITE_ROOTS` (separated by `;`).
pub fn write_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    if let Some(base) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        roots.push(base.join("Korangar").join("screenshots"));
    }
    roots.push(std::env::temp_dir());

    if let Ok(extra) = std::env::var("KORANGAR_MCP_WRITE_ROOTS") {
        roots.extend(extra.split(';').map(str::trim).filter(|part| !part.is_empty()).map(PathBuf::from));
    }

    roots
}

/// Checks that a file path for a write is absolute, has no `..` parts, is a
/// `.png` file and lies inside one of the [`write_roots`].
pub fn check_write_path(path: &std::path::Path) -> Result<(), String> {
    use std::path::Component;

    if !path.is_absolute() {
        return Err("save_to must be an absolute path.".to_owned());
    }
    if path.components().any(|component| matches!(component, Component::ParentDir | Component::CurDir)) {
        return Err("save_to must not contain '.' or '..' parts.".to_owned());
    }
    if !path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png")) {
        return Err("save_to must be a .png file.".to_owned());
    }

    // Windows paths compare case-insensitively; compare normalized lowercase text.
    let normalize = |path: &std::path::Path| path.to_string_lossy().replace('/', "\\").to_lowercase();
    let target = normalize(path);
    let roots = write_roots();
    let inside = roots.iter().any(|root| {
        let root = normalize(root);
        let root = root.trim_end_matches(std::path::MAIN_SEPARATOR);
        target.starts_with(&format!("{root}\\"))
    });

    if inside {
        Ok(())
    } else {
        let allowed: Vec<String> = roots.iter().map(|root| root.display().to_string()).collect();
        Err(format!(
            "save_to is outside the folders this server may write to: {}. Add a folder with KORANGAR_MCP_WRITE_ROOTS.",
            allowed.join(", ")
        ))
    }
}

/// Where the discovery file goes: `KORANGAR_MCP_DISCOVERY` if set, else `%LOCALAPPDATA%\Korangar\mcp.json`.
fn discovery_file_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("KORANGAR_MCP_DISCOVERY").filter(|path| !path.is_empty()) {
        return Some(PathBuf::from(path));
    }

    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share")))?;
    Some(base.join("Korangar").join("mcp.json"))
}

/// Writes the discovery file (url, port, pid) and returns its path.
fn write_discovery_file(url: &str, port: u16) -> Option<PathBuf> {
    let path = discovery_file_path()?;
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory).ok()?;
    }
    let content = serde_json::json!({
        "server": SERVER_NAME,
        "url": url,
        "port": port,
        "pid": std::process::id(),
    });
    std::fs::write(&path, serde_json::to_string_pretty(&content).ok()?).ok()?;
    Some(path)
}
