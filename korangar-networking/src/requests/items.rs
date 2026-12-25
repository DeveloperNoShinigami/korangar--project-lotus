//! Item requests (w2-r03-items).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::*;

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    fn send_items_packet(&mut self, packet: impl MapServerPacket) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(packet),
        }
    }

    pub fn use_item(&mut self, index: InventoryIndex, account_id: AccountId) -> Result<(), NotConnectedError> {
        self.send_items_packet(UseItemPacket::new(index, account_id))
    }

    pub fn drop_item(&mut self, index: InventoryIndex, amount: u16) -> Result<(), NotConnectedError> {
        self.send_items_packet(DropItemPacket::new(index, amount))
    }

    /// `None` closes the identify list without using the magnifier.
    pub fn identify_item(&mut self, index: Option<InventoryIndex>) -> Result<(), NotConnectedError> {
        match index {
            Some(index) => self.send_items_packet(RequestIdentifyPacket::new(index)),
            None => self.send_items_packet(IdentifyCancelPacket::new()),
        }
    }

    pub fn one_click_identify(&mut self, index: InventoryIndex) -> Result<(), NotConnectedError> {
        self.send_items_packet(OneClickIdentifyPacket::new(index))
    }

    pub fn request_composition_list(&mut self, card_index: InventoryIndex) -> Result<(), NotConnectedError> {
        self.send_items_packet(RequestCompositionListPacket::new(card_index))
    }

    pub fn compound_card(&mut self, card_index: InventoryIndex, equip_index: InventoryIndex) -> Result<(), NotConnectedError> {
        self.send_items_packet(RequestCompositionPacket::new(card_index, equip_index))
    }

    pub fn set_show_equip(&mut self, show: bool) -> Result<(), NotConnectedError> {
        self.send_items_packet(RequestConfigurationPacket::new(0, show as u32))
    }

    pub fn item_list_window_select(
        &mut self,
        window_type: u32,
        confirm: bool,
        materials: Vec<ItemListWindowMaterial>,
    ) -> Result<(), NotConnectedError> {
        self.send_items_packet(ItemListWindowSelectPacket::new(window_type, confirm as u32, materials))
    }

    pub fn set_item_favorite(&mut self, index: InventoryIndex, favorite: bool) -> Result<(), NotConnectedError> {
        self.send_items_packet(RequestInventoryTabPacket::new(index, (!favorite) as u8)) // inverted (rAthena clif_parse_MoveItem): 0 = into the favorite tab
    }

    pub fn merge_items(&mut self, indices: Vec<InventoryIndex>) -> Result<(), NotConnectedError> {
        self.send_items_packet(RequestMergeItemPacket::new(indices))
    }

    pub fn cancel_merge_items(&mut self) -> Result<(), NotConnectedError> {
        self.send_items_packet(CancelMergeItemPacket::new())
    }

    pub fn equip_switch_add(&mut self, index: InventoryIndex, position: EquipPosition) -> Result<(), NotConnectedError> {
        self.send_items_packet(EquipSwitchAddPacket::new(index, position))
    }

    pub fn equip_switch_remove(&mut self, index: InventoryIndex) -> Result<(), NotConnectedError> {
        self.send_items_packet(EquipSwitchRemovePacket::new(index))
    }

    pub fn equip_switch_all(&mut self) -> Result<(), NotConnectedError> {
        self.send_items_packet(EquipSwitchRequestPacket::new())
    }

    pub fn equip_switch_single(&mut self, index: InventoryIndex) -> Result<(), NotConnectedError> {
        self.send_items_packet(EquipSwitchSinglePacket::new(index))
    }

    pub fn open_extend_inventory(&mut self) -> Result<(), NotConnectedError> {
        self.send_items_packet(RequestOpenExtendInventoryPacket::new())
    }

    pub fn extend_inventory(&mut self) -> Result<(), NotConnectedError> {
        self.send_items_packet(RequestExtendInventoryPacket::new())
    }

    pub fn close_extend_inventory(&mut self) -> Result<(), NotConnectedError> {
        self.send_items_packet(CloseExtendInventoryPacket::new())
    }

    pub fn take_off_all_equipment(&mut self) -> Result<(), NotConnectedError> {
        self.send_items_packet(RequestTakeOffAllPacket::new())
    }

    pub fn use_package_item(&mut self, index: InventoryIndex, account_id: AccountId, item_id: ItemId, box_index: u32) -> Result<(), NotConnectedError> {
        self.send_items_packet(UsePackageItemPacket::new(index, account_id, item_id, box_index))
    }
}
