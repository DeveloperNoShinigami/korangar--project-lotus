//! NPC windows (builder U): the menu window of the original look, the input box, the cutin and the progress bar.
//! `Client::npc_windows_sync` opens and closes them to match `ClientState::npc` and `ClientState::dialog_window`.

use std::cell::RefCell;
use std::sync::Arc;

use korangar_components::{skin_button, skin_gauge};
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::window::{CustomWindow, Window, WindowFrame};
use rust_state::{PathExt, State};

use super::state::NpcStatePathExt;
use super::{NpcInput, NpcInputKind};
use crate::Client;
use crate::graphics::{Color, Texture};
use crate::input::InputEvent;
use crate::interface::skin::components::{SkinFill, SkinPicture};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, skin_text_box};
use crate::interface::windows::{ChoiceWindow, DialogWindowStatePathExt, WindowClass};
use crate::loaders::ImageType;
use crate::settings::InterfaceSettingsPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// The NPC input box (sysbox art like the delete box): one field, OK and Cancel.
// ponytail: the original number box (`UIInputNumberWnd`) was not reached in the R7 run (npc-economy.md "N"); this
// uses the measured R7 input-box art until a capture exists.
const INPUT_DESIGN: Design = (280.0, 80.0);
/// Own-character progress bar (0x02F0), design pixels.
const PROGRESS_DESIGN: Design = (60.0, 6.0);

thread_local! {
    /// The cutin the open cutin window shows (it is reopened when the image or the location changes).
    // ponytail: thread_local instead of a Client field (lib.rs belongs to builder P).
    static OPEN_CUTIN: RefCell<Option<(String, u8)>> = const { RefCell::new(None) };
}

impl Client {
    /// Opens / closes the NPC windows to match `ClientState::npc` (called after every NPC state change).
    pub(crate) fn npc_windows_sync(&mut self) {
        let original = selectors::original_in(&self.client_state);

        // Menu (original look only; the flat look keeps the choices inside the dialog window).
        let has_choices = !self.client_state.follow(client_state().dialog_window().choices()).is_empty();
        let choice_open = self.interface.is_window_with_class_open(WindowClass::NpcChoice);
        if has_choices && original && !choice_open {
            self.interface.open_window(ChoiceWindow::new(client_state().dialog_window()));
        } else if (!has_choices || !original) && choice_open {
            self.interface.close_window_with_class(WindowClass::NpcChoice);
        }

        // Input box.
        let input = self.client_state.follow(client_state().npc().input()).clone();
        let input_open = self.interface.is_window_with_class_open(WindowClass::NpcInput);
        match input {
            Some(request) if !input_open => {
                self.client_state.follow_mut(client_state().dialog_window().input_text()).clear();
                self.interface.open_window(NpcInputWindow { kind: request.kind });
            }
            None if input_open => self.interface.close_window_with_class(WindowClass::NpcInput),
            _ => {}
        }

        // Cutin.
        let cutin = self
            .client_state
            .follow(client_state().npc().cutin())
            .as_ref()
            .map(|cutin| (cutin.image_name.clone(), cutin.location));
        if OPEN_CUTIN.with_borrow(|open| *open != cutin) {
            self.interface.close_window_with_class(WindowClass::NpcCutin);
            let texture = cutin.as_ref().and_then(|(name, _)| {
                self.texture_loader
                    .get_or_load(&format!("유저인터페이스\\illust\\{name}.bmp"), ImageType::Color)
                    .ok()
            });
            match (texture, &cutin) {
                (Some(texture), Some((_, location))) => {
                    let screen_width = self.client_state.follow(client_state().window_size()).width
                        / self.client_state.follow(client_state().interface_settings().scaling()).get_factor();
                    self.interface.open_window(NpcCutinWindow {
                        texture,
                        location: *location,
                        screen_width,
                    })
                }
                _ => {}
            }
            OPEN_CUTIN.with_borrow_mut(|open| *open = cutin);
        }

        // Own progress bar.
        let has_progress = self.client_state.follow(client_state().npc().progress()).is_some();
        let progress_open = self.interface.is_window_with_class_open(WindowClass::NpcProgress);
        if has_progress && !progress_open {
            self.interface.open_window(NpcProgressWindow);
        } else if !has_progress && progress_open {
            self.interface.close_window_with_class(WindowClass::NpcProgress);
        }
    }
}

