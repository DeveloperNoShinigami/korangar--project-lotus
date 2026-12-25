//! Chat room packets (R15, w3-r15-chatroom). Layouts from kro_c1.exe: C2S built by the game mode messages 0x2B..0x30
//! (0x789F10), S2C read by the dispatcher cases of 0x00D6..0x00E1 (0x7A0570).

use crate::*;

/// `CZ_CREATE_CHATROOM` 0x00D5 (mode msg 0x2B, 0x78F16B): length = title + 15, the title without its NUL.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D5)]
#[variable_length]
pub struct CreateChatRoomPacket {
    pub limit: u16,
    /// 0 = private (password), 1 = public.
    pub kind: u8,
    pub password: [u8; 8],
    #[repeating_remaining]
    pub title: Vec<u8>,
}

/// `ZC_ACK_CREATE_CHATROOM` 0x00D6 (0x7A3A7F): 0 created, 1 room limit exceeded (MSI 65), 2 same room exists (MSI 66).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D6)]
pub struct CreateChatRoomResultPacket {
    pub result: u8,
}

/// `ZC_ROOM_NEWENTRY` 0x00D7 (0x7A3B94): a room sign over its owner.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D7)]
#[variable_length]
pub struct ChatRoomDisplayPacket {
    pub owner_id: u32,
    pub room_id: u32,
    pub limit: u16,
    pub users: u16,
    pub kind: u8,
    #[length_remaining]
    pub title: String,
}

/// `ZC_DESTROY_ROOM` 0x00D8 (0x7A3CFA).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D8)]
pub struct ChatRoomDestroyedPacket {
    pub room_id: u32,
}

/// `CZ_REQ_ENTER_ROOM` 0x00D9 (mode msg 0x2D, 0x78F3BC): password zeros when there is none.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00D9)]
pub struct JoinChatRoomPacket {
    pub room_id: u32,
    pub password: [u8; 8],
}

/// `ZC_REFUSE_ENTER_ROOM` 0x00DA (0x7D0620, table 0x7D0754).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00DA)]
pub struct JoinChatRoomFailedPacket {
    pub result: u8,
}

/// One member of 0x00DB: role 0 = owner, 1 = member.
#[derive(Debug, Clone, ByteConvertable, FixedByteSize)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct ChatRoomMember {
    pub role: u32,
    #[length(24)]
    pub name: String,
}

/// `ZC_ENTER_ROOM` 0x00DB (0x7BAF30): members from +8, 28 bytes each.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00DB)]
#[variable_length]
pub struct ChatRoomEnteredPacket {
    pub room_id: u32,
    #[repeating_remaining]
    pub members: Vec<ChatRoomMember>,
}

/// `ZC_MEMBER_NEWENTRY` 0x00DC (0x7A3D87).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00DC)]
pub struct ChatRoomMemberJoinedPacket {
    pub users: u16,
    #[length(24)]
    pub name: String,
}

/// `ZC_MEMBER_EXIT` 0x00DD (0x7A3E8D): kind 0 left, 1 kicked.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00DD)]
pub struct ChatRoomMemberLeftPacket {
    pub users: u16,
    #[length(24)]
    pub name: String,
    pub kind: u8,
}

/// `CZ_CHANGE_CHATROOM` 0x00DE (mode msg 0x2C, 0x78F28D): the layout of 0x00D5.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00DE)]
#[variable_length]
pub struct ChangeChatRoomPacket {
    pub limit: u16,
    pub kind: u8,
    pub password: [u8; 8],
    #[repeating_remaining]
    pub title: Vec<u8>,
}

/// `ZC_CHANGE_CHATROOM` 0x00DF (0x7A404A): the layout of 0x00D7.
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00DF)]
#[variable_length]
pub struct ChatRoomChangedPacket {
    pub owner_id: u32,
    pub room_id: u32,
    pub limit: u16,
    pub users: u16,
    pub kind: u8,
    #[length_remaining]
    pub title: String,
}

/// `CZ_REQ_ROLE_CHANGE` 0x00E0 (mode msg 0x2E, 0x78EE28): give the owner role (0) to `name`.
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00E0)]
pub struct ChatRoomRolePacket {
    pub role: u32,
    #[length(24)]
    pub name: String,
}

/// `ZC_ROLE_CHANGE` 0x00E1 (0x7A3FE2).
#[derive(Debug, Clone, Packet, ServerPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00E1)]
pub struct ChatRoomRoleChangedPacket {
    pub role: u32,
    #[length(24)]
    pub name: String,
}

/// `CZ_REQ_EXPEL_MEMBER` 0x00E2 (mode msg 0x2F, 0x78EE83).
#[derive(Debug, Clone, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00E2)]
pub struct ChatRoomKickPacket {
    #[length(24)]
    pub name: String,
}

/// `CZ_EXIT_ROOM` 0x00E3 (mode msg 0x30, 0x78EEDD).
#[derive(Debug, Clone, Default, Packet, ClientPacket, MapServer)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
#[header(0x00E3)]
pub struct LeaveChatRoomPacket {}
