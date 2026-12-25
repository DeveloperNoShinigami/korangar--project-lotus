//! Network events of the battleground / instance / GM packets. Layouts: rathena_2026 `clif.cpp` (see the packet docs in
//! `ragnarok-packets/src/feature_packets/bg_instance_gm.rs`).

use korangar_networking::{BattlegroundEvent, BgInstanceGmEvent, FamilyEvent, InstanceEvent, MessageColor};
use ragnarok_packets::ClientTick;

use super::state::{BgInstanceGmStatePathExt, InstanceInfo, QueueEntry, TeamMate};
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::features::guild::state::GuildStatePathExt;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// Position the server sends when a team mate leaves (`clif_bg_xy_remove`: x = y = -1).
const LEFT: u16 = 0xFFFF;

impl Client {
    /// Handles one `NetworkEvent::BgInstanceGm`.
    pub(crate) fn handle_bg_instance_gm_event(&mut self, event: BgInstanceGmEvent, _client_tick: ClientTick) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("bg_instance_gm", serde_json::json!({ "event": format!("{event:?}") }));
        }
        let state = client_state().bg_instance_gm();
        match event {
            BgInstanceGmEvent::UserCount { count } => *self.client_state.follow_mut(state.user_count()) = Some(count),
            BgInstanceGmEvent::GmKickAck { result } => *self.client_state.follow_mut(state.last_kick_ack()) = Some(result),
            BgInstanceGmEvent::MapInfoNotice { info_type } => *self.client_state.follow_mut(state.map_info_notice()) = Some(info_type),
            BgInstanceGmEvent::MapCell { position, cell_type, map_name } => {
                // 0x7E1F40 writes the type into the cell array of the current ground and ignores the map name.
                if let Some(map) = self.map.as_ref() {
                    map.set_cell_type(position, cell_type);
                }
                self.client_state
                    .follow_mut(state.changed_cells())
                    .push((map_name, position.x, position.y, cell_type));
            }
            BgInstanceGmEvent::PvpSet { entity_id, rank, count } => {
                let old = self.client_state.follow_mut(state.pvp()).insert(entity_id.0, (rank, count)).map_or(0, |(rank, _)| rank);
                self.bg_pvp_rank(entity_id.0, old, rank);
            }
            BgInstanceGmEvent::PvpInfo { won, lost, points } => *self.client_state.follow_mut(state.pvp_info()) = Some((won, lost, points)),
            BgInstanceGmEvent::AccountName { account_id, name } => {
                self.client_state.follow_mut(state.account_names()).insert(account_id, name);
            }
            BgInstanceGmEvent::CharacterName { flag, character_id, name } => {
                // flag 3 = found, 2 = unknown id (`clif_solved_charname`).
                if flag == 3 {
                    self.client_state.follow_mut(state.character_names()).insert(character_id, name);
                }
            }
            BgInstanceGmEvent::Check { stats, values } => {
                *self.client_state.follow_mut(state.check()) = Some((stats, values));
                for (text, color) in check_lines(&stats, &values) {
                    self.talk_line(text, color, ChatChannel::Normal, 0x0214);
                }
            }
            BgInstanceGmEvent::BattlefieldHp { account_id, hp, max_hp } => {
                self.client_state.follow_mut(state.battlefield_hp()).insert(account_id, (hp, max_hp));
            }
            BgInstanceGmEvent::PlayersInRange { account_ids } => {
                let ids: Vec<u32> = account_ids.into_iter().map(|id| id.0).collect();
                self.macro_answer(&ids);
                *self.client_state.follow_mut(state.players_in_range()) = ids;
            }
            BgInstanceGmEvent::MacroReportAck { status } => {
                self.macro_report_ack(status);
            }
            BgInstanceGmEvent::Family(event) => self.bg_instance_gm_family(event),
            BgInstanceGmEvent::Instance(event) => self.bg_instance_gm_instance(event),
            BgInstanceGmEvent::Battleground(event) => self.bg_instance_gm_battleground(event),
        }
    }

    fn bg_instance_gm_family(&mut self, event: FamilyEvent) {
        let state = client_state().bg_instance_gm();
        match event {
            FamilyEvent::MarriageProposal { account_id, character_id, name } => {
                *self.client_state.follow_mut(state.pending_marriage()) = Some((account_id, character_id, name));
            }
            FamilyEvent::MarriageProcess => {}
            FamilyEvent::CoupleName { name } => *self.client_state.follow_mut(state.partner()) = Some(name),
            FamilyEvent::Congratulation { .. } => {}
            FamilyEvent::AdoptRequest { account_id, character_id, name } => {
                *self.client_state.follow_mut(state.pending_adoption()) = Some((account_id, character_id, name));
            }
            FamilyEvent::AdoptReply { .. } => *self.client_state.follow_mut(state.pending_adoption()) = None,
            FamilyEvent::Divorce { .. } => *self.client_state.follow_mut(state.partner()) = None,
            FamilyEvent::FeelRequest { level } => *self.client_state.follow_mut(state.feel_level()) = Some(level),
        }
    }

    /// 0x02CB / 0x02CC / 0x02CD / 0x02CE (handlers 0x7C4E10 / 0x7C4E80 / 0x7C4CA0 / 0x7C4D30): each stores the globals
    /// [0x11391C0..E8], then Makes window 0x89 and refreshes it (SendMsg 0x3C), or closes it and prints a line.
    fn bg_instance_gm_instance(&mut self, event: InstanceEvent) {
        let state = client_state().bg_instance_gm();
        match event {
            InstanceEvent::Created { name, waiting } => {
                *self.client_state.follow_mut(state.instance()) = Some(InstanceInfo { name, waiting, ..Default::default() });
                *self.client_state.follow_mut(state.instance_view()) = 0;
                self.open_instance_window();
            }
            InstanceEvent::WaitChanged { waiting } => {
                if let Some(instance) = self.client_state.follow_mut(state.instance()).as_mut() {
                    instance.waiting = waiting;
                }
                // movsx word: a negative position cancels the reservation.
                if (waiting as i16) > -1 {
                    *self.client_state.follow_mut(state.instance_view()) = 0;
                    self.open_instance_window();
                } else {
                    self.interface.close_window_with_class(WindowClass::BgInstance);
                    let text = self.msg_text(1345);
                    self.talk_line(text, MessageColor::Rgb { red: 255, green: 255, blue: 100 }, ChatChannel::Normal, 0x02CC);
                }
            }
            InstanceEvent::Status { name, limit_time, idle_time } => {
                let old = *self.client_state.follow(state.instance_view());
                let waiting = self.client_state.follow(state.instance()).as_ref().map_or(0, |instance| instance.waiting);
                *self.client_state.follow_mut(state.instance()) = Some(InstanceInfo { name, waiting, limit_time, idle_time });
                // 0x02CD: an entry time limit makes it "available" (1), none "in progress" (2).
                let view = if idle_time != 0 { 1 } else { 2 };
                *self.client_state.follow_mut(state.instance_view()) = view;
                let open = self.interface.is_window_with_class_open(WindowClass::BgInstance);
                // The window closed by the user stays closed while the dungeon stays in progress (0x7C4CF5).
                if !(old == view && view == 2 && !open) {
                    self.open_instance_window();
                }
            }
            InstanceEvent::StatusChanged { notify, limit } => {
                *self.client_state.follow_mut(state.instance_notify()) = Some((notify, limit));
                if notify == 0 {
                    let old = *self.client_state.follow(state.instance_view());
                    let instance = self.client_state.follow_mut(state.instance());
                    instance.get_or_insert_with(Default::default).idle_time = limit;
                    let view = if limit != 0 { 1 } else { 2 };
                    *self.client_state.follow_mut(state.instance_view()) = view;
                    let open = self.interface.is_window_with_class_open(WindowClass::BgInstance);
                    if !(old == view && limit == 0 && !open) {
                        self.open_instance_window();
                    }
                } else {
                    // 1: the duration expired, 2: the entry time limit expired, 3: removed (msgstringtable 1346 .. 1348).
                    *self.client_state.follow_mut(state.instance()) = None;
                    self.interface.close_window_with_class(WindowClass::BgInstance);
                    if (1..=3).contains(&notify) {
                        let text = self.msg_text(1345 + notify);
                        self.talk_line(text, MessageColor::Rgb { red: 255, green: 255, blue: 100 }, ChatChannel::Normal, 0x02CE);
                    }
                }
            }
        }
    }
    fn bg_instance_gm_battleground(&mut self, event: BattlegroundEvent) {
        let state = client_state().bg_instance_gm();
        match event {
            BattlegroundEvent::Message { .. } => {}
            BattlegroundEvent::Emblem { entity_id, battleground_id, .. } => {
                self.client_state.follow_mut(state.emblems()).insert(entity_id.0, battleground_id);
            }
            BattlegroundEvent::Score { lion, eagle } => *self.client_state.follow_mut(state.score()) = Some((i32::from(lion as i16), i32::from(eagle as i16))),
            BattlegroundEvent::Position { account_id, name, job, x, y } => {
                let team = self.client_state.follow_mut(state.team());
                if x == LEFT && y == LEFT {
                    team.remove(&account_id);
                } else {
                    team.insert(account_id, TeamMate { name, job, x, y });
                }
            }
            BattlegroundEvent::QueueAck { result, battleground } => self.bg_queue_ack(result, battleground),
            BattlegroundEvent::QueueInfo { name, position } => self.bg_queue_info(name, position),
            BattlegroundEvent::QueueDelete { result, .. } => self.bg_queue_delete(result),
            BattlegroundEvent::QueueInit => {
                // 0x090E (0xB15E20): [obj+0x34] = 0 and [obj+0x38] = 0 (the record and its flag); the windows and the queued name stay.
                *self.client_state.follow_mut(state.queue_display()) = None;
                *self.client_state.follow_mut(state.queue_record()) = None;
            }
            BattlegroundEvent::Begins { battleground, game_name } => self.bg_begins(battleground, game_name),
            BattlegroundEvent::LobbyAck { result, .. } => {
                // 0x08E1 (0xB16310): result 1 only plays se_btg_forward.wav.
                if result == 1 {
                    self.bg_sound("se_btg_forward.wav");
                }
            }        }
    }
}

