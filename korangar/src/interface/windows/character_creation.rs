use korangar_components::{skin_button, skin_character_preview, skin_scroll, skin_text};
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, PathExt, State};

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::PageState;
use crate::interface::skin::preview::{DORAM_JOB, PreviewKey};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{FrontEndStatePathExt, recipe, selectors, skin_text_box, strings};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const MINIMUM_NAME_LENGTH: usize = 4;
const MAXIMUM_NAME_LENGTH: usize = 24;

/// The design size of the character creation (`make_character_ver2/bg_makebg.bmp`).
const DESIGN: Design = (794.0, 422.0);
/// Hair styles per race (1 based) and the number of visible rows of the four column hair grid.
const DORAM_STYLES: usize = 6;
const HAIR_COLUMNS: usize = 4;
const HAIR_ROWS: usize = 6;
const COLOR_RECIPES: [&str; 9] = [
    "color1", "color2", "color3", "color4", "color5", "color6", "color7", "color8", "color9",
];

/// The hair style of every cell of the grid, read off the original client by template matching the cells of
/// login-char-09 against the `img_hairstyle01..23` bitmaps (mean difference 2 to 3 per cell): human cells show the
/// styles in this order, the last cell (0) is the blank art. Doram cells show the styles 1 to 6 in order and the rest of
/// the grid stays empty.
const HUMAN_ORDER: [usize; HAIR_COLUMNS * HAIR_ROWS] = [2, 1, 6, 5, 4, 7, 3, 8, 9, 10, 12, 11, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 0];

/// What a grid cell holds: `Some(style)` (0 = the blank art), `None` for an empty cell.
fn cell_style(doram: bool, cell: usize) -> Option<usize> {
    match doram {
        true => (cell < DORAM_STYLES).then_some(cell + 1),
        false => HUMAN_ORDER.get(cell).copied(),
    }
}

/// The style the first cell selects (the default after choosing a race).
fn default_style(doram: bool) -> usize {
    cell_style(doram, 0).unwrap_or(1)
}

/// The skin texture of a hair style button: `hair_<h|d><m|f>_<style>`.
fn hair_icon(female: bool, doram: bool, style: usize) -> String {
    format!("hair_{}{}_{:02}", if doram { 'd' } else { 'h' }, if female { 'f' } else { 'm' }, style)
}

pub struct CharacterCreationWindow<A> {
    character_name_path: A,
    slot: usize,
}

impl<A> CharacterCreationWindow<A> {
    pub fn new(character_name_path: A, slot: usize) -> Self {
        Self { character_name_path, slot }
    }
}

