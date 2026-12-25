//! UISearchStoreWnd (MakeWindow 0xB5, Create(445, 380), Move Wnd1024(300, 100); ctor 0x5B4F60, OnCreate 0x5CB240,
//! OnDraw 0x5CFD60, LBtnUp 0x5D15C0, SendMsg 0x5DB6D0). Coordinates are the exe's window coordinates.

use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, State};

use super::input::SearchStoreInput;
use super::state::{PAGE_ROWS, SearchStoreStatePathExt};
use crate::features::cart::windows::draw_cell_item;
use crate::features::items::windows::thousands;
use crate::features::party::windows::widgets::{Clicks, checkbox, image_button};
use crate::features::party::windows::{Body, Draw, Origin, TITLE, edit_box, fill, party_window, text, text_width};
use crate::features::trade::windows::zeny_color;
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

pub const DESIGN: Design = (445.0, 380.0);
const W: f32 = DESIGN.0;
const H: f32 = DESIGN.1;
/// [esi+0xC8]: row height.
const ROW: f32 = 25.0;
/// The exe's default text height and the 11 of the labels (0xA96890).
const FONT: u8 = 12;
const LABEL: u8 = 11;
const LINE: Color = Color::rgb_u8(0xC0, 0xC0, 0xC0);
const FIELD: Color = Color::rgb_u8(0xE8, 0xE8, 0xE8);
/// A disabled edit's background: E8E8E8 less 0x1E per channel (0x52D6A5).
const DISABLED_FIELD: Color = Color::rgb_u8(0xCA, 0xCA, 0xCA);
/// COLORREF 0xDFFFFE header, 0xFBDFCA selected row.
const HEADER: Color = Color::rgb_u8(0xFE, 0xFF, 0xDF);
const SELECTED: Color = Color::rgb_u8(0xCA, 0xDF, 0xFB);
/// 0x53FD80 text links: 0x8E8E8E, hover COLORREF 0xEFB700.
const LINK: Color = Color::rgb_u8(0x8E, 0x8E, 0x8E);
const LINK_HOVER: Color = Color::rgb_u8(0x00, 0xB7, 0xEF);
/// 0x5CFEB1: COLORREF 0x7F3CFF text over a 0xFFFFFF outline.
const LABEL_TEXT: Color = Color::rgb_u8(0xFF, 0x3C, 0x7F);
const GHOST: Color = Color::rgb_u8(0x99, 0x99, 0x99);
const ERROR: Color = Color::rgb_u8(0xFF, 0x00, 0x00);

/// The edit boxes (0x521EA0, 76 x 16): item [A0], card [9C], minimum [A4], maximum [A8].
const EDITS: [f32; 4] = [100.0, 187.0, 275.0, 364.0];
const EDIT_Y: f32 = 36.0;

/// The focus of the item edit (OnCreate ends with SetFocus on it).
pub struct SearchItemField;

fn event(input: SearchStoreInput) -> InputEvent {
    InputEvent::SearchStore(input)
}

/// The msgstringtable texts of the window.
pub struct SearchTexts {
    title: String,
    sell: String,
    purchase: String,
    partial: String,
    card_ghost: String,
    previous: String,
    next: String,
    uses: String,
    headers: [String; 4],
    searching: String,
}

impl SearchTexts {
    pub fn new(msg: impl Fn(u32) -> String) -> Self {
        Self {
            title: msg(1780),
            sell: msg(1778),
            purchase: msg(1779),
            partial: msg(1788),
            card_ghost: msg(1801),
            previous: msg(1053),
            next: msg(1054),
            uses: msg(1802),
            headers: [msg(1781), msg(1060), msg(1782), msg(1783)],
            searching: msg(1102),
        }
    }
}

