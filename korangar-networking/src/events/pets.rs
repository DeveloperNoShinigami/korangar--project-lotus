//! Events of the pets (`NetworkEvent::Pets`, w4-r19-pets).

use ragnarok_packets::{EntityId, InventoryIndex};

#[derive(Debug)]
pub enum PetsEvent {
    /// 0x019E: the taming mode starts (kro_c1.exe 0x806100).
    CaptureStart,
    /// 0x01A0: the taming result (kro_c1.exe 0x8066E0).
    CaptureResult { success: bool },
    /// 0x01A2: the properties of the own pet (kro_c1.exe 0x7D02C0).
    Property {
        name: String,
        renamed: bool,
        level: u16,
        hunger: u16,
        intimacy: u16,
        accessory: u16,
        job: u16,
    },
    /// 0x01A3: the answer to feeding (kro_c1.exe 0x7BD8F0).
    FeedResult { success: bool, item_id: u32 },
    /// 0x01A4: a change of state of a pet (kro_c1.exe 0x7B9D90).
    State { state: u8, entity_id: EntityId, data: u32 },
    /// 0x01A6: the egg list (kro_c1.exe 0x7CF660).
    EggList { eggs: Vec<InventoryIndex> },
    /// 0x01AA: an emotion or a talk line of a pet (kro_c1.exe 0x7CF780).
    Act { entity_id: EntityId, data: u32 },
    /// 0x09FC: the result of an evolution (kro_c1.exe 0x7CF930).
    EvolutionResult { result: u32 },
}
