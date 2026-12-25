//! The trait stats of the 4th jobs shown in the "Trait Status" block of the Status window (`w_ex_statwin_bg`, original
//! capture ss-01): POW, STA, WIS, SPL, CON, CRT with their raise costs, the trait points and the derived values.
//! The server (rAthena `clif_updatestatus`, PACKETVER >= 20200916 with `RENEWAL`) sends them through the ordinary stat
//! packets: 0x0141 for the six stats (status id 219 ~ 224, base + bonus), 0x00BE for the raise cost (247 ~ 252),
//! 0x00B0 for the trait points (231) and the derived values (225 ~ 230).

use ragnarok_packets::StatType;

/// Number of trait stats (POW, STA, WIS, SPL, CON, CRT).
pub const TRAIT_COUNT: usize = 6;

#[derive(Clone, Debug, Default)]
pub struct PlayerTraits {
    /// Base value of POW, STA, WIS, SPL, CON, CRT.
    pub base: [i32; TRAIT_COUNT],
    /// Bonus value (equipment and skills) of each trait stat.
    pub bonus: [i32; TRAIT_COUNT],
    /// Points the next raise of each stat costs, 0 when the stat cannot be raised (rAthena shows 0 at the maximum).
    pub cost: [u8; TRAIT_COUNT],
    /// Trait status points left (`SP_TRAITPOINT` 231).
    pub points: u32,
    /// P.Atk (225).
    pub physical_attack: u32,
    /// S.Matk (226).
    pub spell_magic_attack: u32,
    /// Res (227).
    pub resistance: u32,
    /// Mres (228).
    pub magic_resistance: u32,
    /// H.Plus (229).
    pub healing_plus: u32,
    /// C.Rate (230).
    pub critical_damage_rate: u32,
}

impl PlayerTraits {
    /// Applies a stat packet. Returns `false` when the stat is not a trait value.
    pub fn update(&mut self, stat_type: &StatType) -> bool {
        match *stat_type {
            StatType::Power(base, bonus) => self.set(0, base, bonus),
            StatType::Stamina(base, bonus) => self.set(1, base, bonus),
            StatType::Wisdom(base, bonus) => self.set(2, base, bonus),
            StatType::Spell(base, bonus) => self.set(3, base, bonus),
            StatType::Concentration(base, bonus) => self.set(4, base, bonus),
            StatType::Creativity(base, bonus) => self.set(5, base, bonus),
            StatType::PowerStatPointCost(cost) => self.cost[0] = cost,
            StatType::StaminaStatPointCost(cost) => self.cost[1] = cost,
            StatType::WisdomStatPointCost(cost) => self.cost[2] = cost,
            StatType::SpellStatPointCost(cost) => self.cost[3] = cost,
            StatType::ConcentrationStatPointCost(cost) => self.cost[4] = cost,
            StatType::CreativitySpellPointCost(cost) => self.cost[5] = cost,
            StatType::TraitPoint(points) => self.points = points,
            StatType::PhysicalAttack(value) => self.physical_attack = value,
            StatType::SpellMagicAttack(value) => self.spell_magic_attack = value,
            StatType::Resistance(value) => self.resistance = value,
            StatType::MagicResistance(value) => self.magic_resistance = value,
            StatType::HealingPlus(value) => self.healing_plus = value,
            StatType::CriticalDamageRate(value) => self.critical_damage_rate = value,
            _ => return false,
        }
        true
    }

    fn set(&mut self, index: usize, base: i32, bonus: i32) {
        self.base[index] = base;
        self.bonus[index] = bonus;
    }

    /// Whether the stat-up arrow of the stat `index` is shown (exe 0x5A7AE2): no arrow at all below 1 trait point (0x5A7AF4),
    /// otherwise one for every stat whose cost is not 0 (0x5A7B70). A shown arrow is always enabled: the click (0x5A7F3E) sends
    /// when points > 0 and cost > 0, whatever the cost is.
    pub fn arrow_shown(&self, index: usize) -> bool {
        self.points >= 1 && self.cost.get(index).is_some_and(|cost| *cost != 0)
    }}

#[cfg(test)]
mod tests {
    use ragnarok_packets::StatType;

    use super::PlayerTraits;

    #[test]
    fn stat_packets_fill_the_trait_block() {
        let mut traits = PlayerTraits::default();
        assert!(traits.update(&StatType::Wisdom(7, 2)));
        assert!(traits.update(&StatType::WisdomStatPointCost(1)));
        assert!(traits.update(&StatType::TraitPoint(3)));
        assert!(traits.update(&StatType::CriticalDamageRate(150)));
        assert!(!traits.update(&StatType::Strength(1, 0)));
        assert_eq!((traits.base[2], traits.bonus[2], traits.cost[2], traits.points, traits.critical_damage_rate), (7, 2, 1, 3, 150));
        assert!(traits.arrow_shown(2));
        assert!(!traits.arrow_shown(0), "cost 0 = maximum, nothing to raise");
    }

    #[test]
    fn couple_status_packet_is_parsed_like_the_primary_stats() {
        use ragnarok_bytes::{ByteReader, FromBytes};
        // 0x0141 body: id.L=221 (WIS), base.L=12, plus.L=3 (after the 2 byte header).
        let bytes = [221u8, 0, 0, 0, 12, 0, 0, 0, 3, 0, 0, 0];
        let mut reader = ByteReader::without_metadata(&bytes);
        let stat = StatType::from_bytes(&mut reader).unwrap();
        assert_eq!(stat, StatType::Wisdom(12, 3));
    }
}