/// 0xA941B0 (text, width, 0, size, 0): a text wider than `width` keeps the characters whose summed widths (0xA92350
/// per character, CharNextExA 949) stay within `width - width("...")` (0xD1220C) and gets "..." appended; when not
/// even the first character fits, the text is returned whole.
fn clip(text: &str, width: f32, size: u8) -> String {
    if text_width(text, size) <= width {
        return text.to_owned();
    }
    let budget = width - text_width("...", size);
    let (mut used, mut end) = (0.0, 0);
    for (index, character) in text.char_indices() {
        used += text_width(character.encode_utf8(&mut [0; 4]), size);
        if used > budget {
            break;
        }
        end = index + character.len_utf8();
    }
    match end {
        0 => text.to_owned(),
        _ => format!("{}...", &text[..end]),
    }
}

/// The card edit's grey hint cut at the edit's inner width.
fn cut(text: &str, width: f32, size: u8) -> String {
    let mut out = String::new();
    for character in text.chars() {
        out.push(character);
        if text_width(&out, size) > width {
            out.pop();
            break;
        }
    }
    out
}

fn outline(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, label: &str) {
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
        text(layout, origin, x + dx, y + dy, label, Color::WHITE, LABEL);
    }
    text(layout, origin, x, y, label, LABEL_TEXT, LABEL);
}

fn centred(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, width: f32, y: f32, label: &str) {
    text(layout, origin, x + (width - text_width(label, FONT)) / 2.0, y, label, Color::BLACK, FONT);
}

fn frame(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, width, height): (f32, f32, f32, f32)) {
    fill(layout, origin.at(x, y, width, 1.0), LINE);
    fill(layout, origin.at(x, y + height - 1.0, width, 1.0), LINE);
    fill(layout, origin.at(x, y, 1.0, height), LINE);
    fill(layout, origin.at(x + width - 1.0, y, 1.0, height), LINE);
}

struct SearchBody {
    texts: SearchTexts,
}

