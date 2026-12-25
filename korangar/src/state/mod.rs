#[cfg(feature = "debug")]
pub mod cache_statistics;
pub mod character_slots;
pub mod hotbar;
pub mod inventory;
pub mod localization;
pub mod skills;
pub mod theme;

use std::cell::Cell;
use std::sync::Arc;

use korangar_interface::application::Application;
use korangar_interface::components::button::ButtonTheme;
use korangar_interface::components::collapsible::CollapsibleTheme;
use korangar_interface::components::drop_down::DropDownTheme;
use korangar_interface::components::field::FieldTheme;
use korangar_interface::components::state_button::StateButtonTheme;
use korangar_interface::components::text::TextTheme;
use korangar_interface::components::text_box::TextBoxTheme;
use korangar_interface::element::StateElement;
use korangar_interface::layout::tooltip::TooltipTheme;
use korangar_interface::theme::ThemePathGetter;
use korangar_interface::window::{StateWindow, WindowTheme};
use korangar_networking::{MessageColor, SellItem, ShopItem};
use localization::Localization;
#[cfg(feature = "debug")]
use ragnarok_formats::map::{EffectSource, LightSource, MapData, SoundSource};
use ragnarok_packets::{CharacterId, CharacterServerInformation, EntityId};
#[cfg(feature = "debug")]
use rust_state::{ManuallyAssertExt, VecIndexExt};
use rust_state::{Path, PathExt, RustState, Selector};
use theme::{InterfaceTheme, InterfaceThemePathExt, InterfaceThemeType};

#[cfg(feature = "debug")]
use self::cache_statistics::CacheStatistics;
#[cfg(feature = "debug")]
use crate::PacketHistory;
#[cfg(feature = "debug")]
use crate::graphics::RenderOptions;
use crate::graphics::{Color, CornerDiameter, ScreenClip, ScreenPosition, ScreenSize, ShadowPadding};
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::windows::{
    ChatWindowState, DialogWindowState, LoginWindowState, LoginWindowStatePathExt, SkillTreeWindowState, WindowCache, WindowClass,
};
#[cfg(feature = "debug")]
use crate::interface::windows::{ProfilerWindowState, ThemeInspectorWindowState};
use crate::interface::skin::FrontEndState;
use crate::loaders::{ClientInfo, FontLoader, FontSize, GameFileLoader, OverflowBehavior, load_client_info};
use crate::renderer::InterfaceRenderer;
use crate::settings::{
    GameSettings, GraphicsSettingsCapabilities, InterfaceSettings, InterfaceSettingsCapabilities, LoginSettings, ServiceSettings,
};
use crate::state::character_slots::CharacterSlots;
use crate::state::hotbar::Hotbar;
use crate::state::inventory::Inventory;
use crate::state::skills::SkillTree;
use crate::state::theme::WorldTheme;
#[cfg(feature = "debug")]
use crate::world::Object;
use crate::world::{Entity, GroundItem, Player, ResourceMetadata};
use crate::{AudioSettings, GraphicsSettings};

/// A message in the in-game chat.
///
/// The message stores the color separately rather than baking it into the
/// message so the chat window can use the correct colors when switching themes.
#[derive(Debug, Clone, RustState, StateElement)]
pub struct ChatMessage {
    /// Raw message.
    pub text: String,
    /// Color of the message.
    pub color: MessageColor,
    /// Chat channel (R8): normal, whisper, party, guild, clan, battle, broadcast or system.
    pub channel: crate::features::chat::ChatChannel,
}

impl ChatMessage {
    pub fn new(text: String, color: MessageColor) -> Self {
        let channel = crate::features::chat::ChatChannel::from_color(&color);
        Self { text, color, channel }
    }

    pub fn with_channel(text: String, color: MessageColor, channel: crate::features::chat::ChatChannel) -> Self {
        Self { text, color, channel }
    }
}

#[derive(Debug, Clone, Copy, RustState, StateElement)]
pub enum BufferedAction {
    AttackEntity { entity_id: EntityId },
    PickUpItem { entity_id: EntityId },
}

