use korangar_interface::element::StateElement;
use ragnarok_packets::{CharacterId, CharacterInformation};
use rust_state::{Path, PathExt, RustState, Selector};

use crate::state::ClientState;

#[derive(Default, RustState, StateElement)]
pub struct CharacterSlots {
    slots: Vec<Option<CharacterInformation>>,
    /// Records of the 0x0B72 pages received since the last complete list (kro_c1.exe pending count [this+0x1D8]).
    pending: Vec<CharacterInformation>,
}

impl CharacterSlots {
    pub fn set_slot_count(&mut self, slot_count: usize) {
        self.slots.resize(slot_count, None);
    }

    pub fn get_slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Shows a character in its slot. kro_c1.exe keeps the list in arrival order without a slot check (0x81AA60, 0x0B6F at
    /// 0x82252F) and shows the first character of a slot (SendMsg case 8, 0x823A56), so a later character for an occupied
    /// slot, or for a slot that doesn't exist, is not shown.
    pub fn add_character(&mut self, character_information: CharacterInformation) {
        if let Some(slot @ None) = self.slots.get_mut(character_information.character_number as usize) {
            *slot = Some(character_information);
        }
    }

    pub fn remove_with_id(&mut self, character_id: CharacterId) {
        self.slots.iter_mut().for_each(|slot| {
            if slot
                .as_ref()
                .is_some_and(|character_information| character_information.character_id == character_id)
            {
                *slot = None;
            }
        })
    }

    /// Exchanges the characters of two slots (after the character server
    /// confirmed a slot switch) and updates their slot numbers.
    pub fn swap_slots(&mut self, first: usize, second: usize) {
        if first >= self.slots.len() || second >= self.slots.len() || first == second {
            return;
        }

        self.slots.swap(first, second);

        for (index, slot) in self.slots.iter_mut().enumerate() {
            if let Some(character_information) = slot {
                character_information.character_number = index as u8;
            }
        }
    }

    pub fn with_id(&self, character_id: CharacterId) -> Option<&CharacterInformation> {
        self.slots
            .iter()
            .find(|slot| {
                slot.as_ref()
                    .is_some_and(|character_information| character_information.character_id == character_id)
            })
            .and_then(|slot| slot.as_ref())
    }

    /// The character of a slot (w4-r26-charserver: the block gate of Game Start).
    pub fn at_slot(&self, slot: usize) -> Option<&CharacterInformation> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// The new name of a renamed character (0x08FD result 0).
    pub fn rename_with_id(&mut self, character_id: CharacterId, name: &str) {
        for character_information in self.slots.iter_mut().flatten() {
            if character_information.character_id == character_id {
                character_information.name = name.to_owned();
            }
        }
    }

    /// w3-r11-guild: the playing character's id (the slot with the player's name).
    pub fn with_name(&self, name: &str) -> Option<&CharacterInformation> {
        self.slots.iter().flatten().find(|character_information| character_information.name == name)
    }

    /// Starts over: a new character server connection (nothing of an earlier list or half-received list is kept).
    pub fn clear(&mut self) {
        self.slots.iter_mut().for_each(|slot| *slot = None);
        self.pending.clear();
    }

    /// One 0x0B72 page. kro_c1.exe adds the records of a page to the pages before it (0x81AA60 copies them behind the
    /// pending count [this+0x1D8], 0x81AB9A). A page of exactly three records (0x81AC61) means more pages follow; any other
    /// count, an empty page included, completes the list (total to [this+0x1CC], pending count reset at 0x81AC7F) and the
    /// next list starts again from the first record. Returns true when the list is complete and shown.
    pub fn receive_page(&mut self, page: Vec<CharacterInformation>) -> bool {
        let full = page.len() == 3;
        self.pending.extend(page);

        if full {
            return false;
        }

        self.slots.iter_mut().for_each(|slot| *slot = None);
        for character_information in std::mem::take(&mut self.pending) {
            self.add_character(character_information);
        }

        true
    }
}

#[derive(Clone, Copy)]
struct SlotPath<P>
where
    P: Copy,
{
    path: P,
    slot: usize,
}

impl<P> Path<ClientState, CharacterInformation, false> for SlotPath<P>
where
    P: Path<ClientState, CharacterSlots>,
{
    fn follow<'a>(&self, state: &'a ClientState) -> Option<&'a CharacterInformation> {
        self.path.follow_safe(state).slots.get(self.slot).and_then(|slot| slot.as_ref())
    }

    fn follow_mut<'a>(&self, state: &'a mut ClientState) -> Option<&'a mut CharacterInformation> {
        self.path
            .follow_mut_safe(state)
            .slots
            .get_mut(self.slot)
            .and_then(|slot| slot.as_mut())
    }
}

impl<P> Selector<ClientState, CharacterInformation, false> for SlotPath<P>
where
    P: Path<ClientState, CharacterSlots>,
{
    fn select<'a>(&'a self, state: &'a ClientState) -> Option<&'a CharacterInformation> {
        self.follow(state)
    }
}

