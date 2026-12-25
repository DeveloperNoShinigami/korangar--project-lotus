use std::cell::RefCell;
use std::net::IpAddr;
use std::rc::Rc;
use std::time::Instant;

use ragnarok_packets::handler::{DuplicateHandlerError, PacketCallback, PacketHandler};
use ragnarok_packets::*;

use crate::event::{NetworkEventList, NoNetworkEvents};
use crate::items::ItemQuantity;
use crate::packet_versions::v20220406;
use crate::{
    AchievementsEvent, CharacterServerLoginData, GuildEvent, HotkeyState, InventoryItem, InventoryItemDetails, LoginServerLoginData, MessageColor, NetworkEvent,
    NoMetadata, ShopItem, StorageEvent, CartEvent, UnifiedCharacterSelectionFailedReason, UnifiedLoginFailedReason,
};

/// The index of an item list entry (0x0B09 / 0x0B39) of the list `kind`: storage lists (2 / 3) carry the storage
/// index + 1, inventory and cart lists the index + 2. ponytail: an entry below that is dropped (it cannot come from a
/// well-formed list); every other packet still rejects such an index through `InventoryIndex`.
fn list_index(kind: u8, raw: u16) -> Option<InventoryIndex> {
    match kind {
        2 | 3 => raw.checked_sub(1),
        _ => raw.checked_sub(2),
    }
    .map(InventoryIndex)
}

pub fn register_login_server_packets<Callback>(
    packet_handler: &mut PacketHandler<NetworkEventList, Callback>,
) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: LoginServerLoginSuccessPacket| NetworkEvent::LoginServerConnected {
        character_servers: packet.character_server_information,
        login_data: LoginServerLoginData {
            account_id: packet.account_id,
            login_id1: packet.login_id1,
            login_id2: packet.login_id2,
            sex: packet.sex,
            auth_token: packet.auth_token,
        },
    })?;
    packet_handler.register(|packet: LoginFailedPacket| {
        let (reason, message) = match packet.reason {
            LoginFailedReason::ServerClosed => (UnifiedLoginFailedReason::ServerClosed, "Server closed".to_string()),
            LoginFailedReason::AlreadyLoggedIn => (
                UnifiedLoginFailedReason::AlreadyLoggedIn,
                "Someone has already logged in with this id".to_string(),
            ),
            LoginFailedReason::AlreadyOnline => (UnifiedLoginFailedReason::AlreadyOnline, "Already online".to_string()),
        };

        NetworkEvent::LoginServerConnectionFailed { reason, message }
    })?;
    packet_handler.register(|packet: LoginFailedPacket2| {
        let (reason, message) = match packet.reason {
            LoginFailedReason2::UnregisteredId => (UnifiedLoginFailedReason::UnregisteredId, "Unregistered id".to_string()),
            LoginFailedReason2::IncorrectPassword => (UnifiedLoginFailedReason::IncorrectPassword, "Incorrect password".to_string()),
            LoginFailedReason2::IdExpired => (UnifiedLoginFailedReason::IdExpired, "Id has expired".to_string()),
            LoginFailedReason2::RejectedFromServer => (UnifiedLoginFailedReason::RejectedFromServer, "Rejected from server".to_string()),
            LoginFailedReason2::BlockedByGMTeam => (UnifiedLoginFailedReason::BlockedByGMTeam, "Blocked by gm team".to_string()),
            LoginFailedReason2::GameOutdated => (UnifiedLoginFailedReason::GameOutdated, "Game outdated".to_string()),
            LoginFailedReason2::LoginProhibitedUntil => (
                UnifiedLoginFailedReason::LoginProhibitedUntil,
                format!("You are prohibited to log in until {}.", packet.date),
            ),
            LoginFailedReason2::ServerFull => (UnifiedLoginFailedReason::ServerFull, "Server is full".to_string()),
            LoginFailedReason2::CompanyAccountLimitReached => (
                UnifiedLoginFailedReason::CompanyAccountLimitReached,
                "Company account limit reached".to_string(),
            ),
            LoginFailedReason2::BannedByDBATeam => (UnifiedLoginFailedReason::BannedByDBATeam, "Banned by DBA team".to_string()),
            LoginFailedReason2::UnconfirmedEmail => (UnifiedLoginFailedReason::UnconfirmedEmail, "Email not confirmed".to_string()),
            LoginFailedReason2::BannedByGMTeam => (UnifiedLoginFailedReason::BannedByGMTeam, "Banned by GM team".to_string()),
            LoginFailedReason2::TemporaryBanForDatabaseWork => (
                UnifiedLoginFailedReason::TemporaryBanForDatabaseWork,
                "Working in DB".to_string(),
            ),
            LoginFailedReason2::SelfLocked => (UnifiedLoginFailedReason::SelfLocked, "Self lock".to_string()),
            LoginFailedReason2::NotPermittedGroup => (UnifiedLoginFailedReason::NotPermittedGroup, "Not Permitted Group".to_string()),
            LoginFailedReason2::AccountIdErased => (
                UnifiedLoginFailedReason::AccountIdErased,
                "This ID has been totally erased".to_string(),
            ),
            LoginFailedReason2::LoginInformationRemains => (
                UnifiedLoginFailedReason::LoginInformationRemains,
                format!("Login information remains at {}", packet.date),
            ),
            LoginFailedReason2::LockedForHackingInvestigation => (
                UnifiedLoginFailedReason::LockedForHackingInvestigation,
                "Account has been locked for a hacking investigation. Please contact the GM Team for more information".to_string(),
            ),
            LoginFailedReason2::TemporaryLockedForBugInvestigation => (
                UnifiedLoginFailedReason::TemporaryLockedForBugInvestigation,
                "This account has been temporarily prohibited from login due to a bug-related investigation".to_string(),
            ),
            LoginFailedReason2::DeletingCharacter => (
                UnifiedLoginFailedReason::DeletingCharacter,
                "This character is being deleted. Login is temporarily unavailable for the time being".to_string(),
            ),
            LoginFailedReason2::DeletingSpouseCharacter => (
                UnifiedLoginFailedReason::DeletingSpouseCharacter,
                "This character is being deleted. Login is temporarily unavailable for the time being".to_string(),
            ),
            LoginFailedReason2::UnknownError => (UnifiedLoginFailedReason::UnknownError, "Unknown error".to_string()),
        };

        NetworkEvent::LoginServerConnectionFailed { reason, message }
    })?;

    // @@FEATURE-REGISTER-LOGIN-BEGIN (generated by work/phase2/tools/wt/regen-registrations.ps1 - do not edit)
    // @@FEATURE-REGISTER-LOGIN-END

    Ok(())
}