impl BufferedAction {
    pub fn is_attack_entity(&self, entity_id: EntityId) -> bool {
        matches!(self, BufferedAction::AttackEntity { entity_id: buffered_entity_id } if *buffered_entity_id == entity_id)
    }

    pub fn is_pick_up_item(&self, entity_id: EntityId) -> bool {
        matches!(self, BufferedAction::PickUpItem { entity_id: buffered_entity_id } if *buffered_entity_id == entity_id)
    }
}

/// Internal state of the client. Everything that can be viewed or modified via
/// the user interface should be in here. State that takes care of managing OS
/// or rendering resources should be in [`Client`](super::Client).
#[derive(RustState, StateElement, StateWindow)]
#[cfg_attr(feature = "debug", window_class(WindowClass::ClientStateInspector))]
#[window_title("Client State Inspector")]
#[state_root]
pub struct ClientState {
    /// Localization for the selected language.
    localization: Localization,

    /// Saved settings of previous connections and credentials.
    login_settings: LoginSettings,
    /// Saved audio settings.
    audio_settings: AudioSettings,
    /// Saved game settings.
    game_settings: GameSettings,
    /// Saved interface settings.
    interface_settings: InterfaceSettings,
    /// Interface capabilities used in the interface settings window.
    interface_settings_capabilities: InterfaceSettingsCapabilities,
    /// Saved graphics settings.
    graphics_settings: GraphicsSettings,
    /// Graphics capabilities used in the graphics settings window.
    graphics_settings_capabilities: GraphicsSettingsCapabilities,

    /// The interface theme for the menu windows.
    menu_theme: InterfaceTheme,
    /// The interface theme for in-game windows.
    in_game_theme: InterfaceTheme,
    /// Theme for themeable elements that don't change between the menu
    /// and playing theme.
    world_theme: WorldTheme,

    /// Loaded `sclientinfo.xml`.
    client_info: ClientInfo,
    /// Internal state of the login window.
    login_window: LoginWindowState,
    /// Internal state of the chat window.
    chat_window: ChatWindowState,
    /// Internal state of the dialog window.
    dialog_window: DialogWindowState,
    /// Internal state of the skill tree window.
    skill_tree_window: SkillTreeWindowState,

    // State of the feature slices, one field per feature (see plan.md section 2.1).
    // @@FEATURE-STATE-FIELDS-BEGIN (generated by work/phase2/tools/wt/regen-registrations.ps1 - do not edit)
    pub achievements: crate::features::achievements::AchievementsState,
    pub attendance: crate::features::attendance::AttendanceState,
    pub bank: crate::features::bank::BankState,
    pub bg_instance_gm: crate::features::bg_instance_gm::BgInstanceGmState,
    pub cart: crate::features::cart::CartState,
    pub cash_shop: crate::features::cash_shop::CashShopState,
    pub char_delete: crate::features::char_delete::CharDeleteState,
    pub char_server: crate::features::char_server::CharServerState,
    pub chat: crate::features::chat::TalkState,
    pub chatroom: crate::features::chatroom::ChatroomState,
    pub clan: crate::features::clan::ClanState,
    pub combat: crate::features::combat::CombatState,
    pub companion_ai: crate::features::companion_ai::CompanionAiState,
    pub effect_registry: crate::features::effect_registry::EffectRegistryState,
    pub enhanced_effects: crate::features::enhanced_effects::EnhancedEffectsState,
    pub friends: crate::features::friends::FriendsState,
    pub guild: crate::features::guild::GuildState,
    pub homunculus: crate::features::homunculus::HomunculusState,
    pub item_name: crate::features::item_name::ItemNameState,
    pub items: crate::features::items::ItemsState,
    pub mercenary: crate::features::mercenary::MercenaryState,
    pub minimap: crate::features::minimap::MinimapState,
    pub npc: crate::features::npc::NpcState,
    pub old_effects: crate::features::old_effects::OldEffectsState,
    pub options: crate::features::options::OptionsState,
    pub packet_gaps: crate::features::packet_gaps::PacketGapsState,
    pub party: crate::features::party::PartyState,
    pub pets: crate::features::pets::PetsState,
    pub player_menu: crate::features::player_menu::PlayerMenuState,
    pub quest: crate::features::quest::QuestState,
    pub refine: crate::features::refine::RefineState,
    pub reputation: crate::features::reputation::ReputationState,
    pub rodex: crate::features::rodex::RodexState,
    pub roulette: crate::features::roulette::RouletteState,
    pub search_store: crate::features::search_store::SearchStoreState,
    pub skill_sounds: crate::features::skill_sounds::SkillSoundsState,
    pub sprites: crate::features::sprites::SpritesState,
    pub status: crate::features::status::StatusState,
    pub storage: crate::features::storage::StorageState,
    pub stylist: crate::features::stylist::StylistState,
    pub trade: crate::features::trade::TradeState,
    pub traits: crate::features::traits::TraitsState,
    pub vending: crate::features::vending::VendingState,
    // @@FEATURE-STATE-FIELDS-END