impl Draw for SearchBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().search_store();
        let search = state.get(&path);

        image_button(layout, origin, clicks, "sys_close", (W - 14.0, 3.0, 11.0, 11.0), event(SearchStoreInput::Close));

        // Radios (10, 40) / (50, 40).
        for (kind, x, label) in [(0u8, 10.0, &self.texts.sell), (1, 50.0, &self.texts.purchase)] {
            clicks.area(layout, origin.at(x, 40.0, 14.0 + text_width(label, FONT), 12.0), event(SearchStoreInput::Kind { kind }));
            let art = if search.kind == kind { "radiobtn_on" } else { "radiobtn_off" };
            draw(layout, art, origin.at(x, 40.0, 12.0, 12.0), ORIGIN);
            text(layout, origin, x + 14.0, 39.0, label, Color::BLACK, FONT);
        }

        // 0x52D684: the edit fills its rect with the border colour (C0C0C0, 0x535A20) and (1, 1, w - 1, h - 1) with its
        // background, less 0x1E per channel while disabled. 0x5CFE2A disables card / minimum / maximum while the item
        // text is empty; a disabled edit takes no focus (0x52F476 / 0x52F540) and no keys (0x52FC26), so its text is
        // drawn here instead of by the edit box.
        let disabled = search.item_text.is_empty();
        for (index, x) in EDITS.into_iter().enumerate() {
            fill(layout, origin.at(x, EDIT_Y, 76.0, 16.0), LINE);
            let background = if disabled && index > 0 { DISABLED_FIELD } else { FIELD };
            fill(layout, origin.at(x + 1.0, EDIT_Y + 1.0, 74.0, 14.0), background);
        }
        if disabled {
            for (x, value) in [(EDITS[1], &search.card_text), (EDITS[2], &search.minimum_text), (EDITS[3], &search.maximum_text)] {
                text(layout, origin, x + 2.0, EDIT_Y + 2.0, &cut(value, 72.0, FONT), Color::BLACK, FONT);
            }
        }
        if search.card_text.is_empty() {
            text(layout, origin, EDITS[1] + 2.0, EDIT_Y + 2.0, &cut(&self.texts.card_ghost, 72.0, FONT), GHOST, FONT);
        }
        for (x, label) in [(5.0, "Type"), (98.0, "Item"), (185.0, "Card"), (273.0, "Zeny")] {
            outline(layout, origin, x, 20.0, label);
        }
        text(layout, origin, 353.0, 38.0, "~", Color::BLACK, FONT);

        checkbox(
            layout,
            origin,
            clicks,
            (100.0, 60.0, 160.0, 12.0),
            ("checkbox_1", "checkbox_0", 10.0),
            search.partial,
            &self.texts.partial,
            event(SearchStoreInput::TogglePartial),
        );
        // 0x5CFE2A: find and the card / price edits are disabled while the item edit is empty or a search is out.
        let find = (W - 45.0, 56.0, 42.0, 20.0);
        match search.searching || search.item_text.is_empty() {
            true => draw(layout, "btn_find", origin.at(find.0, find.1, find.2, find.3), ORIGIN),
            false => {
                image_button(layout, origin, clicks, "btn_find", find, event(SearchStoreInput::Find));
            }
        }
        let uses = self.texts.uses.replace("%d", &search.uses.to_string());
        text(layout, origin, W - 60.0 - text_width(&uses, FONT), 60.0, &uses, Color::BLACK, FONT);

        // The list: header (5, 80, w - 10, 20), ten rows of 25 below.
        let list_height = ROW * PAGE_ROWS as f32 + 21.0;
        fill(layout, origin.at(5.0, 80.0, W - 10.0, 20.0), HEADER);
        frame(layout, origin, (5.0, 80.0, W - 10.0, list_height));
        frame(layout, origin, (50.0, 80.0, 110.0, 21.0));
        frame(layout, origin, (330.0, 80.0, 30.0, 21.0));
        fill(layout, origin.at(5.0, 100.0, W - 10.0, 1.0), LINE);
        for ((x, width), label) in [(50.0, 110.0), (160.0, 170.0), (330.0, 30.0), (360.0, 75.0)].into_iter().zip(&self.texts.headers) {
            centred(layout, origin, x, width, 85.0, label);
        }

        let scale = origin.at(0.0, 0.0, 1.0, 1.0).width;
        let at = |x: f32, y: f32, width: f32, height: f32| origin.at(x, y, width, height);
        for (number, row) in search.page_rows().iter().enumerate() {
            let y = 100.0 + ROW * number as f32;
            if search.selected == Some(number) {
                fill(layout, origin.at(5.0, y, W - 10.0, ROW), SELECTED);
            }
            frame(layout, origin, (50.0, y, 110.0, ROW + 1.0));
            frame(layout, origin, (330.0, y, 30.0, ROW + 1.0));
            fill(layout, origin.at(5.0, y, W - 10.0, 1.0), LINE);
            // LBtnUp 0x5D1616: the shop name column (x 51..158) opens the shop.
            if !clicks.area(layout, origin.at(51.0, y, 107.0, ROW), event(SearchStoreInput::Row { row: number, shop: true })) {
                clicks.area(layout, origin.at(5.0, y, W - 10.0, ROW), event(SearchStoreInput::Row { row: number, shop: false }));
            }
            draw_cell_item(layout, &at, 13.0, y, &row.item, 0, scale);
            text(layout, origin, 55.0, y + 7.0, &clip(&row.shop_name, 100.0, FONT), Color::BLACK, FONT);
            text(layout, origin, 165.0, y + 7.0, &clip(&row.item.metadata.name, 160.0, FONT), Color::BLACK, FONT);
            centred(layout, origin, 330.0, 30.0, y + 7.0, &row.amount.to_string());
            let price = format!("{} Z", thousands(u64::from(row.price)));
            text(layout, origin, 435.0 - text_width(&price, FONT), y + 7.0, &price, zeny_color(row.price), FONT);
        }
        if search.searching && search.rows.is_empty() {
            text(layout, origin, 10.0, 107.0, &self.texts.searching, Color::BLACK, FONT);
        }

        let (previous, next) = search.buttons();
        let link_y = H - 21.0;
        if previous {
            let x = W / 2.0 - 20.0 - text_width(&self.texts.previous, FONT);
            let hovered = clicks.area(layout, origin.at(x, link_y, text_width(&self.texts.previous, FONT), 14.0), event(SearchStoreInput::Prev));
            text(layout, origin, x, link_y, &self.texts.previous, if hovered { LINK_HOVER } else { LINK }, FONT);
        }
        if next {
            let x = W / 2.0 + 20.0;
            let hovered = clicks.area(layout, origin.at(x, link_y, text_width(&self.texts.next, FONT), 14.0), event(SearchStoreInput::Next));
            text(layout, origin, x, link_y, &self.texts.next, if hovered { LINK_HOVER } else { LINK }, FONT);
        }
        centred(layout, origin, 0.0, W, H - 20.0, &format!(" {} ", search.page));
        if !search.error.is_empty() {
            text(layout, origin, 5.0, H - 20.0, &search.error, ERROR, FONT);
        }
    }
}

