//! Minimap, markers, memo / warp list, boss info and navigation packets of the map server (w3-r25-minimap).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{MinimapEvent, NetworkEvent};

/// 0x0ABE (0x815330): 16-byte names, NUL padded; empty names are skipped.
pub fn warp_names(bytes: &[u8]) -> Vec<String> {
    bytes
        .chunks(16)
        .map(|chunk| {
            let end = chunk.iter().position(|byte| *byte == 0).unwrap_or(chunk.len());
            String::from_utf8_lossy(&chunk[..end]).into_owned()
        })
        .filter(|name| !name.is_empty())
        .collect()
}

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: MarkMinimapPositionPacket| {
        let kind = match packet.marker_type {
            MarkerType::DisplayFor15Seconds => 0,
            MarkerType::DisplayUntilLeave => 1,
            MarkerType::RemoveMark => 2,
        };
        let color = &packet.color;
        NetworkEvent::Minimap(MinimapEvent::Compass {
            npc_id: packet.npc_id.0,
            kind,
            x: packet.position.x,
            y: packet.position.y,
            id: packet.id,
            color: u32::from_le_bytes([color.red, color.green, color.blue, color.alpha]),
        })
    })?;
    packet_handler.register(|packet: MarkerInfoPacket| {
        NetworkEvent::Minimap(MinimapEvent::MarkerInfo {
            account_id: packet.account_id,
            x: packet.x,
            y: packet.y,
        })
    })?;
    packet_handler.register(|packet: BossInfoPacket| {
        NetworkEvent::Minimap(MinimapEvent::BossInfo {
            kind: packet.info_type,
            x: packet.x,
            y: packet.y,
            hours: packet.hours,
            minutes: packet.minutes,
            name: packet.name,
        })
    })?;
    packet_handler.register(|packet: RememberWarpPointResultPacket| {
        NetworkEvent::Minimap(MinimapEvent::RememberResult { result: packet.result })
    })?;
    packet_handler.register(|packet: WarpListPacket| {
        NetworkEvent::Minimap(MinimapEvent::WarpList {
            skill_id: packet.skill_id,
            names: warp_names(&packet.names),
        })
    })?;
    packet_handler.register(|packet: NavigateToMonsterPacket| {
        NetworkEvent::Minimap(MinimapEvent::Navigation {
            kind: packet.target_type,
            flags: packet.flags,
            hide_window: packet.hide_window,
            map_name: packet.map_name,
            x: packet.target_position.x,
            y: packet.target_position.y,
            monster_id: packet.target_monster_id,
        })
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::warp_names;

    #[test]
    fn warp_list_names() {
        let mut bytes = vec![0u8; 64];
        bytes[..12].copy_from_slice(b"prontera.gat");
        bytes[32..39].copy_from_slice(b"geffen\0");
        assert_eq!(warp_names(&bytes), vec!["prontera.gat".to_owned(), "geffen".to_owned()]);
    }
}
