//! The look of a player entity (R2): which sprite parts are drawn, where their files are, and in which order.
//!
//! A part is passed to the animation loader as an encoded string (see [`PartSpec`]) so the existing
//! `Vec<String>` cache key keeps working.
//!
//! DRAW ORDER (taken from the data files of the original client where they exist):
//! - garment: the `_New_BigLayerDir` tables (see `SpriteLayers`) name per job, action and motion where the garment is
//!   drawn behind the body, everywhere else it is in front;
//! - headgear: `TB_Layer_Priority.lub`, per direction (a higher number is drawn later: the table gives the sheep horn
//!   410 facing the camera but 200 facing away, the poring on the shoulder 450 but 321 from behind, and the long wigs 143 below the hat default 200; see
//!   work\phase2\w1-r02-draw-order.md);
//! - body, head, weapon, shield, cart and falcon: the original keeps these in its executable, not in a data file; the
//!   documented default of [`PartRole::draw_order`] is used.

use korangar_networking::EntityLookData;
use ragnarok_packets::{ItemId, JobId, Sex};

use crate::world::{DEFAULT_PRIORITY_BOTTOM, DEFAULT_PRIORITY_MID, DEFAULT_PRIORITY_TOP, ItemInfo, Library, SpriteLayers, SpriteNames, Table};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartRole {
    Body,
    Head,
    /// Headgear with its `TB_Layer_Priority` value per direction.
    Headgear([i32; 8]),
    Weapon,
    /// Slash effect sprite (`_검광`) of the weapon.
    WeaponSlash,
    Shield,
    Robe,
    /// Cart that follows the player (8 actions, one per direction).
    Cart,
    /// Falcon (16 actions: flying, then perched).
    Falcon,
}

impl PartRole {
    /// Sorting key of a part, the part with the larger key is drawn later (in front). `direction` is
    /// `action_index % 8`: 0 S, 1 SW, 2 W, 3 NW, 4 N, 5 NE, 6 E, 7 SE.
    pub fn draw_order(self, direction: usize) -> i32 {
        let facing_away = matches!(direction, 3..=5);
        match self {
            PartRole::Body => 0,
            PartRole::Head => 10,
            PartRole::Headgear(priority) => 1000 + priority[direction % 8],
            // 0x831620 layer slots: weapon and slash always after the body, head, headgear and garment; the shield last
            // for directions 0, 1, 6, 7 and first (behind everything) for 2..5 (table 0x8316C0).
            PartRole::Weapon => 2000,
            PartRole::WeaponSlash => 2001,
            PartRole::Shield if matches!(direction, 2..=5) => -5,
            PartRole::Shield => 2002,
            // Fallback of a garment: the animation loader decides per motion from the table.
            PartRole::Robe => 5,
            PartRole::Cart if facing_away => 20,
            PartRole::Cart => -20,
            PartRole::Falcon => 3000,
        }
    }

    /// Cart and falcon have their own action layout: the `(action, motion)` of the part for the body's action and motion
    /// (`body_motions` motions in the body's action).
    ///
    /// Falcon (`data\sprite\이팩트\매.act`, 16 actions, read from the ACT): actions 0..7 are the wing beat facing each
    /// direction (8 motions, interval 4 = 100 ms; 225 ms for the two back directions), actions 8..15 a single gliding
    /// pose per direction. The falcon follows its owner in the wing beat (idle and walk): the 8 motions run over the
    /// body's motions (the animation has one delay per action, the body's), so the index advances with the body.
    pub fn companion_action(
        self,
        action_index: usize,
        motion_index: usize,
        body_motions: usize,
        actions: usize,
        motions_of: impl Fn(usize) -> usize,
    ) -> Option<(usize, usize)> {
        let direction = action_index % 8;
        match self {
            PartRole::Cart => (direction < actions).then(|| (direction, motion_index % motions_of(direction).max(1))),
            PartRole::Falcon => {
                let own = motions_of(direction).max(1);
                (direction < actions).then(|| (direction, (motion_index * own / body_motions.max(1)) % own))
            }
            _ => None,
        }
    }

    pub fn is_companion(self) -> bool {
        matches!(self, PartRole::Cart | PartRole::Falcon)
    }

    /// Head and headgear are positioned with the attach point of the body.
    pub fn uses_body_attach_point(self) -> bool {
        matches!(self, PartRole::Head | PartRole::Headgear(_))
    }
}