pub trait CharacterSlotsExt {
    fn in_slot(self, slot: usize) -> impl Path<ClientState, CharacterInformation, false>;
}

impl<P> CharacterSlotsExt for P
where
    P: Path<ClientState, CharacterSlots>,
{
    fn in_slot(self, slot: usize) -> impl Path<ClientState, CharacterInformation, false> {
        SlotPath { path: self, slot }
    }
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::{ByteReader, FromBytes};
    use ragnarok_packets::CharacterInformation;

    use super::CharacterSlots;

    /// One 175-byte record of the 0x0B72 page, parsed like the client does: GID at +0, name at +0x6C, slot (CharNum)
    /// at +0x8A (kro_c1.exe reads it at record +0x8A, 0x823A70).
    fn record(character_id: u32, name: &str, slot: u8) -> CharacterInformation {
        let mut bytes = [0u8; 175];
        bytes[0..4].copy_from_slice(&character_id.to_le_bytes());
        bytes[0x6C..0x6C + name.len()].copy_from_slice(name.as_bytes());
        bytes[0x8A] = slot;
        CharacterInformation::from_bytes(&mut ByteReader::without_metadata(&bytes)).unwrap()
    }

    fn ids(slots: &CharacterSlots) -> Vec<Option<u32>> {
        slots.slots.iter().map(|slot| slot.as_ref().map(|c| c.character_id.0)).collect()
    }

    fn slots(count: usize) -> CharacterSlots {
        let mut slots = CharacterSlots::default();
        slots.set_slot_count(count);
        slots
    }

    // kro_c1.exe 0x81AA60 / 0x81AC61: a page of exactly three records is followed by more pages, which are added to it.
    #[test]
    fn pages_are_added_together() {
        let mut slots = slots(9);
        assert!(!slots.receive_page(vec![record(1, "a", 0), record(2, "b", 1), record(3, "c", 2)]));
        assert!(!slots.receive_page(vec![record(4, "d", 3), record(5, "e", 4), record(6, "f", 5)]));
        assert!(slots.receive_page(vec![record(7, "g", 6)]));
        assert_eq!(ids(&slots), (1..=7).map(Some).chain([None, None]).collect::<Vec<_>>());
    }

    // rAthena ends a list of a multiple of three with an empty page; the list is complete then.
    #[test]
    fn an_empty_page_ends_the_list() {
        let mut slots = slots(6);
        assert!(!slots.receive_page(vec![record(1, "a", 0), record(2, "b", 1), record(3, "c", 2)]));
        assert!(!slots.receive_page(vec![record(4, "d", 3), record(5, "e", 4), record(6, "f", 5)]));
        assert!(slots.receive_page(Vec::new()));
        assert_eq!(ids(&slots), (1..=6).map(Some).collect::<Vec<_>>());
    }

    // The exe's counter is reset when a list is complete (0x81AC7F), so the next list starts from nothing.
    #[test]
    fn a_new_list_replaces_the_old_one() {
        let mut slots = slots(6);
        slots.receive_page(vec![record(1, "a", 0), record(2, "b", 1), record(3, "c", 2)]);
        slots.receive_page(vec![record(4, "d", 3)]);
        assert!(slots.receive_page(vec![record(9, "z", 1)]));
        assert_eq!(ids(&slots), vec![None, Some(9), None, None, None, None]);
    }

    #[test]
    fn a_new_connection_drops_a_half_received_list() {
        let mut slots = slots(6);
        slots.receive_page(vec![record(1, "a", 0), record(2, "b", 1), record(3, "c", 2)]);
        slots.clear();
        assert!(slots.receive_page(vec![record(9, "z", 4)]));
        assert_eq!(ids(&slots), vec![None, None, None, None, Some(9), None]);
    }

    // The live case (kit 3 `p2k3dev`): the char server lists a stray character in an occupied slot. 0x81AA60 keeps both,
    // SendMsg case 8 (0x823A56) shows the first.
    #[test]
    fn the_first_character_of_a_slot_wins_even_across_pages() {
        let mut slots = slots(3);
        slots.receive_page(vec![record(150001, "p2k3dev", 0), record(150002, "other", 1), record(150003, "x", 2)]);
        slots.receive_page(vec![record(150307, "U0Taken", 0)]);
        assert_eq!(ids(&slots), vec![Some(150001), Some(150002), Some(150003)]);
        assert!(slots.with_name("U0Taken").is_none());
    }

    #[test]
    fn a_character_for_a_slot_that_does_not_exist_is_not_shown() {
        let mut slots = slots(3);
        slots.receive_page(vec![record(150001, "p2k3dev", 0), record(150308, "far", 9)]);
        assert_eq!(ids(&slots), vec![Some(150001), None, None]);
    }

    #[test]
    fn a_created_character_for_an_occupied_slot_is_not_shown() {
        let mut slots = slots(3);
        slots.receive_page(vec![record(150001, "p2k3dev", 0)]);
        slots.add_character(record(150307, "U0Taken", 0));

        assert_eq!(ids(&slots), vec![Some(150001), None, None]);
    }
}