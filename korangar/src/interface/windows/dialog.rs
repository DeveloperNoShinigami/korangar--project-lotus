use std::cell::UnsafeCell;

use korangar_components::{skin_button, skin_scroll, skin_text};
use korangar_interface::element::store::ElementStoreMut;
use korangar_interface::element::{Element, ElementBox, ErasedElement, StateElement};
use korangar_interface::layout::{Resolvers, with_single_resolver};
use korangar_interface::prelude::ComputedSelector;
use korangar_interface::window::{CustomWindow, Window};
use ragnarok_packets::EntityId;
use rust_state::{Path, PathExt, RustState, State};

use super::WindowClass;
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{PageState, SkinFill};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// R7 (npc-economy.md nn-04): `UISayDialogWnd` 280x180, white rounded box with a 1 px grey border.
const DIALOG_DESIGN: Design = (280.0, 180.0);
/// R7 (nn-04): `UIChooseWnd` 280x120 (the visible box is 116 px), 200 px below the dialog.
const CHOICE_DESIGN: Design = (280.0, 120.0);
/// Text lines visible in the dialog panel (140 px panel, 18 px pitch).
const DIALOG_LINES: usize = 7;
/// Rows visible in the choice list (65 px panel, 17 px rows).
const CHOICE_ROWS: usize = 4;
/// Text panel `#f7f7f7` of both windows.
const PANEL: Color = Color::rgb_u8(247, 247, 247);
/// Selected choice row (nn-04).
const SELECTED: Color = Color::rgb_u8(206, 222, 255);
/// Start colour of the dialog text: `UITextViewer::OnDraw` sets its colour to 0x000000 before the first line (0x55D770).
const VIEWER_TEXT: Color = Color::BLACK;
/// Start colour of the menu rows: `UIListBox::OnDraw` starts at the list box text colour `[+0xC8]` (read at 0x559B31),
/// which the `UIListBox` constructor sets to 0x000000 (0x53E98F); `UIChooseWnd::OnCreate` (0x583560) never changes it.
const LIST_TEXT: Color = Color::BLACK;
/// Width in design pixels the dialog text wraps at (panel 9..269, text from x 13).
const WRAP_PIXELS: u32 = 252;

/// A small wrapper struct that serves two purposes:
/// - Making the elements nicer to construct by putting the [`UnsafeCell::new`]
///   and [`Box::new`] behind a function call.
/// - Storing information about which elements are next / choice buttons since we
///   need to be able to remove those individually.
#[derive(RustState, StateElement)]
pub struct DialogElement {
    /// Stores the UI element.
    // TODO: Unfortunately this has to be an unsafe cell as of now. Ideally this can be changed
    // later.
    #[hidden_element]
    element: UnsafeCell<ElementBox<ClientState>>,
    is_next_button: bool,
    is_choice_button: bool,
}

impl DialogElement {
    /// Creates a new dialog element.
    #[inline(always)]
    fn new<E>(element: E, is_next_button: bool, is_choice_button: bool) -> Self
    where
        E: Element<ClientState> + 'static,
    {
        Self {
            element: UnsafeCell::new(ErasedElement::new(element)),
            is_next_button,
            is_choice_button,
        }
    }
}

/// Internal state of the dialog window.
#[derive(RustState, StateElement)]
pub struct DialogWindowState {
    /// All current dialog elements (flat look).
    elements: Vec<DialogElement>,
    /// The entity id of the NPC the player is talking to.
    npc_id: EntityId,
    /// Whether or not the elements should be cleared the next time
    /// [`start`](Self::start) is called.
    clear_next: bool,
    /// The dialog text as wrapped lines, with their `^RRGGBB` colour codes (original look).
    #[hidden_element]
    pub lines: Vec<String>,
    /// The open menu (0x00B7); empty when no menu is open. The original shows it in its own window.
    #[hidden_element]
    pub choices: Vec<String>,
    /// Highlighted row of the menu.
    pub selected: usize,
    /// The dialog shows "next" (0x00B5).
    pub has_next: bool,
    /// The dialog shows "close" (0x00B6).
    pub has_close: bool,
    /// Text typed into the NPC input box (0x0142 / 0x01D4).
    #[hidden_element]
    pub input_text: String,
}

/// `line` drawn in the colour the lines before it end in (their last `^RRGGBB` code, black when there is none): the
/// original `UITextViewer::OnDraw` (0x55D700) and `UIListBox::OnDraw` (0x559AB0) keep one colour across the rows they
/// draw, so a colour run continues on the next line until the next code.
fn carry_color(before: &[String], line: &str) -> String {
    use crate::interface::skin::bitmap_font::color_code;

    let code = before
        .iter()
        .flat_map(|text| {
            text.char_indices()
                .filter_map(move |(index, _)| color_code(&text[index..]).map(|_| &text[index..index + 7]))
        })
        .last();
    match code {
        Some(code) => format!("{code}{line}"),
        None => line.to_owned(),
    }
}

