use korangar_interface::element::StateElement;
use rust_state::RustState;

/// One row of 0x0235 / 0x0239, as the shared skill list window (UISkillListWnd, `features/mercenary/skill_list.rs`) shows it.
pub type HomunculusSkill = crate::features::mercenary::skill_list::SkillRow;

/// The homunculus globals of kro_c1.exe filled by 0x0BA4 / 0x0BA5 / 0x0230 (name 0x1138DF0, [0x1138E10..0x1138E98]).
#[derive(Default, RustState, StateElement)]
pub struct HomunculusState {
    /// [0x1138E84]: set by 0x0230 state 0, cleared by the delete button.
    pub present: bool,
    /// The homunculus actor id ([0x1138DEC], 0x0230 state 0).
    pub entity_id: u32,
    pub name: String,
    /// 0x0BA4 flags: bit 0 renamed, bit 1 vaporized, bit 2 alive.
    pub flags: u8,
    pub level: u16,
    pub hunger: u16,
    pub intimacy: u16,
    pub attack: u16,
    pub magic_attack: u16,
    pub hit: u16,
    pub critical: u16,
    pub defense: u16,
    pub magic_defense: u16,
    pub flee: u16,
    pub attack_motion: u16,
    pub health_points: u32,
    pub maximum_health_points: u32,
    pub spell_points: u32,
    pub maximum_spell_points: u32,
    pub experience: i64,
    pub experience_next: i64,
    pub skill_points: u16,
    pub attack_range: u16,
    /// [0xE4C] (0x0230 state 3).
    pub accessory: u32,
    /// [0xE94]: the last starving hunger value that printed its warning (1, 5, 10).
    pub starving_warned: u16,
    #[hidden_element]
    pub skills: Vec<HomunculusSkill>,
    /// The auto-feed checkbox ([0x113B5E4]).
    pub auto_feed: bool,
    /// The rename edit box (UIEditCtrl 0x521B70 text).
    pub name_edit: String,
    /// The name of the rename question box (0xBA1) waiting for its OK.
    pub pending_name: String,
    /// The question box that is open (delete 0x3BB / rename 0xBA1).
    #[hidden_element]
    pub question: Option<super::HomunculusQuestion>,
    /// UISkillListWnd [+0xF8]: the selected row.
    #[hidden_element]
    pub skill_selected: Option<usize>,
    /// A skill of the use button waiting for its world click (game mode msg 0x48): (id, level, kind).
    #[hidden_element]
    pub skill_target: Option<(u16, u16, u32)>,
}