/// A row of `lua files\entryqueue\entryqueuelist.lub` (AddEntryQueue 0xB16350): the key BattleFieldName (record +4), the
/// DisplayBattleFieldName (+0x108) and AllianceNum + EnemyNum (+0x20C, +0x210).
struct EntryQueue {
    name: String,
    display: String,
    people: i32,
}

/// The record of the entry queue list [0x12489E8] whose BattleFieldName is `name` (the lookup of 0xB15E40): its display name
/// and the persons required.
fn entry_queue(loader: &crate::loaders::GameFileLoader, name: &str) -> Option<(String, i32)> {
    // The list is read once (the exe keeps it in [0x12489E8]).
    static LIST: std::sync::OnceLock<Vec<EntryQueue>> = std::sync::OnceLock::new();
    let list = LIST.get_or_init(|| read_entry_queue_list(loader).unwrap_or_default());
    list.iter().find(|row| row.name == name).map(|row| (row.display.clone(), row.people))
}

fn read_entry_queue_list(loader: &crate::loaders::GameFileLoader) -> Option<Vec<EntryQueue>> {
    use std::cell::RefCell;
    use std::rc::Rc;

    use korangar_loaders::FileLoader;

    let data = loader.get("data\\luafiles514\\lua files\\entryqueue\\entryqueuelist.lub").ok()?;
    let lua = mlua::Lua::new();
    let rows: Rc<RefCell<Vec<EntryQueue>>> = Rc::default();
    let sink = rows.clone();
    let text = |value: Option<&mlua::Value>| match value {
        // The strings come out as UTF-8 of Latin-1 chars (the loaders' `fix_encoding` form) of the client's EUC-KR bytes.
        Some(mlua::Value::String(text)) => {
            let text = text.to_string_lossy().to_string();
            let bytes: Vec<u8> = text.chars().map(|char| char as u32).take_while(|&char| char < 256).map(|char| char as u8).collect();
            if bytes.len() == text.chars().count() { encoding_rs::EUC_KR.decode(&bytes).0.into_owned() } else { text }
        }
        _ => String::new(),
    };
    let number = |value: Option<&mlua::Value>| match value {
        Some(mlua::Value::Number(number)) => *number as i32,
        Some(mlua::Value::Integer(number)) => *number as i32,
        _ => 0,
    };
    let add = lua
        .create_function(move |_, arguments: mlua::Variadic<mlua::Value>| {
            sink.borrow_mut().push(EntryQueue {
                name: text(arguments.get(1)),
                display: text(arguments.get(2)),
                people: number(arguments.get(3)) + number(arguments.get(4)),
            });
            Ok(())
        })
        .ok()?;
    lua.globals().set("AddEntryQueue", add).ok()?;
    // The loose file is the client's 32-bit bytecode (the lua_files cache only holds converted archive files).
    // The loose file of the install is text Lua; the archive copy is the 32-bit bytecode.
    let data = if data.first() == Some(&0x1B) { lunify::unify(&data, &lunify::Format::default(), &lunify::Settings::default()).unwrap_or(data) } else { data };
    lua.load(&data).exec().ok()?;
    lua.globals().get::<mlua::Function>("ReadEntryQueueList").ok()?.call::<()>(()).ok()?;
    let list = rows.take();
    Some(list)
}

