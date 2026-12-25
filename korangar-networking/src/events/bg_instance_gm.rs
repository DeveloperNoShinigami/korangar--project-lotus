//! Events of the battleground / instance / GM package (`NetworkEvent::BgInstanceGm`, w4-r27-bg-instance-gm).

use ragnarok_packets::{EntityId, TilePosition};

#[derive(Debug)]
pub enum BgInstanceGmEvent {
    /// 0x00C2: the `/who` answer.
    UserCount { count: u32 },
    /// 0x00CD: the `/kill` answer.
    GmKickAck { result: u8 },
    /// 0x0189: 0 no teleport here, 1 the save point cannot be memorized.
    MapInfoNotice { info_type: u16 },
    /// 0x0192: a GM changed the walkability of a cell of `map_name`.
    MapCell { position: TilePosition, cell_type: u16, map_name: String },
    /// 0x019A: PvP rank and count of an actor (`rank` `u32::MAX` = hidden).
    PvpSet { entity_id: EntityId, rank: u32, count: u32 },
    /// 0x0210: the `/pvpinfo` answer.
    PvpInfo { won: u32, lost: u32, points: u32 },
    /// 0x01E0: GM account name answer.
    AccountName { account_id: u32, name: String },
    /// 0x0AF7: name of a character id (`flag` 3 found, 2 unknown).
    CharacterName { flag: u16, character_id: u32, name: String },
    /// 0x0214: the GM `/check` answer (stats `(value, cost)` in the order str agi vit int dex luk, then the 14 word values).
    Check { stats: [(u8, u8); 6], values: [u16; 14] },
    /// 0x01E2 / 0x01E4 / 0x01E6 / 0x01EA / 0x0205 / 0x01F6 / 0x0216 / 0x0253: marriage, adoption and feel packets.
    Family(FamilyEvent),
    /// 0x02CB / 0x02CC / 0x02CD / 0x02CE: memorial dungeon (instance) packets.
    Instance(InstanceEvent),
    /// Battleground packets.
    Battleground(BattlegroundEvent),
    /// 0x0A0E: HP of a battlefield actor.
    BattlefieldHp { account_id: u32, hp: i32, max_hp: i32 },
    /// 0x0A6D: account ids of the players in range of the request 0x0A6C.
    PlayersInRange { account_ids: Vec<EntityId> },
    /// 0x0A57: the answer to a macro report (0 / 1 / 2).
    MacroReportAck { status: u32 },
}

#[derive(Debug)]
pub enum FamilyEvent {
    MarriageProposal { account_id: u32, character_id: u32, name: String },
    MarriageProcess,
    CoupleName { name: String },
    Congratulation { character_id: u32 },
    AdoptRequest { account_id: u32, character_id: u32, name: String },
    AdoptReply { reply: u32 },
    Divorce { name: String },
    FeelRequest { level: u8 },
}

#[derive(Debug)]
pub enum InstanceEvent {
    Created { name: String, waiting: u16 },
    WaitChanged { waiting: u16 },
    Status { name: String, limit_time: u32, idle_time: u32 },
    StatusChanged { notify: u32, limit: u32 },
}

#[derive(Debug)]
pub enum BattlegroundEvent {
    Message { source_id: u32, name: String, message: String },
    Emblem { entity_id: EntityId, name: String, battleground_id: u16 },
    Score { lion: u16, eagle: u16 },
    Position { account_id: u32, name: String, job: u16, x: u16, y: u16 },
    QueueAck { result: u8, battleground: String },
    QueueInfo { name: String, position: i32 },
    QueueDelete { result: u8, battleground: String },
    Begins { battleground: String, game_name: String },
    LobbyAck { result: u8, battleground: String, game_name: String },
    QueueInit,
}
