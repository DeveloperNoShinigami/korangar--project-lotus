//! Events of the roulette (`NetworkEvent::Roulette`).

use ragnarok_packets::RoulettePrize;

#[derive(Debug)]
pub enum RouletteEvent {
    /// 0x0A1A: the roulette window opens.
    Opened { result: u8, serial: u32, step: u8, index: u8, bonus_item_id: u32, gold: i32, silver: i32, bronze: i32 },
    /// 0x0A1C: the prizes of the wheel.
    Info { serial: u32, prizes: Vec<RoulettePrize> },
    /// 0x0A20: the result of a spin.
    Spin { result: u8, step: u16, index: u16, bonus_item_id: u32, gold: i32, silver: i32, bronze: i32 },
    /// 0x0A22: the result of claiming the prize.
    Claim { result: u8, bonus_item_id: u32 },
}
