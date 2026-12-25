//! Party tab of UIMessengerGroupWnd (MakeWindow 0x22, kro_c1.exe OnCreate 0x9E54B0): 273 wide at (f(200), g(200)).
//! Rows are 34 px apart (captures social-11 / social-13): job icon (renewalparty\icon_jobs_<job>) at (5, 22), the
//! leader's ico_partycrown above it, "Lv.%d" (0xD6724C) at x 34 and "Name(Map)" (0xD67458 "Lv.%d %s(%s)") at x 56,
//! the HP bar (60x5, outline 10189C, fill 10EF21) at (47, 42) with the "hp/max" digits at x 113 and
//! icon_party_me / icon_party_on / icon_party_off (26x11) at (218, 39). Toolbar (mesbtn_*, 26x20) 40 px above the bottom, footer
//! radios Friend (msgstringtable 102) / Party (103) and "Cap" (3231) with bg_partymember "n/12".

use std::cell::Cell;

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue, ScrollHandler};
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{FONT, Origin, PARTY_FRAME, SMALL, Send, TITLE, fill, party_window, text, text_width, texture_button};
use crate::features::party::state::{LIST_ROWS, LIST_WHEEL, SetupMode, clamp_list_scroll};
use crate::features::party::{PartyInput, PartyStatePathExt};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw, scroll_bar};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state, this_entity};

/// MakeWindow 0x22 creates 273x326 (ctor 0x625160 defaults W 0x111, H 0x146; the capture's 296 is a saved size).
const DESIGN: Design = (273.0, 326.0);
const ROW: f32 = 34.0;
const MAXIMUM_MEMBERS: usize = 12;
const OUTLINE: Color = Color::rgb_u8(0x10, 0x18, 0x9C);
const HP_FILL: Color = Color::rgb_u8(0x10, 0xEF, 0x21);
const OWN_NAME: Color = Color::rgb_u8(0x08, 0x31, 0x7B);
const MEMBER_NAME: Color = Color::rgb_u8(0x00, 0x7B, 0x7B);
const OFFLINE_NAME: Color = Color::rgb_u8(0x80, 0x80, 0x80);
/// The selected row's name: colorchip.bmp (6, 2) (OnDraw around 0x9E7BA4), no highlight box.
const SELECTED_NAME: Color = Color::rgb_u8(0x70, 0x9F, 0xED);
/// Left edges of the six toolbar buttons (social-11 pixels).
const TOOLBAR_X: [f32; 6] = [5.0, 31.0, 57.0, 83.0, 109.0, 135.0];
/// The toolbar and the footer keep their distance to the bottom edge.
const TOOLBAR_Y: f32 = DESIGN.1 - 40.0;
/// Rows are hit-tested from y 17 (0x9E5240: x in [2, w - 2], index (y - 17) / row height).
const ROWS_TOP: f32 = 17.0;

/// Left click selects row index, right click also opens its menu at the mouse (kept from the last layout).
struct RowClick {
    index: usize,
    right: bool,
    mouse: Cell<(f32, f32)>,
}

impl ClickHandler<ClientState> for RowClick {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let party_path = client_state().party();
        let Some(member) = state.get(&party_path).members.get(self.index) else {
            return;
        };
        let account_id = member.account_id;
        let (left, top) = self.mouse.get();
        queue.queue(InputEvent::Party(match self.right {
            true => PartyInput::OpenMenu { account_id, left, top },
            false => PartyInput::Select { account_id },
        }));
    }
}

/// The mouse wheel over the window (0x9E85C0): 3 rows a notch, up for a positive delta; the layout registers it only while the
/// list has rows to scroll to.
struct ListWheel;

impl ScrollHandler<ClientState> for ListWheel {
    fn handle_scroll(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, delta: f32) -> bool {
        let delta = if delta > 0.0 { -LIST_WHEEL } else { LIST_WHEEL };
        queue.queue(InputEvent::Party(PartyInput::ScrollList { delta }));
        true
    }
}

/// The UIScrollBar at (w - 15, 17), h - 58 high: SendMsg 0x9EA6EA..0x9EA72C and 0x9EA73D..0x9EA751.
const BAR: (f32, f32, f32) = (DESIGN.0 - 15.0, 17.0, DESIGN.1 - 58.0);

struct Body {
    agency: Send,
    setup: Send,
    create: Send,
    lock: Send,
    invite: Send,
    leave: Send,
    friend: Send,
    rows: Vec<[RowClick; 2]>,
    /// Scroll bar up arrow, down arrow, track above and below the thumb (msgs 7 by 1 / 9 / 0xA: a page of LIST_ROWS - 1).
    scrolls: [Send; 4],
    wheel: ListWheel,
}

