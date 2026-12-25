//! Combat requests (w2-r04-combat).

use ragnarok_packets::handler::PacketCallback;
use ragnarok_packets::*;

use crate::{NetworkingSystem, NotConnectedError, SupportedPacketVersion};

impl<Callback> NetworkingSystem<Callback>
where
    Callback: PacketCallback + Send,
{
    fn send_combat_packet(&mut self, packet: impl MapServerPacket) -> Result<(), NotConnectedError> {
        match self.map_server_packet_version()? {
            SupportedPacketVersion::_20220406 => self.send_map_server_packet(packet),
        }
    }

    /// `RequestActionPacket` SitDown (`sit = true`) or StandUp.
    pub fn sit_or_stand(&mut self, sit: bool) -> Result<(), NotConnectedError> {
        let action = if sit { Action::SitDown } else { Action::StandUp };
        self.send_combat_packet(RequestActionPacket::new(EntityId(0), action))
    }

    /// `RequestActionPacket` ContinousAttack (attacks until 0x0118 or the target dies).
    pub fn player_attack_continuous(&mut self, entity_id: EntityId) -> Result<(), NotConnectedError> {
        self.send_combat_packet(RequestActionPacket::new(entity_id, Action::ContinousAttack))
    }

    /// `CZ_CANCEL_LOCKON` 0x0118.
    pub fn stop_attack(&mut self) -> Result<(), NotConnectedError> {
        self.send_combat_packet(StopAttackPacket::new())
    }

    /// `CZ_CHANGE_DIRECTION2` 0x0361.
    pub fn change_direction(&mut self, direction: u8, head_direction: u16) -> Result<(), NotConnectedError> {
        self.send_combat_packet(RequestChangeDirectionPacket::new(head_direction, direction))
    }

    /// `CZ_CMD_RESETCOOLTIME` 0x0A88 (GM only).
    pub fn reset_cooldowns(&mut self) -> Result<(), NotConnectedError> {
        self.send_combat_packet(ResetCooldownPacket::new())
    }

    /// `CZ_SELECTAUTOSPELL` 0x01CE (answer to 0x0AFB).
    pub fn select_autospell(&mut self, skill_id: SkillId) -> Result<(), NotConnectedError> {
        self.send_combat_packet(SelectAutospellPacket::new(u32::from(skill_id.0)))
    }

    /// `CZ_SKILL_SELECT_RESPONSE` 0x0443 (answer to 0x0442).
    pub fn select_skill(&mut self, why: u32, skill_id: SkillId) -> Result<(), NotConnectedError> {
        self.send_combat_packet(SkillSelectResponsePacket::new(why, skill_id))
    }

    /// `CZ_NOVICE_DORIDORI` 0x01E7 (/doridori).
    pub fn novice_doridori(&mut self) -> Result<(), NotConnectedError> {
        self.send_combat_packet(NoviceDoriDoriPacket::new())
    }

    /// `CZ_NOVICE_EXPLOSIONSPIRITS` 0x01ED (/explosion).
    pub fn novice_explosion_spirits(&mut self) -> Result<(), NotConnectedError> {
        self.send_combat_packet(NoviceExplosionSpiritsPacket::new())
    }

    /// `CZ_AUTOREVIVE` 0x0292.
    pub fn auto_revive(&mut self) -> Result<(), NotConnectedError> {
        self.send_combat_packet(AutoRevivePacket::new())
    }

    /// `CZ_BLOCKING_PLAY_CANCEL` 0x0447.
    pub fn blocking_play_cancel(&mut self) -> Result<(), NotConnectedError> {
        self.send_combat_packet(BlockingPlayCancelPacket::new())
    }

    /// `CZ_REQUEST_MOVE` 0x035F (packed 3-byte position like 0x0881).
    pub fn walk_to_legacy(&mut self, position: TilePosition) -> Result<(), NotConnectedError> {
        let (x, y) = (position.x, position.y);
        let packed = [(x >> 2) as u8, (((x & 3) << 6) | ((y >> 4) & 0x3F)) as u8, ((y & 0xF) << 4) as u8];
        self.send_combat_packet(WalkToPacket::new(packed))
    }

    /// `CZ_USE_SKILL_TOGROUND` 0x0366 or, with `text`, 0x0367 (Graffiti).
    pub fn cast_ground_skill_legacy(
        &mut self,
        skill_id: SkillId,
        skill_level: SkillLevel,
        position: TilePosition,
        text: Option<String>,
    ) -> Result<(), NotConnectedError> {
        match text {
            Some(text) => self.send_combat_packet(UseSkillToPositionTextPacket::new(skill_level, skill_id, position, text)),
            None => self.send_combat_packet(UseSkillToPositionPacket::new(skill_level, skill_id, position)),
        }
    }
}