    /// All entities on the map.
    entities: Vec<Entity>,
    /// All dead entities on the map.
    dead_entities: Vec<Entity>,
    /// All ground items on the map.
    ground_items: Vec<GroundItem>,

    /// List of all received chat messages.
    chat_messages: Vec<ChatMessage>,
    /// List of items offered in the shop.
    // TODO: Unhide this
    #[hidden_element]
    shop_items: Vec<ShopItem<ResourceMetadata>>,
    /// List of items in the buying cart.
    // TODO: Unhide this
    #[hidden_element]
    buy_cart: Vec<ShopItem<(ResourceMetadata, u32)>>,
    /// List of items that should be sold.
    // TODO: Unhide this
    #[hidden_element]
    sell_items: Vec<SellItem<(ResourceMetadata, u16)>>,
    /// List of items in the selling cart.
    // TODO: Unhide this
    #[hidden_element]
    sell_cart: Vec<SellItem<(ResourceMetadata, u16)>>,
    /// The name of the active character. This information is not available
    /// while playing if we don't save it here.
    player_name: String,
    /// Player configured hotbar.
    hotbar: Hotbar,
    /// Player inventory.
    inventory: Inventory,
    /// Player skill tree.
    skill_tree: SkillTree,

    /// List of all available character servers.
    character_servers: Vec<CharacterServerInformation>,
    /// List of all the slots and characters on the current character server.
    character_slots: CharacterSlots,
    /// Id of the character that is currently being deleted. The server does not
    /// send back information about which character was deleted
    /// successfully, so we store it instead.
    currently_deleting: Option<CharacterId>,
    /// Slot of the character currently being moved.
    switch_request: Option<usize>,
    /// Name of the character being created currently.
    create_character_name: String,
    /// State of the original front end windows (input box, character creation choices).
    front_end: FrontEndState,

    /// Size of the Korangar window.
    window_size: ScreenSize,

    /// Buffered player action. For example, attacking a target that is out of
    /// range.
    buffered_action: Option<BufferedAction>,

    /// Map data that is viewed in the inspector. Once added to this vector they
    /// are never removed so we can ensure the user interface remains valid.
    #[cfg(feature = "debug")]
    #[hidden_element]
    inspecting_maps: Vec<MapData>,
    /// Objects that are viewed in the inspector. Once added to this vector they
    /// are never removed so we can ensure the user interface remains valid.
    #[cfg(feature = "debug")]
    inspecting_objects: Vec<Object>,
    /// Light sources that are viewed in the inspector. Once added to this
    /// vector they are never removed so we can ensure the user interface
    /// remains valid.
    #[cfg(feature = "debug")]
    inspecting_light_sources: Vec<LightSource>,
    /// Sound sources that are viewed in the inspector. Once added to this
    /// vector they are never removed so we can ensure the user interface
    /// remains valid.
    #[cfg(feature = "debug")]
    inspecting_sound_sources: Vec<SoundSource>,
    /// Effect sources that are viewed in the inspector. Once added to this
    /// vector they are never removed so we can ensure the user interface
    /// remains valid.
    #[cfg(feature = "debug")]
    inspecting_effect_sources: Vec<EffectSource>,
    /// Special render options for debugging the client.
    #[cfg(feature = "debug")]
    render_options: RenderOptions,
    /// Internal state of the profiler window.
    #[cfg(feature = "debug")]
    profiler_window: ProfilerWindowState,
    /// Internal state of the theme inspector window.
    #[cfg(feature = "debug")]
    theme_inspector_window: ThemeInspectorWindowState,
    /// List of packets sent and received for the packet inspector. Also
    /// contains information about which packets to display in the
    /// inspector.
    #[cfg(feature = "debug")]
    packet_history: PacketHistory,
    /// Statistics of all caches of the loaders.
    #[cfg(feature = "debug")]
    cache_statistics: CacheStatistics,
}

