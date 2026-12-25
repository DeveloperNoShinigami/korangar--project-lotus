use korangar_interface::element::StateElement;
use rust_state::RustState;

/// One row of 0x029D (37 byte record), as the shared skill list window shows it.
pub type MercenarySkill = super::skill_list::SkillRow;

/// The mercenary globals of kro_c1.exe (0x1138E9C..0x1138F28) and the elemental record (0x113943C..0x113944C).
#[derive(Default, RustState, StateElement)]
pub struct MercenaryState {
    /// [0x1138F28]: set by 0x029B, cleared by the dismiss and when the actor vanishes.
    pub active: bool,
    pub entity_id: u32,
    pub name: String,
    pub level: u16,
    pub attack: u16,
    pub magic_attack: u16,
    pub hit: u16,
    pub critical: u16,
    pub defense: u16,
    pub magic_defense: u16,
    pub flee: u16,
    /// Raw attack delay; the window shows `(2000 - aspd) / 10`.
    pub attack_speed: u16,
    pub health_points: u32,
    pub maximum_health_points: u32,
    pub spell_points: u32,
    pub maximum_spell_points: u32,
    pub expire_time: u32,
    pub faith: u16,
    pub calls: u32,
    pub kills: u32,
    pub attack_range: u16,
    #[hidden_element]
    pub skills: Vec<MercenarySkill>,
    /// UISkillListWnd [+0xF8]: the selected row (a click on it), drawn highlighted.
    #[hidden_element]
    pub skill_selected: Option<usize>,
    /// A skill of the use button waiting for its world click (game mode msg 0x48): (id, level, kind).
    #[hidden_element]
    pub skill_target: Option<(u16, u16, u32)>,
    /// 0x081D: the elemental has no window in the exe; the record is read only by the AI GetV getters (0x82DA00 family).
    pub elemental_active: bool,
    pub elemental_id: u32,
    pub elemental_health_points: u32,
    pub elemental_maximum_health_points: u32,
    pub elemental_spell_points: u32,
    pub elemental_maximum_spell_points: u32,
}
