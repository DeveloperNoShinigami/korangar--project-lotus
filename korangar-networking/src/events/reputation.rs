//! Events of the reputation window (`NetworkEvent::Reputation`).

use ragnarok_packets::{ReputationEntry, ReputationOpenPacket};

#[derive(Debug)]
pub enum ReputationEvent {
    /// 0x0B8D: reputation points per type (kro_c1.exe 0x804D70).
    List { success: u8, entries: Vec<ReputationEntry> },
    /// 0x0B8E: open the reputation window (0x806780).
    Open(ReputationOpenPacket),
}
