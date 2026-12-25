//! Input of the pets: the pet menu (rows MSI 596 / 592 / 593 / 595 / 594, command ids of 0x01A1), the taming click,
//! the egg list answer and the feed question (MSI 601).

use korangar_loaders::FileLoader;
use korangar_networking::InventoryItemDetails;
use ragnarok_packets::{EntityId, InventoryIndex, ItemId};

use crate::Client;
use crate::features::party::windows::MenuWindow;
use crate::graphics::ScreenPosition;
use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::state::inventory::InventoryPathExt;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{ItemName, ItemNameKey};

/// `CZ_COMMAND_PET` 0x01A1 commands (rathena `clif_parse_PetMenu`).
pub const COMMAND_INFO: u8 = 0;
pub const COMMAND_FEED: u8 = 1;
pub const COMMAND_PERFORMANCE: u8 = 2;
pub const COMMAND_RETURN: u8 = 3;
pub const COMMAND_UNEQUIP: u8 = 4;

/// An event of the pets or MCP (`InputEvent::Pets`).
#[derive(Clone, Debug)]
pub enum PetsInput {
    /// A row of the pet menu or an MCP command: 0 info, 1 feed (asks MSI 601 first), 2 performance, 3 return, 4 unequip.
    Command { command: u8 },
    /// The answer of the MSI 601 question.
    FeedConfirm { accept: bool },
    /// A click on a monster in the taming mode (0x019F), or the MCP catch.
    TryCapture { entity_id: u32 },
    /// A row of the egg list (0x01A7).
    SelectEgg { index: InventoryIndex },
    /// 0x01A5.
    Rename { name: String },
    /// 0x01A9.
    Act { data: u32 },
    /// 0x09FB.
    Evolve { egg_item_id: u32, items: Vec<(InventoryIndex, u16)> },
    /// The cancel button of the egg list: the list closes, nothing is sent.
    EggListCancel,
    /// The close button of the info window.
    CloseInfo,
}

impl Client {
    /// The own pet is on the map (0x01A4 type 0 gave its id and the entity is still in view).
    pub(crate) fn pets_is_own_pet(&self, entity_id: u32) -> bool {
        let pets = self.client_state.follow(client_state().pets());
        pets.entity_id != 0
            && pets.entity_id == entity_id
            && self
                .client_state
                .follow(client_state().entities())
                .iter()
                .any(|entity| entity.get_entity_id() == EntityId(entity_id))
    }

    /// The owner of a pet entity for the MCP entity list: only the own pet is known (0x01A4 reaches the owner only).
    #[cfg(feature = "mcp")]
    pub(crate) fn pets_owner(&self, entity_id: u32) -> Option<u32> {
        self.pets_is_own_pet(entity_id).then(|| self.own_account_id())
    }

    /// The pet menu at the mouse (right click on the own pet): info, feed, performance, accessory off, return to egg.
    pub(crate) fn pets_open_menu(&mut self, left: f32, top: f32) {
        // The order of the rows of the exe's menu builder: MSI 0x254, 0x250, 0x251, 0x253, 0x252.
        let rows = [
            (596, COMMAND_INFO),
            (592, COMMAND_FEED),
            (593, COMMAND_PERFORMANCE),
            (595, COMMAND_UNEQUIP),
            (594, COMMAND_RETURN),
        ]
        .into_iter()
        .map(|(id, command)| Some((self.msg_text(id), InputEvent::Pets(PetsInput::Command { command }))))
        .collect();
        let menu = MenuWindow {
            rows,
            release: None,
            class: WindowClass::PartyMenu,
        };
        // The mouse is in screen pixels, the menu is placed and measured in interface pixels.
        let factor = self.interface_factor();
        let (left, top) = (left / factor, top / factor);
        let screen = self.quest_screen();
        let (width, height) = menu.size();
        let y = if top + 1.0 > screen.1 - height { top - 1.0 - height } else { top + 1.0 };
        let x = if left + 1.0 > screen.0 - width { left - 1.0 - width } else { left + 1.0 };
        self.interface.close_window_with_class(WindowClass::PartyMenu);
        self.interface.open_window_at(menu, ScreenPosition { left: x, top: y });
    }

