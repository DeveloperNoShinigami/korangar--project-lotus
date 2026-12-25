use ragnarok_packets::*;

#[derive(Debug)]
pub struct EntityData {
    pub entity_id: EntityId,
    pub movement_speed: u16,
    pub job_id: JobId,
    pub head: u16,
    pub position: WorldPosition,
    pub destination: Option<WorldPosition>,
    pub health_points: i32,
    pub maximum_health_points: i32,
    pub head_direction: usize,
    pub sex: Sex,
    pub look: EntityLookData,
    /// opt1 (stone, freeze, stun, sleep, ...) of the appear packet (R5).
    pub body_state: u16,
    /// opt2 bits (poison, curse, silence, ...) of the appear packet (R5).
    pub health_state: u16,
    /// Guild id and emblem version of the appear packet (w3-r11-guild: overhead emblems of every player).
    pub guild_id: u32,
    pub emblem_version: u16,
    /// Character id (`group_id` of the appear packets) and base level (`c_level`, actor +0x214): the player menu's
    /// C-Code row (0x8506B0) and adoption check (0x88DB00) (w3-u2-player-menu).
    pub character_id: u32,
    pub level: u16,
}

/// Everything the appear packets say about how an entity looks (R2): equipment view ids, palettes and option bits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EntityLookData {
    pub hair_style: u16,
    pub weapon: u32,
    pub shield: u32,
    pub head_bottom: u16,
    pub head_top: u16,
    pub head_middle: u16,
    pub hair_color: u16,
    pub clothes_color: u16,
    pub robe: u16,
    pub body_style: u16,
    /// Option bits (`effect_state`): falcon, cart, mount, ...
    pub options: u32,
    /// Cart type of the push cart status (EFST 673, val1): 0 = no cart (w3-u4-pushcart, upstream korangar #60).
    pub cart: u8,
    pub object_type: u8,
    /// isPKModeON of the appear packet (kept at actor+0x2CC; class-4 clicks attack, 0x75FAFC).
    pub pk_mode: bool,
}

impl EntityData {
    pub fn from_character(account_id: AccountId, character_information: &CharacterInformation, position: WorldPosition) -> Self {
        Self {
            entity_id: EntityId(account_id.0),
            movement_speed: character_information.movement_speed as u16,
            job_id: character_information.job_id,
            head: character_information.head as u16,
            position,
            destination: None,
            health_points: character_information.health_points as i32,
            maximum_health_points: character_information.maximum_health_points as i32,
            head_direction: 0, // TODO: get correct rotation
            sex: character_information.sex,
            look: EntityLookData::from_character(character_information),
            body_state: 0,
            health_state: 0,
            guild_id: 0,
            emblem_version: 0,
            character_id: character_information.character_id.0,
            level: character_information.base_level as u16,
        }
    }
}

impl EntityLookData {
    /// The look of a character of the character list (used by the world and by the character select previews).
    pub fn from_character(character_information: &CharacterInformation) -> Self {
        Self {
            hair_style: character_information.head as u16,
            weapon: character_information.weapon as u16 as u32,
            shield: character_information.shield as u16 as u32,
            head_bottom: character_information.accessory as u16,
            head_top: character_information.accessory2 as u16,
            head_middle: character_information.accessory3 as u16,
            hair_color: character_information.head_palette as u16,
            clothes_color: character_information.body_palette as u16,
            robe: 0,
            body_style: character_information.body as u16,
            options: character_information.effect_state as u32,
            cart: 0,
            object_type: 0,
            pk_mode: false,
        }
    }
}

impl From<EntityAppearPacket> for EntityData {
    fn from(packet: EntityAppearPacket) -> Self {
        Self {
            entity_id: packet.entity_id,
            movement_speed: packet.movement_speed,
            job_id: packet.job_id,
            head: packet.head,
            position: packet.position,
            destination: None,
            health_points: packet.health_points,
            maximum_health_points: packet.maximum_health_points,
            head_direction: packet.head_direction as usize,
            sex: packet.sex,
            look: EntityLookData {
                hair_style: packet.head as u16,
                weapon: packet.weapon,
                shield: packet.shield,
                head_bottom: packet.accessory,
                head_top: packet.accessory2,
                head_middle: packet.accessory3,
                hair_color: packet.head_palette,
                clothes_color: packet.body_palette,
                robe: packet.robe,
                body_style: packet.body,
                options: packet.effect_state,
                cart: 0,
                object_type: packet.object_type,
                pk_mode: packet.is_pk_mode_on != 0,
            },
            body_state: packet.body_state,
            health_state: packet.health_state,
            guild_id: packet.guild_id,
            emblem_version: packet.emblem_version,
            character_id: packet.group_id,
            level: packet.c_level,
        }
    }
}

impl From<EntityAppear2Packet> for EntityData {
    fn from(packet: EntityAppear2Packet) -> Self {
        Self {
            entity_id: packet.entity_id,
            movement_speed: packet.movement_speed,
            job_id: packet.job_id,
            head: packet.head,
            position: packet.position,
            destination: None,
            health_points: packet.health_points,
            maximum_health_points: packet.maximum_health_points,
            head_direction: packet.head_direction as usize,
            sex: packet.sex,
            look: EntityLookData {
                hair_style: packet.head as u16,
                weapon: packet.weapon,
                shield: packet.shield,
                head_bottom: packet.accessory,
                head_top: packet.accessory2,
                head_middle: packet.accessory3,
                hair_color: packet.head_palette,
                clothes_color: packet.body_palette,
                robe: packet.robe,
                body_style: packet.body,
                options: packet.effect_state,
                cart: 0,
                object_type: packet.object_type,
                pk_mode: packet.is_pk_mode_on != 0,
            },
            body_state: packet.body_state,
            health_state: packet.health_state,
            guild_id: packet.guild_id,
            emblem_version: packet.emblem_version,
            character_id: packet.group_id,
            level: packet.c_level,
        }
    }
}

impl From<MovingEntityAppearPacket> for EntityData {
    fn from(packet: MovingEntityAppearPacket) -> Self {
        let (origin, destination) = packet.position.to_origin_destination();

        Self {
            entity_id: packet.entity_id,
            movement_speed: packet.movement_speed,
            job_id: packet.job_id,
            head: packet.head,
            position: origin,
            destination: Some(destination),
            health_points: packet.health_points,
            maximum_health_points: packet.maximum_health_points,
            head_direction: packet.head_direction as usize,
            sex: packet.sex,
            look: EntityLookData {
                hair_style: packet.head as u16,
                weapon: packet.weapon,
                shield: packet.shield,
                head_bottom: packet.accessory,
                head_top: packet.accessory2,
                head_middle: packet.accessory3,
                hair_color: packet.head_palette,
                clothes_color: packet.body_palette,
                robe: packet.robe,
                body_style: packet.body,
                options: packet.effect_state,
                cart: 0,
                object_type: packet.object_type,
                pk_mode: packet.is_pk_mode_on != 0,
            },
            body_state: packet.body_state,
            health_state: packet.health_state,
            guild_id: packet.guild_id,
            emblem_version: packet.emblem_version,
            character_id: packet.group_id,
            level: packet.c_level,
        }
    }
}
