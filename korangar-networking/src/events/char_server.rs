//! Events of the character server extras (`NetworkEvent::CharServer`), w4-r26-charserver.

use ragnarok_packets::CharacterId;

#[derive(Debug)]
pub enum CharServerEvent {
    /// 0x028E: the name check answer (`accepted` = result != 0, exe 0x00821603).
    NameChecked { accepted: bool },
    /// 0x08FD: result of the rename request (0 = renamed, exe 0x00819810).
    Renamed { result: u32 },
    /// 0x020D: blocked characters with the unblock time text (exe stores the 24 byte entries at 0x01134438).
    Blocked { characters: Vec<(CharacterId, String)> },
    /// 0x08B9: pincode state of the account (`seed` for the key positions, exe 0x0081C440).
    Pincode { seed: u32, state: u16 },
    /// 0x0074: the entry was refused (exe 0x008212EA).
    EnterRefused { error: u8 },
    /// 0x0840: the usable maps (place in the packet, name).
    AccessibleMaps { maps: Vec<(u8, String)> },
    /// 0x0840 with a size that is no multiple of 20: the box of 0x00821962 (%d is the entry size, 20).
    AccessibleMapsMismatch { size: usize },
}
