//! Events of the homunculus (`NetworkEvent::Homunculus`).

use ragnarok_packets::{
    HomunculusFeedResultPacket, HomunculusParameterChangePacket, HomunculusPropertyPacket, HomunculusSkillListPacket,
    HomunculusSkillUpdatePacket, HomunculusStatePacket,
};

#[derive(Debug)]
pub enum HomunculusEvent {
    /// 0x0BA4 (kro_c1.exe 0x7CFF40).
    Property(HomunculusPropertyPacket),
    /// 0x0BA5 (0x7BF3C0).
    ParameterChange(HomunculusParameterChangePacket),
    /// 0x0230 (0x7B9BB0).
    State(HomunculusStatePacket),
    /// 0x022F (0x7BD8F0).
    Feed(HomunculusFeedResultPacket),
    /// 0x0235 (0x7A57C3).
    SkillList(HomunculusSkillListPacket),
    /// 0x0239 (0x7D46A0).
    SkillUpdate(HomunculusSkillUpdatePacket),
}