impl Client {
    /// 0x019A (0x7CA510). It acts on a map with the count-PK property ([0x1138CC8], 0x099B flag bit 5) or the world flag +0x48 (the guild
    /// state's `unknown_name_map`). The own character: crossing the top ten prints msgstringtable 0x246 / 0x247 in yellow, and any change
    /// plays effect\number_change.wav. Every actor: the old effect 0x9F (EF_TOPRANK, the ring over the head) is removed (SendMsg 0x6D)
    /// and, for a rank of 10 or better, launched again (0x74BF80). Not modelled: the rank tint of the ring (the effect's +0x174), the
    /// state-bit tests that skip hidden actors and the admin-list test (0xB05DA0).
    fn bg_pvp_rank(&mut self, entity_id: u32, old: u32, new: u32) {
        let guild = client_state().guild();
        let pvp_map = *self.client_state.follow(guild.map_property_17()) || *self.client_state.follow(guild.unknown_name_map());
        if !pvp_map {
            return;
        }
        if entity_id == self.own_account_id() && old != new {
            let message = match (old > 10, new > 10) {
                (true, false) => Some(0x246),
                (false, true) => Some(0x247),
                _ => None,
            };
            if let Some(message) = message {
                let name = self.client_state.follow(client_state().player_name()).clone();
                let text = self.msg_text(message).replacen("%s", &name, 1).replacen("%d", &new.to_string(), 1);
                self.talk_line(text, MessageColor::Rgb { red: 255, green: 255, blue: 0 }, ChatChannel::Normal, 0x019A);
            }
            self.bg_sound("effect\\number_change.wav");
        }
        let actor = ragnarok_packets::EntityId(entity_id);
        self.old_effect_remove(actor, 0x9F);
        if new <= 10 {
            self.old_effect_launch(0x9F, crate::features::skill_sounds::Place::Entity(actor));
        }
    }

