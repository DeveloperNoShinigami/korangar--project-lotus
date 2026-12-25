use korangar_components::{skin_button, skin_checkbox, skin_text};
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::StateElement;
use korangar_interface::element::id::FocusIdExt;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, PathExt, RustState, State};

use crate::graphics::{Color, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, skin_text_box, strings};
use crate::interface::windows::WindowClass;
use crate::loaders::{ClientInfo, ClientInfoPathExt, OverflowBehavior, ServiceId};
use crate::settings::{InterfaceSettingsPathExt, LoginSettings, LoginSettingsPathExt, ServiceSettingsPathExt};
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, SelectedServicePath, client_state};

/// The design size of the 2022 login window (`bg_login.tga`).
const DESIGN: Design = (301.0, 132.0);
const MAXIMUM_USERNAME_LENGTH: usize = 24;
const MAXIMUM_PASSWORD_LENGTH: usize = 24;

/// Internal state of the login window.
#[derive(RustState, StateElement)]
pub struct LoginWindowState {
    selected_service: ServiceId,
}

impl LoginWindowState {
    pub fn new(selected_service: ServiceId) -> Self {
        Self { selected_service }
    }
}

pub struct LoginWindow<A, B, C> {
    window_state_path: A,
    service_settings_path: B,
    client_info_path: C,
}

impl<A, B, C> LoginWindow<A, B, C> {
    pub fn new(window_state_path: A, service_settings_path: B, client_info_path: C) -> Self {
        Self {
            window_state_path,
            service_settings_path,
            client_info_path,
        }
    }
}