pub fn register_character_server_packets<Callback>(
    packet_handler: &mut PacketHandler<NetworkEventList, Callback>,
) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    packet_handler.register(|packet: LoginFailedPacket| {
        let reason = packet.reason;
        let message = match reason {
            LoginFailedReason::ServerClosed => "Server closed",
            LoginFailedReason::AlreadyLoggedIn => "Someone has already logged in with this id",
            LoginFailedReason::AlreadyOnline => "Already online",
        };

        NetworkEvent::CharacterServerConnectionFailed { reason, message }
    })?;
    packet_handler.register(
        |packet: CharacterServerLoginSuccessPacket| NetworkEvent::CharacterServerConnected {
            normal_slot_count: packet.normal_slot_count as usize,
        },
    )?;
    packet_handler.register(|packet: RequestCharacterListSuccessPacket| NetworkEvent::CharacterList {
        characters: packet.character_information,
    })?;
    packet_handler.register(|packet: CharacterSelectionSuccessPacket| {
        let login_data = CharacterServerLoginData {
            server_ip: IpAddr::V4(packet.map_server_ip.into()),
            server_port: packet.map_server_port,
            character_id: packet.character_id,
        };

        NetworkEvent::CharacterSelected { login_data }
    })?;
    packet_handler.register(|packet: CharacterSelectionFailedPacket| {
        let (reason, message) = match packet.reason {
            CharacterSelectionFailedReason::RejectedFromServer => (
                UnifiedCharacterSelectionFailedReason::RejectedFromServer,
                "Rejected from server",
            ),
        };

        NetworkEvent::CharacterSelectionFailed { reason, message }
    })?;
    packet_handler.register(|packet: CreateCharacterSuccessPacket| NetworkEvent::CharacterCreated {
        character_information: packet.character_information,
    })?;
    packet_handler.register(|packet: CharacterCreationFailedPacket| {
        let reason = packet.reason;
        let message = match reason {
            CharacterCreationFailedReason::CharacterNameAlreadyUsed => "Character name is already used",
            CharacterCreationFailedReason::NotOldEnough => "You are not old enough to create a character",
            CharacterCreationFailedReason::NotAllowedToUseSlot => "You are not allowed to use this character slot",
            CharacterCreationFailedReason::CharacterCerationFailed => "Character creation failed",
        };

        NetworkEvent::CharacterCreationFailed { reason, message }
    })?;
    packet_handler.register(|_: CharacterDeletionSuccessPacket| NetworkEvent::CharacterDeleted)?;
    packet_handler.register(|packet: CharacterDeletionFailedPacket| {
        let reason = packet.reason;
        let message = match reason {
            CharacterDeletionFailedReason::NotAllowed => "You are not allowed to delete this character",
            CharacterDeletionFailedReason::CharacterNotFound => "Character was not found",
            CharacterDeletionFailedReason::NotEligible => "Character is not eligible for deletion",
        };
        NetworkEvent::CharacterDeletionFailed { reason, message }
    })?;
    packet_handler.register(|packet: SwitchCharacterSlotResponsePacket| match packet.status {
        SwitchCharacterSlotResponseStatus::Success => NetworkEvent::CharacterSlotSwitched,
        SwitchCharacterSlotResponseStatus::Error => NetworkEvent::CharacterSlotSwitchFailed,
    })?;

    v20220406::_noops::register_character_server(packet_handler)?;
    // @@FEATURE-REGISTER-CHAR-BEGIN (generated by work/phase2/tools/wt/regen-registrations.ps1 - do not edit)
    v20220406::char_delete::register(packet_handler)?;
    v20220406::char_server::register(packet_handler)?;
    // @@FEATURE-REGISTER-CHAR-END

    Ok(())
}