impl<A> CustomWindow<ClientState> for CharacterCreationWindow<A>
where
    A: Path<ClientState, String>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::CharacterCreation)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct CharacterName;

        let front_end = client_state().front_end();
        let female_path = front_end.create_female();
        let doram_path = front_end.create_doram();
        let style_path = front_end.create_hair_style();
        let color_path = front_end.create_hair_color();
        let name_path = self.character_name_path;
        let slot = self.slot;

        let disabled = ComputedSelector::new_default(move |state: &ClientState| name_path.follow_safe(state).len() < MINIMUM_NAME_LENGTH);

        // A short name is answered with a message box by the event handler (as the original client does).
        let create_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let name = state.get(&name_path).clone();
            queue.queue(InputEvent::CreateCharacter {
                slot,
                name,
                female: *state.get(&female_path),
                doram: *state.get(&doram_path),
                hair_style: *state.get(&style_path) as u16,
                hair_color: *state.get(&color_path) as u16,
            });
        };

        // The first visible row of the hair grid (the scroll bar moves it).
        let hair_row = PageState::default();
        // The facing of the big preview (the two turn buttons step through the eight directions).
        let direction = PageState::default();
        let race_action = move |doram: bool| {
            move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| {
                state.update_value(doram_path, doram);
                state.update_value(style_path, default_style(doram));
                hair_row.set(0);
            }
        };
        let sex_action =
            move |female: bool| move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| state.update_value(female_path, female);

        let hair_cells = std::array::from_fn::<_, { HAIR_COLUMNS * HAIR_ROWS }, _>(|cell| {
            let style_of = move |state: &ClientState| cell_style(*doram_path.follow_safe(state), hair_row.get() * HAIR_COLUMNS + cell);
            at(
                606.0 + 38.0 * (cell % HAIR_COLUMNS) as f32,
                60.0 + 37.0 * (cell / HAIR_COLUMNS) as f32,
                36.0,
                37.0,
                skin_button! {
                    recipe: "hair",
                    icon: ComputedSelector::new_default(move |state: &ClientState| match style_of(state) {
                        Some(0) => "hair_none".to_owned(),
                        Some(style) => hair_icon(*female_path.follow_safe(state), *doram_path.follow_safe(state), style),
                        None => String::new(),
                    }),
                    selected: ComputedSelector::new_default(move |state: &ClientState| {
                        matches!(style_of(state), Some(style) if style != 0 && style == *style_path.follow_safe(state))
                    }),
                    event: move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| {
                        let doram = *state.get(&doram_path);
                        if let Some(style) = cell_style(doram, hair_row.get() * HAIR_COLUMNS + cell).filter(|style| *style != 0) {
                            state.update_value(style_path, style);
                        }
                    },
                },
            )
        });

        let color_cells = std::array::from_fn::<_, 9, _>(|index| {
            at(
                619.0 + 28.0 * (index % 5) as f32,
                306.0 + 25.0 * (index / 5) as f32,
                22.0,
                22.0,
                skin_button! {
                    recipe: COLOR_RECIPES[index],
                    selected: ComputedSelector::new_default(move |state: &ClientState| *color_path.follow_safe(state) == index),
                    event: move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| state.update_value(color_path, index),
                },
            )
        });

        let race_line = |key: &'static str, line: usize| {
            skin_text! {
                text: strings::wrapped_text(key, 40, line),
                font_size: 8.3,
            }
        };

        let skin_elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(45.0, 16.0, 220.0, 16.0, skin_text! {
                    text: strings::text("make.title"),
                    color: Color::rgb_u8(90, 90, 90),
                    font_size: 9.3,
                }),
                at(21.0, 36.0, 364.0, 166.0, skin_button! {
                    recipe: "race_human",
                    selected: ComputedSelector::new_default(move |state: &ClientState| !*doram_path.follow_safe(state)),
                    event: race_action(false),
                }),
                at(21.0, 202.0, 364.0, 166.0, skin_button! {
                    recipe: "race_doram",
                    selected: doram_path,
                    event: race_action(true),
                }),
                at(437.0, 59.0, 63.0, 25.0, skin_button! {
                    recipe: "male",
                    selected: ComputedSelector::new_default(move |state: &ClientState| !*female_path.follow_safe(state)),
                    event: sex_action(false),
                }),
                at(500.0, 59.0, 62.0, 25.0, skin_button! {
                    recipe: "female",
                    selected: female_path,
                    event: sex_action(true),
                }),
                at(51.0, 80.0, 60.0, 95.0, skin_character_preview! {
                    key: ComputedSelector::new_default(|_: &ClientState| Some(PreviewKey { motion: 1, ..PreviewKey::new(0, false, 2, 0, 9) })),
                    foot_margin: -1.0,
                }),
                at(51.0, 251.0, 60.0, 95.0, skin_character_preview! {
                    key: ComputedSelector::new_default(|_: &ClientState| Some(PreviewKey::new(DORAM_JOB, false, 1, 0, 1))),
                    foot_margin: 4.0,
                }),
                at(451.0, 112.0, 98.0, 125.0, skin_character_preview! {
                    key: ComputedSelector::new_default(move |state: &ClientState| {
                        let doram = *doram_path.follow_safe(state);
                        let style = *style_path.follow_safe(state);
                        // The character packet carries the hair style as the sprite lookup index.
                        Some(PreviewKey::new(
                            if doram { DORAM_JOB } else { 0 },
                            *female_path.follow_safe(state),
                            style,
                            *color_path.follow_safe(state),
                            direction.get() as u8,
                        ))
                    }),
                    foot_margin: 9.0,
                }),
                at(426.0, 176.0, 22.0, 23.0, skin_button! {
                    recipe: "leftturn",
                    event: move |_: &State<ClientState>, _: &mut EventQueue<ClientState>| direction.set((direction.get() + 1) % 8),
                }),
                at(550.0, 176.0, 22.0, 23.0, skin_button! {
                    recipe: "rightturn",
                    event: move |_: &State<ClientState>, _: &mut EventQueue<ClientState>| direction.set((direction.get() + 7) % 8),
                }),
                at(610.0, 46.0, 120.0, 14.0, skin_text! {
                    text: strings::text("make.hair_style"),
                    font_size: 7.3,
                    color: Color::rgb_u8(66, 66, 66),
                }),
                at(610.0, 287.0, 120.0, 14.0, skin_text! {
                    text: strings::text("make.hair_color"),
                    font_size: 7.3,
                    color: Color::rgb_u8(66, 66, 66),
                }),
                at(57.0, 58.0, 60.0, 14.0, skin_text! {
                    text: strings::text("make.human"),
                    font_size: 8.6,
                    color: Color::WHITE,
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                }),
                at(57.0, 224.0, 60.0, 14.0, skin_text! {
                    text: strings::text("make.doram"),
                    font_size: 8.6,
                    color: Color::WHITE,
                    horizontal_alignment: HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                }),
                // The card texts wrap by characters (40 per line) with a 20 pixel line pitch, as in the original.
                at(134.0, 58.0, 245.0, 14.0, race_line("make.human_text", 0)),
                at(134.0, 78.0, 245.0, 14.0, race_line("make.human_text", 1)),
                at(134.0, 98.0, 245.0, 14.0, race_line("make.human_text", 2)),
                at(134.0, 224.0, 245.0, 14.0, race_line("make.doram_text", 0)),
                at(134.0, 244.0, 245.0, 14.0, race_line("make.doram_text", 1)),
                hair_cells,
                at(761.0, 60.0, 11.0, 190.0, skin_scroll! {
                    recipe: "light",
                    offset: hair_row,
                    rows: HAIR_ROWS,
                    visible: HAIR_ROWS,
                }),
                color_cells,
                at(426.0, 271.0, 148.0, 20.0, skin_text_box!(
                    name_path,
                    DefaultHandler::<_, _, MAXIMUM_NAME_LENGTH>::new(name_path, create_action),
                    CharacterName,
                    false,
                    "",
                )),
                at(25.0, 379.0, 152.0, 27.0, skin_button! {
                    // Original Return and Create share art but have distinct integer text origins.
                    recipe: "make_return",
                    text: strings::text("make.return"),
                    text_size: 10.4,
                    event: InputEvent::CloseTopWindow,
                }),
                at(615.0, 379.0, 152.0, 27.0, skin_button! {
                    recipe: "make",
                    text: strings::text("make.create"),
                    text_size: 10.4,
                    event: create_action,
                }),
                at(768.0, 9.0, 17.0, 16.0, skin_button! {
                    recipe: "make_close",
                    event: InputEvent::CloseTopWindow,
                }),
            ),
        };

        window! {
            title: client_state().localization().create_character_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::Menu,
            closable: true,
            frame: selectors::frame(recipe::MAKE),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), DESIGN.1, DESIGN),
            // The first layout of a centered window uses this height.
            maximum_height: selectors::sized(theme().window().maximum_height(), DESIGN.1, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    text_box! {
                        ghost_text: client_state().localization().character_name_text(),
                        state: name_path,
                        input_handler: DefaultHandler::<_, _, MAXIMUM_NAME_LENGTH>::new(name_path, create_action),
                        focus_id: CharacterName,
                        overflow_behavior: OverflowBehavior::Shrink,
                    },
                    button! {
                        text: client_state().localization().create_character_button_text(),
                        disabled,
                        disabled_tooltip: client_state().localization().create_character_button_tooltip(),
                        event: create_action,
                    },
                ),
            },
        }
    }
}
