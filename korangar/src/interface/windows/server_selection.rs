use std::cmp::Ordering;

use korangar_components::skin_button;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, DefaultLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::MouseButton;
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use ragnarok_packets::{CharacterServerInformation, CharacterServerInformationPathExt};
use rust_state::{Path, PathExt, State};

use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::skin::components::PageState;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, strings};
use crate::interface::windows::WindowClass;
use crate::renderer::LayoutExt;
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// The design size of the service select window (`UISelectServerWnd`).
const DESIGN: Design = (280.0, 200.0);

pub struct ServerSelectionWindow<P> {
    path: P,
}

impl<P> ServerSelectionWindow<P> {
    pub fn new(path: P) -> Self {
        Self { path }
    }
}

impl<P> CustomWindow<ClientState> for ServerSelectionWindow<P>
where
    P: Path<ClientState, Vec<CharacterServerInformation>>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::SelectServer)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;
        use rust_state::{ManuallyAssertExt, VecIndexExt};

        struct ServerWrapper<P> {
            path: P,
            item_boxes: Vec<Box<dyn Element<ClientState, LayoutInfo = DefaultLayoutInfo<ClientState>>>>,
        }

        impl<P> ServerWrapper<P>
        where
            P: Path<ClientState, Vec<CharacterServerInformation>>,
        {
            fn new(path: P) -> Self {
                Self {
                    path,
                    item_boxes: Vec::new(),
                }
            }

            fn correct_element_size(&mut self, state: &State<ClientState>) {
                let character_server_information = state.get(&self.path);

                match self.item_boxes.len().cmp(&character_server_information.len()) {
                    Ordering::Greater => {
                        // Delete excess elements.
                        self.item_boxes.truncate(character_server_information.len());
                    }
                    Ordering::Less => {
                        // Add new elements.
                        for index in self.item_boxes.len()..character_server_information.len() {
                            let path = self.path.index(index).manually_asserted();
                            self.item_boxes.push(Box::new(button! {
                                text: self.path.index(index).manually_asserted().server_name(),
                                event: move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                                    let character_server_information = state.get(&path).clone();
                                    queue.queue(InputEvent::SelectServer { character_server_information });
                                },
                            }));
                        }
                    }
                    Ordering::Equal => {}
                }
            }
        }

        impl<P> Element<ClientState> for ServerWrapper<P>
        where
            P: Path<ClientState, Vec<CharacterServerInformation>>,
        {
            type LayoutInfo = Vec<DefaultLayoutInfo<ClientState>>;

            fn create_layout_info(
                &mut self,
                state: &State<ClientState>,
                mut store: ElementStoreMut,
                resolvers: &mut dyn Resolvers<ClientState>,
            ) -> Self::LayoutInfo {
                with_single_resolver(resolvers, |resolver| {
                    self.correct_element_size(state);

                    let (_area, layout_info) = resolver.with_derived(2.0, 4.0, |resolver| {
                        self.item_boxes
                            .iter_mut()
                            .enumerate()
                            .map(|(index, item_box)| item_box.create_layout_info(state, store.child_store(index as u64), resolver))
                            .collect()
                    });

                    layout_info
                })
            }

            fn lay_out<'a>(
                &'a self,
                state: &'a State<ClientState>,
                store: ElementStore<'a>,
                layout_info: &'a Self::LayoutInfo,
                layout: &mut WindowLayout<'a, ClientState>,
            ) {
                layout.with_layer(|layout| {
                    for (index, item_box) in self.item_boxes.iter().enumerate() {
                        item_box.lay_out(state, store.child_store(index as u64), &layout_info[index], layout);
                    }
                });
            }
        }

        // The original service select window (UISelectServerWnd, 280x200): the servers as a list in the white area,
        // OK and Cancel in the button band. The y positions are below the title strip (17 design pixels).
        let selected = PageState::default();
        let servers_path = self.path;
        let confirm = {
            move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                if let Some(server) = state.get(&servers_path).get(selected.get()).cloned() {
                    queue.queue(InputEvent::SelectServer {
                        character_server_information: server,
                    });
                }
            }
        };
        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - 17.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(13.0, 5.0, 256.0, 145.0, SkinServerList::new(self.path, selected)),
                at(190.0, 159.0, 42.0, 20.0, skin_button! {
                    recipe: "ok",
                    event: confirm,
                }),
                at(235.0, 159.0, 42.0, 20.0, skin_button! {
                    recipe: "cancel",
                    event: InputEvent::CancelServerSelection,
                }),
            ),
        };

        window! {
            title: strings::title("Select Service:", |state| client_state().localization().server_selection_window_title().follow_safe(state).clone()),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            frame: selectors::frame(recipe::DIALOG),
            title_height: selectors::sized(theme().window().title_height(), 17.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(450.0, DESIGN.0, DESIGN),
            maximum_width: selectors::sized(450.0, DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    ServerWrapper::new(self.path),
                ),
            },
        }
    }
}

