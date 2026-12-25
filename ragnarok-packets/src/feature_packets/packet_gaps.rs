//! Packets the W3 packet matrix found without a client reaction (w3-f15-packet-gaps), after kro_c1.exe (2022). Handler
//! addresses are the S2C dispatcher cases (`0x7A0570`, first level table `0x7AAB40`, index = header - 0x73) and the
//! `CGameMode::SendMsg 0x789F10` cases for the senders.
//!
//! 0x021D (CZ_LESSEFFECT) is not in this file: the exe never builds it (no `0x21D` header store anywhere in `.text`, the
//! "less effect" setting stays client side), so it is N/A-classed in the handoff and not built.

use crate::*;

/// The NPC buy result `0x00CA` (handler 0x7A34AC -> 0x7CF030): one result byte, answered with a message line and the
/// close of the shop windows 0x16 / 0x17.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00CA)]
pub struct NpcBuyResultPacket {
    pub result: u8,
}

/// `0x01AB` (handler 0x7A86E1 -> 0x7CE200): the actor `entity_id` gets a parameter. Only `param` 4 (manner) is acted on:
/// actor vtable +0xA0 with the value.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01AB)]
pub struct ActorParameterPacket {
    pub entity_id: EntityId,
    pub param: u16,
    pub value: u32,
}

/// `0x01AC` (handler 0x7A86F2 -> 0x7D44D0): a trap-like skill unit triggers (actor message 0x77).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01AC)]
pub struct SkillUnitTriggerPacket {
    pub entity_id: EntityId,
}

/// `0x07E1` (handler 0x7AF710 -> 0x79F020): the skill update of `0x010E` with the 4 byte `inf` field in front.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07E1)]
pub struct UpdateSkillInfPacket {
    pub skill_id: SkillId,
    pub inf: u32,
    pub skill_level: SkillLevel,
    pub spell_point_cost: u16,
    pub attack_range: AttackRange,
    pub upgradable: u8,
}

/// `0x01D3` ZC_SOUND (handler 0x7A88FC -> 0x7D4820): `action` 0 plays `name` once at the actor, 1 starts a loop that
/// replays it every `term` ms, 2 stops the loops of that name.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01D3)]
pub struct ServerSoundPacket {
    #[length(24)]
    pub name: String,
    pub action: u8,
    pub term: u32,
    pub entity_id: EntityId,
}

/// `0x0284` (handler 0x7A8604 -> 0x7FF730 -> 0x7F0210): an effect with a value on an actor.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0284)]
pub struct EffectWithValuePacket {
    pub entity_id: EntityId,
    pub effect_id: u32,
    pub value: u32,
}

/// `0x08D2` (handler 0x7FAE70): the actor is put on a cell (actor message 0x90 with x and y).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x08D2)]
pub struct ActorSnapPacket {
    pub entity_id: EntityId,
    pub position: TilePosition,
}

/// `0x0B0D`: the effect `effect_id` of the actor ends.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B0D)]
pub struct RemoveEffectPacket {
    pub entity_id: EntityId,
    pub effect_id: u32,
}

/// CZ_REQ_DISCONNECT `0x018A` (mode message 0x80; 4 bytes in the exe length table 0x47A844 row, work/phase2/exe-facts/packet-lengths.tsv): header
/// and a u16 type, 0 = quit; the answer is `0x018B`.
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x018A)]
pub struct QuitGamePacket {
    pub quit_type: u16,
}

/// CZ_RESET `0x0197` (mode message 0x8D, 0x791DF5): `reset_type` 0 for the stat reset (rAthena answers type 1, the skill reset, only for clients before 20220216).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0197)]
pub struct ResetPacket {
    pub reset_type: u16,
}

/// `0x0BB1` CZ_RESET_SKILL (mode message 0x145, 0x794AA3): one byte, the argument of `/resetskill [n]` (default 1).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0BB1)]
pub struct ResetSkillPacket {
    pub number: u8,
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::{ByteReader, ByteWriter};

    use super::*;

