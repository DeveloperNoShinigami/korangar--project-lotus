use korangar_interface::element::StateElement;
use korangar_networking::InventoryItem;
use rust_state::RustState;

use crate::world::ResourceMetadata;

/// Where an amount box moves its stack to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CartMove {
    /// 0x0126 (inventory index).
    Put,
    /// 0x0127 (cart index).
    Take,
    /// 0x0128 (storage index).
    FromStorage,
    /// 0x0129 (cart index).
    ToStorage,
}

/// Everything the client knows about the pushcart (the cart list of the item manager 0x1133C50 and
/// `UIMerchantItemWnd`, window 0x28).
#[derive(Default, RustState, StateElement)]
pub struct CartState {
    /// A cart is attached: set by 0x0121, cleared by 0x012B (the exe's [0x113949C] guard of the toggle 0xAFA27E).
    pub active: bool,
    /// [0x1134B34] count, [0x1134B38] maximum, [0x1134B3C] weight / 10, [0x1134B40] maximum weight / 10.
    pub count: u16,
    pub maximum: u16,
    pub weight: u32,
    pub maximum_weight: u32,
    /// The cart items; `index` is the zero based cart index.
    #[hidden_element]
    pub items: Vec<InventoryItem<ResourceMetadata>>,
    /// The amount box of a dragged stack: its text, the move and the source index.
    pub quantity_text: String,
    #[hidden_element]
    pub quantity: Option<(CartMove, u16)>,
    /// Byte +0x5F0 of the mode: Alt + right click moves one stack at a time; 0x0125 clears the wait.
    pub alt_waiting: bool,
    /// 0x097F: the identity and the cart looks of the select cart window (0x5F).
    pub select_identity: u32,
    #[hidden_element]
    pub select_carts: Vec<u8>,
    /// Map types with property 0x28 ("use cart") in the map type table [0x111F2DC]: only 0x099B flag bit 9 sets it
    /// (0x7AF34C..0x7AF35A, cleared when the bit is off); `MapInfoTable.scp` fills columns 0..26 only. Kept across maps.
    #[hidden_element]
    pub usecart_types: std::collections::HashSet<u16>,
    /// The current map type [0x1133C50] (0x099B at 0x7AF384, 0x01D6 at 0x7C6EEE).
    pub map_type: u16,
    /// [0x11394B0]: guild storage mode, set by 0x09BB result 1 (0x7B2609), cleared by 0x09BF (0x7B120C) and the
    /// storage window's destructor (0x5FDF49); mode messages 0x4E / 0x4F then send 0x09E4 / 0x09E3.
    pub guild_storage: bool,
}

impl CartState {
    /// The state after 0x012B (0x84FCC0 clears the cart list); the map type table and the storage mode are not cart data.
    pub fn off(&mut self) {
        let kept = (std::mem::take(&mut self.usecart_types), self.map_type, self.guild_storage);
        *self = Self::default();
        (self.usecart_types, self.map_type, self.guild_storage) = kept;
    }

    /// 0x099B: bit 9 of `flags` is property 0x28 of `map_type`, which becomes the current type.
    pub fn map_property(&mut self, map_type: u16, flags: u32) {
        match flags & 0x200 != 0 {
            true => self.usecart_types.insert(map_type),
            false => self.usecart_types.remove(&map_type),
        };
        self.map_type = map_type;
    }

    /// 0x746B70([0x111F2DC], [0x1133C50], 0x28) of MakeWindow 0x28 (0x63638C): property 0x28 of the current map type,
    /// 0 for a type never set.
    pub fn usable_here(&self) -> bool {
        self.usecart_types.contains(&self.map_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usecart_follows_bit_9_of_the_current_type() {
        let mut state = CartState::default();
        assert!(!state.usable_here());
        state.map_property(0, 0x200);
        assert!(state.usable_here());
        state.map_property(3, 0x1FF);
        assert!(!state.usable_here());
        state.map_type = 0;
        assert!(state.usable_here());
        state.active = true;
        state.off();
        assert!(state.usable_here() && !state.active);
        state.map_property(0, 0);
        assert!(!state.usable_here());
    }

    /// 0x78F695 / 0x78F729: the guild storage moves keep 0x0128 / 0x0129's layout under 0x09E4 / 0x09E3.
    #[test]
    fn guild_storage_move_bytes() {
        use ragnarok_bytes::ByteWriter;
        use ragnarok_packets::{InventoryIndex, MoveCartToGuildStoragePacket, MoveGuildStorageToCartPacket, PacketExt};
        let bytes = |write: &dyn Fn(&mut ByteWriter)| {
            let mut writer = ByteWriter::new();
            write(&mut writer);
            writer.into_inner()
        };
        let to_guild = bytes(&|writer| {
            MoveCartToGuildStoragePacket::new(InventoryIndex(3), 7).packet_to_bytes(writer).unwrap();
        });
        let from_guild = bytes(&|writer| {
            MoveGuildStorageToCartPacket::new(4, 7).packet_to_bytes(writer).unwrap();
        });
        assert_eq!(to_guild, [0xE3, 0x09, 5, 0, 7, 0, 0, 0]);
        assert_eq!(from_guild, [0xE4, 0x09, 4, 0, 7, 0, 0, 0]);
    }
}
