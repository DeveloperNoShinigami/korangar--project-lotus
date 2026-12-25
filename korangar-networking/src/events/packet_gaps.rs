//! Events of the packet gaps package (`NetworkEvent::PacketGaps`, w3-f15-packet-gaps).

use ragnarok_packets::{EntityId, TilePosition};

#[derive(Debug)]
pub enum PacketGapsEvent {
    /// 0x00CA: the NPC buy result byte (handler 0x7A34AC -> 0x7CF030).
    NpcBuyResult { result: u8 },
    /// 0x00BC: the stat up answer (handler 0x7A302C -> 0x7D7560): the value is applied only when `success`.
    StatUpAck { stat_type: u16, success: bool, value: u8 },
    /// 0x018B: the answer to the quit request 0x018A (handler 0x7A841D): `accepted` closes the program.
    QuitAnswer { accepted: bool },
    /// 0x01AB: a parameter of an actor (only `param` 4, the manner, is acted on: 0x7CE200).
    ActorParameter { entity_id: EntityId, param: u16, value: u32 },
    /// 0x01AC: a trap-like skill unit triggers (0x7D44D0, actor message 0x77).
    SkillUnitTrigger { entity_id: EntityId },
    /// 0x01D3: a server sound (0x7D4820): `action` 0 once, 1 loop every `term` ms, 2 stop the loops of that name.
    Sound { name: String, action: u8, term: u32, entity_id: EntityId },
    /// 0x0284: an effect with a value on an actor (0x7F0210).
    EffectWithValue { entity_id: EntityId, effect_id: u32, value: u32 },
    /// 0x08D2: the actor is put on a cell (0x7FAE70, actor message 0x90).
    ActorSnap { entity_id: EntityId, position: TilePosition },
    /// 0x0B0D: the effect of the actor ends.
    RemoveEffect { entity_id: EntityId, effect_id: u32 },
}