pub fn register_map_server_packets<Callback>(
    packet_handler: &mut PacketHandler<NetworkEventList, Callback>,
) -> Result<(), DuplicateHandlerError>
where
    Callback: PacketCallback,
{
    // This is a bit of a workaround for the way that the inventory is
    // sent. There is a single packet to start the inventory list,
    // followed by an arbitary number of item packets, and in the
    // end a sinle packet to mark the list as complete.
    //
    // This variable provides some transient storage shared by all the inventory
    // handlers.
    // Keyed by the inventory type of the start packet (0 inventory, 1 cart, 2 storage, 3 guild storage): storage and
    // cart lists reuse these packets and must not replace the inventory.
    let inventory_items: Rc<RefCell<Option<(u8, Vec<InventoryItem<NoMetadata>>)>>> = Rc::new(RefCell::new(None));

    packet_handler.register(|_: MapServerPingPacket| NoNetworkEvents)?;
    // Chat packets (0x008D 0x008E 0x009A 0x01C3 0x02C1) are handled by the chat slice (v20220406/chat.rs).
    packet_handler.register(|packet: DisplayEmotionPacket| NetworkEvent::DisplayEmotion {
        entity_id: packet.entity_id,
        emotion: packet.emotion,
    })?;
    packet_handler.register(|packet: EntityMovePacket| {
        let EntityMovePacket {
            entity_id,
            from_to,
            starting_timestamp,
        } = packet;

        let (origin, destination) = from_to.to_origin_destination();

        NetworkEvent::EntityMove {
            entity_id,
            origin,
            destination,
            starting_timestamp,
        }
    })?;
    packet_handler.register(|packet: PlayerMovePacket| {
        let PlayerMovePacket {
            starting_timestamp,
            from_to,
        } = packet;

        let (origin, destination) = from_to.to_origin_destination();

        NetworkEvent::PlayerMove {
            origin,
            destination,
            starting_timestamp,
        }
    })?;
    packet_handler.register(|packet: ChangeMapPacket| {
        let ChangeMapPacket { map_name, position } = packet;

        let map_name = map_name.replace(".gat", "");

        NetworkEvent::ChangeMap { map_name, position }
    })?;
    packet_handler.register(|packet: ResurrectionPacket| NetworkEvent::ResurrectPlayer {
        entity_id: packet.entity_id,
    })?;
    packet_handler.register(|packet: EntityAppearPacket| NetworkEvent::AddEntity {
        entity_data: packet.into(),
    })?;
    packet_handler.register(|packet: EntityAppear2Packet| NetworkEvent::AddEntity {
        entity_data: packet.into(),
    })?;
    packet_handler.register(|packet: MovingEntityAppearPacket| NetworkEvent::AddEntity {
        entity_data: packet.into(),
    })?;
    packet_handler.register(|packet: EntityDisAppearPacket| NetworkEvent::RemoveEntity {
        entity_id: packet.entity_id,
        reason: packet.reason,
    })?;
    packet_handler.register(|packet: GroundItemAppearPacket| NetworkEvent::AddGroundItem {
        entity_id: packet.entity_id,
        item_id: packet.item_id,
        is_identified: packet.is_identified != 0,
        quantity: packet.quantity,
        position: packet.position,
        x_offset: packet.x_offset,
        y_offset: packet.y_offset,
    })?;
    packet_handler.register(|packet: GroundItemAppear2Packet| NetworkEvent::AddGroundItem {
        entity_id: packet.entity_id,
        item_id: packet.item_id,
        is_identified: packet.is_identified != 0,
        quantity: packet.quantity,
        position: packet.position,
        x_offset: packet.x_offset,
        y_offset: packet.y_offset,
    })?;
    packet_handler.register(|packet: GroundItemAppear3Packet| NetworkEvent::AddGroundItem {
        entity_id: packet.entity_id,
        item_id: packet.item_id,
        is_identified: packet.is_identified != 0,
        quantity: packet.quantity,
        position: packet.position,
        x_offset: packet.x_offset,
        y_offset: packet.y_offset,
    })?;
    packet_handler.register(|packet: GroundItemAppear4Packet| NetworkEvent::AddGroundItem {
        entity_id: packet.entity_id,
        item_id: packet.item_id,
        is_identified: packet.is_identified != 0,
        quantity: packet.quantity,
        position: packet.position,
        x_offset: packet.x_offset,
        y_offset: packet.y_offset,
    })?;
    packet_handler.register(|packet: ItemDisappearPacket| NetworkEvent::RemoveGroundItem {
        entity_id: packet.entity_id,
    })?;
    packet_handler.register(|packet: UpdateStatPacket| {
        let UpdateStatPacket { stat_type } = packet;
        NetworkEvent::UpdateStat { stat_type }
    })?;
    packet_handler.register(|packet: UpdateStatPacket1| {
        let UpdateStatPacket1 { stat_type } = packet;
        NetworkEvent::UpdateStat { stat_type }
    })?;
    packet_handler.register(|packet: UpdateStatPacket2| {
        let UpdateStatPacket2 { stat_type } = packet;
        NetworkEvent::UpdateStat { stat_type }
    })?;
    packet_handler.register(|packet: UpdateStatPacket3| {
        let UpdateStatPacket3 { stat_type } = packet;
        NetworkEvent::UpdateStat { stat_type }
    })?;
    packet_handler.register({
        let inventory_items = inventory_items.clone();

        move |packet: InventoyStartPacket| {
            *inventory_items.borrow_mut() = Some((packet.inventory_type, Vec::new()));
            NoNetworkEvents
        }
    })?;
    packet_handler.register({
        let inventory_items = inventory_items.clone();

        move |packet: RegularItemListPacket| {
            // An item list outside of a start/end pair is ignored instead of panicking on network data.
            let mut inventory_items = inventory_items.borrow_mut();
            let Some((_, inventory_items)) = inventory_items.as_mut().filter(|(kind, _)| *kind == packet.inventory_type) else {
                return NoNetworkEvents;
            };
            let kind = packet.inventory_type;

            inventory_items.extend(packet.item_information.into_iter().filter_map(|item_information| {
                    let RegularItemInformation {
                        index,
                        item_id,
                        item_type,
                        amount,
                        equipped_position,
                        slot,
                        hire_expiration_date,
                        flags,
                    } = item_information;

                    Some(InventoryItem {
                        index: list_index(kind, index)?,
                        metadata: NoMetadata,
                        item_id,
                        item_type,
                        slot,
                        hire_expiration_date,
                        // rAthena clif_item_normal fills WearState with the item_db location, not the worn slot:
                        // worn ammunition is only told by ZC_EQUIP_ARROW 0x013C.
                        details: InventoryItemDetails::Regular {
                            amount,
                            equipped_position: {
                                let _ = equipped_position;
                                EquipPosition::NONE
                            },
                            flags,
                            grade: 0,
                        },
                    })
                }));
            NoNetworkEvents
        }
    })?;
    packet_handler.register({
        let inventory_items = inventory_items.clone();

        move |packet: EquippableItemListPacket| {
            let mut inventory_items = inventory_items.borrow_mut();
            let Some((_, inventory_items)) = inventory_items.as_mut().filter(|(kind, _)| *kind == packet.inventory_type) else {
                return NoNetworkEvents;
            };
            let kind = packet.inventory_type;

            inventory_items.extend(packet.item_information.into_iter().filter_map(|item| {
                    let EquippableItemInformation {
                        index,
                        item_id,
                        item_type,
                        equip_position,
                        equipped_position,
                        slot,
                        hire_expiration_date,
                        bind_on_equip_type,
                        w_item_sprite_number,
                        option_count,
                        option_data,
                        refinement_level,
                        enchantment_level,
                        flags,
                    } = item;

                    Some(InventoryItem {
                        index: list_index(kind, index)?,
                        metadata: NoMetadata,
                        item_id,
                        item_type,
                        slot,
                        hire_expiration_date,
                        details: InventoryItemDetails::Equippable {
                            equip_position,
                            equipped_position,
                            bind_on_equip_type,
                            w_item_sprite_number,
                            option_count,
                            option_data,
                            refinement_level,
                            enchantment_level,
                            flags,
                        },
                    })
                }));
            NoNetworkEvents
        }
    })?;
    packet_handler.register({
        let inventory_items = inventory_items.clone();

        move |packet: InventoyEndPacket| match inventory_items.borrow_mut().take() {
            Some((0, items)) if packet.inventory_type == 0 => Some(NetworkEvent::SetInventory { items }),
            Some((kind @ (2 | 3), items)) if packet.inventory_type == kind => Some(NetworkEvent::Storage(StorageEvent::Items { items })),
            Some((1, items)) if packet.inventory_type == 1 => Some(NetworkEvent::Cart(CartEvent::Items { items })),
            _ => None,
        }
    })?;
    packet_handler.register(|packet: UpdateSkillTreePacket| {
        let UpdateSkillTreePacket { skill_information } = packet;
        NetworkEvent::SkillTree { skill_information }
    })?;
    packet_handler.register(|packet: UpdateHotkeysPacket| NetworkEvent::SetHotkeyData {
        tab: packet.tab,
        rotate: packet.rotate,
        hotkeys: packet
            .hotkeys
            .into_iter()
            .map(|hotkey_data| match hotkey_data == HotkeyData::UNBOUND {
                true => HotkeyState::Unbound,
                false => HotkeyState::Bound(hotkey_data),
            })
            .collect(),
    })?;
    packet_handler.register(|packet: InitialStatsPacket| {
        let InitialStatsPacket {
            strength_stat_points_cost,
            agility_stat_points_cost,
            vitality_stat_points_cost,
            intelligence_stat_points_cost,
            dexterity_stat_points_cost,
            luck_stat_points_cost,
            ..
        } = packet;

        NetworkEvent::InitialStats {
            strength_stat_points_cost,
            agility_stat_points_cost,
            vitality_stat_points_cost,
            intelligence_stat_points_cost,
            dexterity_stat_points_cost,
            luck_stat_points_cost,
        }
    })?;
    packet_handler.register(|packet: NextButtonPacket| {
        let NextButtonPacket { npc_id } = packet;

        NetworkEvent::AddNextButton { npc_id }
    })?;
    packet_handler.register(|packet: CloseButtonPacket| {
        let CloseButtonPacket { npc_id } = packet;

        NetworkEvent::AddCloseButton { npc_id }
    })?;
    packet_handler.register(|packet: DialogMenuPacket| {
        let DialogMenuPacket { npc_id, message } = packet;

        let choices = message.split(':').map(String::from).filter(|text| !text.is_empty()).collect();

        NetworkEvent::AddChoiceButtons { choices, npc_id }
    })?;
    packet_handler.register(|packet: DisplaySkillEffectNoDamagePacket| {
        vec![
            NetworkEvent::HealEffect {
                entity_id: packet.destination_entity_id,
                heal_amount: packet.heal_amount as usize,
            },
            NetworkEvent::Combat(crate::CombatEvent::SkillUse {
                skill_id: packet.skill_id,
                source_entity_id: packet.source_entity_id,
                destination_entity_id: packet.destination_entity_id,
            }),
        ]
    })?;
    packet_handler.register(|packet: VisualEffectPacket| {
        let VisualEffectPacket { entity_id, effect } = packet;

        let effect_path = match effect {
            VisualEffect::BaseLevelUp => "angel.str",
            VisualEffect::JobLevelUp => "joblvup.str",
            VisualEffect::RefineFailure => "bs_refinefailed.str",
            VisualEffect::RefineSuccess => "bs_refinesuccess.str",
            VisualEffect::GameOver => "help_angel\\help_angel\\help_angel.str",
            VisualEffect::PharmacySuccess => "p_success.str",
            VisualEffect::PharmacyFailure => "p_failed.str",
            VisualEffect::BaseLevelUpSuperNovice => "help_angel\\help_angel\\help_angel.str",
            VisualEffect::JobLevelUpSuperNovice => "help_angel\\help_angel\\help_angel.str",
            VisualEffect::BaseLevelUpTaekwon => "help_angel\\help_angel\\help_angel.str",
        };

        NetworkEvent::VisualEffect { effect_path, entity_id }
    })?;

    packet_handler.register(|packet: QuestEffectPacket| match packet.effect {
        QuestEffect::None => NetworkEvent::RemoveQuestEffect {
            entity_id: packet.entity_id,
        },
        _ => NetworkEvent::AddQuestEffect { quest_effect: packet },
    })?;
    packet_handler.register(item_pickup_events)?;
    // kro_c1.exe case 0x7A8F1F: 0x07FA also closes the RODEX compose window first.
    packet_handler.register(|packet: RemoveItemFromInventoryPacket| {
        vec![NetworkEvent::Rodex(crate::RodexEvent::ItemConsumed), NetworkEvent::InventoryItemRemoved {
            reason: packet.remove_reason,
            index: packet.index,
            amount: packet.amount,
        }]
    })?;
    // `ZC_ITEM_THROW_ACK`: the server drops or deletes inventory items with this packet (for example `@dropall`).
    packet_handler.register(|packet: ThrowItemAckPacket| NetworkEvent::InventoryItemRemoved {
        reason: RemoveItemReason::Normal,
        index: packet.index,
        amount: packet.amount,
    })?;
    packet_handler.register(|packet: ServerTickPacket| NetworkEvent::UpdateClientTick {
        client_tick: packet.client_tick,
        received_at: Instant::now(),
    })?;
    // w3-r11-guild: the guild and position names of 0x0A30 also feed the guild hover line ("%s [%s]").
    packet_handler.register(|packet: RequestPlayerDetailsSuccessPacket| {
        vec![
            NetworkEvent::UpdateEntityDetails {
                entity_id: EntityId(packet.character_id.0),
                name: packet.name.clone(),
            },
            // w4-r24-achievements: the title id of 0x0A30 (the exe 0x7F0050 stores it with the name card).
            NetworkEvent::Achievements(AchievementsEvent::PlayerTitle {
                account_id: packet.character_id.0,
                title_id: packet.title_id,
            }),
            NetworkEvent::Guild(GuildEvent::PlayerDetails(packet)),
        ]
    })?;
    packet_handler.register(|packet: RequestEntityDetailsSuccessPacket| NetworkEvent::UpdateEntityDetails {
        entity_id: packet.entity_id,
        name: packet.name,
    })?;
    packet_handler.register(|packet: UpdateEntityHealthPointsPacket| {
        let UpdateEntityHealthPointsPacket {
            entity_id,
            health_points,
            maximum_health_points,
        } = packet;

        NetworkEvent::UpdateEntityHealth {
            entity_id,
            health_points: health_points as usize,
            maximum_health_points: maximum_health_points as usize,
        }
    })?;
    packet_handler.register(|packet: RequestPlayerAttackFailedPacket| {
        let RequestPlayerAttackFailedPacket {
            target_entity_id,
            target_position,
            player_position,
            attack_range,
        } = packet;

        NetworkEvent::AttackFailed {
            target_entity_id,
            target_position,
            player_position,
            attack_range,
        }
    })?;
    packet_handler.register(|packet: DamagePacket1| match packet.damage_type {
        DamageType::Damage => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
            attack_duration: packet.attack_duration,
            is_critical: false,
        }),
        DamageType::CriticalHit => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
            attack_duration: packet.attack_duration,
            is_critical: true,
        }),
        DamageType::PickUpItem => Some(NetworkEvent::EntityPickUpItem {
            entity_id: packet.source_entity_id,
            item_entity_id: packet.destination_entity_id,
        }),
        DamageType::StandUp => Some(NetworkEvent::PlayerStandUp {
            entity_id: packet.destination_entity_id,
        }),
        // w2-r04-combat: sitting, lucky dodge and multi-hit / endure damage.
        DamageType::SitDown => Some(NetworkEvent::Combat(crate::CombatEvent::SitDown {
            entity_id: packet.source_entity_id,
        })),
        DamageType::LuckyDodge => Some(NetworkEvent::Combat(crate::CombatEvent::LuckyDodge {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            attack_duration: packet.attack_duration,
        })),
        DamageType::MultiHitDamage | DamageType::DamageEndure | DamageType::MultiHitDamageEndure | DamageType::CriticalMultiHit => {
            Some(NetworkEvent::DamageEffect {
                source_entity_id: packet.source_entity_id,
                destination_entity_id: packet.destination_entity_id,
                damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
                attack_duration: packet.attack_duration,
                is_critical: matches!(packet.damage_type, DamageType::CriticalMultiHit),
            })
        }
        _ => None,
    })?;
    packet_handler.register(|packet: DamagePacket3| match packet.damage_type {
        DamageType::Damage => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
            attack_duration: packet.attack_duration,
            is_critical: false,
        }),
        DamageType::CriticalHit => Some(NetworkEvent::DamageEffect {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
            attack_duration: packet.attack_duration,
            is_critical: true,
        }),
        DamageType::PickUpItem => Some(NetworkEvent::EntityPickUpItem {
            entity_id: packet.source_entity_id,
            item_entity_id: packet.destination_entity_id,
        }),
        DamageType::StandUp => Some(NetworkEvent::PlayerStandUp {
            entity_id: packet.destination_entity_id,
        }),
        // w2-r04-combat: sitting, lucky dodge and multi-hit / endure damage.
        DamageType::SitDown => Some(NetworkEvent::Combat(crate::CombatEvent::SitDown {
            entity_id: packet.source_entity_id,
        })),
        DamageType::LuckyDodge => Some(NetworkEvent::Combat(crate::CombatEvent::LuckyDodge {
            source_entity_id: packet.source_entity_id,
            destination_entity_id: packet.destination_entity_id,
            attack_duration: packet.attack_duration,
        })),
        DamageType::MultiHitDamage | DamageType::DamageEndure | DamageType::MultiHitDamageEndure | DamageType::CriticalMultiHit => {
            Some(NetworkEvent::DamageEffect {
                source_entity_id: packet.source_entity_id,
                destination_entity_id: packet.destination_entity_id,
                damage_amount: (packet.damage_amount > 0).then_some(packet.damage_amount as usize),
                attack_duration: packet.attack_duration,
                is_critical: matches!(packet.damage_type, DamageType::CriticalMultiHit),
            })
        }
        _ => None,
    })?;
    packet_handler.register(|packet: NpcDialogPacket| {
        let NpcDialogPacket { npc_id, text } = packet;

        NetworkEvent::OpenDialog { text, npc_id }
    })?;
    packet_handler.register(|packet: RequestEquipItemStatusPacket| match packet.result {
        RequestEquipItemStatus::Success => Some(NetworkEvent::UpdateEquippedPosition {
            index: packet.inventory_index,
            equipped_position: packet.equipped_position,
        }),
        _ => None,
    })?;
    packet_handler.register(|packet: RequestUnequipItemStatusPacket| match packet.result {
        RequestUnequipItemStatus::Success => Some(NetworkEvent::UpdateEquippedPosition {
            index: packet.inventory_index,
            equipped_position: EquipPosition::NONE,
        }),
        _ => None,
    })?;
    packet_handler.register(|packet: MapServerLoginSuccessPacket| NetworkEvent::UpdateClientTick {
        client_tick: packet.client_tick,
        received_at: Instant::now(),
    })?;
    packet_handler.register(|packet: RestartResponsePacket| match packet.result {
        RestartResponseStatus::Ok => NetworkEvent::LoggedOut,
        RestartResponseStatus::Nothing => NetworkEvent::ChatMessage {
            text: "Failed to log out.".to_string(),
            color: MessageColor::Error,
        },
    })?;
    packet_handler.register(|packet: ToUseSkillSuccessPacket| NetworkEvent::SkillUseResult {
        skill_id: packet.skill_id,
        btype: packet.btype,
        item_id: packet.item_id,
        success: packet.flag != 0,
        cause: packet.cause,
    })?;
    packet_handler.register(|packet: NotifySkillUnitPacket| {
        let NotifySkillUnitPacket {
            entity_id,
            position,
            unit_id,
            range,
            skill_level,
            ..
        } = packet;

        NetworkEvent::AddSkillUnit {
            entity_id,
            unit_id,
            position,
            range,
            skill_level,
        }
    })?;
    packet_handler.register(|packet: SkillUnitDisappearPacket| {
        let SkillUnitDisappearPacket { entity_id } = packet;
        NetworkEvent::RemoveSkillUnit { entity_id }
    })?;
    packet_handler.register(|packet: BuyOrSellPacket| NetworkEvent::AskBuyOrSell { shop_id: packet.shop_id })?;
    packet_handler.register(|packet: ShopItemListPacket| {
        let items = packet
            .items
            .into_iter()
            .map(|item| ShopItem {
                metadata: NoMetadata,
                item_id: item.item_id,
                item_type: item.item_type,
                price: item.price,
                quantity: ItemQuantity::Infinite,
                weight: 0,
                location: item.location,
            })
            .collect();

        NetworkEvent::OpenShop { items }
    })?;
    packet_handler.register(|packet: BuyShopItemsResultPacket| NetworkEvent::BuyingCompleted { result: packet.result })?;
    // The server sends zeny (and the 32-bit experience values) through this packet.
    packet_handler.register(|packet: ParameterChangePacket| {
        let value = packet.value;
        let stat_type = match packet.variable_id {
            1 => StatType::BaseExperience(u64::from(value)),
            2 => StatType::JobExperience(u64::from(value)),
            20 => StatType::Zeny(value),
            22 => StatType::NextBaseExperience(u64::from(value)),
            23 => StatType::NextJobExperience(u64::from(value)),
            _ => return None,
        };
        Some(NetworkEvent::UpdateStat { stat_type })
    })?;
    packet_handler.register(|packet: SellListPacket| NetworkEvent::SellItemList { items: packet.items })?;
    packet_handler.register(|packet: SellItemsResultPacket| NetworkEvent::SellingCompleted { result: packet.result })?;
    packet_handler.register(|packet: UpdateSkillPacket| {
        let UpdateSkillPacket {
            skill_id,
            skill_level,
            spell_point_cost,
            attack_range,
            upgradable,
        } = packet;

        NetworkEvent::UpdateSkill {
            skill_id,
            skill_level,
            spell_point_cost,
            attack_range,
            upgradable: upgradable != 0,
        }
    })?;
    packet_handler.register(|packet: AddSkillPacket| NetworkEvent::AddSkill {
        skill_information: packet.skill_information,
    })?;
    packet_handler.register(|packet: RemoveSkillPacket| NetworkEvent::RemoveSkill { skill_id: packet.skill_id })?;
    packet_handler.register(|packet: StatusChangePacket| {
        let mut events = vec![NetworkEvent::StatusChange {
            entity_id: packet.entity_id,
            index: packet.index,
            active: packet.state != 0,
            duration_in_milliseconds: packet.duration_in_milliseconds,
            remaining_in_milliseconds: packet.remaining_in_milliseconds,
        }];
        // w3-u4-pushcart: EFST_ON_PUSH_CART (673) val1 is the cart type (kro_c1.exe 0x758164 stores it at actor+0x300).
        if packet.index == 673 {
            events.push(NetworkEvent::Sprites(crate::SpritesEvent::Cart {
                entity_id: packet.entity_id,
                cart_type: if packet.state != 0 { packet.value[0] } else { 0 },
            }));
        }
        // w3-r16-rodex: EFST_DAILYSENDMAILCNT (0x338) val2 is the "%d" of the inbox's "%d/100" (0x7E69B8).
        if packet.index == 0x338 {
            events.push(NetworkEvent::Rodex(crate::RodexEvent::DailyCount {
                account_id: packet.entity_id.0,
                count: packet.value[1],
            }));
        }
        events
    })?;
    packet_handler.register(|packet: StatusChangeSequencePacket| {
        let mut events = vec![NetworkEvent::StatusChange {
            entity_id: EntityId(packet.id),
            index: packet.index,
            active: packet.state != 0,
            duration_in_milliseconds: 0,
            remaining_in_milliseconds: 0,
        }];
        // w3-u4-pushcart: 0x0196 carries no values, so it can only end the push cart status (the start is 0x0983 / 0x0984).
        if packet.index == 673 && packet.state == 0 {
            events.push(NetworkEvent::Sprites(crate::SpritesEvent::Cart {
                entity_id: EntityId(packet.id),
                cart_type: 0,
            }));
        }
        events
    })?;

    v20220406::_noops::register_map_server(packet_handler)?;
    // @@FEATURE-REGISTER-BEGIN (generated by work/phase2/tools/wt/regen-registrations.ps1 - do not edit)
    v20220406::achievements::register(packet_handler)?;
    v20220406::attendance::register(packet_handler)?;
    v20220406::bank::register(packet_handler)?;
    v20220406::bg_instance_gm::register(packet_handler)?;
    v20220406::cart::register(packet_handler)?;
    v20220406::cash_shop::register(packet_handler)?;
    v20220406::chat::register(packet_handler)?;
    v20220406::chatroom::register(packet_handler)?;
    v20220406::clan::register(packet_handler)?;
    v20220406::combat::register(packet_handler)?;
    v20220406::effect_registry::register(packet_handler)?;
    v20220406::friends::register(packet_handler)?;
    v20220406::guild::register(packet_handler)?;
    v20220406::homunculus::register(packet_handler)?;
    v20220406::item_name::register(packet_handler)?;
    v20220406::items::register(packet_handler)?;
    v20220406::mercenary::register(packet_handler)?;
    v20220406::minimap::register(packet_handler)?;
    v20220406::npc::register(packet_handler)?;
    v20220406::packet_gaps::register(packet_handler)?;
    v20220406::party::register(packet_handler)?;
    v20220406::pets::register(packet_handler)?;
    v20220406::player_menu::register(packet_handler)?;
    v20220406::quest::register(packet_handler)?;
    v20220406::refine::register(packet_handler)?;
    v20220406::reputation::register(packet_handler)?;
    v20220406::rodex::register(packet_handler)?;
    v20220406::roulette::register(packet_handler)?;
    v20220406::search_store::register(packet_handler)?;
    v20220406::sprites::register(packet_handler)?;
    v20220406::status::register(packet_handler)?;
    v20220406::storage::register(packet_handler)?;
    v20220406::stylist::register(packet_handler)?;
    v20220406::trade::register(packet_handler)?;
    v20220406::vending::register(packet_handler)?;
    // @@FEATURE-REGISTER-END

    Ok(())
}

