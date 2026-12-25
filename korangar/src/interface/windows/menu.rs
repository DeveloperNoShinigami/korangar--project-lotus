use korangar_components::skin_button;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::PathExt;

use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, strings};
use crate::interface::windows::WindowClass;
#[cfg(feature = "debug")]
use crate::state::client_theme;
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
#[cfg(feature = "debug")]
use crate::state::theme::{DebugButtonThemePathExt, InterfaceThemePathExt};
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// The design size of the original Game option window (wo-options, 280x139 at 1x).
const DESIGN: Design = (280.0, 139.0);

#[derive(Default)]
pub struct MenuWindow;

impl CustomWindow<ClientState> for MenuWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Menu)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        // The 2022 "Game option" window (wo-options): a white body with five 221x20 buttons, 30 px from the left,
        // 5 px below the title strip and 3 px apart. The button art is the escape button without its Korean label
        // (u0_english\esc_blank_*), the label is drawn by the client like the original.
        let entry = |index: usize, text: &'static str, event: InputEvent| {
            at(30.0, 5.0 + 23.0 * index as f32, 221.0, 20.0, skin_button! {
                recipe: "esc",
                text: text.to_string(),
                event: event,
            })
        };
        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - 17.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                entry(0, "Character Select", InputEvent::LogOutCharacter),
                entry(1, "Game Settings", InputEvent::ToggleGameSettingsWindow),
                entry(2, "BM/Shortcut Settings", InputEvent::Options(crate::features::options::OptionsInput::ToggleShortcutSettings)),
                entry(3, "Exit to Windows", InputEvent::Exit),
                entry(4, "Return to game", InputEvent::ToggleMenuWindow),
            ),
        };

        window! {
            title: strings::title("Game option", |state| client_state().localization().menu_window_title().follow_safe(state).clone()),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::MESSAGE),
            title_height: selectors::sized(theme().window().title_height(), 17.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                button! {
                    text: client_state().localization().game_settings_button_text(),
                    event: InputEvent::ToggleGameSettingsWindow,
                },
                button! {
                    text: client_state().localization().interface_settings_button_text(),
                    event: InputEvent::ToggleInterfaceSettingsWindow,
                },
                button! {
                    text: client_state().localization().graphics_settings_button_text(),
                    event: InputEvent::ToggleGraphicsSettingsWindow,
                },
                button! {
                    text: client_state().localization().audio_settings_button_text(),
                    event: InputEvent::ToggleAudioSettingsWindow,
                },
                #[cfg(feature = "debug")]
                button! {
                    text: "Render options",
                    tooltip: "Special render options (^000001only available in debug mode^000000)",
                    event: InputEvent::ToggleRenderOptionsWindow,
                    foreground_color: client_theme().debug_button().foreground_color(),
                    hovered_background_color: client_theme().debug_button().hovered_background_color(),
                },
                #[cfg(feature = "debug")]
                button! {
                    text: "Map inspector",
                    tooltip: "Inspect the raw map data (^000001only available in debug mode^000000)",
                    event: InputEvent::OpenMapDataWindow,
                    foreground_color: client_theme().debug_button().foreground_color(),
                    hovered_background_color: client_theme().debug_button().hovered_background_color(),
                },
                #[cfg(feature = "debug")]
                button! {
                    text: "Client state inspector",
                    tooltip: "Inspect and modify the internal client state (^000001only available in debug mode^000000)",
                    event: InputEvent::ToggleClientStateInspectorWindow,
                    foreground_color: client_theme().debug_button().foreground_color(),
                    hovered_background_color: client_theme().debug_button().hovered_background_color(),
                },
                #[cfg(feature = "debug")]
                button! {
                    text: "Maps",
                    tooltip: "List of maps used for testing (^000001only available in debug mode^000000)",
                    event: InputEvent::ToggleMapsWindow,
                    foreground_color: client_theme().debug_button().foreground_color(),
                    hovered_background_color: client_theme().debug_button().hovered_background_color(),
                },
                #[cfg(feature = "debug")]
                button! {
                    text: "Commands",
                    tooltip: "List of commands used for testing (^000001only available in debug mode^000000)",
                    event: InputEvent::ToggleCommandsWindow,
                    foreground_color: client_theme().debug_button().foreground_color(),
                    hovered_background_color: client_theme().debug_button().hovered_background_color(),
                },
                #[cfg(feature = "debug")]
                button! {
                    text: "Theme inspector",
                    tooltip: "Inspect and edit the theme (^000001only available in debug mode^000000)",
                    event: InputEvent::ToggleThemeInspectorWindow,
                    foreground_color: client_theme().debug_button().foreground_color(),
                    hovered_background_color: client_theme().debug_button().hovered_background_color(),
                },
                #[cfg(feature = "debug")]
                button! {
                    text: "Profiler",
                    tooltip: "Profile the client (^000001only available in debug mode^000000)",
                    event: InputEvent::ToggleProfilerWindow,
                    foreground_color: client_theme().debug_button().foreground_color(),
                    hovered_background_color: client_theme().debug_button().hovered_background_color(),
                },
                #[cfg(feature = "debug")]
                button! {
                    text: "Packet inspector",
                    tooltip: "Inspect all incoming and outgoing packets (^000001only available in debug mode^000000)",
                    event: InputEvent::TogglePacketInspectorWindow,
                    foreground_color: client_theme().debug_button().foreground_color(),
                    hovered_background_color: client_theme().debug_button().hovered_background_color(),
                },
                #[cfg(feature = "debug")]
                button! {
                    text: "Cache statistics",
                    tooltip: "Shows statistics of the caches used by the client (^000001only available in debug mode^000000)",
                    event: InputEvent::ToggleCacheStatisticsWindow,
                    foreground_color: client_theme().debug_button().foreground_color(),
                    hovered_background_color: client_theme().debug_button().hovered_background_color(),
                },
                button! {
                    text: client_state().localization().log_out_button_text(),
                    event: InputEvent::LogOut,
                },
                button! {
                    text: client_state().localization().exit_button_text(),
                    event: InputEvent::Exit,
                },
                ),
            },
        }
    }
}
