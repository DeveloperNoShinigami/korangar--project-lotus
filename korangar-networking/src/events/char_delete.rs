//! Events of the timed character delete (`NetworkEvent::CharDelete`), w2-r26a-char-delete.

use ragnarok_packets::CharacterId;

#[derive(Debug)]
pub enum CharDeleteEvent {
    /// 0x0828: `seconds` until the character can be deleted (valid when `result` is 1).
    Reserved { character_id: CharacterId, result: u32, seconds: u32 },
    /// 0x082C.
    Cancelled { character_id: CharacterId, result: u32 },
    /// 0x082A.
    Deleted { character_id: CharacterId, result: u32 },
}