/// Wraps `text` at `max` design pixels of the 9 px original font (unknown glyphs count 6 px, colour codes 0 px).
fn wrap_pixels(text: &str, max: u32) -> Vec<String> {
    use crate::interface::skin::bitmap_font::{colored_chars, glyph};

    let width = |text: &str| -> u32 {
        colored_chars(text, Color::BLACK)
            .into_iter()
            .map(|(c, _)| glyph(c, 9, false).map_or(6, |g| g.advance as u32))
            .sum()
    };
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if width(line) + width(" ") + width(word) <= max => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

impl DialogWindowState {
    /// Initialize the dialog. This is important so we have the correct entity
    /// id when sending packets to the server.
    pub fn initialize(&mut self, npc_id: EntityId) -> &mut Self {
        self.npc_id = npc_id;
        self
    }

    /// The NPC of the dialog (mode message 0x28 closes it with 0x0146 / answers its menu with -1).
    pub fn npc_id(&self) -> EntityId {
        self.npc_id
    }

    fn clear_if_needed(&mut self) {
        if self.clear_next {
            self.elements.clear();
            self.lines.clear();
            self.has_next = false;
            self.has_close = false;
            self.clear_next = false;
        }
    }

    /// Add text to the dialog.
    pub fn add_text(&mut self, text: String) {
        use korangar_interface::prelude::*;

        self.clear_if_needed();
        // Text after a menu means the menu was answered (also when a tool answered it without the window).
        self.clear_choices();
        self.lines.extend(wrap_pixels(&text, WRAP_PIXELS));

        self.elements.push(DialogElement::new(
            text! {
                text: text,
            },
            false,
            false,
        ));
    }

    /// Add add next button to the dialog.
    ///
    /// This also sets the internal state to clear the dialog the next time
    /// [`start`](Self::start) is called.
    pub fn add_next_button(&mut self) {
        use korangar_interface::prelude::*;

        let npc_id = self.npc_id;

        self.elements.push(DialogElement::new(
            button! {
                text: client_state().localization().next_button_text(),
                event: move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                    queue.queue(InputEvent::NextDialog { npc_id });
                },
            },
            true,
            false,
        ));

        self.has_next = true;
        self.clear_next = true;
    }

    /// Add a close button to the dialog.
    ///
    /// This also removes any existing "Next"-buttons.
    ///
    /// I am unsure why that's the behavior of the official client.
    pub fn add_close_button(&mut self) {
        use korangar_interface::prelude::*;

        self.elements.retain(|element| !element.is_next_button);
        self.has_next = false;
        self.has_close = true;

        let npc_id = self.npc_id;

        self.elements.push(DialogElement::new(
            button! {
                text: client_state().localization().close_button_text(),
                event: move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                    queue.queue(InputEvent::CloseDialog { npc_id });
                },
            },
            false,
            false,
        ));
    }

    /// Add multiple buttons, one for each choice.
    ///
    /// #314: a menu replaces the previous menu (it never appends). It also removes any existing "Next"-buttons.
    /// The page text stays visible above the menu (nn-04) until the next text arrives (`clear_next` is kept).
    pub fn add_choice_buttons(&mut self, choices: Vec<String>) {
        use korangar_interface::prelude::*;

        self.elements.retain(|element| !element.is_next_button && !element.is_choice_button);
        self.has_next = false;
        self.selected = 0;
        self.choices = choices.clone();

        let npc_id = self.npc_id;

        choices.into_iter().enumerate().for_each(|(index, text)| {
            self.elements.push(DialogElement::new(
                button! {
                    text: text,
                    event: move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                        queue.queue(InputEvent::ChooseDialogOption { npc_id, option: index as i8 + 1 });
                    },
                },
                false,
                true,
            ))
        });
    }

    /// Clears the open menu (after a choice was sent).
    pub fn clear_choices(&mut self) {
        self.choices.clear();
        self.elements.retain(|element| !element.is_choice_button);
    }

    /// End the dialog.
    ///
    /// This has no side effects.
    pub fn end(&mut self) {
        self.elements.clear();
        self.lines.clear();
        self.choices.clear();
        self.has_next = false;
        self.has_close = false;
        self.clear_next = false;
    }
}

impl Default for DialogWindowState {
    fn default() -> Self {
        Self {
            elements: Default::default(),
            // Arguably not very clean but avoids using an Option.
            npc_id: EntityId(0),
            clear_next: false,
            lines: Vec::new(),
            choices: Vec::new(),
            selected: 0,
            has_next: false,
            has_close: false,
            input_text: String::new(),
        }
    }
}

