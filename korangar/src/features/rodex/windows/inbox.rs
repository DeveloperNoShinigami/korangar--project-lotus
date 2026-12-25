//! UIRodexInboxWnd (window 0x107, 309x416; OnCreate 0xACFAF0, OnDraw 0xAD0E40, SendMsg 0xAD1AE0). Layout in
//! work/phase2/exe-facts/rodex.md "Builder traces".

use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::layout::WindowLayout;
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{INBOX_FRAME, Texts, button, clipped, ev, label_button, right_aligned, styled, text, wrapped};
use crate::features::party::windows::widgets::{Clicks, checkbox};
use crate::features::party::windows::{Body, Draw, FONT, Origin, SMALL, TITLE, fill, party_window, text_width};
use crate::features::rodex::input::tab_name_message;
use crate::features::rodex::state::{RodexMail, RodexStatePathExt};
use crate::features::rodex::{ROWS, RodexInput, age_text};
use crate::graphics::Color;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (309.0, 416.0);
/// Tab labels: normal RGB(173, 181, 204), over / press / selected RGB(31, 62, 156).
const TAB: Color = Color::rgb_u8(173, 181, 204);
const TAB_ON: Color = Color::rgb_u8(31, 62, 156);
const COUNTER: Color = Color::rgb_u8(130, 148, 200);
const RADIO: Color = Color::rgb_u8(57, 73, 101);
const SEARCH_BORDER: Color = Color::rgb_u8(173, 173, 173);
const SENDER: Color = Color::rgb_u8(66, 74, 132);
const AGE: Color = Color::rgb_u8(233, 10, 10);
const RETURNED_AGE: Color = Color::rgb_u8(115, 102, 102);
const READ_GREY: Color = Color::rgb_u8(200, 200, 200);

/// The rows the inbox reads (titles, labels, tooltips, ages, confirm boxes).
pub(crate) const TEXT_IDS: &[u32] = &[
    1026, 1297, 1298, 2701, 2702, 2848, 2849, 2850, 2851, 2852, 2853, 2907, 3034, 3190, 3191, 3192, 3193, 3546, 3547, 3548, 3549,
    3588, 3589, 3591, 3592,
];

struct Tip;

/// The focus id of the search edit.
struct SearchField;

/// The search edit (UIEditCtrl ctor 0x521EA0, OnCreate 0xAD0A06: (133, 65) 132x18, border 0xADADAD): a white box
/// framed 1 px in the border colour over the art (capture social-49), on a layer above the background; the text black
/// at (3, 2) size 12, the caret "|" at (3 + width - 2, 2) only while focused, on for 500 ms, off for 500 ms.
struct SearchDraw;

impl Draw for SearchDraw {
    fn draw<'a>(&'a self, _: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        use korangar_interface::element::id::FocusIdExt;

        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let focused = layout.try_resolve_focus_id(SearchField.focus_id()).is_some_and(|id| layout.is_element_focused(id));
        // ponytail: the blink phase counts from the first draw, not from the focus change.
        let caret = focused && START.get_or_init(std::time::Instant::now).elapsed().as_millis() / 500 % 2 == 0;
        let path = client_state().rodex();
        let search = &state.get(&path).search_text;
        layout.with_layer(|layout| {
            fill(layout, origin.at(133.0, 65.0, 132.0, 18.0), SEARCH_BORDER);
            fill(layout, origin.at(134.0, 66.0, 130.0, 16.0), Color::WHITE);
            text(layout, origin, 136.0, 67.0, search, Color::BLACK, FONT);
            if caret {
                text(layout, origin, 134.0 + text_width(search, FONT), 67.0, "|", Color::BLACK, FONT);
            }
        });
    }
}

/// The title colour of a row (0xACF9E0): untrusted unread red, untrusted read pink, trusted unread black, trusted
/// read grey.
pub(crate) fn title_color(trusted: bool, read: bool) -> Color {
    match (trusted, read) {
        (false, false) => Color::rgb_u8(255, 0, 0),
        (false, true) => Color::rgb_u8(230, 200, 200),
        (true, false) => Color::BLACK,
        (true, true) => READ_GREY,
    }
}

/// The width 0xA92350 measures for a tab label (GetTextExtentPoint32W of the whole string, 0x4DA12D). For "General"
/// (MSI 3547) it is 29 or 30 where the bitmap glyphs sum to 31: capture social-49 draws the label at x 19 = trunc((68 -
/// w) / 2), which needs w <= 30; the other three labels sit where their glyph sums put them.
fn tab_label_width(id: u32, label: &str) -> f32 {
    match id {
        3547 if label == "General" => 30.0,
        _ => text_width(label, FONT),
    }
}

