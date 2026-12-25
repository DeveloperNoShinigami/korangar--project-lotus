//! The creator names of the item names: 0x0194 fills the cache, unknown ids are asked for once with 0x0369.

use korangar_networking::ItemNameEvent;
use ragnarok_packets::ClientTick;

use super::state::ItemNameStatePathExt;
use super::{NAME_TEXTS, NameItem, card_table, item_name};
use crate::Client;
use crate::state::{ClientStatePathExt, client_state};

impl Client {
    /// Handles one `NetworkEvent::ItemName`.
    pub(crate) fn handle_item_name_event(&mut self, event: ItemNameEvent, _client_tick: ClientTick) {
        match event {
            ItemNameEvent::CharacterName { character_id, name } => {
                let sources = &mut self.client_state.follow_mut(client_state().item_name().sources()).creators;
                sources.insert(character_id, name);
            }
        }
    }

    /// Reads the card tables and the msgstringtable lines of the names once (0x92F0F0 fills the card map at start-up).
    pub(crate) fn item_name_sources_ready(&mut self) {
        super::install_card_tables(&self.game_file_loader);
        if self.client_state.follow(client_state().item_name().sources()).texts.is_empty() {
            let texts = NAME_TEXTS.map(|id| (id, self.msg_text(id))).into();
            self.client_state.follow_mut(client_state().item_name().sources()).texts = texts;
        }
    }

    /// The name cache 0x8F1BE0 queues an unknown creator id once (deque `+0x10`) for 0x0369; the name shows
    /// "Nameless" until 0x0194 answers.
    pub(crate) fn item_name_request_creator(&mut self, item: &NameItem) {
        let sources = self.client_state.follow(client_state().item_name().sources());
        let Some(id) = item_name(item, card_table(), sources, false).creator_id else { return };
        if sources.creators.contains_key(&id) {
            return;
        }
        if self.client_state.follow_mut(client_state().item_name().sources()).requested.insert(id) {
            let _ = self.networking_system.request_character_name(id);
        }
    }
}