/// UISearchStoreWnd.
pub struct SearchStoreWindow {
    pub texts: SearchTexts,
}

impl CustomWindow<ClientState> for SearchStoreWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::SearchStore)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct CardField;
        struct MinimumField;
        struct MaximumField;

        let path = client_state().search_store();
        let title = self.texts.title.clone();
        let edit = |x: f32| (x + 1.0, EDIT_Y + 1.0 - TITLE, 74.0, 14.0);
        let (item, card, minimum, maximum) = (edit(EDITS[0]), edit(EDITS[1]), edit(EDITS[2]), edit(EDITS[3]));
        let elements = fixed_layout! {
            width: W,
            height: H - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, W, H - TITLE, Body::new(SearchBody { texts: self.texts })),
                at(item.0, item.1, item.2, item.3, edit_box!(path.item_text(), 50, SearchItemField, "")),
                at(0.0, 0.0, 0.0, 0.0, either! {
                    selector: ComputedSelector::new_default(|state: &ClientState| !client_state().search_store().item_text().follow_safe(state).is_empty()),
                    on_true: (
                        at(card.0, card.1, card.2, card.3, edit_box!(path.card_text(), 50, CardField, "")),
                        at(minimum.0, minimum.1, minimum.2, minimum.3, edit_box!(path.minimum_text(), 50, MinimumField, "")),
                        at(maximum.0, maximum.1, maximum.2, maximum.3, edit_box!(path.maximum_text(), 50, MaximumField, "")),
                    ),
                    on_false: (),
                }),
            ),
        };

        party_window!(title, Self::window_class(), recipe::SEARCH_STORE, DESIGN, false, (elements,))
    }
}

/// The yes / no box of a row click while the catalog has an effect (MSI 1785, 280 x 120).
pub struct SearchStoreQuestionWindow {
    pub text: String,
}

impl CustomWindow<ClientState> for SearchStoreQuestionWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::SearchStoreQuestion)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        crate::features::party::windows::message_box(
            self.text,
            Self::window_class(),
            "Message",
            event(SearchStoreInput::Confirm { accept: true }),
            event(SearchStoreInput::Confirm { accept: false }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_adds_ellipsis() {
        assert_eq!(clip("", 100.0, FONT), "");
        assert_eq!(clip("Shop", 100.0, FONT), "Shop");
        let long = "a".repeat(200);
        let clipped = clip(&long, 100.0, FONT);
        let prefix = clipped.strip_suffix("...").expect("ellipsis");
        assert!(!prefix.is_empty() && text_width(prefix, FONT) <= 100.0 - text_width("...", FONT));
        assert!(text_width(&format!("{prefix}a"), FONT) > 100.0 - text_width("...", FONT));
        // Not one character fits: the text stays whole.
        assert_eq!(clip("Wide", 1.0, FONT), "Wide");
    }
}
