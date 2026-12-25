#[cfg(feature = "debug")]
use cgmath::Vector2;
#[cfg(feature = "debug")]
use korangar_debug::profiling::FrameMeasurement;
use korangar_interface::event::{ClickHandler, Event, EventQueue};
use korangar_networking::{InventoryItem, ShopItem};
use ragnarok_packets::{
    BuyOrSellOption, CharacterId, CharacterServerInformation, EntityId, HotbarSlot, ShopId, SkillId, SoldItemInformation,
    StatUpType, TilePosition,
};
use rust_state::State;

use crate::interface::resource::{ItemSource, SkillSource};
use crate::loaders::ServiceId;
use crate::state::ClientState;
use crate::state::skills::LearnableSkill;
#[cfg(feature = "debug")]
use crate::world::MarkerIdentifier;
use crate::world::ResourceMetadata;

/// An event triggered by the user through mouse or keyboard input.
#[derive(Clone, Debug)]
pub enum InputEvent {
    /// Log in to the login server.
    LogIn {
        /// Id of the selected service.
        service_id: ServiceId,
        /// Account username.
        username: String,
        /// Account password.
        password: String,
    },
    /// Leave the server selection and go back to the login window.
    CancelServerSelection,
    /// Opens or closes the "Please wait" box (kg_toggle_window wait).
    ToggleWaitWindow,
    /// Opens or closes the loading screen (kg_toggle_window loading; the map load opens it itself).
    ToggleLoadingWindow,
    /// Select a character server.
    SelectServer {
        /// Selected character server.
        character_server_information: CharacterServerInformation,
    },
    /// Respawn the player.
    Respawn,
    /// Log out of the map server.
    LogOut,
    /// Log out of the character server.
    LogOutCharacter,
    /// Ask "Do you want to return to the login screen?" first (the close button of the character select).
    ConfirmLogOutCharacter,
    /// Exit Korangar.
    Exit,
    /// Zoom the player camera.
    ZoomCamera {
        /// Amount to zoom.
        zoom_factor: f32,
    },
    /// Rotate the player camera.
    RotateCamera {
        /// Amount of rotation.
        rotation: f32,
    },
    /// Reset the player camera rotation.
    ResetCameraRotation,
    /// Open or close the menu window. Only works while playing.
    ToggleMenuWindow,
    /// Open or close the inventory window. Only works while playing.
    ToggleInventoryWindow,
    /// Open or close the equipment window. Only works while playing.
    ToggleEquipmentWindow,
    /// Open or close the skill tree window. Only works while playing.
    ToggleSkillTreeWindow,
    /// Open or close the Emoji List (Alt+L, exe 0x63EA58). Only works while playing.
    ToggleEmotionListWindow,
    /// Open or close the stats window. Only works while playing.
    ToggleStatsWindow,
    /// Open or close the Basic Info window (kg_toggle_window). Only works while playing.
    ToggleBasicInfoWindow,
    /// F1-F9 pressed: cast the slot `column` (0..9) of the active hotbar row.
    CastHotbarKey { column: usize },
    /// F1-F9 released.
    StopHotbarKey { column: usize },
    /// Alt+V (exe 0x63E7C4, Basic Info button 0xC2): small / large Basic Info.
    ToggleBasicInfoMini,
    /// Alt+` (exe 0x63F03C, UIMenuIconWnd 0x133): hide / show the Basic Info menu tray.
    ToggleBasicInfoMenuTray,
    /// Ctrl+F12: next hotbar row.
    CycleHotbarRow,
    /// F12 (exe 0x63EB9D -> shortcut button 0xD0): show the bar, or one row more, hiding it past row 4.
    StepHotbarRows,
    /// Shortcut bar close button (exe button 0xC1).
    CloseHotbar,
    /// Shortcut bar `btn_plus` / `btn_minus`: show one row more (+1) or less (-1).
    ChangeHotbarRows { delta: isize },
    /// Open or close the game settings window.
    ToggleGameSettingsWindow,
    /// Open or close the interface settings window.
    ToggleInterfaceSettingsWindow,
    /// Open or close the graphics settings window.
    ToggleGraphicsSettingsWindow,
    /// Open or close the audio settings window.
    ToggleAudioSettingsWindow,
    /// Open or close the friend list window. Only works while playing.
    ToggleFriendListWindow,
    /// Alt+F10: show or hide the chat window. Only works while playing.
    ToggleChatWindow,
    /// F10: next chat window height.
    CycleChatHeight,
    /// Close the most recently opened or clicked closable window.
    CloseTopWindow,
    /// Toggle if the user interface should be rendered or not.
    ToggleShowInterface,
    /// Select a character to start playing.
    SelectCharacter {
        /// Slot that the selected character is in.
        slot: usize,
    },
    /// Open a window to create a new character.
    OpenCharacterCreationWindow {
        /// Slot in which to create the new character.
        slot: usize,
    },
    /// Create a new character.
    CreateCharacter {
        /// Slot in which to create the new character.
        slot: usize,
        /// Name of the new character.
        name: String,
        /// Female character.
        female: bool,
        /// Doram race (start job 4218) instead of human.
        doram: bool,
        /// Hair style (1 to 23 human, 1 to 6 doram).
        hair_style: u16,
        /// Hair colour (0 to 8).
        hair_color: u16,
    },
    /// Ask for the e-mail address that confirms deleting a character (opens the input box).
    OpenDeleteCharacterInput {
        /// Id of the character to be deleted.
        character_id: CharacterId,
    },
    /// Delete a character.
    DeleteCharacter {
        /// Id of the character to be deleted.
        character_id: CharacterId,
        /// E-mail address of the account (the character server checks it).
        email: String,
    },
    /// Switch the characters of two slots.
    SwitchCharacterSlot {
        /// First slot.
        origin_slot: usize,
        /// Second slot.
        destination_slot: usize,
    },
    /// Start moving the player.
    PlayerMove {
        /// Destination of the move.
        destination: TilePosition,
    },
    /// Interact with an entity. The type of interaction depends on the entity
    /// type.
    PlayerInteract {
        /// Id of the entity to interact with.
        entity_id: EntityId,
    },
    /// Pick up an item from the ground.
    PickUpItem {
        /// Id of the item entity to pick up.
        entity_id: EntityId,
    },
    /// Send a chat message.
    SendMessage {
        /// Text of the message.
        text: String,
    },
    /// Action for the "Next"-button in a dialog.
    NextDialog {
        /// Id of the NPC the player is in a dialog with.
        npc_id: EntityId,
    },
    /// Action for the "Close"-button in a dialog.
    CloseDialog {
        /// Id of the NPC the player is in a dialog with.
        npc_id: EntityId,
    },
    /// Choose an option in a dialog.
    ChooseDialogOption {
        /// Id of the NPC the player is in a dialog with.
        npc_id: EntityId,
        /// Id of the option.
        option: i8,
    },
    /// Move an item in the user interface.
    MoveItem {
        /// Source of the move.
        source: ItemSource,
        /// Destination of the move.
        destination: ItemSource,
        /// Item to move.
        item: InventoryItem<ResourceMetadata>,
    },
    /// Show an emotion.
    SendEmotion {
        /// Id of the emotion.
        emotion: u8,
    },
    /// Move a skill in the user interface.
    MoveSkill {
        /// Source of the move.
        source: SkillSource,
        /// Destination of the move.
        destination: SkillSource,
        /// Skill to move.
        skill: LearnableSkill,
    },
    /// Cast a skill.
    CastSkill {
        /// Slot of the hotbar that the skill is bound to.
        slot: HotbarSlot,
    },
    /// Stop a skill.
    StopSkill {
        /// Slot of the hotbar that the skill is bound to.
        slot: HotbarSlot,
    },
    /// Buy items from a shop.
    BuyItems {
        /// Items to buy.
        items: Vec<ShopItem<u32>>,
    },
    /// Close the shop.
    CloseShop,
    /// Choose whether to buy or sell items at a shop.
    BuyOrSell {
        /// Id of the open shop.
        shop_id: ShopId,
        /// Whether to sell or buy items.
        buy_or_sell: BuyOrSellOption,
    },
    /// Sell items to a shop.
    SellItems {
        /// Items to sell.
        items: Vec<SoldItemInformation>,
    },
    /// Up a stat.
    StatUp { stat_type: StatUpType },
    /// Distribute skill points to meet all requirements for a given skill and
    /// put a single point into the provided skill. If the player does not
    /// have enough skill points, this will skill as much of the
    /// dependencies as possible.
    DistributePointsForSkill {
        /// Id of the skill to level up.
        skill_id: SkillId,
    },
    /// Level up a skill.
    LevelUpSkills {
        /// List of skills to level up by one. This list is allowed to contain
        /// the same skill id multiple times and they will be applied
        /// sequentially from start to end.
        skill_ids: Vec<SkillId>,
    },
    /// Reload the language from disk.
    #[cfg(feature = "debug")]
    ReloadLanguage,
    /// Save the language to disk.
    #[cfg(feature = "debug")]
    SaveLanguage,
    /// Warp the player.
    #[cfg(feature = "debug")]
    WarpToMap {
        /// Map name. Can be the same as the current map.
        map_name: String,
        /// Position on the new map after the warp.
        position: TilePosition,
    },
    /// Open a window with the details for a marker.
    #[cfg(feature = "debug")]
    OpenMarkerDetails {
        /// Id of the marker to inspect.
        marker_identifier: MarkerIdentifier,
    },
    /// Open or close the render options window.
    #[cfg(feature = "debug")]
    ToggleRenderOptionsWindow,
    /// Open the map data window.
    #[cfg(feature = "debug")]
    OpenMapDataWindow,
    /// Open or close the client state inspector window.
    #[cfg(feature = "debug")]
    ToggleClientStateInspectorWindow,
    /// Open or close the maps window. Only works while playing.
    #[cfg(feature = "debug")]
    ToggleMapsWindow,
    /// Open or close the commands window. Only works while playing.
    #[cfg(feature = "debug")]
    ToggleCommandsWindow,
    /// Open the theme inspector window.
    #[cfg(feature = "debug")]
    ToggleThemeInspectorWindow,
    /// Open or close the profiler window.
    #[cfg(feature = "debug")]
    ToggleProfilerWindow,
    /// Open or close the packet inspector window.
    #[cfg(feature = "debug")]
    TogglePacketInspectorWindow,
    /// Open the cache statistics window.
    #[cfg(feature = "debug")]
    ToggleCacheStatisticsWindow,
    /// Move the view direction of the debug camera.
    #[cfg(feature = "debug")]
    CameraLookAround {
        /// Offset of the view direction.
        offset: Vector2<f32>,
    },
    /// Move the debug camera forward.
    #[cfg(feature = "debug")]
    CameraMoveForward,
    /// Move the debug camera backward.
    #[cfg(feature = "debug")]
    CameraMoveBackward,
    /// Move the debug camera left.
    #[cfg(feature = "debug")]
    CameraMoveLeft,
    /// Move the debug camera right.
    #[cfg(feature = "debug")]
    CameraMoveRight,
    /// Move the debug camera up.
    #[cfg(feature = "debug")]
    CameraMoveUp,
    /// Set the debug camera speed to its higher value.
    #[cfg(feature = "debug")]
    CameraAccelerate,
    /// Set the debug camera speed to its lower value.
    #[cfg(feature = "debug")]
    CameraDecelerate,
    /// Open a window to inspect a frame.
    #[cfg(feature = "debug")]
    InspectFrame { measurement: FrameMeasurement },
    // Input events of the feature slices, one variant per feature (see plan.md section 2.1).
    // @@FEATURE-INPUTS-BEGIN (generated by work/phase2/tools/wt/regen-registrations.ps1 - do not edit)
    Achievements(crate::features::achievements::AchievementsInput),
    Attendance(crate::features::attendance::AttendanceInput),
    Bank(crate::features::bank::BankInput),
    BgInstanceGm(crate::features::bg_instance_gm::BgInstanceGmInput),
    Cart(crate::features::cart::CartInput),
    CashShop(crate::features::cash_shop::CashShopInput),
    CharDelete(crate::features::char_delete::CharDeleteInput),
    CharServer(crate::features::char_server::CharServerInput),
    Talk(crate::features::chat::TalkInput),
    Chatroom(crate::features::chatroom::ChatroomInput),
    Clan(crate::features::clan::ClanInput),
    Combat(crate::features::combat::CombatInput),
    CompanionAi(crate::features::companion_ai::CompanionAiInput),
    Friends(crate::features::friends::FriendsInput),
    Guild(crate::features::guild::GuildInput),
    Homunculus(crate::features::homunculus::HomunculusInput),
    Items(crate::features::items::ItemsInput),
    Mercenary(crate::features::mercenary::MercenaryInput),
    Minimap(crate::features::minimap::MinimapInput),
    Npc(crate::features::npc::NpcInput),
    Options(crate::features::options::OptionsInput),
    Party(crate::features::party::PartyInput),
    Pets(crate::features::pets::PetsInput),
    PlayerMenu(crate::features::player_menu::PlayerMenuInput),
    Quest(crate::features::quest::QuestInput),
    Refine(crate::features::refine::RefineInput),
    Reputation(crate::features::reputation::ReputationInput),
    Rodex(crate::features::rodex::RodexInput),
    Roulette(crate::features::roulette::RouletteInput),
    SearchStore(crate::features::search_store::SearchStoreInput),
    Storage(crate::features::storage::StorageInput),
    Stylist(crate::features::stylist::StylistInput),
    Trade(crate::features::trade::TradeInput),
    Vending(crate::features::vending::VendingInput),
    // @@FEATURE-INPUTS-END
}

impl From<InputEvent> for Event<ClientState> {
    fn from(custom_event: InputEvent) -> Self {
        Event::Application { custom_event }
    }
}

impl ClickHandler<ClientState> for InputEvent {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(self.clone());
    }
}
