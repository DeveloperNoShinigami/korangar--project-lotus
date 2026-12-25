//! Events of the clan (`NetworkEvent::Clan`).

use ragnarok_packets::ClanInfoPacket;

#[derive(Debug)]
pub enum ClanEvent {
    /// 0x098A: the clan record (kro_c1.exe 0x7F4560).
    Info(ClanInfoPacket),
    /// 0x0988: online / total member count (0x7F4EA0).
    OnlineCount { online: u16, total: u16 },
    /// 0x0989: the character left the clan (0x7F43D0).
    Left,
    /// 0x098E: a clan chat line, already "name : text" (0x7F4D60).
    Chat { name: String, message: String },
}