impl<A, B, C> CustomWindow<ClientState> for LoginWindow<A, B, C>
where
    A: Path<ClientState, LoginWindowState>,
    B: Path<ClientState, LoginSettings>,
    C: Path<ClientState, ClientInfo>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Login)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let selected_service_path = SelectedServicePath::new(self.window_state_path, self.service_settings_path);
        let username_path = selected_service_path.username();
        let password_path = selected_service_path.password();
        let remember_username_path = selected_service_path.remember_username();
        let remember_password_path = selected_service_path.remember_password();

        let disabled_selector = ComputedSelector::new_default(move |state: &ClientState| {
            selected_service_path.username().follow_safe(state).is_empty() || selected_service_path.password().follow_safe(state).is_empty()
        });

        let login_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let selected_service_path = self.window_state_path.selected_service();
            let selected_service_id = state.get(&selected_service_path);
            let username = state.get(&username_path);
            let password = state.get(&password_path);

            // Remember which service was selected so we can select it next time the client
            // starts.
            state.update_value(self.service_settings_path.recent_service_id(), Some(*selected_service_id));

            queue.queue(InputEvent::LogIn {
                service_id: *selected_service_id,
                username: username.clone(),
                password: password.clone(),
            });
        };

        struct UsernameTextBox;
        struct PasswordTextBox;

        let username_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            if !state.get(&username_path).is_empty() {
                queue.queue(Event::FocusElement {
                    focus_id: PasswordTextBox.focus_id(),
                });
            }
        };

        let password_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let username = state.get(&username_path);

            if username.is_empty() {
                queue.queue(Event::FocusElement {
                    focus_id: UsernameTextBox.focus_id(),
                });
                return;
            }

            login_action(state, queue);
        };

        // The 2022 login (bg_login.tga, 301x132): the baked art holds the service combo, the two fields, the check box
        // square and the round Login button; the controls are placed over it. `either!` falls back to the flat window
        // when the skin is off.
        let services_path = self.client_info_path.services();
        let selected_path = self.window_state_path.selected_service();
        let next_service = move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| {
            let services = state.get(&services_path);
            let current = *state.get(&selected_path);
            let position = services.iter().position(|service| service.service_id() == current).unwrap_or(0);
            if let Some(next) = services.get((position + 1) % services.len().max(1)) {
                let next = next.service_id();
                state.update_value(selected_path, next);
            }
        };

        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1,
            scale: selectors::scale_selector(DESIGN),
            children: (
                // This combo selects the account provider, while Select Service chooses the server.
                at(14.0, 11.0, 158.0, 20.0, skin_button! {
                    recipe: "none",
                    event: next_service,
                }),
                at(13.0, 12.0, 158.0, 20.0, skin_text! {
                    text: String::from("Integrated Account"),
                    color: Color::BLACK,
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    font_size: 8.3,
                }),
                at(14.0, 38.0, 158.0, 19.0, skin_text_box!(
                    username_path,
                    DefaultHandler::<_, _, MAXIMUM_USERNAME_LENGTH>::new(username_path, username_action),
                    UsernameTextBox,
                    false,
                    "",
                )),
                // The original shows a centred grey ID / PASSWORD in an empty field.
                at(14.0, 38.0, 158.0, 19.0, skin_text! {
                    text: ComputedSelector::new_default(move |state: &ClientState| {
                        match selected_service_path.username().follow_safe(state).is_empty() {
                            true => strings::lookup(*client_state().interface_settings().language().follow_safe(state), "login.id"),
                            false => String::new(),
                        }
                    }),
                    color: Color::rgb_u8(170, 170, 170),
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    font_size: 8.7,
                }),
                at(14.0, 62.0, 158.0, 19.0, skin_text! {
                    text: ComputedSelector::new_default(move |state: &ClientState| {
                        match selected_service_path.password().follow_safe(state).is_empty() {
                            true => strings::lookup(*client_state().interface_settings().language().follow_safe(state), "login.password"),
                            false => String::new(),
                        }
                    }),
                    color: Color::rgb_u8(170, 170, 170),
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                    font_size: 8.7,
                }),
                at(14.0, 62.0, 158.0, 19.0, skin_text_box!(
                    password_path,
                    DefaultHandler::<_, _, MAXIMUM_PASSWORD_LENGTH>::new(password_path, password_action),
                    PasswordTextBox,
                    true,
                    "",
                )),
                at(56.0, 82.0, 12.0, 12.0, skin_checkbox! {
                    checked: remember_username_path,
                    recipe: "login",
                }),
                at(73.0, 86.0, 90.0, 14.0, skin_text! {
                    text: strings::text("login.save_id"),
                    color: Color::rgb_u8(49, 49, 49),
                    font_size: 8.0,
                }),
                at(192.0, 32.0, 84.0, 84.0, skin_button! {
                    recipe: "login_start",
                    disabled: ComputedSelector::new_default(move |state: &ClientState| {
                        selected_service_path.username().follow_safe(state).is_empty()
                            || selected_service_path.password().follow_safe(state).is_empty()
                    }),
                    event: login_action,
                }),
                // "Opening" and "Sign Up": drawn like the original, inactive (no account web page in this client).
                at(13.0, 104.0, 67.0, 21.0, skin_button! {
                    recipe: "opening",
                    text: strings::text("login.opening"),
                    text_size: 8.7,
                    event: |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {},
                }),
                at(87.0, 104.0, 84.0, 21.0, skin_button! {
                    recipe: "join",
                    text: strings::text("login.sign_up"),
                    text_size: 8.7,
                    event: |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {},
                }),
                at(273.0, 15.0, 19.0, 19.0, skin_button! {
                    recipe: "login_close",
                    event: InputEvent::Exit,
                }),
            ),
        };

        window! {
            title: client_state().localization().log_in_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            frame: selectors::frame_unless(recipe::LOGIN, |front_end| front_end.box_open),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(450.0, DESIGN.0, DESIGN),
            maximum_width: selectors::sized(450.0, DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), DESIGN.1, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: either! {
                    selector: selectors::hidden(|front_end| front_end.box_open),
                    on_true: (),
                    on_false: skin_elements,
                },
                on_false: (
                    text! { text: client_state().localization().select_service_text() },
                    drop_down! {
                        options: self.client_info_path.services(),
                        selected: self.window_state_path.selected_service(),
                        click_handler: DefaultClickHandler::new(self.window_state_path.selected_service(), self.client_info_path.services()),
                    },
                    text! { text: client_state().localization().account_data_text() },
                    fragment! {
                        // TODO: Theme this
                        gaps: 8.0,
                        children: (
                            text_box! {
                                ghost_text: client_state().localization().username_text(),
                                state: username_path,
                                input_handler: DefaultHandler::<_, _, MAXIMUM_USERNAME_LENGTH>::new(username_path, username_action),
                                focus_id: UsernameTextBox,
                                overflow_behavior: OverflowBehavior::Shrink,
                            },
                            text_box! {
                                ghost_text: client_state().localization().password_text(),
                                state: password_path,
                                input_handler: DefaultHandler::<_, _, MAXIMUM_PASSWORD_LENGTH>::new(password_path, password_action),
                                focus_id: PasswordTextBox,
                                hidable: true,
                                overflow_behavior: OverflowBehavior::Shrink,
                            },
                        ),
                    },
                    fragment! {
                        // TODO: Theme this
                        gaps: 8.0,
                        children: (
                            state_button! {
                                text: client_state().localization().remember_username_text(),
                                state: remember_username_path,
                                event: Toggle(remember_username_path),
                                background_color: Color::TRANSPARENT,
                                hovered_background_color: Color::TRANSPARENT,
                                shadow_padding: ShadowPadding::default(),
                            },
                            state_button! {
                                text: client_state().localization().remember_password_text(),
                                state: remember_password_path,
                                event: Toggle(remember_password_path),
                                background_color: Color::TRANSPARENT,
                                hovered_background_color: Color::TRANSPARENT,
                                shadow_padding: ShadowPadding::default(),
                            },
                        ),
                    },
                    button! {
                        text: client_state().localization().log_in_button_text(),
                        disabled: disabled_selector,
                        disabled_tooltip: client_state().localization().log_in_button_tooltip(),
                        event: login_action,
                    },
                ),
            },
        }
    }
}