impl ClientState {
    pub fn new(
        game_file_loader: &GameFileLoader,
        graphics_settings: GraphicsSettings,
        #[cfg(feature = "debug")] packet_history: PacketHistory,
    ) -> Self {
        time_phase!("load settings", {
            let mut login_settings = LoginSettings::new();
            let audio_settings = AudioSettings::new();
            let game_settings = GameSettings::new();
            let interface_settings = InterfaceSettings::new();
            let interface_settings_capabilities = InterfaceSettingsCapabilities::default();
        });

        time_phase!("load localization", {
            let localization = Localization::load_language(game_file_loader, interface_settings.language);
        });

        time_phase!("load themes", {
            let menu_theme = InterfaceTheme::load(InterfaceThemeType::Menu, &interface_settings.menu_theme);
            let in_game_theme = InterfaceTheme::load(InterfaceThemeType::InGame, &interface_settings.in_game_theme);
            let world_theme = WorldTheme::load(&interface_settings.world_theme);
        });

        time_phase!("create login window state", {
            let client_info = load_client_info(game_file_loader);

            let selected_service = login_settings
                .recent_service_id
                // Make sure that the recent service id is still valid.
                .and_then(|service_id| {
                    client_info
                        .services
                        .iter()
                        .any(|service| service.service_id() == service_id)
                        .then_some(service_id)
                })
                // If there is no recent service id or it was no longer valid, select the first
                // service instead.
                .or_else(|| Some(client_info.services.first()?.service_id()))
                .expect("There are no services available. Check your sclientinfo.yaml.");

            // Make sure that every service has a service settings entry. Without a service
            // settings entry the login window will panic.
            for service in &client_info.services {
                login_settings.service_settings.entry(service.service_id()).or_default();
            }

            let login_window = LoginWindowState::new(selected_service);
        });

        time_phase!("create window state", {
            let welcome_string = format!(
                "Welcome to ^ff8800Korangar^000000 version ^ff8800{}^000000!",
                env!("CARGO_PKG_VERSION")
            );
            let chat_messages = vec![ChatMessage::new(welcome_string, MessageColor::Server)];

            let chat_window = ChatWindowState::default();
        });

        time_phase!("create character server resources", {
            // TODO: This could be in a single struct.
            let character_servers = Vec::new();
            // TODO: This could be in a single struct.
            let character_slots = CharacterSlots::default();
            // TODO: This could be in a single struct.
            let currently_deleting = None;
            // TODO: This could be in a single struct.
            let switch_request = None;
            let create_character_name = String::new();
            let front_end = FrontEndState::default();
        });

        time_phase!("create player resources", {
            let dialog_window = DialogWindowState::default();

            let shop_items = Vec::default();
            let buy_cart = Vec::default();
            let sell_items = Vec::default();
            let sell_cart = Vec::default();
            let player_name = String::new();
            let hotbar = Hotbar::default();
            let inventory = Inventory::default();
            let skill_tree = SkillTree::default();
            let skill_tree_window = SkillTreeWindowState::default();
        });

        time_phase!("create window resources", {
            let window_size = ScreenSize::default();
            let graphics_settings_capabilities = GraphicsSettingsCapabilities::default();
        });

        let buffered_action = None;

        // The messenger layout comes from the saved MESSENGERGROUPWNDINFO record.
        let friends = crate::features::friends::FriendsState::from_record(&game_settings.messenger);

        #[cfg(feature = "debug")]
        let debug_timer = korangar_debug::logging::Timer::new("creating debug resources");

        #[cfg(feature = "debug")]
        let inspecting_maps = Vec::new();
        #[cfg(feature = "debug")]
        let inspecting_objects = Vec::new();
        #[cfg(feature = "debug")]
        let inspecting_light_sources = Vec::new();
        #[cfg(feature = "debug")]
        let inspecting_sound_sources = Vec::new();
        #[cfg(feature = "debug")]
        let inspecting_effect_sources = Vec::new();

        #[cfg(feature = "debug")]
        let render_options = RenderOptions::new();

        #[cfg(feature = "debug")]
        let profiler_window = ProfilerWindowState::default();
        #[cfg(feature = "debug")]
        let theme_inspector_window = ThemeInspectorWindowState::default();

        #[cfg(feature = "debug")]
        let cache_statistics = CacheStatistics::default();

        #[cfg(feature = "debug")]
        debug_timer.stop();

        let mut state = ClientState {
            localization,
            login_settings,
            audio_settings,
            game_settings,
            interface_settings,
            interface_settings_capabilities,
            graphics_settings,
            graphics_settings_capabilities,
            menu_theme,
            in_game_theme,
            world_theme,
            client_info,
            login_window,
            chat_window,
            dialog_window,
            skill_tree_window,
            // @@FEATURE-STATE-INIT-BEGIN (generated by work/phase2/tools/wt/regen-registrations.ps1 - do not edit)
            achievements: Default::default(),
            attendance: Default::default(),
            bank: Default::default(),
            bg_instance_gm: Default::default(),
            cart: Default::default(),
            cash_shop: Default::default(),
            char_delete: Default::default(),
            char_server: Default::default(),
            chat: Default::default(),
            chatroom: Default::default(),
            clan: Default::default(),
            combat: Default::default(),
            companion_ai: Default::default(),
            effect_registry: Default::default(),
            enhanced_effects: Default::default(),
            friends: Default::default(),
            guild: Default::default(),
            homunculus: Default::default(),
            item_name: Default::default(),
            items: Default::default(),
            mercenary: Default::default(),
            minimap: Default::default(),
            npc: Default::default(),
            old_effects: Default::default(),
            options: Default::default(),
            packet_gaps: Default::default(),
            party: Default::default(),
            pets: Default::default(),
            player_menu: Default::default(),
            quest: Default::default(),
            refine: Default::default(),
            reputation: Default::default(),
            rodex: Default::default(),
            roulette: Default::default(),
            search_store: Default::default(),
            skill_sounds: Default::default(),
            sprites: Default::default(),
            status: Default::default(),
            storage: Default::default(),
            stylist: Default::default(),
            trade: Default::default(),
            traits: Default::default(),
            vending: Default::default(),
            // @@FEATURE-STATE-INIT-END
            entities: Vec::new(),
            dead_entities: Vec::new(),
            ground_items: Vec::new(),
            chat_messages,
            shop_items,
            buy_cart,
            sell_items,
            sell_cart,
            player_name,
            hotbar,
            inventory,
            skill_tree,
            character_servers,
            character_slots,
            currently_deleting,
            switch_request,
            create_character_name,
            front_end,
            window_size,
            buffered_action,
            #[cfg(feature = "debug")]
            inspecting_maps,
            #[cfg(feature = "debug")]
            inspecting_objects,
            #[cfg(feature = "debug")]
            inspecting_light_sources,
            #[cfg(feature = "debug")]
            inspecting_sound_sources,
            #[cfg(feature = "debug")]
            inspecting_effect_sources,
            #[cfg(feature = "debug")]
            render_options,
            #[cfg(feature = "debug")]
            profiler_window,
            #[cfg(feature = "debug")]
            theme_inspector_window,
            #[cfg(feature = "debug")]
            packet_history,
            #[cfg(feature = "debug")]
            cache_statistics,
        };

        // The generated block above starts every feature with its default; the messenger layout comes from the saved record.
        state.friends = friends;
        state
    }
}