/// The status icon of a row: returned (search view of box 2), read, received.
fn status_icon(mail: &RodexMail, searching: bool) -> &'static str {
    match (searching && mail.box_type == 2, mail.read) {
        (true, _) => "rodex_icon_status_mail_returned",
        (false, true) => "rodex_icon_status_mail_read",
        (false, false) => "rodex_icon_status_mail_received",
    }
}

/// The attachment icon of a row (flags & 6).
fn attachment_icon(flags: u8) -> Option<&'static str> {
    match flags & 0x6 {
        0x6 => Some("rodex_icon_zeny_n_item"),
        0x2 => Some("rodex_icon_zeny"),
        0x4 => Some("rodex_icon_item"),
        _ => None,
    }
}

struct InboxBody {
    texts: Texts,
}

impl InboxBody {
    fn age(&self, remaining: i64) -> Option<String> {
        age_text(remaining).map(|(id, value)| self.texts.get(id).replacen("%d", &value.to_string(), 1))
    }
}

impl Draw for InboxBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let rodex_path = client_state().rodex();
        let rodex = state.get(&rodex_path);
        let t = |id: u32| self.texts.get(id);
        // While refreshing (0xAD2F20(1)) Prev / Next / Refresh / Delete all / Write / Retrieve all take no click.
        let idle = !rodex.refreshing;
        let when = |event: RodexInput| idle.then(|| ev(event));

        let background = origin.at(0.0, 0.0, DESIGN.0, DESIGN.1);
        super::beside_hole(layout, origin, DESIGN, (304.0, 11.0), |layout| draw(layout, "rodex_bg_rodex_list", background, ORIGIN));
        // 0x578590: sys_close at (w - 14, 3), id 0xC1.
        button(layout, origin, clicks, "rodex_sys_close", (295.0, 3.0, 11.0, 11.0), Some(ev(RodexInput::CloseInbox)));

        if button(layout, origin, clicks, "rodex_btn_refresh", (248.0, 20.0, 24.0, 26.0), when(RodexInput::Refresh)) {
            layout.add_tooltip(t(2849), Tip.tooltip_id());
        }
        let write = RodexInput::WriteNew;
        if button(layout, origin, clicks, "rodex_btn_write", (277.0, 18.0, 24.0, 26.0), when(write)) {
            layout.add_tooltip(t(1026), Tip.tooltip_id());
        }
        // mgr+0x14 "%d" right aligned at 273, then MSI 0xBDA "/100", size 11 bold (the 1 pushed at 0xAD1623 / 0xAD1650).
        right_aligned(layout, origin, (273.0, 46.0), &rodex.daily_sent.to_string(), COUNTER, SMALL, true);
        styled(layout, origin, (273.0, 46.0), t(3034), COUNTER, SMALL, true);

        // Search: the radio pair (10x10 one px below the label row, capture social-49; label 13 px right), the edit (an
        // element of the window), btn_search.
        for (x, sender, label) in [(22.0, false, 3192), (73.0, true, 3193)] {
            let (on, off) = ("rodex_checkbox_search_on", "rodex_checkbox_search_off");
            let event = ev(RodexInput::SearchBy { sender });
            clicks.area(layout, origin.at(x, 68.0, 51.0, 12.0), event);
            draw(layout, if rodex.search_sender == sender { on } else { off }, origin.at(x, 69.0, 10.0, 10.0), ORIGIN);
            text(layout, origin, x + 13.0, 68.0, t(label), RADIO, FONT);
        }
        button(layout, origin, clicks, "rodex_btn_search", (264.0, 65.0, 32.0, 18.0), Some(ev(RodexInput::Search)));
        // The search edit is drawn by `SearchDraw`, laid out after its text box.

        // Tabs: Notice (box 1), General (box 0), Return (box 2), Search.
        for (x, box_type) in [(19.0, Some(1u8)), (87.0, Some(0)), (155.0, Some(2)), (223.0, None)] {
            let selected = match box_type {
                Some(box_type) => !rodex.searching && rodex.box_type == box_type,
                None => rodex.searching,
            };
            let area = origin.at(x, 86.0, 68.0, 28.0);
            let hovered = clicks.area(layout, area, ev(RodexInput::Tab { box_type }));
            let art = match (selected, hovered) {
                (true, _) => "rodex_btn_listtab_empty_press",
                (false, true) => "rodex_btn_listtab_empty_hover",
                (false, false) => "rodex_btn_listtab_empty",
            };
            draw(layout, art, area, ORIGIN);
            // 0xACFC57: the label is centred by its regular width, trunc((68 - w) * 0.5), and drawn bold (0x569720).
            let id = tab_name_message(box_type.unwrap_or(0), box_type.is_none());
            let label = t(id);
            let left = x + ((68.0 - tab_label_width(id, label)) / 2.0).floor();
            let color = if selected || hovered { TAB_ON } else { TAB };
            styled(layout, origin, (left, 92.0 + f32::from(u8::from(selected))), label, color, FONT, true);
        }

        // 0xAD0EB8: until the list arrives img_notice and MSI 0xC76 / 0xC77 stand in for the rows.
        if !rodex.loaded {
            draw(layout, "rodex_img_notice", origin.at(31.0, 154.0, 248.0, 162.0), ORIGIN);
            for (line, row) in wrapped(t(3190), 248.0, FONT).iter().zip(0..) {
                text(layout, origin, 31.0, 229.0 + 14.0 * row as f32, line, Color::BLACK, FONT);
            }
            // ponytail: size 18 has no bitmap font; the 12 px ASCII face stands in.
            let loading = t(3191);
            text(layout, origin, 31.0 + ((248.0 - text_width(loading, 12)) / 2.0).floor(), 270.0, loading, COUNTER, 12);
        } else {
            let rows = rodex.rows();
            let now = crate::features::rodex::network::now_seconds();
            let visible: Vec<&RodexMail> = rows.iter().skip(rodex.page * ROWS).take(ROWS).copied().collect();
            for k in 0..ROWS {
                let y = 121.0 + 44.0 * k as f32;
                // An empty row draws nothing (its ellipse is part of bg_rodex_list, capture social-49).
                let shadow = origin.at(216.0, 139.0 + 44.0 * k as f32, 32.0, 18.0);
                let Some(mail) = visible.get(k) else {
                    continue;
                };
                let remaining = mail.expires_at - now;
                let age = self.age(remaining);
                // An expired row is erased (0xAD3530 returns 0).
                if age.is_none() && !mail.deleted {
                    continue;
                }
                let checked = rodex.checked.contains(&mail.mail_id);
                checkbox(
                    layout,
                    origin,
                    clicks,
                    (17.0, y + 7.0, 14.0, 14.0),
                    ("checkbox_on", "checkbox_off", 14.0),
                    checked,
                    "",
                    ev(RodexInput::Check { mail_id: mail.mail_id }),
                );
                draw(layout, status_icon(mail, rodex.searching), origin.at(36.0, 124.0 + 44.0 * k as f32, 24.0, 24.0), ORIGIN);
                // The title static (69, y) and the sender static (71, y + 20) draw their text 1 px in and down (capture
                // social-52).
                if mail.deleted {
                    text(layout, origin, 70.0, y + 1.0, t(2907), READ_GREY, FONT);
                } else {
                    // Title (id 0x13B, "Read mail") and sender (id 0x13A, "Write reply").
                    let read = ev(RodexInput::Read { mail_id: mail.mail_id, confirmed: false });
                    if clicks.area(layout, origin.at(69.0, y, 140.0, 14.0), read) {
                        layout.add_tooltip(t(2702), Tip.tooltip_id());
                    }
                    text(layout, origin, 70.0, y + 1.0, &clipped(&mail.title, 140.0, FONT), title_color(mail.trusted, mail.read), FONT);
                    let sender_width = text_width(&mail.sender, SMALL) + 4.0;
                    let reply_allowed = rodex.box_type == 0 && mail.flags & 0x8 == 0 && !mail.sender.is_empty() && !super::super::strip_no_reply(&mail.title).1;
                    let reply = ev(RodexInput::RowSender { mail_id: mail.mail_id });
                    if reply_allowed && clicks.area(layout, origin.at(71.0, y + 20.0, sender_width, 13.0), reply) {
                        layout.add_tooltip(t(2701), Tip.tooltip_id());
                    }
                    styled(layout, origin, (72.0, y + 21.0), &mail.sender, SENDER, SMALL, true);
                    // Return (id 0x12E): untrusted rows; a click works in General only.
                    if !mail.trusted {
                        let event = (rodex.box_type == 0 && !rodex.searching).then(|| ev(RodexInput::RowReturn { mail_id: mail.mail_id }));
                        let hovered = match event {
                            Some(event) => button(layout, origin, clicks, "rodex_btn_return", (186.0, y + 10.0, 42.0, 20.0), Some(event)),
                            None => {
                                draw(layout, "rodex_btn_return", origin.at(186.0, y + 10.0, 42.0, 20.0), ORIGIN);
                                false
                            }
                        };
                        if hovered {
                            layout.add_tooltip(t(2848), Tip.tooltip_id());
                        }
                    }
                }
                // 0xACF9E0: shadow_item_on (0xD8, 0x8B + 44k) and the icon (0xDB, 0x7F + 44k); nothing without one.
                if let Some(icon) = attachment_icon(mail.flags) {
                    draw(layout, "rodex_shadow_item_on", shadow, ORIGIN);
                    draw(layout, icon, origin.at(219.0, 127.0 + 44.0 * k as f32, 28.0, 25.0), ORIGIN);
                }
                if let Some(age) = age {
                    match rodex.searching && mail.box_type == 2 {
                        true => {
                            styled(layout, origin, (260.0, 125.0 + 44.0 * k as f32), t(2853), RETURNED_AGE, SMALL, true);
                            styled(layout, origin, (260.0, 138.0 + 44.0 * k as f32), &age, RETURNED_AGE, SMALL, true);
                        }
                        // Bold (capture social-52).
                        false => styled(layout, origin, (260.0, 130.0 + 44.0 * k as f32), &age, AGE, SMALL, true),
                    }
                }
            }
        }

        // Footer: Delete all / Delete Selection (4, 392), Retrieve all / Retrieve selected (84, 392), Prev / Next.
        let any_checked = !rodex.checked.is_empty();
        let (delete, retrieve) = match any_checked {
            true => (t(3588), t(3591)),
            false => (t(3589), t(3592)),
        };
        let delete_event = ev(RodexInput::Delete { confirmed: false });
        let retrieve_event = ev(RodexInput::Retrieve { confirmed: false });
        label_button(layout, origin, clicks, (4.0, 392.0, 70.0), delete, delete_event);
        label_button(layout, origin, clicks, (84.0, 392.0, 70.0), retrieve, retrieve_event);
        if button(layout, origin, clicks, "rodex_btn_prev", (255.0, 390.0, 24.0, 24.0), when(RodexInput::Page { next: false })) {
            layout.add_tooltip(t(1297), Tip.tooltip_id());
        }
        if button(layout, origin, clicks, "rodex_btn_next", (279.0, 390.0, 24.0, 24.0), when(RodexInput::Page { next: true })) {
            layout.add_tooltip(t(1298), Tip.tooltip_id());
        }
    }
}