    /// PlaySound of the exe (0x90E8A0): the file is looked up in `data\wav`; a missing one stays silent.
    fn bg_sound(&mut self, name: &str) {
        if self.game_file_loader.file_exists(&format!("data\\wav\\{name}").to_lowercase()) {
            let sound = self.audio_engine.load(name);
            self.audio_engine.play_sound_effect(sound);
        }
    }

    /// The queue chat line of 0xB15910 / 0xB16120 / 0xB15C20: "[" + display name of the record (when one is held) + "]" + text.
    fn bg_queue_line(&mut self, message: u32, color: MessageColor, packet: u16) {
        let display = self.client_state.follow(client_state().bg_instance_gm().queue_display()).as_ref().map(|(name, _)| name.clone());
        let text = format!("[{}]{}", display.unwrap_or_default(), self.msg_text(message));
        self.talk_line(text, color, ChatChannel::Normal, packet);
    }

    /// 0x08D8 (0xB15910): result 1 opens UIBattleQueue (0xD1); 2 to 10 and 15 are message boxes (msgstringtable 2100 to 2109).
    fn bg_queue_ack(&mut self, result: u8, battleground: String) {
        let state = client_state().bg_instance_gm();
        match result {
            1 => {
                *self.client_state.follow_mut(state.queue()) = Some(QueueEntry { battleground, ..Default::default() });
                self.open_queue_window();
                self.bg_sound("se_btg_request.wav");
                self.bg_queue_line(2099, MessageColor::Rgb { red: 255, green: 99, blue: 71 }, 0x08D8);
            }
            // 0x834 .. 0x83A for 2 to 8, 0x83C for 9, 0x83B for 10, 0x83D for 15.
            2..=8 => self.bg_message_box(2099 + u32::from(result)),
            9 => self.bg_message_box(2108),
            10 => self.bg_message_box(2107),
            15 => self.bg_message_box(2109),
            _ => {}
        }
    }