    fn bytes(packet: &impl Packet) -> Vec<u8> {
        let mut writer = ByteWriter::new();
        packet.packet_to_bytes(&mut writer).expect("the packet serializes");
        writer.into_inner()
    }

    fn parse<T: Packet>(bytes: &[u8]) -> T {
        T::packet_from_bytes(&mut ByteReader::without_metadata(bytes)).expect("the packet parses")
    }

    #[test]
    fn client_packets_write_the_exe_bytes() {
        assert_eq!(bytes(&QuitGamePacket::default()), [0x8A, 0x01, 0x00, 0x00]);
        assert_eq!(bytes(&ResetPacket { reset_type: 1 }), [0x97, 0x01, 0x01, 0x00]);
        assert_eq!(bytes(&ResetPacket { reset_type: 0 }), [0x97, 0x01, 0x00, 0x00]);
        assert_eq!(bytes(&ResetSkillPacket { number: 7 }), [0xB1, 0x0B, 0x07]);
    }

    #[test]
    fn server_packets_follow_the_rathena_field_order() {
        // 0x00CA: u8 result (3 bytes with the header).
        assert_eq!(parse::<NpcBuyResultPacket>(&[0xCA, 0x00, 0x0B]).result, 11);
        // 0x01AB: u32 gid, u16 type, u32 value (12 bytes).
        let packet = parse::<ActorParameterPacket>(&[0xAB, 0x01, 1, 2, 3, 4, 0x04, 0x00, 0xF6, 0xFF, 0xFF, 0xFF]);
        assert_eq!((packet.entity_id, packet.param, packet.value), (EntityId(0x0403_0201), 4, 0xFFFF_FFF6));
        // 0x01AC: u32 id (6 bytes).
        assert_eq!(parse::<SkillUnitTriggerPacket>(&[0xAC, 0x01, 9, 0, 0, 0]).entity_id, EntityId(9));
        // 0x07E1: u16 id, i32 inf, u16 level, u16 sp, u16 range, u8 upgradable (15 bytes).
        let packet = parse::<UpdateSkillInfPacket>(&[0xE1, 0x07, 0x1C, 0x00, 4, 0, 0, 0, 5, 0, 20, 0, 9, 0, 1]);
        assert_eq!(
            (packet.skill_id, packet.inf, packet.skill_level, packet.spell_point_cost, packet.attack_range, packet.upgradable),
            (SkillId(28), 4, SkillLevel(5), 20, AttackRange(9), 1)
        );
        // 0x01D3: name[24], u8 action, u32 term, u32 gid (35 bytes).
        let mut raw = vec![0xD3, 0x01];
        let mut name = b"effect\\heal.wav".to_vec();
        name.resize(24, 0);
        raw.extend(name);
        raw.push(1);
        raw.extend(1500_u32.to_le_bytes());
        raw.extend(77_u32.to_le_bytes());
        assert_eq!(raw.len(), 35);
        let packet = parse::<ServerSoundPacket>(&raw);
        assert_eq!((packet.name.as_str(), packet.action, packet.term, packet.entity_id), ("effect\\heal.wav", 1, 1500, EntityId(77)));
        // 0x0284: u32 id, u32 effect, u32 value (14 bytes).
        let packet = parse::<EffectWithValuePacket>(&[0x84, 0x02, 1, 0, 0, 0, 0x4B, 0x01, 0, 0, 100, 0, 0, 0]);
        assert_eq!((packet.entity_id, packet.effect_id, packet.value), (EntityId(1), 331, 100));
        // 0x08D2: u32 id, u16 x, u16 y (10 bytes).
        let packet = parse::<ActorSnapPacket>(&[0xD2, 0x08, 2, 0, 0, 0, 0x10, 0x00, 0x20, 0x00]);
        assert_eq!((packet.entity_id, packet.position), (EntityId(2), TilePosition { x: 16, y: 32 }));
        // 0x0B0D: u32 id, u32 effect (10 bytes).
        let packet = parse::<RemoveEffectPacket>(&[0x0D, 0x0B, 3, 0, 0, 0, 0x2A, 0, 0, 0]);
        assert_eq!((packet.entity_id, packet.effect_id), (EntityId(3), 42));
    }
}