/// One sprite part: the first existing candidate file is used (weapons, shields and headgear are optional).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartSpec {
    pub role: PartRole,
    pub candidates: Vec<String>,
    /// Full game file path of the `.pal` file replacing the sprite palette.
    pub palette: Option<String>,
    /// Role specific data: a garment carries `action:motion.motion,...` (motions drawn behind the body), headgear on a
    /// Doram body carries `x.y;x.y;...` (extra offset per direction).
    pub extra: String,
}

impl PartSpec {
    pub fn encode(&self) -> String {
        let role = match self.role {
            PartRole::Body => "b".to_string(),
            PartRole::Head => "h".to_string(),
            PartRole::Headgear(priority) => format!("g{}", priority.map(|value| value.to_string()).join(".")),
            PartRole::Weapon => "w".to_string(),
            PartRole::WeaponSlash => "x".to_string(),
            PartRole::Shield => "s".to_string(),
            PartRole::Robe => "r".to_string(),
            PartRole::Cart => "c".to_string(),
            PartRole::Falcon => "f".to_string(),
        };
        format!("{role}|{}|{}|{}", self.candidates.join(";"), self.palette.as_deref().unwrap_or(""), self.extra)
    }

    /// Doram headgear offset for a direction (0 S, 1 SW, 2 W, 3 NW, 4 N, 5 NE, 6 E, 7 SE).
    pub fn doram_offset(&self, direction: usize) -> (i32, i32) {
        self.extra
            .split(';')
            .nth(direction)
            .and_then(|pair| pair.split_once('.'))
            .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))
            .unwrap_or((0, 0))
    }

    /// Motions of a garment that are drawn behind the body: `(action index, motion indices)`.
    pub fn robe_under(&self) -> Vec<(usize, Vec<usize>)> {
        self.extra
            .split(',')
            .filter_map(|entry| {
                let (action, motions) = entry.split_once(':')?;
                Some((action.parse().ok()?, motions.split('.').filter_map(|motion| motion.parse().ok()).collect()))
            })
            .collect()
    }

    /// Parses an encoded part. A plain path (NPCs, monsters) is a body part.
    pub fn parse(encoded: &str) -> Self {
        let mut fields = encoded.splitn(4, '|');
        let (Some(role), Some(candidates)) = (fields.next(), fields.next()) else {
            return Self {
                role: PartRole::Body,
                candidates: vec![encoded.to_string()],
                palette: None,
                extra: String::new(),
            };
        };
        let palette = fields.next().filter(|palette| !palette.is_empty()).map(str::to_string);
        let extra = fields.next().unwrap_or("").to_string();
        let role = match role {
            "h" => PartRole::Head,
            "w" => PartRole::Weapon,
            "x" => PartRole::WeaponSlash,
            "s" => PartRole::Shield,
            "r" => PartRole::Robe,
            "c" => PartRole::Cart,
            "f" => PartRole::Falcon,
            other => match other.strip_prefix('g').and_then(parse_priority) {
                Some(priority) => PartRole::Headgear(priority),
                None => PartRole::Body,
            },
        };

        Self {
            role,
            candidates: candidates.split(';').map(str::to_string).collect(),
            palette,
            extra,
        }
    }
}

/// `a.b.c.d.e.f.g.h` of eight priorities.
fn parse_priority(encoded: &str) -> Option<[i32; 8]> {
    let values: Vec<i32> = encoded.split('.').map(|value| value.parse().ok()).collect::<Option<_>>()?;
    values.try_into().ok()
}

