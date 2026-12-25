use korangar_interface::element::StateElement;
use rust_state::RustState;

/// State of the character server extras (kro_c1.exe globals in the comments).
#[derive(Default, RustState, StateElement)]
pub struct CharServerState {
    /// Blocked characters of 0x020D: (character id, unblock time text) (24 byte entries at 0x01134438).
    #[hidden_element]
    pub blocked: Vec<(u32, String)>,
    /// Seed of the keypad of the last 0x08B9 (`[0x1138F5C]`).
    pub pin_seed: u32,
    /// State word of the last 0x08B9.
    pub pin_state: u16,
    /// What the pincode window has to do (`[0x1138F58]`): 0 nothing, 1 passed, 2 ask, 3 change, 4 create, 5 new.
    pub pin_mode: u8,
    /// Wrong entries since the last ask (`[this+0x6F18]`).
    pub pin_wrong: u32,
    /// Phase of the pincode window (`[this+0xD4]`): 0 first entry, 1 old, 2 new, 3 repeat.
    pub pin_phase: u8,
    /// The three entry fields of the pincode window (`[this+0xB0]`, `[this+0xB9]`, `[this+0xC2]`): the digits typed.
    pub pin_a: String,
    pub pin_b: String,
    pub pin_c: String,
    /// Screen slot -> key of the pad (position table 0xD22080..): 0x005ADA20 moves the ten keys to other places after each
    /// phase change; a key keeps its digit and its key number (the number is what the server gets), only its place changes.
    #[hidden_element]
    pub pin_layout: [u8; 10],
    /// The slot of the character that went out with Game Start (`[0x1131AEA]`): 0x0841 names it.
    pub selected_slot: u8,
    /// The 0x0841 that the list window sent last, "slot:map_number" (tools and tests).
    pub map_pick_sent: String,
    /// The 0x08D4 that went out last, "from:to:count" (tools and tests).
    pub switch_sent: String,
    /// Counts the opened pincode windows (the tools wait for a change).
    pub pin_opened: usize,
    /// The packet the pincode window sent last: "0x08B8", "0x08BA" or "0x08BE" with the key positions of the pins
    /// (tools and tests).
    pub pin_sent: String,
    /// Set by the injection of the tool: the pincode packets are recorded in `pin_sent` and not sent.
    pub pin_simulated: bool,
    /// The usable maps of the last 0x0840: (place in the packet, name), shown by the list window.
    #[hidden_element]
    pub accessible_maps: Vec<(u8, String)>,
    /// Counts the received 0x0840 packets (the tools wait for a change).
    pub accessible_maps_received: usize,
    /// The rename that waits for the answer 0x08FD: (character id, new name).
    #[hidden_element]
    pub pending_rename: Option<(u32, String)>,
    /// Result of the last 0x08FD.
    pub rename_result: Option<u32>,
    /// Counts the answers 0x08FD (the tools wait for a change).
    pub rename_answers: u32,
    /// The text of the rename window's edit control.
    pub rename_text: String,
    /// The character that the rename window renames.
    pub rename_character: u32,
    /// Counts the opened rename windows (menu "change name").
    pub rename_opened: usize,
}

/// What a press of OK / Next does in the pincode window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinAction {
    /// Nothing to send, nothing to say (the phase moved on).
    None,
    /// The message box of that text (MSI 0x75F / 0x3F8).
    Message(&'static str),
    /// 0x08B8.
    Answer(String),
    /// 0x08BA.
    Create(String),
    /// 0x08BE: old pin, new pin.
    Change(String, String),
}

/// Length of a pin (`[this+0xEC]` of the pincode window).
pub const PIN_LENGTH: usize = 4;

impl CharServerState {
    /// The phase the pincode window starts in for a `pin_mode`: ask 2 starts at 0, change 3 at 1, create 4 / 5 at 2
    /// (kro_c1.exe 0x005AEE62 shows OK in mode 2, Next otherwise; the start phases of 3, 4 and 5 are not decoded).
    pub fn pin_start(&mut self, mode: u8) {
        self.pin_a.clear();
        self.pin_b.clear();
        self.pin_c.clear();
        // OnCreate puts the keys on the table order; the first shuffle comes with the first phase change.
        self.pin_layout = std::array::from_fn(|index| index as u8);
        // Table 0x0081FF34 (0x0081EB0B): mode 3 sends 0x11C (Change) to the new pad, mode 4 0x11C and 0xB0 (val 1, no entry
        // check) which moves on to phase 2 (SendMsg 0x005A5526: flag 1 -> phase 2 on the second row); that is the start
        // phase of 3, 4 and 5 below.
        self.pin_phase = match mode {
            3 => 1,
            4 | 5 => 2,
            _ => 0,
        };
    }