/// The NPC input box (0x0142 number / 0x01D4 text).
pub struct NpcInputWindow {
    kind: NpcInputKind,
}

impl CustomWindow<ClientState> for NpcInputWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::NpcInput)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct NpcInputField;

        let text_path = client_state().dialog_window().input_text();
        let number = matches!(self.kind, NpcInputKind::Number);
        let submit = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let text = state.get(&text_path).clone();
            let event = match number {
                // rAthena clamps the number; text that is not a number sends 0 like an empty box.
                true => NpcInput::SubmitNumber {
                    value: text.trim().parse().unwrap_or(0),
                },
                false => NpcInput::SubmitText { text },
            };
            queue.queue(InputEvent::Npc(event));
        };
        let cancel = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::Npc(NpcInput::CancelInput));

        let skin_elements = fixed_layout! {
            width: INPUT_DESIGN.0,
            height: INPUT_DESIGN.1,
            scale: selectors::scale_selector(INPUT_DESIGN),
            children: (
                at(16.0, 16.0, 248.0, 22.0, skin_gauge! {
                    value: 0.0,
                    recipe: "field",
                }),
                at(22.0, 18.0, 236.0, 18.0, skin_text_box!(
                    text_path,
                    DefaultHandler::<_, _, 70>::new(text_path, submit),
                    NpcInputField,
                    false,
                    "",
                )),
                at(172.0, 50.0, 42.0, 20.0, skin_button! {
                    recipe: "ok",
                    event: submit,
                }),
                at(220.0, 50.0, 42.0, 20.0, skin_button! {
                    recipe: "cancel",
                    event: cancel,
                }),
            ),
        };

        window! {
            title: "Input",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            frame: selectors::frame(recipe::INPUT),
            title_height: selectors::sized(theme().window().title_height(), 0.0, INPUT_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, INPUT_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, INPUT_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, INPUT_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), INPUT_DESIGN.0, INPUT_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), INPUT_DESIGN.0, INPUT_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), INPUT_DESIGN.1, INPUT_DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), INPUT_DESIGN.1, INPUT_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    text_box! {
                        ghost_text: if number { "Number" } else { "Text" },
                        state: text_path,
                        input_handler: DefaultHandler::<_, _, 70>::new(text_path, submit),
                        focus_id: NpcInputField,
                    },
                    button! {
                        text: "OK",
                        event: submit,
                    },
                    button! {
                        text: "Cancel",
                        event: cancel,
                    },
                ),
            },
        }
    }
}

/// The cutin (0x01B3): `illust\<name>.bmp` 1:1 at the bottom left / middle / right of the screen (location 0/1/2);
/// 3 and 4 (middle) are drawn bottom middle.
// ponytail: the window spans the screen width at the height of the picture, so it also takes clicks next to the
// picture in that band; a per-picture window needs horizontal default positions in korangar-interface.
pub struct NpcCutinWindow {
    texture: Arc<Texture>,
    location: u8,
    /// The layout area must span the window (the screen), else the picture is placed in a 1 px wide area.
    screen_width: f32,
}

impl CustomWindow<ClientState> for NpcCutinWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::NpcCutin)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let height = self.texture.get_size().height as f32;
        let align = match self.location {
            0 => 0,
            2 => 2,
            _ => 1,
        };

        window! {
            title: "Cutin",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: WindowFrame::Custom(recipe::LOADING),
            title_height: 0.0,
            title_gap: 0.0,
            gaps: 0.0,
            border: 0.0,
            minimum_width: selectors::screen_width(theme().window().minimum_width()),
            maximum_width: selectors::screen_width(theme().window().maximum_width()),
            minimum_height: height,
            maximum_height: height,
            elements: (
                fixed_layout! {
                    width: self.screen_width,
                    height: height,
                    scale: 1.0,
                    children: (
                        // ponytail: an invisible fill over the whole window, because kg_window_tree starts a window at
                        // the first element covering its area (this frame draws none); per-window instruction ranges
                        // in the tree would remove the need.
                        at(0.0, 0.0, self.screen_width, height, SkinFill::new(Color::rgba_u8(0, 0, 0, 1))),
                        at(0.0, 0.0, self.screen_width, height, SkinPicture { texture: self.texture, align }),
                    ),
                },
            ),
        }
    }
}

