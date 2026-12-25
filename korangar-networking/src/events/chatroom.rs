//! Events of the chat room (`NetworkEvent::Chatroom`).

/// The room information the exe keeps (`std::string` title +0, password +0x18, type +0x30, users +0x34, limit +0x38,
/// room id +0x3C).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChatRoomInfo {
    pub owner_id: u32,
    pub room_id: u32,
    pub limit: u16,
    pub users: u16,
    /// 0 private, 1 public, 3 = sign without a count (0x533810).
    pub kind: u8,
    pub title: String,
}

#[derive(Debug)]
pub enum ChatroomEvent {
    /// 0x00D6.
    Created { result: u8 },
    /// 0x00D7.
    Display { info: ChatRoomInfo },
    /// 0x00D8.
    Destroyed { room_id: u32 },
    /// 0x00DA.
    JoinFailed { result: u8 },
    /// 0x00DB: (role, name).
    Entered { room_id: u32, members: Vec<(u32, String)> },
    /// 0x00DC.
    MemberJoined { users: u16, name: String },
    /// 0x00DD: kind 0 left, 1 kicked.
    MemberLeft { users: u16, name: String, kind: u8 },
    /// 0x00DF.
    Changed { info: ChatRoomInfo },
    /// 0x00E1.
    RoleChanged { role: u32, name: String },
}