/// `ZC_ITEM_PICKUP_ACK` 0x0B41.
fn item_pickup_events(packet: ItemPickupPacket) -> Vec<NetworkEvent> {
    let ItemPickupPacket {
        index,
        quantity,
        item_id,
        is_identified,
        is_broken,
        cards,
        equip_position,
        item_type,
        result,
        hire_expiration_date,
        bind_on_equip_type,
        option_data,
        favorite,
        look,
        refinement_level,
        enchantment_level,
    } = packet;

    if result != ItemPickupResult::Success {
        return vec![NetworkEvent::ChatMessage {
            text: "Failed to pick up item.".to_string(),
            color: MessageColor::Error,
        }];
    }

    // TODO: Not sure where to store these, since the *InventoryItem packets are not
    // sending these either. We will certainly use them at some point though.
    let _ = (favorite, look);

    // Ammunition (client item type 10) is stackable although it has a location: a regular item, not worn yet.
    let details = match equip_position.is_empty() || item_type == 10 {
        true => InventoryItemDetails::Regular {
            amount: quantity,
            equipped_position: EquipPosition::NONE,
            flags: {
                let mut flags = RegularItemFlags::empty();
                flags.set(RegularItemFlags::IDENTIFIED, is_identified != 0);
                flags
            },
            // kro_c1.exe 0x7C39FC / 0x7C3E2C read byte +0x45 and 0x7C3C87 stores it for every item type.
            grade: enchantment_level,
        },
        false => InventoryItemDetails::Equippable {
            equip_position,
            equipped_position: EquipPosition::empty(),
            bind_on_equip_type,
            w_item_sprite_number: 0,
            option_count: option_data.len() as u8,
            option_data,
            refinement_level,
            enchantment_level,
            flags: {
                let mut flags = EquippableItemFlags::empty();
                flags.set(EquippableItemFlags::IDENTIFIED, is_identified != 0);
                flags.set(EquippableItemFlags::IS_BROKEN, is_broken != 0);
                flags
            },
        },
    };

    let item = InventoryItem {
        metadata: NoMetadata,
        index,
        item_id,
        item_type,
        slot: cards,
        hire_expiration_date,
        details,
    };

    let is_identified = is_identified != 0;

    vec![NetworkEvent::IventoryItemAdded { item }, NetworkEvent::ItemObtained {
        item_id,
        quantity,
        is_identified,
    }]
}

