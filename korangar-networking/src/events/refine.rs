//! Events of refine, repair, crafting, grade enchant, enchant, item reform and Laphine (`NetworkEvent::Refine`).

use ragnarok_packets::{
    EnchantResponsePacket, GradeAnnouncePacket, GradeMaterialListPacket, GradeResultPacket, ItemId, LaphineSynthesisResultPacket, MakableEntry,
    MakeItemResultPacket, RefineAnnouncePacket, RefineResultPacket, RefiningMaterialListPacket, RepairEntry, WeaponRefineEntry,
    WeaponRefineResultPacket,
};

#[derive(Debug)]
pub enum RefineEvent {
    /// 0x0AA0: open the refine window.
    RefiningOpen,
    /// 0x0AA2: the materials of the chosen equipment.
    RefiningMaterials(RefiningMaterialListPacket),
    /// 0x0188: refine result.
    RefineResult(RefineResultPacket),
    /// 0x0ADA: refine announcement.
    RefineAnnounce(RefineAnnouncePacket),
    /// 0x0221: weapons the Upgrade Weapon skill can refine.
    WeaponList(Vec<WeaponRefineEntry>),
    /// 0x0223.
    WeaponResult(WeaponRefineResultPacket),
    /// 0x0B65: the broken items of the repair target.
    RepairList(Vec<RepairEntry>),
    /// 0x01FE.
    RepairResult { index: u16, failed: u8 },
    /// 0x018D: the Pharmacy list.
    MakableList(Vec<MakableEntry>),
    /// 0x018F.
    MakeItemResult(MakeItemResultPacket),
    /// 0x01AD.
    MakingArrowList(Vec<ItemId>),
    /// 0x025A.
    MakingItemList { kind: u16, item_ids: Vec<ItemId> },
    /// 0x0B5A.
    GradeMaterials(GradeMaterialListPacket),
    /// 0x0B5D.
    GradeResult(GradeResultPacket),
    /// 0x0B5E.
    GradeAnnounce(GradeAnnouncePacket),
    /// 0x0B8F.
    ReformOpen(ItemId),
    /// 0x0B92.
    ReformResult { index: ragnarok_packets::InventoryIndex, result: u8 },
    /// 0x0B9F.
    EnchantResponse(EnchantResponsePacket),
    /// 0x0A4E.
    LaphineSynthesisOpen(ItemId),
    /// 0x0A50.
    LaphineSynthesisResult(LaphineSynthesisResultPacket),
    /// 0x0AB4.
    LaphineUpgradeOpen(ItemId),
    /// 0x0AB7.
    LaphineUpgradeResult(u16),
}