    /// 0x08D9 (0xB15E40): opens UIBattleQueue, finds the entry queue record and refreshes the three text lines (0xB18C80).
    fn bg_queue_info(&mut self, name: String, position: i32) {
        let state = client_state().bg_instance_gm();
        self.open_queue_window();
        // 0xB15E40 looks the record up only while none is held (0xB15EB5; 0x090E drops it) and refreshes the text lines when the
        // held record is the packet's battleground. Without a record the text lines stay empty.
        if self.client_state.follow(state.queue_display()).is_none() {
            *self.client_state.follow_mut(state.queue_display()) = entry_queue(&self.game_file_loader, &name);
            *self.client_state.follow_mut(state.queue_record()) = Some(name.clone());
        }
        let held = self.client_state.follow(state.queue_record()).as_deref() == Some(name.as_str());
        let people = self.client_state.follow(state.queue_display()).as_ref().map(|(_, people)| *people);
        *self.client_state.follow_mut(state.queue_view()) = people.filter(|_| held).map(|people| (name.clone(), people, position));
        let queue = self.client_state.follow_mut(state.queue());
        match queue.as_mut() {
            Some(entry) if entry.battleground == name => entry.position = position,
            _ => *queue = Some(QueueEntry { battleground: name, position, ready_game: None }),
        }
    }

    /// 0x08DB (0xB15C20): the result picks a message box (1, 3, 11, 14), results 1 and 14 close UIBattleQueue, then the
    /// "left the queue" chat line.
    fn bg_queue_delete(&mut self, result: u8) {
        let state = client_state().bg_instance_gm();
        let message = match result {
            1 => Some(2110),
            3 => Some(2111),
            11 => Some(2112),
            14 => Some(2113),
            _ => None,
        };
        if let Some(message) = message {
            self.bg_message_box(message);
        }
        if matches!(result, 1 | 14) {
            self.interface.close_window_with_class(WindowClass::BgQueue);
        }
        self.bg_queue_line(2114, MessageColor::Rgb { red: 255, green: 0, blue: 0 }, 0x08DB);
        if !matches!(result, 3 | 11) {
            *self.client_state.follow_mut(state.queue()) = None;
            *self.client_state.follow_mut(state.queue_view()) = None;
        }
    }

