//! `UIItemDropCntWnd`: the amount box of a dragged stack (182x46 at Exe640(200,200), no title strip), shared by every
//! window that takes a stack (trade, storage). Look from capture social-43: the item name at (15, 6) and the field
//! text at (18, 24) in GDI -9, the edit field (15, 22) 80x16 in (239, 239, 239), the default amount selected in
//! (115, 156, 239) over the field height, OK at (127, 14).
//!
//! Callers keep the text in their own state, open the box with [`AmountBox::open`] and read the text back on
//! `confirm` (OK, Enter or Tab).
//!
//! [`PasswordBox`] is `UIPasswordWnd` (MakeWindow 0x1D, a UIItemDropCntWnd subclass, OnCreate 0x58AB80): 176x46 at
//! Exe640(200, 200), the label MSI 15 at (15, 6), the edit field 90x16 at (15, 22) in 0xE8E8E8 holding at most 8
//! characters shown as '*' (+0x84 = 0x2A, +0x88 = 8), OK at (w - 55, h - 32).

use std::cell::Cell;

use korangar_components::skin_button;
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::id::{ElementId, FocusIdExt};
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, Event, EventQueue, InputHandler};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use korangar_interface::Interface;
use rust_state::{Path, State};

use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::renderer::LayoutExt;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

/// 182x46 (social-43 frame (459,363)-(634,402) with the 3 px border).
const DESIGN: Design = (182.0, 46.0);
/// The edit field holds at most 6 characters.
const INPUT_LENGTH: usize = 6;
const FIELD_COLOR: Color = Color::rgb_u8(239, 239, 239);
const SELECTION_COLOR: Color = Color::rgb_u8(115, 156, 239);
/// GDI height -9 (bitmap style 0), the font of the name and the field.
const FONT: u8 = 9;

/// Focus id of the edit field.
pub struct AmountField;

/// What differs between the amount box and the password box.
struct Style {
    design: Design,
    field_width: f32,
    field_color: Color,
    length: usize,
    mask: bool,
}

static AMOUNT: Style = Style {
    design: DESIGN,
    field_width: 80.0,
    field_color: FIELD_COLOR,
    length: INPUT_LENGTH,
    mask: false,
};

static PASSWORD: Style = Style {
    design: (176.0, 46.0),
    field_width: 90.0,
    field_color: Color::rgb_u8(0xE8, 0xE8, 0xE8),
    length: 8,
    mask: true,
};

/// The amount box. `text` is the caller's state for the field (set it to the default amount before opening),
/// `confirm` is queued on OK, Enter and Tab, `class` lets the caller close it.
pub struct AmountBox<P> {
    pub name: String,
    pub text: P,
    pub confirm: InputEvent,
    pub class: WindowClass,
}

impl<P> AmountBox<P>
where
    P: Path<ClientState, String>,
{
    /// Opens the box with the field focused and its text selected (social-43); an open box of the same class closes.
    pub fn open(self, interface: &mut Interface<'static, ClientState>) {
        interface.close_window_with_class(self.class);
        interface.open_window(self);
        interface.focus_element(AmountField);
    }
}

/// The password box of a private chat room: `label` over the masked field, `confirm` on OK, Enter and Tab.
pub struct PasswordBox<P> {
    pub label: String,
    pub text: P,
    pub confirm: InputEvent,
    pub class: WindowClass,
}

impl<P> PasswordBox<P>
where
    P: Path<ClientState, String>,
{
    /// Opens the box with the (empty) field focused.
    pub fn open(self, interface: &mut Interface<'static, ClientState>) {
        interface.close_window_with_class(self.class);
        interface.open_window(self);
        interface.focus_element(AmountField);
    }
}

/// Keyboard and click handling of the field: a selected text is replaced by the first key (or cleared by
/// backspace), a click into the field drops the selection.
struct AmountInput<P> {
    path: P,
    confirm: InputEvent,
    length: usize,
    selected: Cell<bool>,
    element_id: Cell<Option<ElementId>>,
}

impl<P> InputHandler<ClientState> for AmountInput<P>
where
    P: Path<ClientState, String>,
{
    fn handle_character(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>, character: char) {
        match character {
            '\x09' | '\x0d' => queue.queue(self.confirm.clone()),
            '\x1b' => queue.queue(Event::Unfocus),
            '\x08' => {
                let selected = self.selected.replace(false);
                state.update_value_with(self.path, move |text| match selected {
                    true => text.clear(),
                    false => _ = text.pop(),
                });
            }
            character if !character.is_control() => {
                let selected = self.selected.replace(false);
                let length = self.length;
                state.update_value_with(self.path, move |text| {
                    if selected {
                        text.clear();
                    }
                    if text.len() < length {
                        text.push(character);
                    }
                });
            }
            _ => {}
        }
    }
}

impl<P> ClickHandler<ClientState> for AmountInput<P> {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        self.selected.set(false);
        if let Some(element_id) = self.element_id.get() {
            queue.queue(Event::FocusElementPost { element_id });
        }
    }
}

