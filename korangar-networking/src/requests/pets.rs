//! Pet requests.

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::{
    EntityId, InventoryIndex, PetActPacket, PetCaptureTryPacket, PetCommandPacket, PetEvolutionItem, PetEvolutionPacket, PetRenamePacket,
    PetSelectEggPacket,
};

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    /// 0x019F: tame the monster `entity_id`.
    pub fn pet_try_capture(&mut self, entity_id: EntityId) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PetCaptureTryPacket::new(entity_id)),
        }
    }

    /// 0x01A1: 0 info, 1 feed, 2 performance, 3 return to egg, 4 unequip accessory.
    pub fn pet_command(&mut self, command: u8) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PetCommandPacket::new(command)),
        }
    }

    /// 0x01A5.
    pub fn pet_rename(&mut self, name: String) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PetRenamePacket::new(name)),
        }
    }

    /// 0x01A7: hatch the egg at `index`.
    pub fn pet_select_egg(&mut self, index: InventoryIndex) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PetSelectEggPacket::new(index)),
        }
    }

    /// 0x01A9: the pet talk request.
    pub fn pet_act(&mut self, data: u32) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PetActPacket::new(data)),
        }
    }

    /// 0x09FB: evolve the pet into the egg `evolved_egg_id` with the materials `items`.
    pub fn pet_evolve(&mut self, evolved_egg_id: u32, items: Vec<(InventoryIndex, u16)>) -> Result<(), NotConnectedError> {
        let items = items.into_iter().map(|(index, amount)| PetEvolutionItem { index, amount }).collect();
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(PetEvolutionPacket::new(evolved_egg_id, items)),
        }
    }
}