impl Element<ClientState> for Body {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let origin = Origin {
            area: info.area,
            scale: current_fixed_scale(),
        };
        let party_path = client_state().party();
        let party = state.get(&party_path);
        let own_path = this_entity();
        let own = state.try_get(&own_path).map(|entity| entity.get_common());
        let own_id = own.map_or(0, |common| common.entity_id.0);

        // Rows from the first shown one (UIMessengerGroupWnd [0xF4]), as many as fit above the toolbar (0x9E8890).
        let scroll = clamp_list_scroll(party.list_scroll, 0, party.members.len());
        for (index, member) in party.members.iter().take(MAXIMUM_MEMBERS).skip(scroll).take(LIST_ROWS).enumerate() {
            let y = ROW * index as f32;
            let is_own = member.account_id == own_id;
            draw(layout, &format!("jobicon_{}", member.job), origin.at(5.0, y + 22.0, 25.0, 25.0), ORIGIN);
            if member.leader {
                draw(layout, "party_crown", origin.at(7.0, y + 16.0, 21.0, 10.0), ORIGIN);
            }
            text(layout, origin, 33.0, y + 26.0, &format!("Lv.{}", member.level), Color::BLACK, FONT);
            let name_color = match (is_own, member.online) {
                _ if party.selected == Some(member.account_id) => SELECTED_NAME,
                (true, _) => OWN_NAME,
                (false, true) => MEMBER_NAME,
                (false, false) => OFFLINE_NAME,
            };
            let map = crate::interface::skin::strings::map_name(&member.map_name);
            text(layout, origin, 55.0, y + 26.0, &format!("{}({map})", member.name), name_color, FONT);

            let (hp, max_hp) = match (is_own, own) {
                (true, Some(common)) => (common.health_points as u32, common.maximum_health_points as u32),
                _ => (member.hp, member.max_hp),
            };
            fill(layout, origin.at(47.0, y + 42.0, 60.0, 5.0), OUTLINE);
            fill(layout, origin.at(48.0, y + 43.0, 58.0, 3.0), Color::WHITE);
            if max_hp > 0 {
                let width = 58.0 * (hp.min(max_hp) as f32 / max_hp as f32);
                fill(layout, origin.at(48.0, y + 43.0, width, 3.0), HP_FILL);
                text(layout, origin, 113.0, y + 41.0, &format!("{hp}/{max_hp}"), Color::BLACK, SMALL);
            }

            let tag = match (is_own, member.online) {
                (true, _) => "party_me",
                (false, true) => "party_on",
                (false, false) => "party_off",
            };
            draw(layout, tag, origin.at(218.0, y + 39.0, 26.0, 11.0), ORIGIN);
        }

        // Toolbar band and buttons (mesbtn_left / mid / right, 7x20).
        let (band_left, band_right) = (0.0, DESIGN.0);
        draw(layout, "mesbtn_left", origin.at(band_left, TOOLBAR_Y, 7.0, 20.0), ORIGIN);
        let mut x = band_left + 7.0;
        while x < band_right - 7.0 {
            draw(layout, "mesbtn_mid", origin.at(x, TOOLBAR_Y, 7.0f32.min(band_right - 7.0 - x), 20.0), ORIGIN);
            x += 7.0;
        }
        draw(layout, "mesbtn_right", origin.at(band_right - 7.0, TOOLBAR_Y, 7.0, 20.0), ORIGIN);

        let slot = |index: usize| (TOOLBAR_X[index], TOOLBAR_Y, 26.0, 20.0);
        // Adventurer's Agency (msgstringtable 3514): opens UIAdvenPartyBoardWnd (0x9EA3A2).
        texture_button(layout, origin, "mesbtn_partymaster_01", slot(0), &self.agency);
        texture_button(layout, origin, "mesbtn_04", slot(1), &self.setup);
        texture_button(layout, origin, if party.locked { "mesbtn_06" } else { "mesbtn_07" }, slot(2), &self.lock);
        match party.name.is_empty() {
            true => texture_button(layout, origin, "mesbtn_08", slot(3), &self.create),
            false => {
                texture_button(layout, origin, "mesbtn_010", slot(3), &self.invite);
                texture_button(layout, origin, "mesbtn_09", slot(4), &self.leave);
                // Sort Mini Party Window (3983): the mini party window is not built, the button only draws.
                draw(layout, "mesbtn_011", origin.at(TOOLBAR_X[5], TOOLBAR_Y, 26.0, 20.0), ORIGIN);
            }
        }

