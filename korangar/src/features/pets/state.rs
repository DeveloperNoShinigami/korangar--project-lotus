use korangar_interface::element::StateElement;
use ragnarok_packets::InventoryIndex;
use rust_state::RustState;

/// The properties of the own pet (0x01A2, handler 0x7D02C0).
#[derive(Clone, Debug, Default)]
pub struct PetInfo {
    pub name: String,
    /// `bModified`: the pet can no longer be renamed.
    pub renamed: bool,
    pub level: u16,
    /// Fullness 0 ..= 100 (MSI 585).
    pub hunger: u16,
    /// Intimacy 0 ..= 1000 (MSI 586).
    pub intimacy: u16,
    pub accessory: u16,
    pub job: u16,
}

/// The pets slice: the taming mode, the egg list, the own pet and the last answers of the server.
#[derive(Default, RustState, StateElement)]
pub struct PetsState {
    /// 0x019E: the next click on a monster tames it (the exe's mode +0x400 = 2).
    pub taming: bool,
    /// When the taming mode started; the exe's mode counter +0x404 = 10000 ms (0x806100) ends it.
    #[hidden_element]
    pub taming_since: Option<std::time::Instant>,
    /// 0x01A6: inventory indices of the hatchable eggs.
    #[hidden_element]
    pub eggs: Vec<InventoryIndex>,
    /// 0x01A4 type 0: the entity id of the own pet (0 while none is out).
    pub entity_id: u32,
    /// 0x01A2: the last properties (`None` until the server sent them).
    #[hidden_element]
    pub info: Option<PetInfo>,
    /// 0x01A4 types 1 / 2 / 3 / 5 patch the properties; type 5 is the hair style, type 4 the performance.
    pub hair_style: u32,
    pub performance: u32,
    /// 0x01A0: the last taming result (`None` = none yet).
    pub capture: Option<bool>,
    /// 0x01A3: the last feeding answer (success, food item id).
    #[hidden_element]
    pub feed: Option<(bool, u32)>,
    /// 0x09FC: the last evolution result (6 = success).
    pub evolution: Option<u32>,
    /// 0x01AA: the last emotion / talk value and its pet.
    #[hidden_element]
    pub act: Option<(u32, u32)>,
    /// 0x01AA: whether the emotion bubble of the last emotion value was spawned (`None` for a talk value).
    pub emote_spawned: Option<bool>,
    /// 0x01AA: the line of the last talk value that was printed.
    #[hidden_element]
    pub talk: Option<String>,
}

impl PetsState {
    /// The pet is out (0x01A4 type 0 arrived and it was not returned to its egg).
    pub fn out(&self) -> bool {
        self.entity_id != 0
    }

    /// The taming mode is on and its 10 s have not passed.
    pub fn taming_active(&self) -> bool {
        self.taming && self.taming_since.is_some_and(|since| since.elapsed() < std::time::Duration::from_secs(10))
    }
}

/// The value of 0x01AA as kro_c1.exe 0x7CF780 reads it (the client's own encoder is 0x8787D0: owner sex + 1000 * class +
/// 100 * act + 10 * hunger): `data % 10 == 2` is the emotion `data / 10`; any other value is the pet talk lookup 0x878480
/// (class `data / 1000`, act `data / 100 % 10`, hunger `data / 10 % 10`) and `data % 10` is the owner's sex (1 male).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PetAct {
    Emotion(u32),
    Talk { class: u32, act: u32, hunger: u32, male: bool },
}

pub fn split_act(data: u32) -> PetAct {
    match data % 10 {
        2 => PetAct::Emotion(data / 10),
        sex => PetAct::Talk {
            class: data / 1000,
            act: data / 100 % 10,
            hunger: data / 10 % 10,
            male: sex != 0,
        },
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn act_values() {
        // Emotion 1 is sent as 1 * 10 + 2.
        assert_eq!(split_act(12), PetAct::Emotion(1));
        // Poring (class 1002), stand (act 4), hunger level 3, male owner: 1002 * 1000 + 4 * 100 + 3 * 10 + 1.
        assert_eq!(split_act(1_002_431), PetAct::Talk { class: 1002, act: 4, hunger: 3, male: true });
        assert_eq!(split_act(1_002_430), PetAct::Talk { class: 1002, act: 4, hunger: 3, male: false });
    }
}