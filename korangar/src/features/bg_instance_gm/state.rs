use hashbrown::HashMap;
use korangar_interface::element::StateElement;
use rust_state::RustState;

/// A memorial dungeon (0x02CB / 0x02CD): rAthena sends the time stamps in server seconds.
#[derive(Debug, Clone, Default)]
pub struct InstanceInfo {
    pub name: String,
    pub waiting: u16,
    pub limit_time: u32,
    pub idle_time: u32,
}

/// One battleground queue entry (0x08D8 / 0x08D9 / 0x08DF).
#[derive(Debug, Clone, Default)]
pub struct QueueEntry {
    pub battleground: String,
    pub position: i32,
    /// The battle is ready (0x08DF) and waits for the answer 0x08E0.
    pub ready_game: Option<String>,
}

/// A team mate on the battleground map (0x02DF).
#[derive(Debug, Clone, Default)]
pub struct TeamMate {
    pub name: String,
    pub job: u16,
    pub x: u16,
    pub y: u16,
}

#[derive(Default, RustState, StateElement)]
pub struct BgInstanceGmState {
    /// The memorial dungeon of the party (0x02CB created, 0x02CD status); `None` after 0x02CE destroyed it.
    #[hidden_element]
    pub instance: Option<InstanceInfo>,
    /// [0x11391C0], what UIMemorialDungeon (0x89) shows: 0 standby, 1 available (an entry time limit), 2 in progress.
    pub instance_view: u8,
    /// Last 0x02CE notification `(notify, limit)`.
    #[hidden_element]
    pub instance_notify: Option<(u32, u32)>,
    /// The battleground queue (0x08D8 ack, 0x08D9 position, 0x08DB removed, 0x090E cleared when the battle is joined).
    #[hidden_element]
    pub queue: Option<QueueEntry>,
    /// UIEntryQueue record found for the queue name by 0x08D9 (exe [obj+0x34], 0xB15E40): its (display name, persons required); 0x090E clears it.
    #[hidden_element]
    pub queue_display: Option<(String, i32)>,
    /// BattleFieldName the held record was looked up for (the record's +4 compared by 0xB15E40).
    #[hidden_element]
    pub queue_record: Option<String>,
    /// UIBattleQueue (0xD1) text lines of the last 0x08D9 refresh 0xB18C80: (name, persons required, position).
    #[hidden_element]
    pub queue_view: Option<(String, i32, i32)>,
    /// UIBattleReady (0xD2) creation time: the 20 s accept countdown of its OnProcess 0xB18330.
    #[hidden_element]
    pub ready_since: Option<std::time::Instant>,
    /// Team scores of the battleground map (0x02DE, [0x1134B28] / [0x1134B2C], -1 = none; reset on a map change 0x65AA1F).
    #[hidden_element]
    pub score: Option<(i32, i32)>,
    /// Team mates with their position (0x02DF, removed when x = y = 0xFFFF).
    #[hidden_element]
    pub team: HashMap<u32, TeamMate>,
    /// Battleground id per actor (0x02DD).
    #[hidden_element]
    pub emblems: HashMap<u32, u16>,
    /// HP of battlefield actors (0x0A0E): account id -> (hp, max hp).
    #[hidden_element]
    pub battlefield_hp: HashMap<u32, (i32, i32)>,
    /// PvP rank and count per actor (0x019A).
    #[hidden_element]
    pub pvp: HashMap<u32, (u32, u32)>,
    /// `/pvpinfo` answer (0x0210): won, lost, points.
    #[hidden_element]
    pub pvp_info: Option<(u32, u32, u32)>,
    /// `/who` answer (0x00C2).
    #[hidden_element]
    pub user_count: Option<u32>,
    /// GM name lookups: account id -> name (0x01E0), character id -> name (0x0AF7).
    #[hidden_element]
    pub account_names: HashMap<u32, String>,
    #[hidden_element]
    pub character_names: HashMap<u32, String>,
    /// Account ids answered for the last 0x0A6C request (0x0A6D).
    #[hidden_element]
    pub players_in_range: Vec<u32>,
    /// UIMacroReporterWnd (0x11E): the listed account ids, the mode (0 character, 1 range), the area radius text, the active
    /// toggle (the click hook of 0x77A380 only acts while it is on) and the first visible row.
    #[hidden_element]
    pub macro_rows: Vec<u32>,
    #[hidden_element]
    pub macro_mode: u8,
    #[hidden_element]
    pub macro_radius: String,
    #[hidden_element]
    pub macro_active: bool,
    #[hidden_element]
    pub macro_scroll: usize,
    /// The `/check` answer (0x0214): `(stats, values)`.
    #[hidden_element]
    pub check: Option<([(u8, u8); 6], [u16; 14])>,
    /// Last GM `/kill` answer (0x00CD) and the last 0x0189 notice.
    #[hidden_element]
    pub last_kick_ack: Option<u8>,
    #[hidden_element]
    pub map_info_notice: Option<u16>,
    /// Family state: partner name (0x01E6, 0x0205 clears it), pending proposal / adoption (0x01E2, 0x01F6), feel level (0x0253).
    #[hidden_element]
    pub partner: Option<String>,
    #[hidden_element]
    pub pending_adoption: Option<(u32, u32, String)>,
    #[hidden_element]
    pub pending_marriage: Option<(u32, u32, String)>,
    #[hidden_element]
    pub feel_level: Option<u8>,
    /// Cells a GM changed (0x0192): `(map, x, y)` -> cell type.
    #[hidden_element]
    pub changed_cells: Vec<(String, u16, u16, u16)>,
}
