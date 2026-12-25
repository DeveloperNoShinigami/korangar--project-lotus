//! Chat room packets of the map server.

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{ChatRoomInfo, ChatroomEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: CreateChatRoomResultPacket| NetworkEvent::Chatroom(ChatroomEvent::Created { result: packet.result }))?;
    packet_handler.register(|packet: ChatRoomDisplayPacket| {
        NetworkEvent::Chatroom(ChatroomEvent::Display {
            info: ChatRoomInfo {
                owner_id: packet.owner_id,
                room_id: packet.room_id,
                limit: packet.limit,
                users: packet.users,
                kind: packet.kind,
                title: packet.title,
            },
        })
    })?;
    packet_handler.register(|packet: ChatRoomDestroyedPacket| NetworkEvent::Chatroom(ChatroomEvent::Destroyed { room_id: packet.room_id }))?;
    packet_handler.register(|packet: JoinChatRoomFailedPacket| NetworkEvent::Chatroom(ChatroomEvent::JoinFailed { result: packet.result }))?;
    packet_handler.register(|packet: ChatRoomEnteredPacket| {
        NetworkEvent::Chatroom(ChatroomEvent::Entered {
            room_id: packet.room_id,
            members: packet.members.into_iter().map(|member| (member.role, member.name)).collect(),
        })
    })?;
    packet_handler.register(|packet: ChatRoomMemberJoinedPacket| {
        NetworkEvent::Chatroom(ChatroomEvent::MemberJoined {
            users: packet.users,
            name: packet.name,
        })
    })?;
    packet_handler.register(|packet: ChatRoomMemberLeftPacket| {
        NetworkEvent::Chatroom(ChatroomEvent::MemberLeft {
            users: packet.users,
            name: packet.name,
            kind: packet.kind,
        })
    })?;
    packet_handler.register(|packet: ChatRoomChangedPacket| {
        NetworkEvent::Chatroom(ChatroomEvent::Changed {
            info: ChatRoomInfo {
                owner_id: packet.owner_id,
                room_id: packet.room_id,
                limit: packet.limit,
                users: packet.users,
                kind: packet.kind,
                title: packet.title,
            },
        })
    })?;
    packet_handler.register(|packet: ChatRoomRoleChangedPacket| {
        NetworkEvent::Chatroom(ChatroomEvent::RoleChanged {
            role: packet.role,
            name: packet.name,
        })
    })?;

    Ok(())
}
