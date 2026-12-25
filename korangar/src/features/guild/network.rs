//! Network events of the guild. Chat lines, colours and categories follow kro_c1.exe (COLORREF 0x00BBGGRR; category
//! 4 -> `ChatChannel::Guild`, 0 -> `System`). Handler addresses are in the comments.

use std::io::Read;

use korangar_networking::{GuildEvent, MessageColor};
use ragnarok_packets::{ClientTick, GuildMemberEntry, SkillId};

use super::state::{GuildEmblem, GuildExpelled, GuildMember, GuildPosition, GuildRelation, GuildSkill, GuildStatePathExt};
use super::windows::GuildAcceptWindow;
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::interface::windows::WindowClass;
use crate::loaders::ImageType;
use crate::state::{ClientStatePathExt, client_state, this_entity};
use crate::world::SkillListInformation;

const CYAN: MessageColor = MessageColor::Rgb { red: 0, green: 255, blue: 255 }; // 0xFFFF00
pub(super) const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 }; // 0x0000FF
const YELLOW: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 0 }; // 0x00FFFF
const NOTICE: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 128 }; // 0x80FFFF
const GUILD_CHAT: MessageColor = MessageColor::Rgb { red: 180, green: 255, blue: 180 }; // 0xB4FFB4

/// `%s` / `%d` of a msgstringtable row, filled in order.
pub(crate) fn guild_fill(format: &str, arguments: &[&str]) -> String {
    let mut text = format.to_owned();
    let mut from = 0;
    for argument in arguments {
        let next = [text[from..].find("%s"), text[from..].find("%d")].into_iter().flatten().min();
        let Some(index) = next.map(|index| from + index) else { break };
        text.replace_range(index..index + 2, argument);
        from = index + argument.len();
    }
    text
}

/// `get_agit_name(castle_id)` of `lua files\agit\agitconfig(_f).lub` (the castle name of 0x0B2D, 0x804F0E).
fn agit_name(loader: &crate::loaders::GameFileLoader, castle_id: u8) -> Option<String> {
    use korangar_loaders::FileLoader;

    let state = mlua::Lua::new();
    for file in [
        "data\\luafiles514\\lua files\\agit\\agitconfig.lub",
        "data\\luafiles514\\lua files\\agit\\agitconfig_f.lub",
    ] {
        let data = loader.get(file).ok()?;
        state.load(&data).exec().ok()?;
    }
    let name: mlua::String = state.globals().get::<mlua::Function>("get_agit_name").ok()?.call(castle_id).ok()?;
    Some(encoding_rs::EUC_KR.decode(&name.as_bytes()).0.into_owned())
}

/// Where the exe draws a player's overhead emblem (UIEmblemWnd, 0x52D800): the actor's screen point minus (W / 64,
/// H / 4.8) times the actor zoom (+0x5C), 28 px with the emblem frame option, 24 without.
pub(crate) fn emblem_overhead_area(screen: (f32, f32), window: (f32, f32), zoom: f32, frame: bool) -> (f32, f32, f32) {
    let size = if frame { 28.0 } else { 24.0 };
    (screen.0 - window.0 / 64.0 * zoom, screen.1 - window.1 / 4.8 * zoom, size)
}

/// A zlib-compressed BMP (0x0152) to RGBA; magenta pixels become transparent like the exe's emblem cache (0x86C830).
pub(crate) fn decode_emblem(data: &[u8], version: u32) -> Option<GuildEmblem> {
    let mut bitmap = Vec::new();
    flate2::read::ZlibDecoder::new(data).read_to_end(&mut bitmap).ok()?;
    let mut image = image::load_from_memory_with_format(&bitmap, image::ImageFormat::Bmp).ok()?.to_rgba8();
    for pixel in image.pixels_mut() {
        if pixel[0] == 255 && pixel[1] == 0 && pixel[2] == 255 {
            pixel[3] = 0;
        }
    }
    Some(GuildEmblem {
        version,
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}

/// The skill tab icon of a skill resource (0x5F5130 via 0x8563A0): `유저인터페이스\item\<resource>.bmp`.
pub(crate) fn skill_icon_path(resource: &str) -> String {
    format!("유저인터페이스\\item\\{resource}.bmp")
}

fn member_from_entry(entry: GuildMemberEntry) -> GuildMember {
    GuildMember {
        account_id: entry.account_id.0,
        character_id: entry.character_id.0,
        name: entry.name,
        job: entry.job,
        level: entry.level,
        sex: entry.sex,
        position_id: entry.position_id,
        contribution: entry.contribution,
        online: entry.online != 0,
        last_login: entry.last_login,
        map_position: None,
    }
}

/// Records an MCP event (mcp builds only).
macro_rules! guild_event {
    ($client:expr, $name:literal, $data:expr $(,)?) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, $data);
        }
    };
}