/// Sprite file name of a player job (`몸통\<sex>\<name>_<sex>`). Mounted jobs (peco, dragon, wolf, ...) are
/// their own job ids and have their own names. Babies use the sprite of the adult job.
pub fn job_sprite_name(job_id: JobId) -> &'static str {
    match job_id.0 {
        0 => "초보자",
        1 => "검사",
        2 => "마법사",
        3 => "궁수",
        4 => "성직자",
        5 => "상인",
        6 => "도둑",
        7 => "기사",
        8 => "프리스트",
        9 => "위저드",
        10 => "제철공",
        11 => "헌터",
        12 => "어세신",
        13 => "페코페코_기사",
        14 => "크루세이더",
        15 => "몽크",
        16 => "세이지",
        17 => "로그",
        18 => "연금술사",
        19 => "바드",
        20 => "무희",
        21 => "신페코크루세이더",
        22 => "결혼",
        23 => "슈퍼노비스",
        24 => "건너",
        25 => "닌자",
        26 => "산타",
        27 => "여름",
        28 => "한복",
        29 => "옥토버패스트",
        30 => "여름2",
        4001 => "초보자",
        4002 => "검사",
        4003 => "마법사",
        4004 => "궁수",
        4005 => "성직자",
        4006 => "상인",
        4007 => "도둑",
        4008 => "로드나이트",
        4009 => "하이프리",
        4010 => "하이위저드",
        4011 => "화이트스미스",
        4012 => "스나이퍼",
        4013 => "어쌔신크로스",
        4014 => "로드페코",
        4015 => "팔라딘",
        4016 => "챔피온",
        4017 => "프로페서",
        4018 => "스토커",
        4019 => "크리에이터",
        4020 => "클라운",
        4021 => "집시",
        4022 => "페코팔라딘",
        4023 => "초보자",
        4024 => "검사",
        4025 => "마법사",
        4026 => "궁수",
        4027 => "성직자",
        4028 => "상인",
        4029 => "도둑",
        4030 => "기사",
        4031 => "프리스트",
        4032 => "위저드",
        4033 => "제철공",
        4034 => "헌터",
        4035 => "어세신",
        4036 => "페코페코_기사",
        4037 => "크루세이더",
        4038 => "몽크",
        4039 => "세이지",
        4040 => "로그",
        4041 => "연금술사",
        4042 => "바드",
        4043 => "무희",
        4044 => "신페코크루세이더",
        4045 => "슈퍼노비스",
        4046 => "태권소년",
        4047 => "권성",
        4048 => "권성융합",
        4049 => "소울링커",
        4054 => "룬나이트",
        4055 => "워록",
        4056 => "레인져",
        4057 => "아크비숍",
        4058 => "미케닉",
        4059 => "길로틴크로스",
        4060 => "룬나이트",
        4061 => "워록",
        4062 => "레인져",
        4063 => "아크비숍",
        4064 => "미케닉",
        4065 => "길로틴크로스",
        4066 => "가드",
        4067 => "소서러",
        4068 => "민스트럴",
        4069 => "원더러",
        4070 => "슈라",
        4071 => "제네릭",
        4072 => "쉐도우체이서",
        4073 => "가드",
        4074 => "소서러",
        4075 => "민스트럴",
        4076 => "원더러",
        4077 => "슈라",
        4078 => "제네릭",
        4079 => "쉐도우체이서",
        // Mounted variants ("2" jobs of rAthena): the rider on the mount.
        4080..=4081 => "룬나이트쁘띠",
        4082..=4083 => "그리폰가드",
        4084..=4085 => "레인져늑대",
        4086..=4087 => "마도아머",
        4088..=4095 => "초보자",
        4096 => "룬나이트",
        4097 => "워록",
        4098 => "레인져",
        4099 => "아크비숍",
        4100 => "미케닉",
        4101 => "길로틴크로스",
        4102 => "가드",
        4103 => "소서러",
        4104 => "민스트럴",
        4105 => "원더러",
        4106 => "슈라",
        4107 => "제네릭",
        4108 => "쉐도우체이서",
        // Baby jobs with a mount (BABY_*2) use the adult mounted sprite.
        4109 => "룬나이트쁘띠",
        4110 => "그리폰가드",
        4111 => "레인져늑대",
        4112 => "마도아머",
        4190..=4191 => "슈퍼노비스",
        4211 => "kagerou",
        4212 => "oboro",
        4215 => "rebellion",
        4218 => "summoner",
        4220 => "summoner",
        4222 => "닌자",
        4223 => "kagerou",
        4224 => "oboro",
        4225 => "태권소년",
        4226 => "권성",
        4227 => "소울링커",
        4228 => "건너",
        4229 => "rebellion",
        4239 => "성제",
        4240 => "소울리퍼",
        4241 => "성제",
        4242 => "소울리퍼",
        4252 => "dragon_knight",
        4253 => "meister",
        4254 => "shadow_cross",
        4255 => "arch_mage",
        4256 => "cardinal",
        4257 => "windhawk",
        4258 => "imperial_guard",
        4259 => "biolo",
        4260 => "abyss_chaser",
        4261 => "elemetal_master",
        4262 => "inquisitor",
        4263 => "troubadour",
        4264 => "trouvere",
        4302 => "sky_emperor",
        4303 => "soul_ascetic",
        4304 => "shinkiro",
        4305 => "shiranui",
        4306 => "night_watch",
        4307 => "hyper_novice",
        4308..=4309 => "spirit_handler",
        _ => "초보자",
    }
}

