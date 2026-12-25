use korangar_interface::window::{CustomWindow, Window};
use crate::interface::skin::selectors::SETTINGS_DESIGN;
use crate::interface::skin::{recipe, selectors};
use rust_state::Path;

use crate::interface::windows::WindowClass;
use crate::settings::{GameSettings, GameSettingsPathExt};
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

#[derive(Default)]
pub struct GameSettingsWindow<A> {
    game_settings_path: A,
}

impl<A> GameSettingsWindow<A> {
    pub fn new(game_settings_path: A) -> Self {
        Self { game_settings_path }
    }
}

impl<A> CustomWindow<ClientState> for GameSettingsWindow<A>
where
    A: Path<ClientState, GameSettings>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::GameSettings)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        window! {
            title: client_state().localization().game_settings_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::SETTINGS),
            title_height: selectors::sized(theme().window().title_height(), 17.0, SETTINGS_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), SETTINGS_DESIGN.0, SETTINGS_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), SETTINGS_DESIGN.0, SETTINGS_DESIGN),
            elements: (
                state_button! {
                    text: client_state().localization().auto_attack_button_text(),
                    state: self.game_settings_path.auto_attack(),
                    event: Toggle(self.game_settings_path.auto_attack()),
                },
            ),
        }
    }
}