/// Window 0x107.
pub struct RodexInboxWindow {
    pub texts: Texts,
}

impl CustomWindow<ClientState> for RodexInboxWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::RodexInbox)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let path = client_state().rodex().search_text();
        let enter = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(ev(RodexInput::Search));
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, Body::new(InboxBody { texts: self.texts })),
                // The search edit (133, 65) 132x18, 16 bytes: input only (`InboxBody` draws it).
                at(135.0, 67.0 - TITLE, 128.0, 14.0, text_box! {
                    ghost_text: "",
                    state: path,
                    input_handler: DefaultHandler::<_, _, 16>::new(path, enter),
                    focus_id: SearchField,
                    hidable: false,
                    foreground_color: Color::TRANSPARENT,
                    hovered_foreground_color: Color::TRANSPARENT,
                    focused_foreground_color: Color::TRANSPARENT,
                    background_color: Color::TRANSPARENT,
                    hovered_background_color: Color::TRANSPARENT,
                    focused_background_color: Color::TRANSPARENT,
                    hide_icon_color: Color::TRANSPARENT,
                    hovered_hide_icon_color: Color::TRANSPARENT,
                    shadow_color: Color::TRANSPARENT,
                    shadow_padding: crate::graphics::ShadowPadding::default(),
                    height: selectors::scaled(14.0),
                    font_size: selectors::scaled_font(12.0),
                    corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
                    horizontal_alignment: HorizontalAlignment::Left { offset: 1.0, border: 1.0 },
                    overflow_behavior: crate::loaders::OverflowBehavior::Shrink,
                }),
                at(0.0, 0.0, 0.0, 0.0, Body::new(SearchDraw)),
            ),
        };

        party_window!(String::new(), Self::window_class(), INBOX_FRAME, DESIGN, false, (elements,))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_styles() {
        assert_eq!(title_color(false, false), Color::rgb_u8(255, 0, 0));
        assert_eq!(title_color(true, true), READ_GREY);
        assert_eq!(attachment_icon(0x6), Some("rodex_icon_zeny_n_item"));
        assert_eq!(attachment_icon(0x2 | 0x8), Some("rodex_icon_zeny"));
        assert_eq!(attachment_icon(0x4), Some("rodex_icon_item"));
        assert_eq!(attachment_icon(0x8), None);
        let mail = RodexMail {
            box_type: 2,
            mail_id: 1,
            read: true,
            flags: 0,
            sender: String::new(),
            title: String::new(),
            expires_at: 0,
            deleted: false,
            trusted: true,
        };
        assert_eq!(status_icon(&mail, true), "rodex_icon_status_mail_returned");
        assert_eq!(status_icon(&mail, false), "rodex_icon_status_mail_read");
        assert!(TEXT_IDS.contains(&3190) && TEXT_IDS.contains(&2907));
    }
}
