//! Network events of the achievement slice (kro_c1.exe handler addresses in the comments).

use korangar_networking::{AchievementsEvent, MessageColor};
use ragnarok_packets::ClientTick;

use super::data;
use super::state::Ranking;
use crate::Client;
use crate::features::chat::{ChatChannel, bubble_now_ms};
use crate::features::item_name::ItemNameStatePathExt;
use crate::state::{ClientStatePathExt, client_state, this_entity};

/// Reports an MCP event (nothing without the `mcp` feature).
macro_rules! mcp_event {
    ($client:expr, $name:expr, $json:tt) => {{
        #[cfg(feature = "mcp")]
        if let Some(mcp) = $client.mcp.as_ref() {
            mcp.push_event($name, serde_json::json!($json));
        }
    }};
}

const DIVIDER: &str = "===========================================";

fn rgb(red: u8, green: u8, blue: u8) -> MessageColor {
    MessageColor::Rgb { red, green, blue }
}

/// 0x9084C0: the header text and the (header, entry) colours of a ranking type (COLORREF BGR in the exe).
fn style(kind: u16) -> (&'static str, MessageColor, MessageColor) {
    match kind {
        0 => ("========== BLACKSMITH RANK ============", rgb(155, 155, 155), rgb(205, 205, 205)),
        1 => ("=========== ALCHEMIST RANK =============", rgb(155, 205, 155), rgb(205, 255, 205)),
        2 => ("============ TAEKWON RANK =============", rgb(155, 155, 205), rgb(205, 205, 255)),
        _ => ("=========== KILLER RANK ==============", rgb(155, 155, 155), rgb(205, 205, 205)),
    }
}

impl Client {
    /// Handles one `NetworkEvent::Achievements`.
    pub(crate) fn handle_achievements_event(&mut self, event: AchievementsEvent, _client_tick: ClientTick) {
        let table = data::data(&self.game_file_loader);
        match event {
            // 0x7A9C3B -> 0x7F90B0: the globals, every entry into the store, the window refreshes.
            AchievementsEvent::List(packet) => {
                mcp_event!(self, "achievements_list", { "count": packet.acheivement_data.len(), "score": packet.total_score, "level": packet.level });
                let disable = self.msg_text(2686);
                let state = self.client_state.follow_mut(client_state().achievements());
                state.disable_title = disable;
                state.receive_list(table, &packet);
            }
            // 0x7F56F0: a record that became complete shows the notice MSI 2681 "< %s > achieved.".
            AchievementsEvent::Update(packet) => {
                let id = packet.acheivement_data.acheivement_id;
                let newly = self.client_state.follow_mut(client_state().achievements()).receive_update(table, &packet);
                mcp_event!(self, "achievement_update", { "id": id, "completed": packet.acheivement_data.is_completed, "newly_completed": newly, "score": packet.total_score });
                if newly {
                    let name = table.info(id).map_or_else(|| id.to_string(), |info| info.title.clone());
                    // ponytail: the balloon with sound (window 0x133) is not drawn; the notice itself and effect 0x446 are.
                    let text = self.msg_text(2681).replacen("%s", &name, 1);
                    self.client_state.follow_mut(client_state().achievements()).notice = Some((text, bubble_now_ms()));
                    if let Some(own) = self.client_state.try_follow(this_entity()).map(|player| player.get_entity_id()) {
                        self.effect_registry_launch(own, 0x446);
                    }
                }
            }
            // 0x7A9CB3 -> 0x7F5AD0.
            AchievementsEvent::RewardAck(packet) => {
                mcp_event!(self, "achievement_reward", { "result": packet.result, "id": packet.achievement_id });
                let state = self.client_state.follow_mut(client_state().achievements());
                state.waiting = false;
                if packet.result == 0 {
                    state.reward_taken(table, packet.achievement_id);
                }
            }
            // 0x7A9CCD -> 0x7F68F0: result 0 stores the worn title (0x1139988) and rebuilds the own name card.
            AchievementsEvent::TitleAck(packet) => {
                mcp_event!(self, "title_ack", { "result": packet.result, "title": packet.title_id });
                if packet.result == 0 {
                    let own = self.client_state.try_follow(this_entity()).map(|player| player.get_entity_id().0);
                    let state = self.client_state.follow_mut(client_state().achievements());
                    state.own_title = packet.title_id;
                    if let Some(own) = own {
                        state.set_player_title(own, packet.title_id);
                    }
                }
            }
            // 0x0A30 -> 0x7F0050: the title id kept with the name card of the player.
            AchievementsEvent::PlayerTitle { account_id, title_id } => {
                self.client_state.follow_mut(client_state().achievements()).set_player_title(account_id, title_id);
            }
            // 0x7A3288 -> 0x7AF7F0: one chat line by type.
            AchievementsEvent::RankingPoints(packet) => {
                mcp_event!(self, "ranking_points", { "type": packet.ranking_type, "points": packet.points, "total": packet.total });
                let id = match packet.ranking_type {
                    0 => 901,
                    1 => 902,
                    2 => 926,
                    3 => 953,
                    _ => return,
                };
                let (_, _, color) = style(packet.ranking_type);
                let line = self.msg_text(id).replacen("%d", &packet.points.to_string(), 1).replacen("%d", &packet.total.to_string(), 1);
                self.talk_line(line, color, ChatChannel::System, 0x097E);
            }
            // 0x7AA5C2 -> 0x7B4560 -> 0x899C30 -> CShowRankingScheduler 0x908A40: the list goes to the chat box.
            AchievementsEvent::Ranking(packet) => {
                let entries: Vec<(u32, u32)> = packet.character_ids.iter().copied().zip(packet.points.iter().copied()).collect();
                self.client_state.follow_mut(client_state().achievements()).rankings.retain(|ranking| ranking.kind != packet.ranking_type);
                self.client_state.follow_mut(client_state().achievements()).rankings.push(Ranking {
                    kind: packet.ranking_type,
                    entries: entries.clone(),
                    own_points: packet.own_points,
                });
                let (header, header_color, color) = style(packet.ranking_type);
                let nameless = self.msg_text(581);
                self.talk_line(header.to_owned(), header_color, ChatChannel::System, 0x0AF6);
                for (index, (character_id, points)) in entries.iter().enumerate() {
                    let name = self.achievement_character_name(*character_id).unwrap_or_else(|| nameless.clone());
                    self.talk_line(format!("[ {:2} ] {}  :  {:4} POINT", index + 1, name, points), color, ChatChannel::System, 0x0AF6);
                }
                self.talk_line(DIVIDER.to_owned(), color, ChatChannel::System, 0x0AF6);
                self.talk_line(format!("MY POINT :  {:4} POINT ", packet.own_points), color, ChatChannel::System, 0x0AF6);
                self.talk_line(DIVIDER.to_owned(), color, ChatChannel::System, 0x0AF6);
            }
        }
    }

    /// The name of a character id from the item name cache (0x0194); an unknown id is asked for once (0x0369).
    pub(crate) fn achievement_character_name(&mut self, character_id: u32) -> Option<String> {
        if character_id == 0 {
            return None;
        }
        let sources = self.client_state.follow_mut(client_state().item_name().sources());
        if let Some(name) = sources.creators.get(&character_id) {
            return Some(name.clone());
        }
        if sources.requested.insert(character_id) {
            let _ = self.networking_system.request_character_name(character_id);
        }
        None
    }
}