/// The name, the field and its text (everything but the frame and OK).
struct AmountView<P> {
    name: String,
    input: AmountInput<P>,
    style: &'static Style,
}

impl<P> Element<ClientState> for AmountView<P>
where
    P: Path<ClientState, String>,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, store: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        self.input.element_id.set(Some(store.get_element_id()));
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, store: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let element_id = store.get_element_id();
        let origin = layout_info.area;
        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: origin.left + x * scale,
            top: origin.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
        let style = self.style;

        layout.add_bitmap_text(at(15.0, 6.0, style.design.0 - 22.0, 12.0), &self.name, Color::BLACK, left, FONT, false, scale);

        let field = at(15.0, 22.0, style.field_width, 16.0);
        if field.check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &self.input);
        }
        if layout.is_element_focused(element_id) {
            layout.register_input_handler(&self.input);
        }
        let no_shadow = (Color::TRANSPARENT, ShadowPadding::uniform(0.0));
        layout.add_rectangle(field, CornerDiameter::uniform(0.0), style.field_color, no_shadow.0, no_shadow.1);

        let text = state.get(&self.input.path);
        let masked = "*".repeat(text.chars().count());
        let text: &str = if style.mask { &masked } else { text };
        if self.input.selected.get() && !text.is_empty() {
            let width: f32 = text.chars().filter_map(|character| glyph(character, FONT, false)).map(|g| f32::from(g.advance)).sum();
            layout.add_rectangle(at(18.0, 22.0, width, 16.0), CornerDiameter::uniform(0.0), SELECTION_COLOR, no_shadow.0, no_shadow.1);
        }
        layout.add_bitmap_text(at(18.0, 24.0, style.field_width - 3.0, 12.0), text, Color::BLACK, left, FONT, false, scale);

        layout.register_focus_id(AmountField.focus_id(), element_id);
    }
}

/// The box as a window: `name` is the item name (amount box) or the label (password box).
fn amount_window<'a, P, const LENGTH: usize>(name: String, text_path: P, confirm: InputEvent, class: WindowClass, style: &'static Style) -> impl Window<ClientState> + 'a
where
    P: Path<ClientState, String>,
{
    use korangar_interface::prelude::*;

    let design = style.design;
    let flat_confirm = {
        let confirm = confirm.clone();
        move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(confirm.clone())
    };

    let skin = fixed_layout! {
        width: design.0,
        height: design.1,
        scale: selectors::scale_selector(design),
        children: (
            at(0.0, 0.0, design.0, design.1, AmountView {
                name: name.clone(),
                input: AmountInput {
                    path: text_path,
                    confirm: confirm.clone(),
                    length: style.length,
                    selected: Cell::new(!style.mask),
                    element_id: Cell::new(None),
                },
                style,
            }),
            // OK at (w - 55, h - 32).
            at(design.0 - 55.0, 14.0, 42.0, 20.0, skin_button! { recipe: "ok", event: confirm.clone() }),
        ),
    };

    window! {
        title: name,
        class: Some(class),
        theme: InterfaceThemeType::InGame,
        closable: false,
        frame: selectors::frame(recipe::INPUT),
        title_height: selectors::sized(theme().window().title_height(), 0.0, design),
        title_gap: selectors::sized(theme().window().title_gap(), 0.0, design),
        gaps: selectors::sized(theme().window().gaps(), 0.0, design),
        border: selectors::sized(theme().window().border(), 0.0, design),
        minimum_width: selectors::sized(theme().window().minimum_width(), design.0, design),
        maximum_width: selectors::sized(theme().window().maximum_width(), design.0, design),
        minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, design),
        elements: either! {
            selector: selectors::is_original(),
            on_true: skin,
            on_false: (
                text_box! {
                    ghost_text: "",
                    state: text_path,
                    input_handler: DefaultHandler::<_, _, LENGTH>::new(text_path, flat_confirm),
                    focus_id: AmountField,
                    overflow_behavior: OverflowBehavior::Shrink,
                },
                button! { text: "OK", event: confirm },
            ),
        },
    }
}

impl<P> CustomWindow<ClientState> for AmountBox<P>
where
    P: Path<ClientState, String>,
{
    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        amount_window::<_, INPUT_LENGTH>(self.name, self.text, self.confirm, self.class, &AMOUNT)
    }
}

impl<P> CustomWindow<ClientState> for PasswordBox<P>
where
    P: Path<ClientState, String>,
{
    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        amount_window::<_, 8>(self.label, self.text, self.confirm, self.class, &PASSWORD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_width_is_the_text_advance() {
        // social-43: "8" selected from x 18 to 22 (one GDI -9 digit, advance 5).
        assert_eq!(glyph('8', FONT, false).map(|g| g.advance), Some(5));
        // OK at (w - 55, 14): (127, 14) in the amount box, (121, 14) in the password box (0x58AD17).
        assert_eq!(AMOUNT.design.0 - 55.0, 127.0);
        assert_eq!(PASSWORD.design.0 - 55.0, 121.0);
    }
}