impl Client {
    /// An appear packet's guild id and emblem version: kept for the overhead emblem and the hover line; an emblem
    /// that is not cached (or older) is asked for once (0x0151).
    pub(crate) fn guild_entity_appeared(&mut self, account_id: u32, guild_id: u32, emblem_version: u16) {
        let guild = self.client_state.follow_mut(client_state().guild());
        if guild_id == 0 {
            guild.players.remove(&account_id);
            return;
        }
        let player = guild.players.entry(account_id).or_default();
        // 0x0A30 can come before the appear packet (entry with guild 0); only another guild drops the names.
        if player.guild_id != 0 && player.guild_id != guild_id {
            player.guild_name.clear();
            player.position.clear();
        }
        player.guild_id = guild_id;
        player.emblem_version = emblem_version;
        let missing = guild
            .emblems
            .get(&guild_id)
            .is_none_or(|emblem| emblem.version < u32::from(emblem_version));
        if missing && emblem_version > 0 && guild.emblem_requests.insert(guild_id) {
            let _ = self.networking_system.request_guild_emblem_by_id(guild_id);
        }
    }

    pub(crate) fn guild_account_id(&self) -> u32 {
        self.saved_login_data.as_ref().map_or(0, |login_data| login_data.account_id.0)
    }

    /// The playing character's id (character slot with the player's name).
    pub(crate) fn guild_character_id(&self) -> u32 {
        let name = self.client_state.follow(client_state().player_name());
        self.client_state
            .follow(client_state().character_slots())
            .with_name(name)
            .map_or(0, |character| character.character_id.0)
    }

    pub(super) fn guild_line(&mut self, id: u32, color: MessageColor, channel: ChatChannel, packet: u16) {
        let text = self.msg_text(id);
        self.talk_line(text, color, channel, packet);
    }

    /// Name of a member by character id, msgstringtable 581 "Nameless" when unknown (0x7DA4C0 / 0x7DB5D0).
    fn guild_member_name(&self, character_id: u32) -> String {
        self.client_state
            .follow(client_state().guild())
            .member_by_character(character_id)
            .map(|member| member.name.clone())
            .unwrap_or_else(|| self.msg_text(581))
    }

    fn leave_own_guild(&mut self) {
        self.client_state.follow_mut(client_state().guild()).clear();
        self.interface.close_window_with_class(WindowClass::Guild);
    }