/// Option bits of rAthena (`status.hpp`).
const OPTION_FALCON: u32 = 0x10;
const OPTION_RIDING: u32 = 0x20;
const OPTION_WUGRIDER: u32 = 0x20_0000;
const OPTION_MADOGEAR: u32 = 0x40_0000;
const OPTION_DRAGON: [u32; 5] = [0x8_0000, 0x80_0000, 0x100_0000, 0x200_0000, 0x400_0000];

/// The server keeps the base job id for the peco riding (`OPTION_RIDING`), the original client then draws the
/// mounted job of the peco peco.
pub fn mounted_job(job_id: JobId, options: u32) -> JobId {
    if options & OPTION_RIDING == 0 {
        return job_id;
    }
    JobId(match job_id.0 {
        7 => 13,
        14 => 21,
        4008 => 4014,
        4015 => 4022,
        4030 => 4036,
        4037 => 4044,
        other => other,
    })
}

/// Body sprite names of the mount a character rides (dragon, gryphon, warg, mado gear and the `_riding` sprites of
/// the 4th jobs), most specific first. Empty when the character is on foot or rides a peco peco (see
/// [`mounted_job`]).
pub fn mount_names(job_id: JobId, options: u32) -> Vec<String> {
    let mut names = Vec::new();
    let job = job_id.0;
    let rune_knight = matches!(job, 4054 | 4060 | 4096 | 4080..=4081 | 4109);
    let royal_guard = matches!(job, 4066 | 4073 | 4102 | 4082..=4083 | 4110);
    let ranger = matches!(job, 4056 | 4062 | 4098 | 4084..=4085 | 4111);
    if rune_knight && let Some(index) = OPTION_DRAGON.iter().position(|bit| options & bit != 0) {
        names.push(if index == 0 { "룬나이트쁘띠".to_string() } else { format!("룬나이트쁘띠{}", index + 1) });
    }
    if royal_guard && options & OPTION_RIDING != 0 {
        names.push("그리폰가드".to_string());
    }
    if ranger && options & OPTION_WUGRIDER != 0 {
        names.push("레인져늑대".to_string());
    }
    if options & OPTION_MADOGEAR != 0 {
        match job {
            4253 => {
                names.push("meister_madogear1".to_string());
                names.push("meister_madogear2".to_string());
            }
            4058 | 4064 | 4100 | 4086..=4087 | 4112 => names.push("마도아머".to_string()),
            _ => {}
        }
    }
    // The Windhawk rides its warg with the wug rider option and uses the `_riding` sprite for it.
    let windhawk_on_warg = job == 4257 && options & OPTION_WUGRIDER != 0;
    if (options & OPTION_RIDING != 0 || windhawk_on_warg) && job >= 4252 && mounted_job(job_id, options) == job_id {
        let name = job_sprite_name(job_id);
        names.push(format!("{name}_riding"));
    }
    names
}

/// Whether the character rides a mount (peco peco, dragon, gryphon, warg, mado gear): no ready stance (0x83A181).
/// ponytail: approximates 0x74ADB0 by the mounts drawn here; its exact predicate is not traced.
pub fn is_mounted(job_id: JobId, options: u32) -> bool {
    mounted_job(job_id, options) != job_id || !mount_names(job_id, options).is_empty()
}

/// Weapon type (0 fist, 1 dagger, 2 one-handed sword, ..., 11 bow, ...) of the weapon look: the `ClassNum` of the
/// weapon item, else the look value itself (a view id), through `Expansion_Weapon_IDs` (Lua GetRealWeaponId 0x855E20).
pub fn weapon_type(library: &Library, look: &EntityLookData) -> u32 {
    let names = library.get::<SpriteNames>(());
    let class = ItemInfo::try_get(library, ItemId(look.weapon))
        .map(|info| info.class_num())
        .filter(|class| *class != 0)
        .unwrap_or(look.weapon);
    names.weapon_type(class)
}