/// Thread local used to create a path without arguments that points to the
/// current theme when creating the layout for a given window.
#[thread_local]
static CURRENT_THEME: Cell<InterfaceThemeType> = Cell::new(InterfaceThemeType::InGame);

/// Path resolving to the selected theme for the window.
#[derive(Clone, Copy)]
pub struct ThemePath;

impl Path<ClientState, InterfaceTheme> for ThemePath {
    fn follow<'a>(&self, state: &'a ClientState) -> Option<&'a InterfaceTheme> {
        match CURRENT_THEME.get() {
            InterfaceThemeType::Menu => Some(&state.menu_theme),
            InterfaceThemeType::InGame => Some(&state.in_game_theme),
        }
    }

    fn follow_mut<'a>(&self, state: &'a mut ClientState) -> Option<&'a mut InterfaceTheme> {
        match CURRENT_THEME.get() {
            InterfaceThemeType::Menu => Some(&mut state.menu_theme),
            InterfaceThemeType::InGame => Some(&mut state.in_game_theme),
        }
    }
}

impl Selector<ClientState, InterfaceTheme> for ThemePath {
    fn select<'a>(&'a self, state: &'a ClientState) -> Option<&'a InterfaceTheme> {
        self.follow(state)
    }
}

/// Glue between our [`InterfaceTheme`] and [`korangar_interface`].
#[derive(Clone, Copy)]
pub struct ClientThemeGetter;