    /// 0x005ADA20: the ten keys move to random places (seed `timeGetTime`, the LCG of 0x00570C90 = `keypad`); called after
    /// each phase change (0x005A55AC, 0x005A6C8C).
    fn pin_reshuffle(&mut self) {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos() as u32);
        self.pin_layout = super::keypad(seed);
    }

    /// The key of the pad that sits at a screen slot.
    pub fn pin_key_at(&self, slot: usize) -> u8 {
        self.pin_layout[slot % 10]
    }

    /// The field that the keys fill in the current phase (0x005A6074: the phases 0 and 1 fill the first one).
    fn pin_field(&mut self) -> &mut String {
        match self.pin_phase {
            0 | 1 => &mut self.pin_a,
            2 => &mut self.pin_b,
            _ => &mut self.pin_c,
        }
    }

    /// A key of the pad: the digit is appended; a fifth digit gives MSI 0x75F (0x005A6086).
    pub fn pin_key(&mut self, digit: u8) -> Option<&'static str> {
        let field = self.pin_field();
        if field.len() >= PIN_LENGTH {
            return Some(super::PIN_LENGTH_TEXT);
        }
        field.push((b'0' + digit) as char);
        None
    }

    /// The reset key (command 0x127, 0x005A6B9D): all fields are cleared, the entry starts again.
    pub fn pin_reset(&mut self) {
        let phase = self.pin_phase;
        self.pin_a.clear();
        self.pin_b.clear();
        self.pin_c.clear();
        self.pin_phase = match (phase, self.pin_mode) {
            (0, _) => 0,
            (_, 4 | 5) => 2,
            _ => 1,
        };
        self.pin_reshuffle();
    }

    /// The "change" button (command 0x11C, 0x005A5FBE): the change entry starts with the old pin.
    pub fn pin_change(&mut self) {
        self.pin_a.clear();
        self.pin_b.clear();
        self.pin_c.clear();
        self.pin_phase = 1;
        self.pin_reshuffle();
    }

    /// OK (0xB0) and Next (0xD2): the checks of the phases (0x005A59B5 / 0x005A5B14 / 0x005A5C16 / 0x005A5D38).
    pub fn pin_confirm(&mut self) -> PinAction {
        let phase = self.pin_phase;
        let length = self.pin_field().len();
        if length != PIN_LENGTH {
            self.pin_field().clear();
            return PinAction::Message(super::PIN_LENGTH_TEXT);
        }
        match phase {
            0 => PinAction::Answer(self.pin_a.clone()),
            1 | 2 => {
                self.pin_phase = phase + 1;
                self.pin_reshuffle();
                PinAction::None
            }
            _ => match self.pin_b == self.pin_c {
                false => {
                    self.pin_b.clear();
                    self.pin_c.clear();
                    self.pin_phase = 2;
                    self.pin_reshuffle();
                    PinAction::Message(super::PIN_MISMATCH)
                }
                true if self.pin_mode >= 4 => PinAction::Create(self.pin_c.clone()),
                true => PinAction::Change(self.pin_a.clone(), self.pin_c.clone()),
            },
        }
    }

    /// OK is shown in phase 3 and in the first phase of the ask (0x005AEE62: mode 2), Next otherwise (0x005A5C43).
    pub fn pin_ok_visible(&self) -> bool {
        self.pin_phase == 3 || (self.pin_phase == 0 && self.pin_mode == 2)
    }

    /// The "change" button is greyed out in the create modes 4 and 5 (0x005AF032).
    pub fn pin_change_off(&self) -> bool {
        matches!(self.pin_mode, 4 | 5)
    }

    /// The unblock time text of a blocked character.
    pub fn blocked_until(&self, character_id: u32) -> Option<&str> {
        self.blocked.iter().find(|(id, _)| *id == character_id).map(|(_, time)| time.as_str())
    }
}
