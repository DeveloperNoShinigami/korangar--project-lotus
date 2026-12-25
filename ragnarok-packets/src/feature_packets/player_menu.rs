//! Packets of the player right-click menu (w3-u2-player-menu, kro_c1.exe builder 0x773F70, commands 0x78BA54).
//! 0x02D6 / 0x0B37 are this package's; the GM rows' 0x00CC 0x07F5 0x0149 and the adoption 0x01F9 belong to
//! w4-r27-bg-instance-gm (struct + sender needed, reused there), 0x0AF9 (close shop) has no owner yet.

use crate::*;

/// CZ_EQUIPWIN_MICROSCOPE: "Check %s's Equipment Info" (cmd 0x2A, 0x78C35D: word 0x02D6 + target GID).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x02D6)]
pub struct RequestEquipmentViewPacket {
    pub account_id: AccountId,
}

/// ZC_EQUIPWIN_MICROSCOPE_V7 (handler 0x7BCA00): the viewed player's look and worn items. The header words go to the
/// viewed-player globals (+0x1C job -> 0x11391F0 ... byte +0x2E sex -> 0x11391F4); the records are 0x44 bytes from
/// +0x2F, `(length - 0x2F) / 0x44` of them (0x7BCA4A).
///
/// The words at +0x20 / +0x22 / +0x24 / +0x26 are stored in 0x11391FC / 0x1139200 / 0x1139204 / 0x1139210 and no code
/// reads those globals: the doll takes headgear and robe from the item records (view sprite at record +0x25).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0B37)]
#[variable_length]
pub struct EquipmentViewPacket {
    #[length(24)]
    pub name: String,
    pub job: u16,
    pub head: u16,
    pub unread_20: u16,
    pub unread_22: u16,
    pub unread_24: u16,
    pub unread_26: u16,
    pub hair_color: u16,
    pub body_palette: u16,
    pub body: u16,
    pub sex: u8,
    #[repeating_remaining]
    pub items: Vec<EquippableItemInformation>,
}

/// CZ_DISCONNECT_CHARACTER: "Kill %s" (GM, cmd 0x1C -> mode msg 0x0E -> 0x78EA86).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00CC)]
pub struct GmKickPacket {
    pub account_id: AccountId,
}

/// "Remove all equipment" (GM, cmd 0x2C, 0x78C386: word 0x07F5 + GID).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x07F5)]
pub struct GmRemoveEquipmentPacket {
    pub account_id: AccountId,
}

/// CZ_REQ_GIVE_MANNER_POINT: "Align with a Good / Bad Point" (GM; mode msg 0x75 at 0x7917E0: type 0 good / 1 bad,
/// value clamped to 0..=30000).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0149)]
pub struct GmMannerPointPacket {
    pub account_id: AccountId,
    pub kind: u8,
    pub value: u16,
}

/// CZ_BABY_REQ: "Send an adoption request to %s" (cmd 0x24 -> mode msg 0xB3 -> 0x78FAD5).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x01F9)]
pub struct AdoptionRequestPacket {
    pub account_id: AccountId,
}

/// "Close shop" of a vending player (GM, cmd 0x41, 0x78C51A: word 0x0AF9 + GID).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x0AF9)]
pub struct GmCloseShopPacket {
    pub account_id: AccountId,
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::ByteWriter;

    use super::*;

    fn bytes(packet: &impl Packet) -> Vec<u8> {
        let mut writer = ByteWriter::new();
        packet.packet_to_bytes(&mut writer).expect("the packet serializes");
        writer.into_inner()
    }

    #[test]
    fn menu_senders_write_the_exe_bytes() {
        let target = AccountId(0x0102_0304);
        // Word header and the little endian GID: 0x00CC (0x78EA86), 0x07F5 (0x78C386), 0x02D6 (0x78C35D), 0x01F9
        // (0x78FAD5); the lengths are the 20220406 table's 6.
        assert_eq!(bytes(&GmKickPacket { account_id: target }), [0xCC, 0x00, 0x04, 0x03, 0x02, 0x01]);
        assert_eq!(bytes(&GmRemoveEquipmentPacket { account_id: target }), [0xF5, 0x07, 0x04, 0x03, 0x02, 0x01]);
        assert_eq!(bytes(&RequestEquipmentViewPacket { account_id: target }), [0xD6, 0x02, 0x04, 0x03, 0x02, 0x01]);
        assert_eq!(bytes(&AdoptionRequestPacket { account_id: target }), [0xF9, 0x01, 0x04, 0x03, 0x02, 0x01]);
        // 0x0149 (0x7917E0): word, GID, type byte (0 good / 1 bad), word value; 9 bytes.
        assert_eq!(
            bytes(&GmMannerPointPacket { account_id: target, kind: 1, value: 30000 }),
            [0x49, 0x01, 0x04, 0x03, 0x02, 0x01, 0x01, 0x30, 0x75]
        );
        assert_eq!(
            bytes(&GmMannerPointPacket { account_id: target, kind: 0, value: 0 }),
            [0x49, 0x01, 0x04, 0x03, 0x02, 0x01, 0x00, 0x00, 0x00]
        );
        // 0x0AF9 has no owner and is never sent live: only its bytes are checked here, not sent.
        assert_eq!(bytes(&GmCloseShopPacket { account_id: target }), [0xF9, 0x0A, 0x04, 0x03, 0x02, 0x01]);
    }
}
