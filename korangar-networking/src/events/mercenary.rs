//! Events of the mercenary and the elemental (`NetworkEvent::Mercenary`).

use ragnarok_packets::{ElementalInfoPacket, ElementalUpdatePacket, MercenaryInfoPacket, MercenarySkillListPacket, MercenaryUpdatePacket};

#[derive(Debug)]
pub enum MercenaryEvent {
    /// 0x029B (kro_c1.exe 0x7C5010).
    Info(MercenaryInfoPacket),
    /// 0x02A2 (0x7C5130).
    Update(MercenaryUpdatePacket),
    /// 0x029D (0x7A57C3).
    Skills(MercenarySkillListPacket),
    /// 0x081D (0x7BADE0).
    ElementalInfo(ElementalInfoPacket),
    /// 0x081E (0x7BAE50).
    ElementalUpdate(ElementalUpdatePacket),
}
