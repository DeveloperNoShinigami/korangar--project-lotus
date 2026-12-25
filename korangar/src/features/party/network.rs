//! Network events of the party. Chat lines, colours and categories follow kro_c1.exe (COLORREF 0x00BBGGRR; category
//! 1 -> `ChatChannel::Normal`, 3 -> `Party`, 8 / 11 -> `System` because the chat feature has no channel for them).

use korangar_networking::{MessageColor, PartyEvent};
use ragnarok_packets::{ClientTick, EntityId, PartyListEntry};

use super::state::{PartyMember, PartyStatePathExt};
use super::windows::PartyAcceptWindow;
use crate::Client;
use crate::features::chat::{BUBBLE_MS, ChatBubble, ChatChannel, TalkStatePathExt, bubble_now_ms};
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{ItemName, ItemNameKey};

pub(super) const CYAN: MessageColor = MessageColor::Rgb { red: 0, green: 255, blue: 255 }; // 0xFFFF00
pub(super) const RED: MessageColor = MessageColor::Rgb { red: 255, green: 0, blue: 0 }; // 0x0000FF
const YELLOW: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 0 }; // 0x00FFFF
const CONFIG: MessageColor = MessageColor::Rgb { red: 255, green: 255, blue: 100 }; // 0x64FFFF
const OWN_CHAT: MessageColor = MessageColor::Rgb { red: 255, green: 200, blue: 0 }; // 0x00C8FF
const OTHER_CHAT: MessageColor = MessageColor::Rgb { red: 255, green: 200, blue: 200 }; // 0xC8C8FF

/// `%s` / `%d` of a msgstringtable row, filled in order.
pub(crate) fn fill(format: &str, arguments: &[&str]) -> String {
    let mut text = format.to_owned();
    for argument in arguments {
        let next = [text.find("%s"), text.find("%d")].into_iter().flatten().min();
        if let Some(index) = next {
            text.replace_range(index..index + 2, argument);
        }
    }
    text
}

fn member_from_entry(entry: PartyListEntry) -> PartyMember {
    PartyMember {
        account_id: entry.account_id.0,
        character_id: entry.character_id.0,
        name: entry.name,
        map_name: entry.map_name,
        leader: entry.leader == 0,
        online: entry.offline == 0,
        job: entry.job,
        level: entry.level,
        ..PartyMember::default()
    }
}

/// Records an MCP event (mcp builds only; the JSON is not even built otherwise).
macro_rules! party_event {
    ($client:expr, $name:literal, $data:expr $(,)?) => {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, $data);
        }
    };
}
impl Client {
    pub(crate) fn own_account_id(&self) -> u32 {
        self.saved_login_data.as_ref().map_or(0, |login_data| login_data.account_id.0)
    }

    fn party_line(&mut self, id: u32, color: MessageColor, channel: ChatChannel, packet: u16) {
        let text = self.msg_text(id);
        self.talk_line(text, color, channel, packet);
    }

    pub(crate) fn refresh_party_title(&mut self) {
        let party_text = self.msg_text(103);
        let party = self.client_state.follow_mut(client_state().party());
        party.title = match party.name.is_empty() {
            true => party_text,
            false => format!("{party_text}({})", party.name),
        };
    }

    /// Handles one `NetworkEvent::Party`.
    pub(crate) fn handle_party_event(&mut self, event: PartyEvent, client_tick: ClientTick) {
        self.handle_party_packet(event, client_tick);
        self.refresh_party_title();
    }

