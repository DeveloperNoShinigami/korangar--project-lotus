//! Refine, repair, crafting, grade enchant, enchant, reform and Laphine packets of the map server (w4-r22-refine-enchant).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{NetworkEvent, RefineEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|_: RefiningOpenPacket| NetworkEvent::Refine(RefineEvent::RefiningOpen))?;
    packet_handler.register(|packet: RefiningMaterialListPacket| NetworkEvent::Refine(RefineEvent::RefiningMaterials(packet)))?;
    packet_handler.register(|packet: RefineResultPacket| NetworkEvent::Refine(RefineEvent::RefineResult(packet)))?;
    packet_handler.register(|packet: RefineAnnouncePacket| NetworkEvent::Refine(RefineEvent::RefineAnnounce(packet)))?;
    packet_handler.register(|packet: WeaponRefineListPacket| NetworkEvent::Refine(RefineEvent::WeaponList(packet.entries)))?;
    packet_handler.register(|packet: WeaponRefineResultPacket| NetworkEvent::Refine(RefineEvent::WeaponResult(packet)))?;
    packet_handler.register(|packet: RepairListPacket| NetworkEvent::Refine(RefineEvent::RepairList(packet.entries)))?;
    packet_handler.register(|packet: RepairResultPacket| {
        NetworkEvent::Refine(RefineEvent::RepairResult {
            index: packet.index,
            failed: packet.failed,
        })
    })?;
    packet_handler.register(|packet: MakableItemListPacket| NetworkEvent::Refine(RefineEvent::MakableList(packet.entries)))?;
    packet_handler.register(|packet: MakeItemResultPacket| NetworkEvent::Refine(RefineEvent::MakeItemResult(packet)))?;
    packet_handler.register(|packet: MakingArrowListPacket| NetworkEvent::Refine(RefineEvent::MakingArrowList(packet.item_ids)))?;
    packet_handler.register(|packet: MakingItemListPacket| {
        NetworkEvent::Refine(RefineEvent::MakingItemList {
            kind: packet.kind,
            item_ids: packet.item_ids,
        })
    })?;
    packet_handler.register(|packet: GradeMaterialListPacket| NetworkEvent::Refine(RefineEvent::GradeMaterials(packet)))?;
    packet_handler.register(|packet: GradeResultPacket| NetworkEvent::Refine(RefineEvent::GradeResult(packet)))?;
    packet_handler.register(|packet: GradeAnnouncePacket| NetworkEvent::Refine(RefineEvent::GradeAnnounce(packet)))?;
    packet_handler.register(|packet: ReformOpenPacket| NetworkEvent::Refine(RefineEvent::ReformOpen(packet.item_id)))?;
    packet_handler.register(|packet: ReformResultPacket| {
        NetworkEvent::Refine(RefineEvent::ReformResult {
            index: packet.index,
            result: packet.result,
        })
    })?;
    packet_handler.register(|packet: EnchantResponsePacket| NetworkEvent::Refine(RefineEvent::EnchantResponse(packet)))?;
    packet_handler.register(|packet: LaphineSynthesisOpenPacket| NetworkEvent::Refine(RefineEvent::LaphineSynthesisOpen(packet.item_id)))?;
    packet_handler.register(|packet: LaphineSynthesisResultPacket| NetworkEvent::Refine(RefineEvent::LaphineSynthesisResult(packet)))?;
    packet_handler.register(|packet: LaphineUpgradeOpenPacket| NetworkEvent::Refine(RefineEvent::LaphineUpgradeOpen(packet.item_id)))?;
    packet_handler.register(|packet: LaphineUpgradeResultPacket| NetworkEvent::Refine(RefineEvent::LaphineUpgradeResult(packet.result)))?;

    Ok(())
}