        // The scroll bar (a child control: its presses come before the rows'). Nothing is drawn when every member fits.
        let total = party.members.len().min(MAXIMUM_MEMBERS);
        scroll_bar(layout, |y, height| origin.at(BAR.0, BAR.1 + y, 13.0, height), BAR.2, total, LIST_ROWS, scroll);
        let range = total.saturating_sub(LIST_ROWS);
        if range > 0 {
            // The thumb (UIScrollBar 0x550950) is as in the guild skill list; dragging it is not built, so it only takes the mouse.
            let track = BAR.2 - 26.0;
            let length = ((track as usize * LIST_ROWS / total) as f32).max(8.0);
            let thumb = 13.0 + (scroll.min(range) * (track - length).max(0.0) as usize / range) as f32;
            let parts = [
                (BAR.1 + 1.0, 13.0),
                (BAR.1 + BAR.2 - 14.0, 13.0),
                (BAR.1 + 13.0, thumb - 13.0),
                (BAR.1 + thumb + length, BAR.2 - 13.0 - thumb - length),
            ];
            for ((top, height), handler) in parts.into_iter().zip(&self.scrolls) {
                if height > 0.0 && origin.at(BAR.0, top, 13.0, height).check().run(layout) {
                    layout.register_click_handler(MouseButton::Left, handler);
                }
            }
            origin.at(BAR.0, BAR.1 + thumb, 13.0, length).check().run(layout);
        }

        // Rows after the toolbar and the scroll bar (the first hover check takes the mouse), only the shown ones.
        let shown_rows = LIST_ROWS.min(party.members.len().saturating_sub(scroll));
        for (shown, [left, right]) in self.rows.iter().skip(scroll).take(shown_rows).enumerate() {
            let top = ROWS_TOP + ROW * shown as f32;
            if origin.at(2.0, top, DESIGN.0 - 4.0, ROW).check().run(layout) {
                // The menu opens at the mouse in interface pixels (the units of `open_window_at`).
                let mouse = layout.to_interface_position(layout.get_mouse_position());
                right.mouse.set((mouse.left, mouse.top));
                layout.register_click_handler(MouseButton::Left, left);
                layout.register_click_handler(MouseButton::Right, right);
            }
        }

        // Footer: Friend / Party radios, "Cap" and the member count.
        let footer = DESIGN.1 - 19.0;
        // Radios and labels at the social-11 pixels (Friend radio at 4, labels 13 / 12 px right of the radios).
        if origin.at(4.0, footer + 3.0, 13.0 + text_width("Friend", FONT), 12.0).check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &self.friend);
        }
        if range > 0 {
            layout.register_scroll_handler(&self.wheel);
        }
        draw(layout, "radiobtn_off", origin.at(4.0, footer + 3.0, 12.0, 12.0), ORIGIN);
        text(layout, origin, 17.0, footer + 2.0, "Friend", Color::BLACK, FONT);
        draw(layout, "radiobtn_on", origin.at(64.0, footer + 3.0, 12.0, 12.0), ORIGIN);
        text(layout, origin, 76.0, footer + 2.0, "Party", Color::BLACK, FONT);
        if !party.name.is_empty() {
            text(layout, origin, 177.0, footer + 2.0, "Cap", Color::BLACK, FONT);
            draw(layout, "party_cap", origin.at(215.0, footer + 1.0, 38.0, 15.0), ORIGIN);
            let count = format!("{}/{MAXIMUM_MEMBERS}", party.members.len());
            text(layout, origin, 234.0 - text_width(&count, FONT) / 2.0, footer + 2.0, &count, Color::WHITE, FONT);
        }
    }
}

/// The party window (Alt+Z).
pub struct PartyWindow;

impl CustomWindow<ClientState> for PartyWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Party)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let body = Body {
            agency: Send(InputEvent::Party(PartyInput::ToggleAgency)),
            setup: Send(InputEvent::Party(PartyInput::OpenSetup { mode: SetupMode::Options })),
            create: Send(InputEvent::Party(PartyInput::OpenSetup { mode: SetupMode::Create })),
            lock: Send(InputEvent::Party(PartyInput::ToggleLock)),
            invite: Send(InputEvent::Party(PartyInput::OpenInvite)),
            leave: Send(InputEvent::Party(PartyInput::AskLeave)),
            friend: Send(InputEvent::ToggleFriendListWindow),
            rows: (0..MAXIMUM_MEMBERS)
                .map(|index| {
                    [false, true].map(|right| RowClick {
                        index,
                        right,
                        mouse: Cell::new((0.0, 0.0)),
                    })
                })
                .collect(),
            scrolls: [-1, 1, -(LIST_ROWS as isize - 1), LIST_ROWS as isize - 1]
                .map(|delta| Send(InputEvent::Party(PartyInput::ScrollList { delta }))),
            wheel: ListWheel,
        };
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),),
        };

        // "%s(%s)" (0xD67140) of msgstringtable 103 and the party name, or 103 alone outside a party.
        party_window!(client_state().party().title(), Self::window_class(), PARTY_FRAME, DESIGN, true, (elements,))
    }
}
