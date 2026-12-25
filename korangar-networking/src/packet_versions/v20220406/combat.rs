//! Combat packets of the map server (w2-r04-combat).

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::NetworkEventList;
use crate::{CombatEvent, NetworkEvent};

pub(crate) fn register<Callback>(packet_handler: &mut PacketHandler<NetworkEventList, Callback>) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    let event = NetworkEvent::Combat;

    packet_handler.register(move |packet: DisplaySkillEffectAndDamagePacket| {
        event(CombatEvent::SkillDamage {
            skill_id: packet.skill_id,
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage: packet.damage as i32,
            level: packet.level,
            hits: packet.div,
            source_delay: packet.soruce_delay,
            damage_type: packet.skill_type,
        })
    })?;
    packet_handler.register(move |packet: UseSkillSuccessPacket| {
        event(CombatEvent::Casting {
            source_entity_id: packet.source_entity,
            destination_entity_id: packet.destination_entity,
            position: packet.position,
            skill_id: packet.skill_id,
            cast_time: packet.delay_time,
            element: packet.element,
        })
    })?;
    packet_handler.register(move |packet: UseSkillAckPacket| {
        event(CombatEvent::Casting {
            source_entity_id: packet.source_entity,
            destination_entity_id: packet.destination_entity,
            position: packet.position,
            skill_id: packet.skill_id,
            cast_time: packet.delay_time,
            element: packet.element,
        })
    })?;
    packet_handler.register(move |packet: UseSkillAckLegacyPacket| {
        event(CombatEvent::Casting {
            source_entity_id: packet.source_entity,
            destination_entity_id: packet.destination_entity,
            position: packet.position,
            skill_id: packet.skill_id,
            cast_time: packet.delay_time,
            element: packet.element,
        })
    })?;
    packet_handler.register(move |packet: NotifyGroundSkillPacket| {
        event(CombatEvent::GroundSkill {
            skill_id: packet.skill_id,
            entity_id: packet.entity_id,
            level: packet.level,
            position: packet.position,
        })
    })?;
    // rAthena clif_skill_cooldown sends the remaining delay in ms in this field, not an absolute tick.
    packet_handler.register(move |packet: DisplaySkillCooldownPacket| {
        event(CombatEvent::Cooldown {
            skill_id: packet.skill_id,
            delay: packet.until.0,
        })
    })?;
    packet_handler.register(move |packet: EntityStopMovePacket| {
        event(CombatEvent::StopMove {
            entity_id: packet.entity_id,
            position: packet.position,
        })
    })?;
    packet_handler.register(move |packet: ChangeDirectionPacket| {
        event(CombatEvent::ChangeDirection {
            entity_id: packet.entity_id,
            head_direction: packet.head_direction,
            direction: packet.direction,
        })
    })?;
    packet_handler.register(move |packet: DisplayGainedExperiencePacket| {
        event(CombatEvent::Experience {
            account_id: packet.account_id,
            amount: packet.amount,
            experience_type: packet.experience_type,
            experience_source: packet.experience_source,
        })
    })?;
    packet_handler.register(move |packet: MvpPacket| event(CombatEvent::Mvp { account_id: packet.account_id }))?;
    packet_handler.register(move |packet: MvpItemPacket| event(CombatEvent::MvpItem { item_id: Some(packet.item_id) }))?;
    packet_handler.register(move |_: MvpItemThrownPacket| event(CombatEvent::MvpItem { item_id: None }))?;
    packet_handler.register(move |packet: SpiritsPacket| {
        event(CombatEvent::Spirits {
            entity_id: packet.entity_id,
            count: packet.count,
        })
    })?;
    packet_handler.register(move |packet: ComboDelayPacket| {
        event(CombatEvent::ComboDelay {
            entity_id: packet.entity_id,
            delay: packet.delay,
        })
    })?;
    packet_handler.register(move |packet: SkillMessagePacket| event(CombatEvent::SkillMessage { message_id: packet.message_id }))?;
    packet_handler.register(move |packet: SkillDamagePositionPacket| {
        vec![
            NetworkEvent::Combat(CombatEvent::Knockback {
                entity_id: packet.destination_entity_id,
                position: packet.position,
            }),
            NetworkEvent::Combat(CombatEvent::SkillDamage {
                skill_id: packet.skill_id,
                source_entity_id: packet.source_entity_id,
                destination_entity_id: packet.destination_entity_id,
                damage: i32::from(packet.damage),
                level: packet.level,
                hits: packet.div,
                source_delay: packet.source_delay,
                damage_type: packet.damage_type,
            }),
        ]
    })?;
    packet_handler.register(move |packet: HighJumpPacket| {
        event(CombatEvent::Knockback {
            entity_id: packet.entity_id,
            position: packet.position,
        })
    })?;
    packet_handler.register(move |packet: AutorunSkillPacket| {
        event(CombatEvent::AutorunSkill {
            skill_id: packet.skill_id,
            level: packet.level,
            skill_type: packet.skill_type,
        })
    })?;
    packet_handler.register(move |packet: DevotionPacket| {
        event(CombatEvent::Devotion {
            source_entity_id: packet.source_entity_id,
            targets: packet.targets.iter().filter(|id| **id != 0).map(|id| EntityId(*id)).collect(),
        })
    })?;
    packet_handler.register(move |packet: BladeStopPacket| {
        event(CombatEvent::BladeStop {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            active: packet.active != 0,
        })
    })?;
    packet_handler.register(move |packet: StarSkillPacket| {
        event(CombatEvent::StarSkill {
            name: packet.name,
            monster_id: packet.monster_id,
            kind: packet.kind,
            result: packet.result,
        })
    })?;
    packet_handler.register(move |packet: EquipItemDamagedPacket| {
        event(CombatEvent::EquipDamaged {
            equip_position: packet.equip_position,
            account_id: packet.account_id,
        })
    })?;
    let counter = move |entity_id: EntityId, kind: &'static str, count: u16| event(CombatEvent::Counter { entity_id, kind, count });
    packet_handler.register(move |packet: MillenniumShieldPacket| counter(packet.entity_id, "millennium_shield", packet.count))?;
    packet_handler.register(move |packet: SpiritsAttributePacket| counter(packet.entity_id, "elemental_spirits", packet.count))?;
    packet_handler.register(move |packet: TargetSpiritsPacket| counter(packet.entity_id, "target_spirits", packet.count))?;
    packet_handler.register(move |packet: SoulEnergyPacket| counter(packet.entity_id, "soul_energy", packet.count))?;
    packet_handler.register(move |packet: SkillSelectRequestPacket| {
        event(CombatEvent::SkillSelect {
            why: packet.why,
            skills: packet.skills.into_iter().map(SkillId).collect(),
        })
    })?;
    packet_handler.register(move |packet: AutospellListPacket| {
        event(CombatEvent::AutospellList {
            skills: packet.skills.into_iter().map(|id| SkillId(id as u16)).collect(),
        })
    })?;
    packet_handler.register(move |packet: SummonHpInitPacket| {
        event(CombatEvent::SummonHitPoints {
            summon_id: packet.summon_id,
            hit_points: packet.hit_points,
            maximum: Some(packet.maximum_hit_points),
        })
    })?;
    packet_handler.register(move |packet: SummonHpUpdatePacket| {
        event(CombatEvent::SummonHitPoints {
            summon_id: packet.summon_id,
            hit_points: packet.value,
            maximum: None,
        })
    })?;
    packet_handler.register(move |packet: AmmunitionActionPacket| event(CombatEvent::ActionFailure { kind: packet.action_type }))?;
    packet_handler.register(move |packet: DisplayPlayerHealEffect| {
        event(CombatEvent::Recovery {
            kind: packet.heal_type,
            amount: packet.heal_amount,
        })
    })?;

    Ok(())
}