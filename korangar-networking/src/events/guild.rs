//! Events of the guild (`NetworkEvent::Guild`): the received packets, interpreted by `korangar::features::guild`.

use ragnarok_packets::*;

#[derive(Debug)]
pub enum GuildEvent {
    Relations(GuildRelationsPacket),
    MenuInterface(GuildMenuInterfacePacket),
    Emblem(GuildEmblemPacket),
    MemberPositionChanged(GuildMemberPositionChangedPacket),
    DisbandResult(GuildDisbandResultPacket),
    Skills(GuildSkillsPacket),
    PositionNames(GuildPositionNamesPacket),
    CreateResult(GuildCreateResultPacket),
    InviteResult(GuildInviteResultPacket),
    Invited(GuildInvitedPacket),
    MemberStatus(GuildMemberStatusPacket),
    Notice(GuildNoticePacket),
    AllyRequest(GuildAllyRequestPacket),
    AllyResult(GuildAllyResultPacket),
    PositionInfoChanged(GuildPositionInfoChangedPacket),
    PositionList(GuildPositionListPacket),
    MapPropertyType(MapPropertyTypePacket),
    /// 0x099B: map type and property flags (bit 2 turns the overhead emblems on).
    MapProperty(MapTypePacket),
    /// 0x0A30: a player's guild and position names.
    PlayerDetails(RequestPlayerDetailsSuccessPacket),
    Chat(GuildChatMessagePacket),
    HostileResult(GuildHostileResultPacket),
    RelationDeleted(GuildRelationDeletedPacket),
    RelationAdded(GuildRelationAddedPacket),
    MemberMapPosition(FixEntityPositionPacket),
    BelongInfo(GuildBelongInfoPacket),
    MemberLeft(GuildMemberLeftPacket),
    MemberExpelled(GuildMemberExpelledPacket),
    PositionText(GuildPositionTextPacket),
    Castles(GuildCastlesPacket),
    CastleInvestment(GuildCastleInvestmentPacket),
    CastleMoveResult(GuildCastleMoveResultPacket),
    EmblemChanged(GuildEmblemChangedPacket),
    Info(GuildInfoPacket),
    ExpelList(GuildExpelListPacket),
    Members(GuildMembersPacket),
}