/// Wrapper struct for collecting all [`DialogElement::element`]s into a single
/// element.
struct InnerElement<A> {
    dialog_elements_path: A,
}

impl<A> Element<ClientState> for InnerElement<A>
where
    A: Path<ClientState, Vec<DialogElement>>,
{
    type LayoutInfo = ();

    fn create_layout_info(&mut self, state: &State<ClientState>, mut store: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) {
        with_single_resolver(resolvers, |resolver| {
            state
                .get(&self.dialog_elements_path)
                .iter()
                .enumerate()
                .for_each(|(index, dialog_element)| {
                    // We only create this mutable reference for the lifetime of this scope, and
                    // since nothing is captured from the element this is safe.
                    let element = unsafe { &mut *dialog_element.element.get() };

                    element.create_layout_info(state, store.child_store(index as u64), resolver)
                });
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        store: korangar_interface::element::store::ElementStore<'a>,
        _: &'a Self::LayoutInfo,
        layout: &mut korangar_interface::layout::WindowLayout<'a, ClientState>,
    ) {
        state
            .get(&self.dialog_elements_path)
            .iter()
            .enumerate()
            .for_each(|(index, dialog_element)| {
                // There are no mutable references at this point in time and the immutable
                // reference will be dropped after the interface is rendered, making this safe.
                let element = unsafe { &*dialog_element.element.get() };

                element.lay_out(state, store.child_store(index as u64), &(), layout)
            });
    }
}

/// A window representing a dialog with an NPC.
pub struct DialogWindow<A> {
    /// Path to the [`DialogWindowState`].
    window_state_path: A,
}

impl<A> DialogWindow<A> {
    /// Creates a new dialog window.
    ///
    /// This does not modify the [`DialogWindowState`].
    pub fn new(window_state_path: A) -> Self {
        Self { window_state_path }
    }
}

/// Line `line` of the last [`DIALOG_LINES`] dialog lines.
// ponytail: shows the newest page; the original scrolls back with a scroll bar.
fn dialog_line<A>(path: A, line: usize) -> impl rust_state::Selector<ClientState, String>
where
    A: Path<ClientState, DialogWindowState>,
{
    ComputedSelector::new_default(move |state: &ClientState| {
        let lines = &path.lines().follow_safe(state);
        let first = lines.len().saturating_sub(DIALOG_LINES);
        // The original also scans the lines above the view (0x55D7A0), so their colour carries into the first visible line.
        lines
            .get(first + line)
            .map(|text| carry_color(&lines[..first + line], text))
            .unwrap_or_default()
    })
}

impl<A> CustomWindow<ClientState> for DialogWindow<A>
where
    A: Path<ClientState, DialogWindowState>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Dialog)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let path = self.window_state_path;
        let line = |index: usize| at(12.0, 11.0 + 18.0 * index as f32, 252.0, 16.0, skin_text! { text: dialog_line(path, index), color: VIEWER_TEXT, font_size: 8.3 });
        let button_recipe = ComputedSelector::new_default(move |state: &ClientState| -> &'static str {
            let dialog = path.follow_safe(state);
            match (dialog.has_next, dialog.has_close) {
                (true, _) => "next",
                (false, true) => "close",
                _ => "none",
            }
        });
        let button_hidden = ComputedSelector::new_default(move |state: &ClientState| {
            let dialog = path.follow_safe(state);
            !dialog.has_next && !dialog.has_close
        });
        let button_event = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let npc_id = *state.get(&path.npc_id());
            match *state.get(&path.has_next()) {
                true => queue.queue(InputEvent::NextDialog { npc_id }),
                false => queue.queue(InputEvent::CloseDialog { npc_id }),
            }
        };

        // R7 (nn-04, box-relative): text panel #f7f7f7 at (9,9) 260x140, text from x 12 (ink 4 px into the panel, 8 px below its top, nn-01) with an 18 px pitch, the
        // next/close button 42x20 in the bottom right corner.
        let skin_elements = fixed_layout! {
            width: DIALOG_DESIGN.0,
            height: DIALOG_DESIGN.1,
            scale: selectors::scale_selector(DIALOG_DESIGN),
            children: (
                at(9.0, 9.0, 260.0, 140.0, SkinFill::new(PANEL)),
                line(0),
                line(1),
                line(2),
                line(3),
                line(4),
                line(5),
                line(6),
                at(232.0, 155.0, 42.0, 20.0, skin_button! {
                    recipe: button_recipe,
                    disabled: button_hidden,
                    event: button_event,
                }),
            ),
        };

        window! {
            title: client_state().localization().dialog_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            frame: selectors::frame(recipe::INPUT),
            title_height: selectors::sized(theme().window().title_height(), 0.0, DIALOG_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DIALOG_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DIALOG_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DIALOG_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DIALOG_DESIGN.0, DIALOG_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DIALOG_DESIGN.0, DIALOG_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), DIALOG_DESIGN.1, DIALOG_DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), DIALOG_DESIGN.1, DIALOG_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    InnerElement {
                        dialog_elements_path: path.elements(),
                    },
                ),
            },
        }
    }
}