/// The server list of the original service select window: one line per server, the hovered line is highlighted and
/// the clicked one stays selected (the OK button connects to it).
struct SkinServerList<P> {
    path: P,
    selected: PageState,
    handlers: Vec<Box<dyn ClickHandler<ClientState>>>,
}

impl<P> SkinServerList<P> {
    fn new(path: P, selected: PageState) -> Self {
        Self {
            path,
            selected,
            handlers: Vec::new(),
        }
    }
}

struct SelectRow {
    selected: PageState,
    index: usize,
}

impl ClickHandler<ClientState> for SelectRow {
    fn handle_click(&self, _: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        self.selected.set(self.index);
    }
}

impl<P> Element<ClientState> for SkinServerList<P>
where
    P: Path<ClientState, Vec<CharacterServerInformation>>,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        let count = state.get(&self.path).len();
        self.handlers.truncate(count);
        for index in self.handlers.len()..count {
            self.handlers.push(Box::new(SelectRow {
                selected: self.selected,
                index,
            }));
        }

        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let scale = current_fixed_scale();
        let row_height = 15.0 * scale;
        let area = layout_info.area;

        layout.add_rectangle(
            area,
            CornerDiameter::uniform(0.0),
            Color::rgb_u8(247, 247, 247),
            Color::TRANSPARENT,
            ShadowPadding::uniform(0.0),
        );
        for (index, server) in state.get(&self.path).iter().enumerate() {
            let row = Area {
                left: area.left,
                top: area.top + index as f32 * row_height,
                width: area.width,
                height: row_height,
            };
            if row.top + row.height > area.top + area.height {
                break;
            }

            let hovered = row.check().run(layout);
            if hovered {
                layout.register_click_handler(MouseButton::Left, &*self.handlers[index]);
            }
            if hovered || self.selected.get() == index {
                let color = match self.selected.get() == index {
                    true => Color::rgb_u8(206, 222, 255),
                    false => Color::rgb_u8(206, 222, 255),
                };
                layout.add_rectangle(
                    row,
                    CornerDiameter::uniform(0.0),
                    color,
                    Color::TRANSPARENT,
                    ShadowPadding::uniform(0.0),
                );
            }

            layout.add_bitmap_text(
                Area {
                    height: 12.0 * scale,
                    ..row
                },
                "Smooth",
                Color::rgb_u8(0, 181, 8),
                HorizontalAlignment::Left {
                    offset: 3.0 * scale,
                    border: 0.0,
                },
                9,
                false,
                scale,
            );
            layout.add_bitmap_text(
                Area {
                    height: 12.0 * scale,
                    ..row
                },
                &server.server_name,
                Color::BLACK,
                HorizontalAlignment::Left {
                    offset: 38.0 * scale,
                    border: 0.0,
                },
                9,
                false,
                scale,
            );
        }
    }
}