    fn handle_party_packet(&mut self, event: PartyEvent, _client_tick: ClientTick) {
        match event {
            event @ (PartyEvent::BookingRegisterResult(_)
            | PartyEvent::BookingSearchResult(_)
            | PartyEvent::BookingDeleteResult(_)
            | PartyEvent::BookingInsert(_)
            | PartyEvent::BookingUpdate(_)
            | PartyEvent::BookingDelete(_)) => self.handle_booking_event(event),
            event @ (PartyEvent::JoinRequested(_) | PartyEvent::JoinResult(_)) => self.handle_agency_event(event),
            // 0x00FA, kro_c1.exe case 0x7A492F.
            PartyEvent::CreateResult(packet) => {
                party_event!(self, "party_created", serde_json::json!({ "result": packet.result }));
                match packet.result {
                    0 => {
                        self.party_line(77, CYAN, ChatChannel::Normal, 0x00FA);
                        // MakeWindow 0x22 (UIMessengerGroupWnd).
                        if !self.interface.is_window_with_class_open(WindowClass::Party) {
                            self.open_messenger(false);
                        }
                    }
                    1 => self.party_line(78, RED, ChatChannel::Normal, 0x00FA),
                    2 => self.party_line(79, RED, ChatChannel::Normal, 0x00FA),
                    3 => self.party_line(1387, RED, ChatChannel::Normal, 0x00FA),
                    _ => {}
                }
            }
            // 0x02C5, handler 0x7B2790 (tables 0x7B2A18 / 0x7B2A2C).
            PartyEvent::InviteResult(packet) => {
                party_event!(self, "party_invite_result", serde_json::json!({ "name": packet.name, "result": packet.result }));
                let (text, color) = match packet.result {
                    0 => (self.msg_text(80), RED),
                    1 => (format!("{}{}", packet.name, self.msg_text(2060)), RED),
                    2 => (format!("{}{}", packet.name, self.msg_text(2061)), CYAN),
                    3 => (self.msg_text(83), RED),
                    4 => (self.msg_text(608), RED),
                    5 => (self.msg_text(1324), RED),
                    7 => (self.msg_text(71), RED),
                    8 => (fill(&self.msg_text(1388), &[&packet.name]), RED),
                    9 => (self.msg_text(1871), RED),
                    10 => (self.msg_text(3027), RED),
                    11 => (self.msg_text(3226), RED),
                    18 => (self.msg_text(3634), RED),
                    _ => return,
                };
                self.talk_line(text, color, ChatChannel::Normal, 0x02C5);
            }
            // 0x02C6, case 0x7A4A42: MakeWindow 0x23 (UIJoinPartyAcceptWnd).
            PartyEvent::Invited(packet) => {
                party_event!(
                    self,
                    "party_invite",
                    serde_json::json!({ "party_id": packet.party_id.0, "party_name": packet.party_name }),
                );
                let text = format!("({}){}", packet.party_name, self.msg_text(94));
                self.client_state.follow_mut(client_state().party().invite()).replace((packet.party_id.0, packet.party_name));
                self.interface.close_window_with_class(WindowClass::PartyAccept);
                self.interface.open_window(PartyAcceptWindow { text });
            }
            // 0x02C9, handler 0x7CE550.
            PartyEvent::InviteConfig(packet) => {
                let refuse = packet.allowed != 0;
                *self.client_state.follow_mut(client_state().party().refuse_invites()) = refuse;
                self.party_line(if refuse { 1325 } else { 1326 }, CONFIG, ChatChannel::Normal, 0x02C9);
            }
            // 0x0105, handler 0x7BA750.
            PartyEvent::MemberRemoved(packet) => {
                party_event!(
                    self,
                    "party_member_removed",
                    serde_json::json!({ "name": packet.name, "account_id": packet.account_id.0, "result": packet.result }),
                );
                match packet.result {
                    0 | 1 => {
                        let own = packet.account_id.0 == self.own_account_id()
                            || *self.client_state.follow(client_state().player_name()) == packet.name;
                        if own {
                            self.party_line(84, CYAN, ChatChannel::Normal, 0x0105);
                            let party = self.client_state.follow_mut(client_state().party());
                            party.name.clear();
                            party.members.clear();
                            self.interface.close_window_with_class(WindowClass::PartySetup);
                            self.interface.close_window_with_class(WindowClass::PartyInvite);
                        } else {
                            self.client_state
                                .follow_mut(client_state().party().members())
                                .retain(|member| member.account_id != packet.account_id.0);
                        }
                    }
                    2 => self.party_line(1872, RED, ChatChannel::Normal, 0x0105),
                    3 => self.party_line(1873, RED, ChatChannel::Normal, 0x0105),
                    _ => {}
                }
            }
            // 0x07D8, handler 0x7D0F70: three yellow category 11 lines.
            PartyEvent::Options(packet) => {
                let party = self.client_state.follow_mut(client_state().party());
                party.experience = packet.experience;
                party.item_pickup = packet.item_pickup;
                party.item_share = packet.item_share;
                party_event!(
                    self,
                    "party_options",
                    serde_json::json!({ "experience": packet.experience, "item_pickup": packet.item_pickup, "item_share": packet.item_share }),
                );

                let setup = self.msg_text(291);
                let experience = match packet.experience {
                    0 => self.msg_text(287),
                    1 => self.msg_text(288),
                    _ => format!("{}({})", self.msg_text(287), self.msg_text(1535)),
                };
                let pickup = self.msg_text(if packet.item_pickup == 0 { 287 } else { 290 });
                let share = self.msg_text(if packet.item_share == 0 { 287 } else { 288 });
                for (label, value) in [(292, experience), (293, pickup), (738, share)] {
                    let line = format!("{setup} - {} : {value}", self.msg_text(label));
                    self.talk_line(line, YELLOW, ChatChannel::System, 0x07D8);
                }
            }
            // 0x07FC, handler 0x7B9A70.
            PartyEvent::LeaderChanged(packet) => {
                let party = self.client_state.follow_mut(client_state().party());
                let Some(name) = party.member(packet.new_leader.0).map(|member| member.name.clone()) else {
                    return;
                };
                if let Some(old) = party.member_mut(packet.old_leader.0) {
                    old.leader = false;
                }
                if let Some(new) = party.member_mut(packet.new_leader.0) {
                    new.leader = true;
                }
                party_event!(self, "party_leader", serde_json::json!({ "name": name }));
                let text = fill(&self.msg_text(1552), &[&name]);
                self.talk_line(text, YELLOW, ChatChannel::System, 0x07FC);
            }
            // 0x0109, handler 0x7C6920: own line 0xC8FF, others 0xC8C8FF, category 3, then the speaker's balloon.
            PartyEvent::Chat(packet) => {
                let own = packet.account_id.0 == self.own_account_id();
                let text = packet.message.trim_end_matches('\0').to_owned();
                self.talk_line(text.clone(), if own { OWN_CHAT } else { OTHER_CHAT }, ChatChannel::Party, 0x0109);

                let entity_id = EntityId(packet.account_id.0);
                let now = bubble_now_ms();
                let bubbles = self.client_state.follow_mut(client_state().chat().bubbles());
                bubbles.retain(|bubble| bubble.entity_id != entity_id && bubble.expires_ms > now);
                bubbles.push(ChatBubble {
                    entity_id,
                    text,
                    expires_ms: now + BUBBLE_MS,
                });
            }
            // 0x080E (inline case 0x7A5301): the window's bar and the bar under the member.
            PartyEvent::MemberHealth(packet) => {
                if let Some(member) = self.client_state.follow_mut(client_state().party()).member_mut(packet.account_id.0) {
                    member.hp = packet.health_points;
                    member.max_hp = packet.maximum_health_points;
                }
                if let Some(entity) = self
                    .client_state
                    .follow_mut(client_state().entities())
                    .iter_mut()
                    .find(|entity| entity.get_entity_id().0 == packet.account_id.0)
                {
                    entity.update_health(packet.health_points as usize, packet.maximum_health_points as usize);
                }
            }
            // 0x0107 (inline case 0x7A53EC).
            PartyEvent::MemberPosition(packet) => {
                if let Some(member) = self.client_state.follow_mut(client_state().party()).member_mut(packet.account_id.0) {
                    member.position = (packet.x >= 0 && packet.y >= 0).then_some((packet.x, packet.y));
                }
            }
            // 0x0AB2 (0x815BC0).
            PartyEvent::MemberDead(packet) => {
                if let Some(member) = self.client_state.follow_mut(client_state().party()).member_mut(packet.account_id.0) {
                    member.dead = packet.dead != 0;
                }
            }
            // 0x0ABD (0x803780).
            PartyEvent::MemberInfo(packet) => {
                if let Some(member) = self.client_state.follow_mut(client_state().party()).member_mut(packet.account_id.0) {
                    member.job = packet.job_id;
                    member.level = packet.level;
                }
            }
            // 0x0AE4 (0x7F4510).
            PartyEvent::MemberAdded(packet) => {
                party_event!(
                    self,
                    "party_member_added",
                    serde_json::json!({ "name": packet.name, "account_id": packet.account_id.0, "party_name": packet.party_name }),
                );
                let party = self.client_state.follow_mut(client_state().party());
                party.name = packet.party_name;
                party.item_pickup = packet.item_pickup;
                party.item_share = packet.item_share;
                let position = (packet.x >= 0 && packet.y >= 0).then_some((packet.x, packet.y));
                let index = match party.members.iter().position(|member| member.account_id == packet.account_id.0) {
                    Some(index) => index,
                    None => {
                        party.members.push(PartyMember::default());
                        party.members.len() - 1
                    }
                };
                let member = &mut party.members[index];
                member.account_id = packet.account_id.0;
                member.character_id = packet.character_id.0;
                member.name = packet.name;
                member.map_name = packet.map_name;
                member.leader = packet.leader == 0;
                member.online = packet.offline == 0;
                member.job = packet.job;
                member.level = packet.level;
                member.position = position;
            }
            // 0x0AE5 (0x7F4B90): the whole list; HP, death and positions of known members are kept.
            PartyEvent::List(packet) => {
                let party = self.client_state.follow_mut(client_state().party());
                party.name = packet.party_name;
                let old = std::mem::take(&mut party.members);
                party.members = packet
                    .members
                    .into_iter()
                    .map(|entry| {
                        let mut member = member_from_entry(entry);
                        if let Some(known) = old.iter().find(|known| known.account_id == member.account_id) {
                            member.hp = known.hp;
                            member.max_hp = known.max_hp;
                            member.dead = known.dead;
                            member.position = known.position;
                        }
                        member
                    })
                    .collect();
                #[cfg(feature = "mcp")]
                let names: Vec<String> = party.members.iter().map(|member| member.name.clone()).collect();
                #[cfg(feature = "mcp")]
                let party_name = party.name.clone();
                party_event!(self, "party_list", serde_json::json!({ "party_name": party_name, "members": names }));
            }
            // 0x0B67 (0x7FB980): "%s has acquired %s." (1276), 0xFFFF00, category 8; not for the own pickups.
            PartyEvent::ItemPickup(packet) => {
                if packet.account_id.0 == self.own_account_id() {
                    return;
                }
                let Some(name) = self
                    .client_state
                    .follow(client_state().party())
                    .member(packet.account_id.0)
                    .map(|member| member.name.clone())
                else {
                    return;
                };
                let item = self
                    .library
                    .get::<ItemName>(ItemNameKey {
                        item_id: packet.item_id,
                        is_identified: packet.identified != 0,
                    })
                    .to_string();
                // ponytail: refine prefix only; the exe's full name builder (0x92D720) also adds cards and slots.
                let item = match packet.refine {
                    0 => item,
                    refine => format!("+{refine} {item}"),
                };
                let text = fill(&self.msg_text(1276), &[&name, &item]);
                self.talk_line(text, CYAN, ChatChannel::System, 0x0B67);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fill;

    #[test]
    fn fills_in_order() {
        assert_eq!(fill("%s has acquired %s.", &["Bot", "Apple"]), "Bot has acquired Apple.");
        assert_eq!(fill("Party leader is '%s'.", &["Bot"]), "Party leader is 'Bot'.");
        assert_eq!(fill("no args", &["x"]), "no args");
    }
}