/// Cart number (1..=5) of the option bits, if a cart is attached.
pub fn cart_number(options: u32) -> Option<u32> {
    [0x8u32, 0x80, 0x100, 0x200, 0x400]
        .iter()
        .position(|bit| options & bit != 0)
        .map(|index| index as u32 + 1)
}

/// Babies use their own job ids but the adult sprite sets (and the baby cart).
fn is_baby_job(job_id: JobId) -> bool {
    matches!(job_id.0, 4023..=4045 | 4096..=4112 | 4191)
}

/// Doram jobs (summoner, spirit handler) use the `도람족` directories.
pub fn is_doram_job(job_id: JobId) -> bool {
    matches!(job_id.0, 4218 | 4220 | 4308 | 4309)
}

const MALE_HAIR_LOOKUP: &[u16] = &[2, 2, 1, 7, 5, 4, 3, 6, 8, 9, 10, 12, 11];
const FEMALE_HAIR_LOOKUP: &[u16] = &[2, 2, 4, 7, 1, 5, 3, 6, 12, 10, 9, 11, 8];

/// Head sprite id of a hair style.
pub fn hair_file_id(sex: Sex, hair_style: u16) -> u16 {
    let lookup = match sex {
        Sex::Female => FEMALE_HAIR_LOOKUP,
        _ => MALE_HAIR_LOOKUP,
    };
    lookup.get(hair_style as usize).copied().unwrap_or(hair_style)
}

/// (directory, file name) pairs a job's weapon and shield files might use, most likely first.
fn equipment_names(name: &str) -> Vec<(String, String)> {
    let mut names = vec![(name.to_string(), name.to_string())];
    for suffix in ["_riding", "_chicken"] {
        if let Some(base) = name.strip_suffix(suffix) {
            names.push((base.to_string(), name.to_string()));
            names.push((base.to_string(), base.to_string()));
        }
    }
    for prefix in ["wolf_", "cart_", "peco_"] {
        if let Some(base) = name.strip_prefix(prefix) {
            names.push((base.to_string(), name.to_string()));
        }
    }
    if let Some(base) = name.strip_suffix(|character: char| character.is_ascii_digit()) {
        names.push((base.trim_end_matches('_').to_string(), name.to_string()));
    }
    names
}

fn shield_suffix(shield: u32) -> String {
    match shield {
        1 => "가드".to_string(),
        2 => "버클러".to_string(),
        3 => "쉴드".to_string(),
        4 => "미러쉴드".to_string(),
        other => format!("{other}_방패"),
    }
}

/// Jobs whose weapon, shield and garment files a character can use, most specific first: the sprite job (the mounted
/// job), the job itself, the job of the mount rider and the inherit table of the original client (a Lord Knight uses the
/// Knight files), repeated until the chain ends.
fn equipment_chain(library: &Library, job_id: JobId, sprite_job: JobId) -> Vec<JobId> {
    let layers = library.get::<SpriteLayers>(());
    let mut chain = vec![sprite_job];
    let push = |job: JobId, chain: &mut Vec<JobId>| {
        if !chain.contains(&job) {
            chain.push(job);
        }
    };
    push(job_id, &mut chain);
    let mut index = 0;
    while index < chain.len() && chain.len() < 8 {
        if let Some(inherited) = layers.equipment_job(chain[index]) {
            push(inherited, &mut chain);
        }
        index += 1;
    }
    chain
}

/// `(folder, file)` pairs the weapon files of a job may use: the exe's own folder of the job (0x88F440) when its table has
/// one, else the inherit chain.
fn weapon_chain(weapon_job: u32, chain: &[(String, String)]) -> Vec<(String, String)> {
    match super::equipment_folder::weapon_folder(weapon_job) {
        Some(pair) => vec![pair],
        None => chain.to_vec(),
    }
}