#[cfg(test)]
mod tests {
    use super::{InventoryIndex, list_index};

    #[test]
    fn list_indices() {
        assert_eq!(list_index(2, 1), Some(InventoryIndex(0)));
        assert_eq!(list_index(3, 0), None);
        assert_eq!(list_index(0, 2), Some(InventoryIndex(0)));
        assert_eq!(list_index(0, 1), None);
    }

    #[test]
    fn pickup_keeps_the_grade_of_a_regular_item() {
        // 0x7C39FC / 0x7C3E2C read byte +0x45 and 0x7C3C87 stores it as the grade, with no item-type check.
        let packet = ragnarok_packets::ItemPickupPacket {
            index: InventoryIndex(4),
            quantity: 5,
            item_id: ragnarok_packets::ItemId(501),
            is_identified: 1,
            is_broken: 0,
            cards: [0; 4],
            equip_position: ragnarok_packets::EquipPosition::NONE,
            item_type: 2,
            result: ragnarok_packets::ItemPickupResult::Success,
            hire_expiration_date: 0,
            bind_on_equip_type: 0,
            option_data: std::array::from_fn(|_| ragnarok_packets::ItemOptions { index: 0, value: 0, parameter: 0 }),
            favorite: 0,
            look: 0,
            refinement_level: 0,
            enchantment_level: 3,
        };
        let events = super::item_pickup_events(packet);
        let Some(crate::NetworkEvent::IventoryItemAdded { item }) = events.first() else {
            panic!("no item added");
        };
        assert!(
            matches!(item.details, crate::InventoryItemDetails::Regular { amount: 5, grade: 3, .. }),
            "{:?}",
            item.details
        );
    }
}