impl ThemePathGetter<ClientState> for ClientThemeGetter {
    fn new() -> Self {
        Self
    }

    fn window(self) -> impl Path<ClientState, WindowTheme<ClientState>> {
        ThemePath.window()
    }

    fn text(self) -> impl Path<ClientState, TextTheme<ClientState>> {
        ThemePath.text()
    }

    fn button(self) -> impl Path<ClientState, ButtonTheme<ClientState>> {
        ThemePath.button()
    }

    fn state_button(self) -> impl Path<ClientState, StateButtonTheme<ClientState>> {
        ThemePath.state_button()
    }

    fn text_box(self) -> impl Path<ClientState, TextBoxTheme<ClientState>> {
        ThemePath.text_box()
    }

    fn collapsible(self) -> impl Path<ClientState, CollapsibleTheme<ClientState>> {
        ThemePath.collapsible()
    }

    fn drop_down(self) -> impl Path<ClientState, DropDownTheme<ClientState>> {
        ThemePath.drop_down()
    }

    fn field(self) -> impl Path<ClientState, FieldTheme<ClientState>> {
        ThemePath.field()
    }

    fn tooltip(self) -> impl Path<ClientState, TooltipTheme<ClientState>> {
        ThemePath.tooltip()
    }
}

impl Application for ClientState {
    type Cache = WindowCache;
    type Clip = ScreenClip;
    type Color = Color;
    type CornerDiameter = CornerDiameter;
    type CustomEvent = InputEvent;
    type CustomMouseMode = MouseInputMode;
    type FontSize = FontSize;
    type OverflowBehavior = OverflowBehavior;
    type Position = ScreenPosition;
    type Renderer = InterfaceRenderer;
    type ShadowPadding = ShadowPadding;
    type Size = ScreenSize;
    type TextLayouter = Arc<FontLoader>;
    type ThemeGetter = ClientThemeGetter;
    type ThemeType = InterfaceThemeType;
    type WindowClass = WindowClass;

    fn set_current_theme_type(theme: InterfaceThemeType) {
        CURRENT_THEME.set(theme);
    }

    fn custom_frame_geometry(
        state: &rust_state::State<ClientState>,
        recipe: u32,
        area: korangar_interface::layout::area::Area,
        closable: bool,
    ) -> Option<korangar_interface::window::CustomFrameGeometry> {
        crate::interface::skin::frame::geometry(state, recipe, area, closable)
    }

    fn default_window_top(
        state: &rust_state::State<ClientState>,
        class: WindowClass,
        screen: ScreenSize,
        window: ScreenSize,
    ) -> Option<(Option<f32>, f32)> {
        crate::interface::skin::frame::default_top(state, class, screen, window)
    }

    fn default_window_left(
        state: &rust_state::State<ClientState>,
        class: WindowClass,
        screen: ScreenSize,
        window: ScreenSize,
    ) -> Option<f32> {
        crate::interface::skin::frame::default_left(state, class, screen, window)
    }

    fn pinned_window_left(state: &rust_state::State<ClientState>, class: WindowClass) -> Option<f32> {
        crate::interface::skin::frame::pinned_left(state, class)
    }