    /// Handles one `NetworkEvent::Guild`.
    pub(crate) fn handle_guild_event(&mut self, event: GuildEvent, client_tick: ClientTick) {
        match event {
            // 0x0167, case 0x7A7572 (table 0x7AD978).
            GuildEvent::CreateResult(packet) => {
                guild_event!(self, "guild_created", serde_json::json!({ "result": packet.result }));
                match packet.result {
                    0 => {
                        // SendMsg to 0xD6 / 0xD5 / 0xD4: the helper windows close.
                        for class in [WindowClass::GuildTip, WindowClass::GuildCreate, WindowClass::GuildHelper] {
                            self.interface.close_window_with_class(class);
                        }
                        self.guild_line(374, CYAN, ChatChannel::Guild, 0x0167)
                    }
                    1 => self.guild_line(375, YELLOW, ChatChannel::Guild, 0x0167),
                    2 => self.guild_line(376, YELLOW, ChatChannel::Guild, 0x0167),
                    3 => self.guild_line(405, YELLOW, ChatChannel::Guild, 0x0167),
                    4 => self.guild_line(2687, YELLOW, ChatChannel::Guild, 0x0167),
                    _ => {}
                }
            }
            // 0x0169, case 0x7A762A (table 0x7AD98C).
            GuildEvent::InviteResult(packet) => {
                guild_event!(self, "guild_invite_result", serde_json::json!({ "result": packet.result }));
                match packet.result {
                    0 => self.guild_line(378, RED, ChatChannel::Guild, 0x0169),
                    1 => self.guild_line(379, RED, ChatChannel::Guild, 0x0169),
                    2 => self.guild_line(380, CYAN, ChatChannel::Guild, 0x0169),
                    3 => self.guild_line(381, RED, ChatChannel::Guild, 0x0169),
                    4 => self.guild_line(2090, RED, ChatChannel::Guild, 0x0169),
                    _ => {}
                }
            }
            // 0x016A, case 0x7A76B4: MakeWindow 0x46 (UIJoinGuildAcceptWnd), "(name)" + msgstringtable 377.
            GuildEvent::Invited(packet) => {
                guild_event!(
                    self,
                    "guild_invite",
                    serde_json::json!({ "guild_id": packet.guild_id, "guild_name": packet.guild_name }),
                );
                let text = format!("({}){}", packet.guild_name, self.msg_text(377));
                self.client_state.follow_mut(client_state().guild().invite()).replace((packet.guild_id, packet.guild_name));
                self.interface.close_window_with_class(WindowClass::GuildAccept);
                self.interface.open_window(GuildAcceptWindow::<false> { text });
            }
            // 0x0171, case 0x7A7E24: MakeWindow 0x48 (UIAllyGuildAcceptWnd), "(guild)" + msgstringtable 393.
            GuildEvent::AllyRequest(packet) => {
                guild_event!(
                    self,
                    "guild_ally_request",
                    serde_json::json!({ "account_id": packet.inviter_account_id.0, "guild_name": packet.guild_name }),
                );
                let text = format!("({}){}", packet.guild_name, self.msg_text(393));
                self.client_state
                    .follow_mut(client_state().guild().ally_invite())
                    .replace((packet.inviter_account_id.0, packet.guild_name));
                self.interface.close_window_with_class(WindowClass::GuildAllyAccept);
                self.interface.open_window(GuildAcceptWindow::<true> { text });
            }
            // 0x0173, case 0x7A7F02 (table 0x7AD9A0).
            GuildEvent::AllyResult(packet) => {
                guild_event!(self, "guild_ally_result", serde_json::json!({ "result": packet.result }));
                match packet.result {
                    0 => self.guild_line(394, YELLOW, ChatChannel::Guild, 0x0173),
                    1 => self.guild_line(395, YELLOW, ChatChannel::Guild, 0x0173),
                    2 => self.guild_line(396, CYAN, ChatChannel::Guild, 0x0173),
                    3 => self.guild_line(397, YELLOW, ChatChannel::Guild, 0x0173),
                    4 => self.guild_line(398, YELLOW, ChatChannel::Guild, 0x0173),
                    5 => self.guild_line(1717, YELLOW, ChatChannel::Guild, 0x0173),
                    _ => {}
                }
            }
            // 0x0181, case 0x7A8240 (table 0x7AD9B8).
            GuildEvent::HostileResult(packet) => {
                guild_event!(self, "guild_hostile_result", serde_json::json!({ "result": packet.result }));
                match packet.result {
                    0 => self.guild_line(495, CYAN, ChatChannel::Guild, 0x0181),
                    1 => self.guild_line(496, RED, ChatChannel::Guild, 0x0181),
                    2 => self.guild_line(497, RED, ChatChannel::Guild, 0x0181),
                    3 => self.guild_line(1718, RED, ChatChannel::Guild, 0x0181),
                    _ => {}
                }
            }
            // 0x015E, case 0x7A7885.
            GuildEvent::DisbandResult(packet) => {
                guild_event!(self, "guild_disbanded", serde_json::json!({ "reason": packet.reason }));
                match packet.reason {
                    0 => {
                        self.leave_own_guild();
                        self.guild_line(400, YELLOW, ChatChannel::Guild, 0x015E);
                    }
                    1 => self.guild_line(401, YELLOW, ChatChannel::System, 0x015E),
                    2 => self.guild_line(402, YELLOW, ChatChannel::Guild, 0x015E),
                    _ => {}
                }
            }
            // 0x0A83, 0x7DB5D0: own character -> 489 red; others -> 364 / 365 yellow.
            GuildEvent::MemberLeft(packet) => {
                let own = packet.character_id.0 == self.guild_character_id();
                guild_event!(
                    self,
                    "guild_member_left",
                    serde_json::json!({ "character_id": packet.character_id.0, "own": own, "reason": packet.reason }),
                );
                if own {
                    self.leave_own_guild();
                    self.guild_line(489, RED, ChatChannel::Guild, 0x0A83);
                } else {
                    let name = self.guild_member_name(packet.character_id.0);
                    self.client_state
                        .follow_mut(client_state().guild().members())
                        .retain(|member| member.character_id != packet.character_id.0);
                    let left = guild_fill(&self.msg_text(364), &[&name]);
                    let reason = guild_fill(&self.msg_text(365), &[&packet.reason]);
                    self.talk_line(left, YELLOW, ChatChannel::Guild, 0x0A83);
                    self.talk_line(reason, YELLOW, ChatChannel::Guild, 0x0A83);
                }
            }
            // 0x0A82, 0x7DA4C0: own character -> 490 red; others -> 370 / 371 yellow.
            GuildEvent::MemberExpelled(packet) => {
                let own = packet.character_id.0 == self.guild_character_id();
                guild_event!(
                    self,
                    "guild_member_expelled",
                    serde_json::json!({ "character_id": packet.character_id.0, "own": own, "reason": packet.reason }),
                );
                if own {
                    self.leave_own_guild();
                    self.guild_line(490, RED, ChatChannel::Guild, 0x0A82);
                } else {
                    let name = self.guild_member_name(packet.character_id.0);
                    self.client_state
                        .follow_mut(client_state().guild().members())
                        .retain(|member| member.character_id != packet.character_id.0);
                    let expelled = guild_fill(&self.msg_text(370), &[&name]);
                    let reason = guild_fill(&self.msg_text(371), &[&packet.reason]);
                    self.talk_line(expelled, YELLOW, ChatChannel::Guild, 0x0A82);
                    self.talk_line(reason, YELLOW, ChatChannel::Guild, 0x0A82);
                }
            }
            // 0x016F, 0x7DE740: stores the notice; prints "[ subject ]" / "[ body ]" (0xD33A30 / 0xD33A34) in 0x80FFFF.
            GuildEvent::Notice(packet) => {
                let subject = packet.subject.trim_end_matches('\0').to_owned();
                let body = packet.notice.trim_end_matches('\0').to_owned();
                guild_event!(self, "guild_notice", serde_json::json!({ "subject": subject, "body": body }));
                let guild = self.client_state.follow_mut(client_state().guild());
                guild.notice_subject = subject.clone();
                guild.notice_body = body.clone();
                guild.notice_subject_edit = subject.clone();
                guild.notice_body_edit = body.clone();
                // Printed only while /li is on ([0x1138C90], optioninfo.lub default ON).
                if self.client_state.follow(client_state().game_settings()).command("/loginout") {
                    for line in [subject, body] {
                        if !line.is_empty() {
                            self.talk_line(format!("[ {line} ]"), NOTICE, ChatChannel::System, 0x016F);
                        }
                    }
                }
            }
            // 0x017F, case 0x7A7D39: 0xB4FFB4, category 4, no balloon (0x786130 after the line is the chat-log file
            // writer). Skipped while /nm2 (/notalkmsg2, [0x1138CAC]) is on.
            GuildEvent::Chat(packet) => {
                let text = packet.message.trim_end_matches('\0').to_owned();
                let hidden = self.client_state.follow(client_state().game_settings()).command("/notalkmsg2");
                guild_event!(self, "guild_chat", serde_json::json!({ "text": text, "hidden": hidden }));
                if !hidden {
                    self.talk_line(text, GUILD_CHAT, ChatChannel::Guild, 0x017F);
                }
            }
            // 0x02F7, case 0x7A7A4B.
            GuildEvent::BelongInfo(packet) => {
                guild_event!(
                    self,
                    "guild_belong",
                    serde_json::json!({ "guild_id": packet.guild_id, "guild_name": packet.guild_name, "is_master": packet.is_master }),
                );
                let guild = self.client_state.follow_mut(client_state().guild());
                guild.id = packet.guild_id;
                guild.name = packet.guild_name;
                guild.is_master = packet.is_master != 0;
                guild.invite_right = packet.mode & 1 != 0;
                guild.emblem_version = packet.emblem_version;
            }
            // 0x014E, case 0x7A77A3: menu flags (0x1118B64).
            GuildEvent::MenuInterface(packet) => {
                let guild = self.client_state.follow_mut(client_state().guild());
                guild.menu_flags = packet.flags;
                guild.is_master = packet.flags & 0x80 != 0;
            }
            // 0x0B7B, 0x7DE3C0: master name falls back to msgstringtable 581.
            GuildEvent::Info(packet) => {
                let master = match packet.master_name.is_empty() {
                    true => self.msg_text(581),
                    false => packet.master_name,
                };
                let guild = self.client_state.follow_mut(client_state().guild());
                guild.id = packet.guild_id;
                guild.name = packet.guild_name;
                guild.master_name = master;
                guild.level = packet.level;
                guild.member_count = packet.member_count;
                guild.maximum_members = packet.maximum_member_count;
                guild.average_level = packet.average_level;
                guild.experience = packet.experience;
                guild.maximum_experience = packet.maximum_experience;
                guild.tax_points = packet.points;
                guild.manage_land = packet.manage_land;
                guild.emblem_version = packet.emblem_version;
                let missing = guild.emblem.as_ref().is_none_or(|emblem| emblem.version != packet.emblem_version);
                guild_event!(self, "guild_info", serde_json::json!({ "guild_id": packet.guild_id, "name": guild.name }));
                if missing && packet.emblem_version > 0 {
                    let _ = self.networking_system.request_guild_emblem_by_id(packet.guild_id);
                }
            }
            // 0x014C, 0x7E02D0.
            GuildEvent::Relations(packet) => {
                self.client_state.follow_mut(client_state().guild()).relations = packet
                    .relations
                    .into_iter()
                    .map(|entry| GuildRelation {
                        relation: entry.relation,
                        guild_id: entry.guild_id,
                        name: entry.name,
                    })
                    .collect();
            }
            // 0x0185, case 0x7A82E8: adds the relation and refreshes the window, no chat line.
            GuildEvent::RelationAdded(packet) => {
                let guild = self.client_state.follow_mut(client_state().guild());
                guild.relations.retain(|relation| relation.guild_id != packet.guild_id);
                guild.relations.push(GuildRelation {
                    relation: packet.relation,
                    guild_id: packet.guild_id,
                    name: packet.name,
                });
            }
            // 0x0184, case 0x7A82C0.
            GuildEvent::RelationDeleted(packet) => {
                self.client_state
                    .follow_mut(client_state().guild().relations())
                    .retain(|relation| !(relation.guild_id == packet.guild_id && relation.relation == packet.relation));
            }
            // 0x0B7D, 0x7DF7A0: the whole member list.
            GuildEvent::Members(packet) => {
                let guild = self.client_state.follow_mut(client_state().guild());
                let old = std::mem::take(&mut guild.members);
                guild.members = packet
                    .members
                    .into_iter()
                    .map(|entry| {
                        let mut member = member_from_entry(entry);
                        member.map_position = old
                            .iter()
                            .find(|known| known.account_id == member.account_id)
                            .and_then(|known| known.map_position);
                        member
                    })
                    .collect();
                #[cfg(feature = "mcp")]
                let names: Vec<String> = guild.members.iter().map(|member| member.name.clone()).collect();
                guild_event!(self, "guild_members", serde_json::json!({ "members": names }));
            }
            // 0x016D, case 0x7A7B00: online flag; offline members leave the minimap (SendMsg 0xAB). SendMsg 0x8C prints,
            // while /li is on, MSI 485 (status 1) / 486 (status 0) with the member name, cyan, guild category.
            // 0x016D / 0x01F2: MSI 485 / 486 cyan (0x791D5F, only while /li [0x1138C90] is on).
            GuildEvent::MemberStatus(packet) => {
                let mut name = None;
                if let Some(member) = self.client_state.follow_mut(client_state().guild()).member_mut(packet.account_id.0) {
                    member.online = packet.status != 0;
                    if packet.status == 0 {
                        member.map_position = None;
                    }
                    name = Some(member.name.clone());
                }
                if let Some(name) = name
                    && self.client_state.follow(client_state().game_settings()).command("/loginout")
                {
                    let id = if packet.status != 0 { 485 } else { 486 };
                    let line = guild_fill(&self.msg_text(id), &[&name]);
                    self.talk_line(line, CYAN, ChatChannel::Guild, 0x016D);
                }
            }
            // 0x0156, case 0x7A77C3.
            GuildEvent::MemberPositionChanged(packet) => {
                let guild = self.client_state.follow_mut(client_state().guild());
                for entry in packet.members {
                    if let Some(member) = guild.member_mut(entry.account_id.0) {
                        member.position_id = entry.position_id;
                    }
                }
            }
            // 0x01EB, case 0x7A5414: other members' map position (SendMsg 0xAA to the minimap).
            GuildEvent::MemberMapPosition(packet) => {
                if packet.entity_id.0 != self.guild_account_id()
                    && let Some(member) = self.client_state.follow_mut(client_state().guild()).member_mut(packet.entity_id.0)
                {
                    member.map_position = Some((packet.position.x, packet.position.y));
                }
            }
            // 0x0166, 0x7E1200: position names.
            GuildEvent::PositionNames(packet) => {
                let guild = self.client_state.follow_mut(client_state().guild());
                for entry in packet.positions {
                    match guild.positions.iter_mut().find(|position| position.position_id == entry.position_id) {
                        Some(position) => position.name = entry.name,
                        None => guild.positions.push(GuildPosition {
                            position_id: entry.position_id,
                            name: entry.name,
                            ..GuildPosition::default()
                        }),
                    }
                }
            }
            // 0x0174, 0x7DA830: position rights (0x0160, the full list, follows below).
            GuildEvent::PositionInfoChanged(packet) => {
                let guild = self.client_state.follow_mut(client_state().guild());
                for entry in packet.positions {
                    let index = match guild.positions.iter().position(|position| position.position_id == entry.position_id) {
                        Some(index) => index,
                        None => {
                            guild.positions.push(GuildPosition::default());
                            guild.positions.len() - 1
                        }
                    };
                    let position = &mut guild.positions[index];
                    *position = GuildPosition {
                        position_id: entry.position_id,
                        name: entry.name,
                        mode: entry.mode,
                        ranking: entry.ranking,
                        pay_rate: entry.pay_rate,
                        listed: position.listed,
                    };
                }
            }
            // 0x0160, 0x7E13E0: the position list rebuilt from the packet (ranking, rights, pay rate; names stay).
            GuildEvent::PositionList(packet) => {
                let guild = self.client_state.follow_mut(client_state().guild());
                for position in &mut guild.positions {
                    position.listed = false;
                }
                for entry in packet.positions {
                    let index = match guild.positions.iter().position(|position| position.position_id == entry.position_id) {
                        Some(index) => index,
                        None => {
                            guild.positions.push(GuildPosition {
                                position_id: entry.position_id,
                                ..GuildPosition::default()
                            });
                            guild.positions.len() - 1
                        }
                    };
                    let position = &mut guild.positions[index];
                    position.mode = entry.mode;
                    position.ranking = entry.ranking;
                    position.pay_rate = entry.pay_rate;
                    position.listed = true;
                }
            }
            // 0x01D6, case 0x7C6ED0: property 9 of the map type, type 8 or 0x12 set world +0x4C, the overhead emblems'
            // condition.
            GuildEvent::MapPropertyType(packet) => {
                self.client_state.follow_mut(client_state().guild()).map_type(packet.map_type);
                // 0x7C6EEE: the type is also the current map type [0x1133C50] (the cart's 0x746B70 key).
                self.client_state.follow_mut(client_state().cart()).map_type = packet.map_type;
                guild_event!(self, "guild_map_type", serde_json::json!({ "map_type": packet.map_type }));
            }
            // 0x099B, 0x7AF240: the property flags of the map type; bit 2 (property 9) sets world +0x4C.
            GuildEvent::MapProperty(packet) => {
                self.client_state
                    .follow_mut(client_state().guild())
                    .map_property(packet.map_type, packet.flags);
                // 0x7AF34C..0x7AF35A (bit 9 -> property 0x28) and 0x7AF384 (current type), read by MakeWindow 0x28.
                self.client_state
                    .follow_mut(client_state().cart())
                    .map_property(packet.map_type, packet.flags);
                guild_event!(
                    self,
                    "guild_map_property",
                    serde_json::json!({ "map_type": packet.map_type, "flags": packet.flags }),
                );
            }
            // 0x0A30: guild and position names of a player (the hover line of players outside the own guild).
            GuildEvent::PlayerDetails(packet) => {
                let player = self
                    .client_state
                    .follow_mut(client_state().guild().players())
                    .entry(packet.character_id.0)
                    .or_default();
                player.guild_name = packet.guild_name;
                player.position = packet.position_name;
            }
            // 0x0162, 0x7BE820.
            GuildEvent::Skills(packet) => {
                let job_id = self
                    .client_state
                    .try_follow(this_entity())
                    .map(crate::world::Entity::get_job_id)
                    .unwrap_or(ragnarok_packets::JobId(0));
                let skills = packet
                    .skills
                    .into_iter()
                    .map(|entry| {
                        let resource = &self.library.get::<SkillListInformation>(SkillId(entry.skill_id)).file_name;
                        let icon = self.texture_loader.get_or_load(&skill_icon_path(resource), ImageType::Color).ok();
                        // 0x5F5130 draws the GetSkillName (0xA11290) name, not the packet's.
                        let name_id = SkillId(super::state::skill_name_id(entry.skill_id));
                        let name = <SkillListInformation as crate::world::Table>::try_get(&self.library, name_id)
                            .map_or_else(|| "Unknown-Skill".to_owned(), |information| information.name.clone());
                        let learnable = self
                            .async_loader
                            .request_learnable_skill_load(job_id, SkillId(entry.skill_id), client_tick);
                        GuildSkill {
                            learnable,
                            skill_id: entry.skill_id,
                            kind: entry.kind,
                            level: entry.level,
                            sp: entry.sp,
                            name,
                            icon,
                            upgradable: entry.upgradable,
                        }
                    })
                    .collect();
                let guild = self.client_state.follow_mut(client_state().guild());
                guild.skill_point = packet.skill_point;
                guild.skills = skills;
                // msg 0x17 rebuilds the list, then 0x5F6DF0 clamps the scroll.
                let rows = guild.skill_rows().len();
                guild.skill_scroll = super::state::clamp_skill_scroll(guild.skill_scroll as isize, rows);
            }
            // 0x0B7C, 0x7DD250: the expel list.
            GuildEvent::ExpelList(packet) => {
                self.client_state.follow_mut(client_state().guild()).expelled = packet
                    .entries
                    .into_iter()
                    .map(|entry| GuildExpelled {
                        name: entry.name,
                        reason: entry.reason,
                    })
                    .collect();
            }
            // 0x0152, case 0x7A7336: emblem bitmap of a guild, kept in the emblem cache of every guild (0x86C830).
            GuildEvent::Emblem(packet) => {
                let guild = self.client_state.follow_mut(client_state().guild());
                let emblem = decode_emblem(&packet.data, packet.emblem_id);
                guild_event!(
                    self,
                    "guild_emblem",
                    serde_json::json!({ "guild_id": packet.guild_id, "version": packet.emblem_id, "decoded": emblem.is_some() }),
                );
                guild.emblem_requests.remove(&packet.guild_id);
                if let Some(emblem) = emblem {
                    if packet.guild_id == guild.id {
                        guild.emblem = Some(emblem.clone());
                    }
                    guild.emblems.insert(packet.guild_id, emblem);
                }
            }
            // 0x0B47, 0x7F6000: a player's emblem changed; the own guild's new version is downloaded.
            GuildEvent::EmblemChanged(packet) => {
                let guild = self.client_state.follow_mut(client_state().guild());
                if packet.guild_id == guild.id && guild.id != 0 {
                    guild.emblem_version = packet.emblem_id;
                    let missing = guild.emblem.as_ref().is_none_or(|emblem| emblem.version != packet.emblem_id);
                    // rAthena parses 0x0B46 as CZ_REQ_ADD_NEW_EMBLEM (a master's version change, answered with 0x0B47), so
                    // asking with it loops 0x0B47 -> 0x0B46 until the map server drops the client: 0x0151 asks for the image.
                    if missing && packet.emblem_id > 0 {
                        let _ = self.networking_system.request_guild_emblem_by_id(packet.guild_id);
                    }
                }
            }
            // 0x0AFD, 0x7F4C80: a player's position title, drawn after the guild name ("%s [%s]") of the name label.
            GuildEvent::PositionText(packet) => {
                let position = packet.position.trim_end_matches('\0').to_owned();
                guild_event!(
                    self,
                    "guild_position_text",
                    serde_json::json!({ "account_id": packet.account_id.0, "position": position }),
                );
                self.client_state
                    .follow_mut(client_state().guild().titles())
                    .insert(packet.account_id.0, position);
            }
            // 0x0B27, 0x7FB760.
            GuildEvent::Castles(packet) => {
                self.client_state.follow_mut(client_state().guild()).castles = packet.castles;
            }
            // 0x0B2D, 0x804EA0: message box (type 0, "Message", 250x130) with MSI 3632 of (castle name, defense, 100,
            // economy, 100).
            GuildEvent::CastleInvestment(packet) => {
                guild_event!(
                    self,
                    "guild_castle_investment",
                    serde_json::json!({ "castle": packet.castle_id, "economy": packet.economy, "defense": packet.defense }),
                );
                let name = agit_name(&self.game_file_loader, packet.castle_id).unwrap_or_default();
                let text = guild_fill(&self.msg_text(3632), &[
                    &name,
                    &packet.defense.to_string(),
                    "100",
                    &packet.economy.to_string(),
                    "100",
                ]);
                self.guild_message(text, "Message", (250.0, 130.0));
            }
            // 0x0B2E, 0x804FC0: 1 -> 1090, 2 -> 3633, red, category 0.
            GuildEvent::CastleMoveResult(packet) => match packet.result {
                1 => self.guild_line(1090, RED, ChatChannel::System, 0x0B2E),
                2 => self.guild_line(3633, RED, ChatChannel::System, 0x0B2E),
                _ => {}
            },
        }
        if !self.interface.is_window_with_class_open(WindowClass::Guild) {
            return;
        }
        // The window shows the guild only while there is one (without one Alt+G opens UIGuildHelperWnd).
        if self.client_state.follow(client_state().guild()).id == 0 {
            self.interface.close_window_with_class(WindowClass::Guild);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::guild_fill;

    #[test]
    fn loads_the_skill_icon_from_the_utf8_folder() {
        // 유저인터페이스 in UTF-8 (the texture root of the GRF), not its CP949 bytes read as Latin-1.
        let path = super::skill_icon_path("gd_approval");
        assert_eq!(&path.as_bytes()[..21], [
            0xEC, 0x9C, 0xA0, 0xEC, 0xA0, 0x80, 0xEC, 0x9D, 0xB8, 0xED, 0x84, 0xB0, 0xED, 0x8E, 0x98, 0xEC, 0x9D, 0xB4, 0xEC, 0x8A,
            0xA4
        ]);
        assert!(path.ends_with("\\item\\gd_approval.bmp"));
    }

    #[test]
    fn fills_in_order() {
        assert_eq!(guild_fill("%s has left the guild.", &["Bot"]), "Bot has left the guild.");
        assert_eq!(guild_fill("no args", &["x"]), "no args");
        assert_eq!(guild_fill("%s: %d / %d", &["%d", "5", "100"]), "%d: 5 / 100");
    }

    #[test]
    fn places_the_overhead_emblem() {
        assert_eq!(super::emblem_overhead_area((640.0, 400.0), (1280.0, 720.0), 1.0, false), (620.0, 250.0, 24.0));
        assert_eq!(super::emblem_overhead_area((640.0, 400.0), (1280.0, 720.0), 1.0, true).2, 28.0);
    }

    #[test]
    fn decodes_a_compressed_bitmap() {
        use std::io::Write;

        let mut image = image::RgbImage::new(24, 24);
        image.put_pixel(0, 0, image::Rgb([255, 0, 255]));
        image.put_pixel(1, 0, image::Rgb([10, 20, 30]));
        let mut bitmap = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bitmap, image::ImageFormat::Bmp).unwrap();
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(bitmap.get_ref()).unwrap();
        let emblem = super::decode_emblem(&encoder.finish().unwrap(), 3).unwrap();
        assert_eq!((emblem.width, emblem.height, emblem.version), (24, 24, 3));
        assert_eq!(emblem.rgba[3], 0);
        assert_eq!(&emblem.rgba[4..8], &[10, 20, 30, 255]);
    }
}