/// Builds the sprite parts of a player. The body is always the first part.
pub fn player_parts(library: &Library, job_id: JobId, sex: Sex, look: &EntityLookData) -> Vec<PartSpec> {
    let base_job = job_id;
    let job_id = mounted_job(job_id, look.options);
    let sex_name = match sex {
        Sex::Female => "여",
        _ => "남",
    };
    let female = sex == Sex::Female;
    let doram = is_doram_job(job_id);
    let race = if doram { "도람족" } else { "인간족" };
    let name = job_sprite_name(job_id);
    let names = library.get::<SpriteNames>(());
    let layers = library.get::<SpriteLayers>(());
    let mut parts = Vec::new();

    // Body: the mount sprite when the character rides one, the (peco) job sprite otherwise.
    let mut body_candidates: Vec<String> = mount_names(base_job, look.options)
        .iter()
        .map(|mount| format!("{race}\\몸통\\{sex_name}\\{mount}_{sex_name}"))
        .collect();
    body_candidates.push(format!("{race}\\몸통\\{sex_name}\\{name}_{sex_name}"));
    let body_palette = (look.clothes_color > 0).then(|| match doram {
        true => format!("data\\palette\\도람족\\body\\{name}_{sex_name}_{}.pal", look.clothes_color),
        false => format!("data\\palette\\몸\\{name}_{sex_name}_{}.pal", look.clothes_color),
    });
    parts.push(PartSpec {
        role: PartRole::Body,
        candidates: body_candidates,
        palette: body_palette,
        extra: String::new(),
    });

    // Doram heads are numbered by the style itself, human heads go through the hair lookup table.
    let head_id = if doram { look.hair_style.max(1) } else { hair_file_id(sex, look.hair_style) };
    let hair_palette = (look.hair_color > 0).then(|| {
        let palette_directory = if doram { "도람족\\머리" } else { "머리" };
        format!("data\\palette\\{palette_directory}\\머리{head_id}_{sex_name}_{}.pal", look.hair_color)
    });
    parts.push(PartSpec {
        role: PartRole::Head,
        candidates: vec![format!("{race}\\머리통\\{sex_name}\\{head_id}_{sex_name}")],
        palette: hair_palette,
        extra: String::new(),
    });

    let headgear = [
        (look.head_bottom, DEFAULT_PRIORITY_BOTTOM),
        (look.head_top, DEFAULT_PRIORITY_TOP),
        (look.head_middle, DEFAULT_PRIORITY_MID),
    ];
    for (view_id, default_priority) in headgear {
        if view_id == 0 {
            continue;
        }
        let Some(accessory_name) = names.accessory(view_id as u32) else {
            continue;
        };
        parts.push(PartSpec {
            role: PartRole::Headgear(names.layer_priority(view_id as u32).unwrap_or([default_priority; 8])),
            candidates: vec![format!("악세사리\\{sex_name}\\{sex_name}{accessory_name}")],
            palette: None,
            extra: if doram { layers.doram_offsets_encoded(view_id as u32, female) } else { String::new() },
        });
    }

    let chain: Vec<(String, String)> = equipment_chain(library, base_job, job_id)
        .into_iter()
        .flat_map(|job| equipment_names(job_sprite_name(job)))
        .fold(Vec::new(), |mut all, pair| {
            if !all.contains(&pair) {
                all.push(pair);
            }
            all
        });

    // 0x88F440: the exe names the weapon folder per job (a Peco Lord Knight uses the Peco Knight files); a job without
    // an entry keeps the inherit chain. 0x838A50: some jobs never get a weapon layer.
    // The job the exe draws the weapon of: base job + mount option (0x74AEA0), e.g. a Rune Knight on a dragon is 4080.
    let weapon_job = super::equipment_folder::weapon_job(base_job.0 as u32, look.options);
    let weapon_chain = weapon_chain(weapon_job, &chain);

    if look.weapon != 0 && super::equipment_folder::weapon_layer(weapon_job) {
        // The server sends the item id (or the view id) of the weapon. The weapon type comes from the `ClassNum` of the
        // item info; special weapons have a sprite named after the id itself.
        let mut suffixes = Vec::new();
        if let Some(info) = ItemInfo::try_get(library, ItemId(look.weapon))
            && info.class_num() != 0
            && let Some(suffix) = names.weapon(names.weapon_type(info.class_num()))
        {
            suffixes.push(suffix.to_string());
        }
        suffixes.push(format!("_{}", look.weapon));
        if let Some(suffix) = names.weapon(look.weapon) {
            suffixes.push(suffix.to_string());
        }
        let mut candidates = Vec::new();
        for (directory, file) in &weapon_chain {
            for suffix in &suffixes {
                candidates.push(format!("{race}\\{directory}\\{file}_{sex_name}{suffix}"));
            }
        }
        let slash = candidates.iter().map(|path| format!("{path}_검광")).collect();
        parts.push(PartSpec {
            role: PartRole::Weapon,
            candidates,
            palette: None,
            extra: String::new(),
        });
        parts.push(PartSpec {
            role: PartRole::WeaponSlash,
            candidates: slash,
            palette: None,
            extra: String::new(),
        });
    }

    if look.shield != 0 && !super::facing::shield_hidden(job_id.0 as u32) {
        // Same for shields: the `ClassNum` selects the shield class (guard, buckler, shield, mirror shield), a shield
        // with its own sprite is named `<id>_방패`.
        let mut suffixes = Vec::new();
        if let Some(info) = ItemInfo::try_get(library, ItemId(look.shield))
            && info.class_num() != 0
        {
            suffixes.push(shield_suffix(info.class_num()));
        }
        suffixes.push(format!("{}_방패", look.shield));
        suffixes.push(shield_suffix(look.shield));
        let mut candidates = Vec::new();
        for (directory, file) in &chain {
            for suffix in &suffixes {
                candidates.push(format!("방패\\{directory}\\{file}_{sex_name}_{suffix}"));
            }
        }
        parts.push(PartSpec {
            role: PartRole::Shield,
            candidates,
            palette: None,
            extra: String::new(),
        });
    }

    if look.robe != 0
        && let Some(robe_name) = names.robe(look.robe as u32)
    {
        let candidates = chain
            .iter()
            .map(|(_, file)| format!("로브\\{robe_name}\\{sex_name}\\{file}_{sex_name}"))
            .collect();
        parts.push(PartSpec {
            role: PartRole::Robe,
            candidates,
            palette: None,
            extra: layers.robe_under_encoded(female, base_job),
        });
    }

    // The push cart status (EFST 673) carries the cart type; the old option bits are the fallback.
    if look.cart != 0 {
        let baby = is_baby_job(base_job);
        if let Some(sprite) = super::cart::cart_sprite(base_job.0 as u32, look.cart as u32, baby) {
            parts.push(PartSpec {
                role: PartRole::Cart,
                candidates: vec![sprite.to_string()],
                palette: None,
                extra: String::new(),
            });
        }
    } else if let Some(cart) = cart_number(look.options) {
        let baby = if is_baby_job(base_job) { "베이비" } else { "" };
        parts.push(PartSpec {
            role: PartRole::Cart,
            candidates: vec![
                format!("이팩트\\손수레{cart}{baby}"),
                format!("이팩트\\손수레{cart}"),
                "이팩트\\손수레".to_string(),
            ],
            palette: None,
            extra: String::new(),
        });
    }
    if look.options & OPTION_FALCON != 0 {
        parts.push(PartSpec {
            role: PartRole::Falcon,
            candidates: vec!["이팩트\\매".to_string()],
            palette: None,
            extra: String::new(),
        });
    }

    parts
}