/// The own-character progress bar (0x02F0 `progressbar`): a bar in the packet colour filling over the given seconds.
// ponytail: drawn as a small window just above the screen centre (the character), not attached to the entity; the
// 0x09D1 bars over other units are not drawn.
pub struct NpcProgressWindow;

impl CustomWindow<ClientState> for NpcProgressWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::NpcProgress)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let fill_width = ComputedSelector::new_default(|state: &ClientState| {
            client_state().npc().progress().follow_safe(state).as_ref().map_or(0.0, |p| p.fraction())
        });
        let fill_color = ComputedSelector::new_default(|state: &ClientState| {
            client_state().npc().progress().follow_safe(state).as_ref().map_or(Color::TRANSPARENT, |p| {
                Color::rgb_u8((p.color >> 16) as u8, (p.color >> 8) as u8, p.color as u8)
            })
        });

        window! {
            title: "Progress",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: WindowFrame::Custom(recipe::LOADING),
            title_height: 0.0,
            title_gap: 0.0,
            gaps: 0.0,
            border: 0.0,
            minimum_width: selectors::sized(theme().window().minimum_width(), PROGRESS_DESIGN.0, PROGRESS_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), PROGRESS_DESIGN.0, PROGRESS_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), PROGRESS_DESIGN.1, PROGRESS_DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), PROGRESS_DESIGN.1, PROGRESS_DESIGN),
            elements: (
                fixed_layout! {
                    width: PROGRESS_DESIGN.0,
                    height: PROGRESS_DESIGN.1,
                    scale: selectors::scale_selector(PROGRESS_DESIGN),
                    children: (
                        at(0.0, 0.0, PROGRESS_DESIGN.0, PROGRESS_DESIGN.1, SkinFill::new(Color::rgb_u8(16, 16, 16))),
                        at(1.0, 1.0, PROGRESS_DESIGN.0 - 2.0, PROGRESS_DESIGN.1 - 2.0, SkinFill::new(Color::rgb_u8(255, 255, 255))),
                        at(1.0, 1.0, PROGRESS_DESIGN.0 - 2.0, PROGRESS_DESIGN.1 - 2.0, ProgressFill { fraction: fill_width, color: fill_color }),
                    ),
                },
            ),
        }
    }
}

/// The filled part of the progress bar: `fraction` of the area from the left.
struct ProgressFill<A, B> {
    fraction: A,
    color: B,
}

impl<A, B> korangar_interface::element::Element<ClientState> for ProgressFill<A, B>
where
    A: rust_state::Selector<ClientState, f32>,
    B: rust_state::Selector<ClientState, Color>,
{
    type LayoutInfo = korangar_interface::element::BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        _: korangar_interface::element::store::ElementStoreMut,
        resolvers: &mut dyn korangar_interface::layout::Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        korangar_interface::layout::with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            korangar_interface::element::BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: korangar_interface::element::store::ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut korangar_interface::layout::WindowLayout<'a, ClientState>,
    ) {
        let area = korangar_interface::layout::area::Area {
            width: (layout_info.area.width * state.get(&self.fraction).clamp(0.0, 1.0)).round(),
            ..layout_info.area
        };
        layout.add_rectangle(
            area,
            crate::graphics::CornerDiameter::uniform(0.0),
            *state.get(&self.color),
            Color::TRANSPARENT,
            crate::graphics::ShadowPadding::uniform(0.0),
        );
    }
}
