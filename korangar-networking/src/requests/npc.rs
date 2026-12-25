//! NPC script requests (w2-r07-npc).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::*;

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    pub fn npc_input_number(&mut self, npc_id: EntityId, value: i32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(NumberInputPacket::new(npc_id, value)),
        }
    }

    pub fn npc_input_text(&mut self, npc_id: EntityId, text: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(TextInputPacket::new(npc_id, text)),
        }
    }

    pub fn progress_bar_done(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ProgressBarDonePacket::new()),
        }
    }

    pub fn npc_market_purchase(&mut self, items: Vec<BuyShopItemInformation>) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(BuyShopItemsPacket::new(items)),
        }
    }

    pub fn close_market(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CloseMarketPacket::new()),
        }
    }

    pub fn open_ui(&mut self, ui_type: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(OpenUiRequestPacket::new(ui_type)),
        }
    }

    pub fn barter_purchase(&mut self, items: Vec<BarterPurchaseInformation>) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(BarterPurchasePacket::new(items)),
        }
    }

    pub fn close_barter(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CloseBarterPacket::new()),
        }
    }

    pub fn expanded_barter_purchase(&mut self, items: Vec<ExpandedBarterPurchaseInformation>) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(ExpandedBarterPurchasePacket::new(items)),
        }
    }

    pub fn close_expanded_barter(&mut self) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(CloseExpandedBarterPacket::new()),
        }
    }

    pub fn request_move_npc(&mut self, entity_id: EntityId, position: WorldPosition) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(RequestMoveNpcPacket::new(entity_id, position)),
        }
    }
}