/// Encoded part files of a player.
pub fn player_part_files(library: &Library, job_id: JobId, sex: Sex, look: &EntityLookData) -> Vec<String> {
    player_parts(library, job_id, sex, look).iter().map(PartSpec::encode).collect()
}

/// Size of the minimum hit box in original sprite pixels (a human body). Entities whose art is smaller or has
/// transparent gaps can still be hovered and clicked inside of it (R9).
const MINIMUM_HIT_BOX_PIXELS: (f32, f32) = (30.0, 70.0);
/// World units per sprite pixel (`SPRITE_SCALE / TILE_SIZE` of the animation module).
const WORLD_UNITS_PER_PIXEL: f32 = 0.14;
/// Half side of the warp's pick box in original sprite pixels (CNpc init of job 45).
const WARP_BOX_HALF_PIXELS: f32 = 50.0;
/// Bounding radius of every Granny model (`[res+0x3A0]`, `[res+0x3A4]`, set to 10.0 in Load at `0x9FB905`).
const GRANNY_BOX_RADIUS: f32 = 10.0;

impl crate::world::Entity {
    /// Screen rectangle `[left, top, right, bottom]` in window pixels that always counts as the entity, or `None`
    /// when the entity is behind the camera.
    pub fn minimum_hit_box(&self, camera: &dyn crate::world::Camera, window_size: crate::graphics::ScreenSize) -> Option<[f32; 4]> {
        use cgmath::{InnerSpace, Vector3};

        let common = self.get_common();
        match common.entity_type {
            // The warp draws no sprite (it launches effect 321, CNpc init) and is picked by the box of +-50 sprite pixels
            // around its projected position, in the scale of the screen.
            // The case is gated by [actor+0xA1] (not option-hidden, bit 0x2): a hidden warp has no box.
            crate::EntityType::Warp => {
                if (common.look.options as u32) & 0x2 != 0 {
                    return None;
                }
                let right_direction = camera.view_direction().cross(camera.look_up_vector()).normalize();
                let half = WARP_BOX_HALF_PIXELS * WORLD_UNITS_PER_PIXEL;
                let up = right_direction.cross(camera.view_direction()).normalize() * half;
                let right = right_direction * half;
                let view_projection = camera.view_projection_matrix();
                let mut rectangle = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for (side, lift) in [(-1.0, -up), (1.0, -up), (-1.0, up), (1.0, up)] {
                    let clip = view_projection * (common.world_position + right * side + lift).to_homogeneous();
                    if clip.w <= 0.0 {
                        return None;
                    }
                    let screen = camera.clip_to_screen_space(clip);
                    let (x, y) = (screen.x * window_size.width, screen.y * window_size.height);
                    rectangle = [rectangle[0].min(x), rectangle[1].min(y), rectangle[2].max(x), rectangle[3].max(y)];
                }
                return Some(rectangle);
            }
            // The box-only job (CNpc 0x82B517): a box from the appear packet's xSize/ySize (0 from rAthena) centred on the
            // projected position, widened to the minimum m x m box (0x75FB61..0x75FBD6).
            crate::EntityType::Hidden => {
                let clip = camera.view_projection_matrix() * common.world_position.to_homogeneous();
                if clip.w <= 0.0 {
                    return None;
                }
                let screen = camera.clip_to_screen_space(clip);
                let (x, y) = (screen.x * window_size.width, screen.y * window_size.height);
                let half = crate::world::exe_table::table().pick_box_side(window_size.width) / 2.0;
                return Some([x - half, y - half, x + half, y + half]);
            }
            _ => {}
        }

        let right_direction = camera.view_direction().cross(camera.look_up_vector()).normalize();
        let (center, right, low, high) = match common.granny_job {
            // 0xA005D0: the screen box of a Granny actor is its model origin +- r / sqrt(2) in view x and y,
            // r = 10.0 ([res+0x3A0] = [res+0x3A4], Load 0x9FB905); 0x763690 hands it to vtable slot 5 (0x75F780).
            // Built from the job name, so a missing or broken model stays clickable.
            true => {
                let half = GRANNY_BOX_RADIUS * std::f32::consts::FRAC_1_SQRT_2;
                let up = right_direction.cross(camera.view_direction()).normalize() * half;
                let origin = common
                    .granny
                    .as_ref()
                    .map_or(common.world_position, |granny| granny.origin(common.world_position));
                (origin, right_direction * half, -up, up)
            }
            false => {
                let half_width = MINIMUM_HIT_BOX_PIXELS.0 / 2.0 * WORLD_UNITS_PER_PIXEL * common.scale;
                let height = MINIMUM_HIT_BOX_PIXELS.1 * WORLD_UNITS_PER_PIXEL * common.scale;
                (
                    common.world_position,
                    right_direction * half_width,
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(0.0, height, 0.0),
                )
            }
        };
        let view_projection = camera.view_projection_matrix();

        let mut rectangle = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (side, lift) in [(-1.0, low), (1.0, low), (-1.0, high), (1.0, high)] {
            let point = center + right * side + lift;
            let clip = view_projection * point.to_homogeneous();
            if clip.w <= 0.0 {
                return None;
            }
            let screen = camera.clip_to_screen_space(clip);
            let (x, y) = (screen.x * window_size.width, screen.y * window_size.height);
            rectangle = [rectangle[0].min(x), rectangle[1].min(y), rectangle[2].max(x), rectangle[3].max(y)];
        }

        Some(rectangle)
    }
}

#[cfg(test)]
mod tests {

    use super::weapon_chain;

    #[test]
    fn mounted_weapon_chain_is_the_exe_folder_of_the_job() {
        let inherit = vec![("로드페코".to_string(), "로드페코".to_string()), ("기사".to_string(), "기사".to_string())];
        // The Peco Lord Knight only looks into the Peco Knight files (0x88F440, index 64).
        assert_eq!(weapon_chain(4014, &inherit), vec![("페코페코_기사".to_string(), "페코페코_기사".to_string())]);
        // A job the table does not know keeps the inherit chain.
        assert_eq!(weapon_chain(65000, &inherit), inherit);
    }
}