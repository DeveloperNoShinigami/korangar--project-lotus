//! RODEX mail requests.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    InventoryIndex, RodexAddItemPacket, RodexCancelWritePacket, RodexCheckNamePacket, RodexCloseMailboxPacket, RodexDeletePacket, RodexOpenMailboxPacket,
    RodexOpenWritePacket, RodexReadPacket, RodexRefreshMailboxPacket, RodexRemoveItemPacket, RodexReturnPacket, RodexSendPacket,
    RodexTakeItemsPacket, RodexTakeZenyPacket,
};

use crate::{NetworkingSystem, NotConnectedError, RodexOutgoingMail, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x0AC0 (`refresh` false) or 0x0AC1: one mail id per box (character, returned, account).
    pub fn rodex_open_mailbox(&mut self, mail_ids: [u64; 3], refresh: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => match refresh {
                false => self.send_map_server_packet(RodexOpenMailboxPacket::new(mail_ids)),
                true => self.send_map_server_packet(RodexRefreshMailboxPacket::new(mail_ids)),
            },
        }
    }

    pub fn rodex_read(&mut self, box_type: u8, mail_id: u64) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RodexReadPacket::new(box_type, mail_id)),
        }
    }

    pub fn rodex_delete(&mut self, box_type: u8, mail_id: u64) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RodexDeletePacket::new(box_type, mail_id)),
        }
    }

    /// 0x09F1 (`items` false) or 0x09F3.
    pub fn rodex_take(&mut self, mail_id: u64, box_type: u8, items: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => match items {
                false => self.send_map_server_packet(RodexTakeZenyPacket::new(mail_id, box_type)),
                true => self.send_map_server_packet(RodexTakeItemsPacket::new(mail_id, box_type)),
            },
        }
    }

    pub fn rodex_return(&mut self, mail_id: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RodexReturnPacket::new(mail_id)),
        }
    }

    pub fn rodex_open_write(&mut self, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RodexOpenWritePacket::new(name)),
        }
    }

    pub fn rodex_cancel_write(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RodexCancelWritePacket::default()),
        }
    }

    /// 0x09E9: the inbox closed (0x62D280).
    pub fn rodex_close_mailbox(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RodexCloseMailboxPacket::default()),
        }
    }

    /// 0x0B97: byte +0x1A is 1 for a name the player knows (0x868330 / 0x8683D0).
    pub fn rodex_check_name(&mut self, name: String, known: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RodexCheckNamePacket::new(name, u8::from(known))),
        }
    }

    /// 0x0A04 (`remove` false) or 0x0A06.
    pub fn rodex_attach_item(&mut self, index: InventoryIndex, amount: u16, remove: bool) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => match remove {
                false => self.send_map_server_packet(RodexAddItemPacket::new(index, amount)),
                true => self.send_map_server_packet(RodexRemoveItemPacket::new(index, amount)),
            },
        }
    }

    pub fn rodex_send(&mut self, mail: RodexOutgoingMail) -> Result<(), NotConnectedError> {
        // Both lengths count the NUL (0x792B0C / 0x792B2A).
        let title_length = (mail.title.len() + 1) as u16;
        let body_length = (mail.body.len() + 1) as u16;

        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RodexSendPacket::new(
                mail.receiver,
                mail.sender,
                mail.zeny,
                title_length,
                body_length,
                mail.receiver_character_id,
                mail.title,
                mail.body,
            )),
        }
    }
}