    /// The click handler of the taming mode (0x019F): returns true when the click was taken.
    pub(crate) fn pets_taming_click(&mut self, entity_id: EntityId) -> bool {
        let pets = self.client_state.follow_mut(client_state().pets());
        // The mode ends after its 10 s (0x806100 +0x404 = 10000 ms).
        let active = pets.taming_active();
        pets.taming = false;
        if !active {
            return false;
        }
        let _ = self.networking_system.pet_try_capture(entity_id);
        true
    }

    /// The feed pre-check of 0x791FE4: without the pet food in the inventory (or without a known food) the red line MSI 591
    /// is printed and nothing is sent.
    fn pets_no_food(&mut self) -> bool {
        let job = self.client_state.follow(client_state().pets()).info.as_ref().map(|info| u32::from(info.job));
        let food = job.and_then(|job| {
            super::talk::food_item(&|file| self.game_file_loader.get(&format!("data\\luafiles514\\lua files\\datainfo\\{file}")).ok(), job)
        });
        let owned = food.is_some_and(|food| {
            self.client_state.follow(client_state().inventory().items()).iter().any(|item| {
                item.item_id == ItemId(food)
                    && match &item.details {
                        InventoryItemDetails::Regular { amount, .. } => *amount > 0,
                        InventoryItemDetails::Equippable { .. } => true,
                    }
            })
        });
        if !owned {
            let name = food
                .map(|food| self.library.get::<ItemName>(ItemNameKey { item_id: ItemId(food), is_identified: true }).to_string())
                .unwrap_or_default();
            self.pets_missing_food_lines(&name);
        }
        !owned
    }
    /// Handles one `InputEvent::Pets`.
    pub(crate) fn handle_pets_input(&mut self, event: PetsInput) {
        match event {
            PetsInput::Command { command } => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                match command {
                    COMMAND_FEED => {
                        let text = self.msg_text(601);
                        self.interface.close_window_with_class(WindowClass::PetFeedConfirm);
                        self.interface.open_window(super::windows::PetFeedConfirmWindow { text });
                    }
                    // 0x78C110: the menu row sends 0x01A1 0, then closes the info window when open, else opens it.
                    COMMAND_INFO => {
                        let _ = self.networking_system.pet_command(command);
                        match self.interface.is_window_with_class_open(WindowClass::PetInfo) {
                            true => self.interface.close_window_with_class(WindowClass::PetInfo),
                            false => {
                                let title = self.msg_text(584);
                                let texts = super::windows::PetTexts::new(|id| self.msg_text(id));
                                self.interface.open_window(super::windows::PetInfoWindow { title, texts });
                            }
                        }
                    }
                    COMMAND_RETURN => {
                        let _ = self.networking_system.pet_command(command);
                        self.interface.close_window_with_class(WindowClass::PetInfo);
                    }
                    _ => {
                        let _ = self.networking_system.pet_command(command);
                    }
                }
            }
            PetsInput::FeedConfirm { accept } => {
                self.interface.close_window_with_class(WindowClass::PetFeedConfirm);
                if accept && !self.pets_no_food() {
                    let _ = self.networking_system.pet_command(COMMAND_FEED);
                }
            }
            PetsInput::TryCapture { entity_id } => {
                self.client_state.follow_mut(client_state().pets()).taming = false;
                let _ = self.networking_system.pet_try_capture(EntityId(entity_id));
            }
            PetsInput::SelectEgg { index } => {
                self.interface.close_window_with_class(WindowClass::ItemPick);
                let _ = self.networking_system.pet_select_egg(index);
            }
            PetsInput::Rename { name } => {
                let _ = self.networking_system.pet_rename(name);
            }
            PetsInput::Act { data } => {
                let _ = self.networking_system.pet_act(data);
            }
            PetsInput::Evolve { egg_item_id, items } => {
                let _ = self.networking_system.pet_evolve(egg_item_id, items);
            }
            PetsInput::EggListCancel => self.interface.close_window_with_class(WindowClass::ItemPick),
            PetsInput::CloseInfo =>self.interface.close_window_with_class(WindowClass::PetInfo),
        }
    }
}
