//! Events of the shared item name slice (`NetworkEvent::ItemName`).

#[derive(Debug)]
pub enum ItemNameEvent {
    /// 0x0194: the name of a character id (the creator of a named or forged item).
    CharacterName { character_id: u32, name: String },
}