/// The NPC menu in the original look (`UIChooseWnd`): the choices of [`DialogWindowState::choices`], a click
/// highlights a row, OK sends it, cancel sends 255 (ends the script). Only opened in the original skin; the flat
/// look keeps the choice buttons inside the dialog window.
pub struct ChoiceWindow<A> {
    window_state_path: A,
}

impl<A> ChoiceWindow<A> {
    pub fn new(window_state_path: A) -> Self {
        Self { window_state_path }
    }
}

impl<A> CustomWindow<ClientState> for ChoiceWindow<A>
where
    A: Path<ClientState, DialogWindowState>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::NpcChoice)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let path = self.window_state_path;
        let offset = PageState::default();
        let row = move |index: usize| {
            let top = 25.0 + 17.0 * index as f32;
            let highlight = ComputedSelector::new_default(move |state: &ClientState| match *path.selected().follow_safe(state) == offset.get() + index {
                true if offset.get() + index < path.choices().follow_safe(state).len() => SELECTED,
                _ => Color::TRANSPARENT,
            });
            let text = ComputedSelector::new_default(move |state: &ClientState| {
                // The list colour starts black at the first visible row (0x559B3C) and carries down.
                let choices = path.choices().follow_safe(state);
                let first = offset.get().min(choices.len());
                choices
                    .get(offset.get() + index)
                    .map(|text| carry_color(&choices[first..offset.get() + index], text))
                    .unwrap_or_default()
            });
            (
                at(11.0, top, 256.0, 16.0, SkinFill::new(highlight)),
                at(14.0, top, 250.0, 16.0, skin_text! { text: text, color: LIST_TEXT, font_size: 8.3 }),
                at(11.0, top, 256.0, 16.0, skin_button! {
                    recipe: "none",
                    event: move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| {
                        if offset.get() + index < state.get(&path.choices()).len() {
                            state.update_value(path.selected(), offset.get() + index);
                        }
                    },
                }),
            )
        };
        let choose = move |cancel: bool| {
            move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                let npc_id = *state.get(&path.npc_id());
                let option = match cancel {
                    true => -1,
                    false => *state.get(&path.selected()) as i8 + 1,
                };
                if state.get(&path.choices()).is_empty() {
                    return;
                }
                state.update_value_with(path, |dialog| dialog.clear_choices());
                queue.queue(InputEvent::ChooseDialogOption { npc_id, option });
            }
        };
        let rows = ComputedSelector::new_default(move |state: &ClientState| path.choices().follow_safe(state).len());

        // R7 (nn-04, box-relative): list panel #f7f7f7 at (11,25) 256x65, rows 17 px (selection #cedeff 16 px), text
        // from x 14; OK at (187,93) and cancel at (232,93), 42x20.
        let skin_elements = fixed_layout! {
            width: CHOICE_DESIGN.0,
            height: CHOICE_DESIGN.1,
            scale: selectors::scale_selector(CHOICE_DESIGN),
            children: (
                at(11.0, 25.0, 256.0, 65.0, SkinFill::new(PANEL)),
                row(0),
                row(1),
                row(2),
                row(3),
                at(267.0, 25.0, 11.0, 65.0, skin_scroll! {
                    offset: offset,
                    rows: rows,
                    visible: CHOICE_ROWS,
                }),
                at(187.0, 93.0, 42.0, 20.0, skin_button! {
                    recipe: "ok",
                    event: choose(false),
                }),
                at(232.0, 93.0, 42.0, 20.0, skin_button! {
                    recipe: "cancel",
                    event: choose(true),
                }),
            ),
        };

        window! {
            title: client_state().localization().dialog_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            frame: selectors::frame(recipe::INPUT),
            title_height: selectors::sized(theme().window().title_height(), 0.0, CHOICE_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, CHOICE_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, CHOICE_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, CHOICE_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), CHOICE_DESIGN.0, CHOICE_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), CHOICE_DESIGN.0, CHOICE_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), CHOICE_DESIGN.1, CHOICE_DESIGN),
            maximum_height: selectors::sized(theme().window().maximum_height(), CHOICE_DESIGN.1, CHOICE_DESIGN),
            elements: (skin_elements,),
        }
    }
}

#[test]
fn carried_colors() {
    let lines = vec!["a ^4d4dffb".to_owned(), "c ^000000d".to_owned()];
    assert_eq!(carry_color(&lines[..1], "c"), "^4d4dffc");
    assert_eq!(carry_color(&lines, "e"), "^000000e");
    assert_eq!(carry_color(&[], "c"), "c");
}