    fn window_size_step(state: &rust_state::State<ClientState>, class: WindowClass) -> Option<f32> {
        crate::interface::skin::frame::size_step(state, class)
    }

    fn window_size_snaps(class: WindowClass) -> bool {
        crate::interface::skin::frame::snaps(class)
    }

    fn default_window_size(state: &rust_state::State<ClientState>, class: WindowClass) -> Option<(f32, f32)> {
        crate::interface::skin::frame::default_size(state, class)
    }

    fn saved_window_valid(
        state: &rust_state::State<ClientState>,
        class: WindowClass,
        position: ScreenPosition,
        size: ScreenSize,
        screen: ScreenSize,
    ) -> bool {
        let scale = crate::features::storage::windows::window_scale(state, class);
        crate::features::storage::saved_rect_valid(class, (position.left, position.top), (size.width, size.height), (screen.width, screen.height), scale)
    }

    fn draw_custom_frame<'a>(
        state: &'a rust_state::State<ClientState>,
        recipe: u32,
        layout: &mut korangar_interface::layout::WindowLayout<'a, ClientState>,
        frame: &korangar_interface::window::CustomFrameDraw<'a>,
    ) {
        crate::interface::skin::frame::draw(state, recipe, layout, frame);
    }
}

/// Path to the [`ClientState`] root.
pub fn client_state() -> impl Path<ClientState, ClientState> {
    ClientState::path()
}

/// Path to the current theme, same as [`korangar_interface::theme::theme`] but
/// more strongly typed so we can use the additional fields.
pub fn client_theme() -> impl Path<ClientState, InterfaceTheme> {
    ThemePath
}

/// Path to the player as [`Player`].
pub fn this_player() -> impl Path<ClientState, Player, false> {
    #[derive(Clone, Copy)]
    struct CustomPath;

    impl Selector<ClientState, Player, false> for CustomPath {
        fn select<'a>(&'a self, state: &'a ClientState) -> Option<&'a Player> {
            self.follow(state)
        }
    }

    impl Path<ClientState, Player, false> for CustomPath {
        fn follow<'a>(&self, state: &'a ClientState) -> Option<&'a Player> {
            // TODO: Select our player better.
            match state.entities.first()? {
                Entity::Player(player) => Some(player),
                _ => unreachable!(),
            }
        }

        fn follow_mut<'a>(&self, state: &'a mut ClientState) -> Option<&'a mut Player> {
            // TODO: Select our player better.
            match state.entities.first_mut()? {
                Entity::Player(player) => Some(player),
                _ => unreachable!(),
            }
        }
    }

    CustomPath
}

/// Path to the player as [`Entity`].
pub fn this_entity() -> impl Path<ClientState, Entity, false> {
    #[derive(Clone, Copy)]
    struct CustomPath;

    impl Selector<ClientState, Entity, false> for CustomPath {
        fn select<'a>(&'a self, state: &'a ClientState) -> Option<&'a Entity> {
            self.follow(state)
        }
    }

    impl Path<ClientState, Entity, false> for CustomPath {
        fn follow<'a>(&self, state: &'a ClientState) -> Option<&'a Entity> {
            // TODO: Select our player better.
            state.entities.first()
        }

        fn follow_mut<'a>(&self, state: &'a mut ClientState) -> Option<&'a mut Entity> {
            // TODO: Select our player better.
            state.entities.first_mut()
        }
    }

    CustomPath
}

pub struct SelectedServicePath<P, S> {
    window_state_path: P,
    service_settings_path: S,
}

impl<P, S> SelectedServicePath<P, S>
where
    P: Path<ClientState, LoginWindowState>,
    S: Path<ClientState, LoginSettings>,
{
    pub fn new(window_state_path: P, service_settings_path: S) -> Self {
        Self {
            window_state_path,
            service_settings_path,
        }
    }
}

impl<P, S> Clone for SelectedServicePath<P, S>
where
    P: Path<ClientState, LoginWindowState>,
    S: Path<ClientState, LoginSettings>,
{
    fn clone(&self) -> Self {
        *self
    }
}