    /// 0x08DF (0xB16120): stores the names, opens UIBattleReady (0xD2) and prints the ready line.
    fn bg_begins(&mut self, battleground: String, game_name: String) {
        let state = client_state().bg_instance_gm();
        let queue = self.client_state.follow_mut(state.queue());
        let position = queue.as_ref().map_or(0, |entry| entry.position);
        *queue = Some(QueueEntry { battleground, position, ready_game: Some(game_name) });
        if !self.interface.is_window_with_class_open(WindowClass::BgReady) {
            self.open_ready_window();
            self.bg_sound("se_btg_ready.wav");
            self.bg_queue_line(2115, MessageColor::Rgb { red: 255, green: 99, blue: 71 }, 0x08DF);
        }
    }

    /// UIMessageBox of 0x62E260 (title "Message", 280 x 120).
    fn bg_message_box(&mut self, message: u32) {
        let text = self.msg_text(message);
        self.interface.open_window(crate::interface::windows::ErrorWindow::new(text));
    }
}

/// 0x0214 (0x7B33A0): the five status lines of the GM `/check` (formats 0xD33860 .. 0xD339C0). The colours are COLORREF
/// values: 0xFFFF is (255, 255, 0), 0xFF37 is (55, 255, 0). Words are read signed (movsx).
fn check_lines(stats: &[(u8, u8); 6], values: &[u16; 14]) -> [(String, MessageColor); 5] {
    let yellow = MessageColor::Rgb { red: 255, green: 255, blue: 0 };
    let green = MessageColor::Rgb { red: 55, green: 255, blue: 0 };
    let [str, agi, vit, int, dex, luk] = stats.map(|stat| stat.0);
    let [sstr, sagi, svit, sint, sdex, sluk] = stats.map(|stat| stat.1);
    let v = |index: usize| values[index] as i16;
    [
        (format!("             STR={str:>3}      AGI={agi:>3}      VIT={vit:>3}      INT={int:>3}      DEX={dex:>3}      LUK={luk}"), yellow),
        (format!("standard STR={sstr:>3}      AGI={sagi:>3}      VIT={svit:>3}      INT={sint:>3}      DEX={sdex:>3}      LUK={sluk:>2}"), green),
        (format!("    attPower={:>3}    refiningPow={:>3}    MAXmatPow={:>3}    MINmatPower={:>3}       ASPD={:>3}", v(0), v(1), v(2), v(3), v(12)), yellow),
        (format!("itemdefPow={:>3}     plusdefPow={:>3}    mdefPower={:>3}    plusmdefPow={:>3}    plusASPD={:>3}", v(4), v(5), v(6), v(7), v(13)), green),
        (format!("hitSuccessVal={:>3}    avoidSuccessVal={:>3}    plusAvoidSuccessValue={:>3}", v(8), v(9), v(10)), yellow),
    ]
}

#[cfg(test)]
mod check_tests {
    use super::*;

    #[test]
    fn check_lines_follow_the_exe_formats() {
        let stats = [(1, 7), (2, 8), (3, 9), (4, 10), (5, 11), (6, 12)];
        let values = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140];
        let lines = check_lines(&stats, &values);
        assert!(lines[0].0.starts_with("             STR=  1      AGI=  2") && lines[0].0.ends_with("LUK=6"));
        assert!(lines[1].0.ends_with("LUK=12") && lines[1].0.starts_with("standard STR=  7"));
        assert!(lines[2].0.ends_with("ASPD=130") && lines[3].0.ends_with("plusASPD=140"));
        assert!(lines[4].0.ends_with("plusAvoidSuccessValue=110"));
    }
}