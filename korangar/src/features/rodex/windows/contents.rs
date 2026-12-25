//! UIRodexContentsWnd (window 0x109, 300x400; OnCreate 0xACC4D0, OnDraw 0xACC800, SendMsg 0xACCDD0).

use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{Path, State};

use super::{BodyView, READ_FRAME, RightClicks, Slot, SlotDrag, Texts, ZENY_COLOR, body_lines, button, ev, label_button, slots, styled, text, zeny_text};
use crate::features::party::windows::widgets::Clicks;
use crate::features::party::windows::{Body, Draw, FONT, Origin, SMALL, TITLE, party_window, title};
use crate::features::rodex::{RodexInput, RodexState};
use crate::graphics::Color;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (300.0, 400.0);
const SENDER: Color = Color::rgb_u8(15, 51, 149);
const TEXT: Color = Color::rgb_u8(49, 49, 49);
/// The body control 0x1F0 at (15, 81), 267x192 (ctor 0xAC98B0).
const BODY: (f32, f32) = (15.0, 81.0);

pub(crate) const TEXT_IDS: &[u32] = &[2727, 3542, 3543, 3548];

/// `path` lives as long as the window: the slot tooltips borrow the item names for the frame.
struct ContentsBody<P> {
    path: P,
    texts: Texts,
    right: RightClicks,
    drag: SlotDrag,
}

impl<P: Path<ClientState, RodexState>> Draw for ContentsBody<P> {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let rodex = state.get(&self.path);
        let t = |id: u32| self.texts.get(id);

        // 0x57AF70(1, MSI 0xAA7 "RODEX"): the shared title bar art, the text white (19, 4) then black (18, 3) at the
        // exe's text y.
        let background = origin.at(0.0, 0.0, DESIGN.0, DESIGN.1);
        super::beside_hole(layout, origin, DESIGN, (295.0, 11.0), |layout| {
            draw(layout, "rodex_bg_rodex_read", background, ORIGIN);
            title(layout, origin, DESIGN.0, "");
        });
        text(layout, origin, 19.0, 4.0, t(2727), Color::WHITE, FONT);
        text(layout, origin, 18.0, 3.0, t(2727), Color::BLACK, FONT);
        button(layout, origin, clicks, "rodex_sys_close", (286.0, 3.0, 11.0, 11.0), Some(ev(RodexInput::CloseContents)));
        draw(layout, "rodex_icon_zeny", origin.at(19.0, 342.0, 28.0, 25.0), ORIGIN);

        let Some(contents) = rodex.contents.as_ref() else { return };
        let mail = rodex.find(contents.box_type, contents.mail_id);
        let flags = mail.map_or(0, |mail| mail.flags);
        let trusted = mail.is_none_or(|mail| mail.trusted);

        styled(layout, origin, (8.0, 29.0), &contents.sender, SENDER, FONT, true);
        text(layout, origin, 9.0, 52.0, &contents.title, TEXT, FONT);
        // The body 0x1F0 is disabled ([+0xD4] = 1): no caret, no follow; it scrolls only by its bar and the wheel.
        let view = BodyView::new(&contents.text, FONT, true, Some(contents.body_first));
        body_lines(layout, origin, clicks, &view, BODY, TEXT, true);
        if contents.zeny > 0 {
            // Bold: the 1 pushed at 0xACC965.
            styled(layout, origin, (50.0, 350.0), &zeny_text(contents.zeny), ZENY_COLOR, SMALL, true);
        }

        let items = contents
            .items
            .iter()
            .map(|item| Slot {
                row: &item.row,
                grade: item.grade,
                tooltip: &item.name,
                drag: None,
            })
            .collect();
        slots(layout, origin, &self.right, &self.drag, items, false);

        // Take items (id 0xB5) / take zeny (id 0xB6): only with something to take, disabled until the ack.
        if !contents.items.is_empty() {
            let event = (!contents.taking_items).then(|| ev(RodexInput::TakeItems));
            button(layout, origin, clicks, "rodex_btn_receive", (252.0, 312.0, 26.0, 20.0), event);
        }
        if contents.zeny > 0 {
            let event = (!contents.taking_zeny).then(|| ev(RodexInput::TakeZeny));
            button(layout, origin, clicks, "rodex_btn_receive", (252.0, 345.0, 26.0, 20.0), event);
        }

        // Reply (box 0, not from an NPC), Return (also untrusted), Delete (always).
        let general = contents.box_type == 0 && flags & 0x8 == 0;
        if general {
            label_button(layout, origin, clicks, (224.0, 376.0, 70.0), t(3543), ev(RodexInput::Reply));
        }
        if general && !trusted {
            let event = ev(RodexInput::Return { mail_id: contents.mail_id });
            label_button(layout, origin, clicks, (224.0, 29.0, 70.0), t(3548), event);
        }
        label_button(layout, origin, clicks, (6.0, 376.0, 50.0), t(3542), ev(RodexInput::DeleteRead { confirmed: false }));
    }
}

/// Window 0x109.
pub struct RodexContentsWindow {
    pub texts: Texts,
}

impl CustomWindow<ClientState> for RodexContentsWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::RodexContents)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let body = ContentsBody {
            path: client_state().rodex(),
            texts: self.texts,
            right: RightClicks::default(),
            drag: SlotDrag::default(),
        };
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, Body::new(body)),),
        };

        party_window!(String::new(), Self::window_class(), READ_FRAME, DESIGN, false, (elements,))
    }
}