impl<P, S> Copy for SelectedServicePath<P, S>
where
    P: Path<ClientState, LoginWindowState>,
    S: Path<ClientState, LoginSettings>,
{
}

impl<P, S> Selector<ClientState, ServiceSettings> for SelectedServicePath<P, S>
where
    P: Path<ClientState, LoginWindowState>,
    S: Path<ClientState, LoginSettings>,
{
    fn select<'a>(&'a self, state: &'a ClientState) -> Option<&'a ServiceSettings> {
        self.follow(state)
    }
}

impl<P, S> Path<ClientState, ServiceSettings> for SelectedServicePath<P, S>
where
    P: Path<ClientState, LoginWindowState>,
    S: Path<ClientState, LoginSettings>,
{
    fn follow<'a>(&self, state: &'a ClientState) -> Option<&'a ServiceSettings> {
        let selected_service_path = self.window_state_path.selected_service();
        let selected_service = selected_service_path.follow_safe(state);

        self.service_settings_path.follow_safe(state).service_settings.get(selected_service)
    }

    fn follow_mut<'a>(&self, state: &'a mut ClientState) -> Option<&'a mut ServiceSettings> {
        let selected_service_path = self.window_state_path.selected_service();
        let selected_service = *selected_service_path.follow_mut_safe(state);

        self.service_settings_path
            .follow_mut_safe(state)
            .service_settings
            .get_mut(&selected_service)
    }
}

#[cfg(feature = "debug")]
pub fn prepare_map_inspection(inspecting_maps: &mut Vec<MapData>, map_data: &MapData) -> impl Path<ClientState, MapData> {
    let index = inspecting_maps
        .iter()
        .position(|item| {
            item.ground_file == map_data.ground_file
                && item._ini_file == map_data._ini_file
                && item.gat_file == map_data.gat_file
                && item.build_version == map_data.build_version
        })
        .unwrap_or_else(|| {
            let index = inspecting_maps.len();
            inspecting_maps.push(map_data.clone());
            index
        });

    client_state().inspecting_maps().index(index).manually_asserted()
}

#[cfg(feature = "debug")]
pub fn prepare_object_inspection(inspecting_objects: &mut Vec<Object>, object: &Object) -> impl Path<ClientState, Object> {
    let index = inspecting_objects
        .iter()
        .position(|item| item.name == object.name && item.model_name == object.model_name && item.transform == object.transform)
        .unwrap_or_else(|| {
            let index = inspecting_objects.len();
            inspecting_objects.push(object.clone());
            index
        });

    client_state().inspecting_objects().index(index).manually_asserted()
}

#[cfg(feature = "debug")]
pub fn prepare_light_source_inspection(
    inspecting_light_sources: &mut Vec<LightSource>,
    light_source: &LightSource,
) -> impl Path<ClientState, LightSource> {
    let index = inspecting_light_sources
        .iter()
        .position(|item| item == light_source)
        .unwrap_or_else(|| {
            let index = inspecting_light_sources.len();
            inspecting_light_sources.push(light_source.clone());
            index
        });

    client_state().inspecting_light_sources().index(index).manually_asserted()
}

#[cfg(feature = "debug")]
pub fn prepare_sound_source_inspection(
    inspecting_sound_sources: &mut Vec<SoundSource>,
    sound_source: &SoundSource,
) -> impl Path<ClientState, SoundSource> {
    let index = inspecting_sound_sources
        .iter()
        .position(|item| item == sound_source)
        .unwrap_or_else(|| {
            let index = inspecting_sound_sources.len();
            inspecting_sound_sources.push(sound_source.clone());
            index
        });

    client_state().inspecting_sound_sources().index(index).manually_asserted()
}

#[cfg(feature = "debug")]
pub fn prepare_effect_source_inspection(
    inspecting_effect_sources: &mut Vec<EffectSource>,
    effect_source: &EffectSource,
) -> impl Path<ClientState, EffectSource> {
    let index = inspecting_effect_sources
        .iter()
        .position(|item| item == effect_source)
        .unwrap_or_else(|| {
            let index = inspecting_effect_sources.len();
            inspecting_effect_sources.push(effect_source.clone());
            index
        });

    client_state().inspecting_effect_sources().index(index).manually_asserted()
}
