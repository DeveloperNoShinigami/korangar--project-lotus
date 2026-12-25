//! Adventurer's Agency windows of kro_c1.exe (art `uiadventureragency\`):
//!
//! - UIAdvenPartyBoardWnd (0x144, 480x340; OnCreate 0xA2EA70, OnDraw 0xA315D0, SendMsg 0xA32390): bg_agencylist, level
//!   boxes (25x14) at (10, 24) / (46, 24), purpose combo (76, 22), role toggles at (160 / 178 / 196 / 214, 23), the search
//!   box (116x14) at (238, 24), btn_search (354, 22), btn_initialize (401, 22), btn_refresh (452, 22), the recruitment
//!   banner (id 0x22D / 0x22C) at (1, 49), ten btn_list rows at (1, 73 + 24 i) ("%d~%d" at (11, 5), purpose (64, 5), roles
//!   at (109 + 18 r, 3), memo (192, 5) clipped to 119, name (315, 5)), arrows at (199, 319) / (265, 319), Close (42 wide,
//!   x w - 52, y 317) and msgstringtable 3375 (label + 10, left of Close by 5; id 0x192, shown with an own recruitment).
//! - UIRegisterPartyWnd (0x143, 220x215; 0xA301C0 / 0xA31C10 / 0xA332E0) and UIApplyForPartyWnd (0x159, 220x190; 0xA2FEB0
//!   / 0xA31650 / 0xA330F0): bg_agency_register, labels at (10, 23 + 24 n), Edit / Register / Join at (108, 165), PM at
//!   (51, 165), close at (173, 165) (btn_close / a 3045 text button), 3370 in lines of 0x28 at (9, 136 + 12 i).
//! - UIRequestJoinPartyWnd (0x146, 220x160; 0xA31110 / 0xA31C80 / 0xA33630): bg_agency_admit, the job icon (12, 29),
//!   msgstringtable 3378 at (43, 20 / 30), the level under the job icon (centred on x 25, y 56), btn_block_on / _off
//!   (7, 81) with 3518 at (31, 81), Accept (122, 136), Refuse (169, 136).
//! - Titles 3504 / 3356 / 3368 / 3505 on the title bar art (0x57AF70).

use korangar_interface::layout::WindowLayout;
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::widgets::{Clicks, combo_list, image_button, text_button, text_button_width};
use super::{AGENCY_FRAME, AGENCY_SMALL_FRAME, Body, Draw, FONT, Origin, SMALL, TITLE, edit_box, fill, party_window, text, text_width};
use crate::features::party::agency::{AgencyEntry, PAGE_ROWS};
use crate::features::party::state::Combo;
use crate::features::party::{PartyInput, PartyStatePathExt};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const BOARD_DESIGN: Design = (480.0, 340.0);
const REGISTER_DESIGN: Design = (220.0, 215.0);
const APPLY_DESIGN: Design = (220.0, 190.0);
const REQUEST_DESIGN: Design = (220.0, 160.0);
const LEVEL_FIELD: Color = Color::rgb_u8(0xF2, 0xF2, 0xF2);
const REGISTER_FIELD: Color = Color::rgb_u8(0xE8, 0xE8, 0xE8);
const RED: Color = Color::rgb_u8(0xFF, 0x00, 0x00);
const GHOST: Color = Color::rgb_u8(0x99, 0x99, 0x99);
/// Tank, healer, dealer, support.
const ROLE_ART: [&str; 4] = ["btn_job_def", "btn_job_heal", "btn_job_atk", "btn_job_buf"];
/// [A4] of the purpose combos (0xA2F9ED / 0xA30E2D).
const LIST_HEIGHT: f32 = 126.0;

struct Tip;

fn party_event(event: PartyInput) -> InputEvent {
    InputEvent::Party(event)
}

/// The title bar drawn over the background art (0x57AF70 with 1): titlebar_left (0, 0), titlebar_right (`width` - 12, 0),
/// then ceil((`width` - 24) / 12) full titlebar_mid tiles from x 12, so on widths that don't divide the last tile
/// overdraws the right cap, sys_base (3, 3), the label white at (19, 4) under black at (18, 3).
pub(crate) fn title(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, width: f32, label: &str) {
    draw(layout, "titlebar_left", origin.at(0.0, 0.0, 12.0, 17.0), ORIGIN);
    draw(layout, "titlebar_right", origin.at(width - 12.0, 0.0, 12.0, 17.0), ORIGIN);
    let mut x = 12.0;
    while x < width - 12.0 {
        draw(layout, "titlebar_mid", origin.at(x, 0.0, 12.0, 17.0), ORIGIN);
        x += 12.0;
    }
    draw(layout, "sys_base", origin.at(3.0, 3.0, 11.0, 11.0), ORIGIN);
    text(layout, origin, 19.0, 4.0, label, Color::WHITE, FONT);
    text(layout, origin, 18.0, 3.0, label, Color::BLACK, FONT);
}

/// UIComboBoxDef2Wnd (OnCreate 0x5544A0, OnDraw 0x558360): no frame, the label at (2, 3) and btn_dropdown (18x18,
/// `uiadventureragency\`) at the right end; the list (UIComboBoxEx2) 126 high below it.
#[allow(clippy::too_many_arguments)]
fn agency_combo<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    (x, y, width): (f32, f32, f32),
    combo: Combo,
    items: &[(String, Color)],
    chosen: usize,
    open: bool,
) {
    let hovered = clicks.area(layout, origin.at(x, y, width, 18.0), party_event(PartyInput::ToggleCombo(combo)));
    let label = items.get(chosen).map_or("", |(label, _)| label.as_str());
    text(layout, origin, x + 2.0, y + 3.0, label, Color::BLACK, FONT);
    let art = match (open, hovered) {
        (true, _) => "agency_dropdown_press",
        (false, true) => "agency_dropdown_hover",
        (false, false) => "agency_dropdown",
    };
    draw(layout, art, origin.at(x + width - 18.0, y, 18.0, 18.0), ORIGIN);
}

/// 0xA84AA0: `text` in lines of at most `limit` characters, broken before the last word that starts inside the limit
/// (a line keeps its trailing space; the next one skips leading spaces); "\n" breaks too.
fn word_lines(text: &str, limit: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest: Vec<char> = text.chars().collect();
    loop {
        let skip = rest.iter().take_while(|ch| **ch == ' ').count();
        rest.drain(..skip);
        if rest.is_empty() {
            return lines;
        }
        if let Some(newline) = rest.iter().take(limit).position(|ch| *ch == '\n') {
            lines.push(rest[..newline].iter().collect());
            rest.drain(..=newline);
            continue;
        }
        if rest.len() <= limit {
            lines.push(rest.iter().collect());
            return lines;
        }
        let cut = (1..limit).rev().find(|&index| rest[index - 1] == ' ' && rest[index] != ' ').unwrap_or(limit);
        lines.push(rest[..cut].iter().collect());
        rest.drain(..cut);
    }
}

/// UITextViewer SendMsg 0x1D: `text` cut every `limit` characters.
fn char_lines(text: &str, limit: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars.chunks(limit).map(|chunk| chunk.iter().collect()).collect()
}

/// msgstringtable 3370 of the register / apply windows: UIStaticText lines (9, 136 + 12 i), font 11, red (0xA30C55).
fn rules(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, label: &str) {
    for (index, line) in word_lines(label, 0x28).iter().enumerate() {
        text(layout, origin, 9.0, 136.0 + 12.0 * index as f32, line, RED, SMALL);
    }
}

fn roles(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y): (f32, f32), roles: [bool; 4]) {
    for (index, on) in roles.into_iter().enumerate() {
        let art = format!("{}_{}", ROLE_ART[index], if on { "on" } else { "off" });
        draw(layout, &art, origin.at(x + 18.0 * index as f32, y, 16.0, 16.0), ORIGIN);
    }
}

/// `text` cut to `width` px.
fn clipped(text: &str, width: f32) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if text_width(&out, FONT) > width {
            out.pop();
            break;
        }
    }
    out
}

fn purpose_items(texts: &[String]) -> Vec<(String, Color)> {
    texts.iter().map(|text| (text.clone(), Color::BLACK)).collect()
}

/// One recruitment on a btn_list row at window y `y`.
fn entry_row(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, y: f32, entry: &AgencyEntry, purposes: &[String]) {
    let level = format!("{}~{}", entry.minimum_level, entry.maximum_level);
    text(layout, origin, 12.0, y + 5.0, &level, Color::BLACK, FONT);
    let purpose = purposes.get(usize::from(entry.purpose)).map_or("", String::as_str);
    text(layout, origin, 65.0, y + 5.0, purpose, Color::BLACK, FONT);
    roles(layout, origin, (110.0, y + 3.0), entry.roles);
    text(layout, origin, 193.0, y + 5.0, &clipped(&entry.memo, 119.0), Color::BLACK, FONT);
    text(layout, origin, 316.0, y + 5.0, &entry.name, Color::BLACK, FONT);
}

/// UIAdvenPartyBoardWnd.
pub struct AgencyWindow {
    /// msgstringtable 3504 (title), 3377 3360..3365 (purposes), 3420 3491 3444 3508 (roles), 3419, 3366, 3367, 3357,
    /// 3045, 3375.
    pub texts: Vec<String>,
}

struct BoardBody {
    texts: Vec<String>,
}

impl Draw for BoardBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let party_path = client_state().party();
        let party = state.get(&party_path);
        let agency = &party.agency;
        let purposes = &self.texts[1..=7];
        let items = purpose_items(purposes);
        let open = party.booking.combo == Some(Combo::BoardPurpose);
        if open {
            layout.with_layer(|layout| {
                combo_list(
                    layout,
                    origin,
                    clicks,
                    (76.0, 22.0, 76.0, LIST_HEIGHT),
                    Combo::BoardPurpose,
                    &items,
                    usize::from(agency.purpose),
                    party.booking.combo_scroll,
                )
            });
        }

        draw(layout, "bg_agencylist", origin.at(0.0, 0.0, BOARD_DESIGN.0, BOARD_DESIGN.1), ORIGIN);
        title(layout, origin, BOARD_DESIGN.0, &self.texts[0]);
        fill(layout, origin.at(10.0, 24.0, 25.0, 14.0), LEVEL_FIELD);
        fill(layout, origin.at(46.0, 24.0, 25.0, 14.0), LEVEL_FIELD);
        text(layout, origin, 36.0, 25.0, "~", Color::BLACK, FONT);
        fill(layout, origin.at(238.0, 24.0, 116.0, 14.0), Color::WHITE);
        if party.agency_search.is_empty() {
            text(layout, origin, 240.0, 25.0, &self.texts[12], GHOST, FONT);
        }
        agency_combo(layout, origin, clicks, (76.0, 22.0, 76.0), Combo::BoardPurpose, &items, usize::from(agency.purpose), open);
        for (index, on) in agency.roles.into_iter().enumerate() {
            let x = 160.0 + 18.0 * index as f32;
            if clicks.area(layout, origin.at(x, 23.0, 16.0, 16.0), party_event(PartyInput::AgencyRole(index))) {
                layout.add_tooltip(&self.texts[8 + index], Tip.tooltip_id());
            }
            let art = format!("{}_{}", ROLE_ART[index], if on { "on" } else { "off" });
            draw(layout, &art, origin.at(x, 23.0, 16.0, 16.0), ORIGIN);
        }
        if image_button(layout, origin, clicks, "agency_search", (354.0, 22.0, 40.0, 18.0), party_event(PartyInput::AgencySearch)) {
            layout.add_tooltip(&self.texts[13], Tip.tooltip_id());
        }
        if image_button(layout, origin, clicks, "agency_initialize", (401.0, 22.0, 44.0, 18.0), party_event(PartyInput::AgencyReset)) {
            layout.add_tooltip(&self.texts[14], Tip.tooltip_id());
        }
        image_button(layout, origin, clicks, "agency_refresh", (452.0, 22.0, 18.0, 18.0), party_event(PartyInput::AgencyRefresh));

        // The recruitment banner: the own recruitment (0x22C, edit) or the label (0x22D, new).
        let banner = origin.at(1.0, 49.0, 478.0, 22.0);
        let hovered = clicks.area(layout, banner, party_event(PartyInput::OpenRegister));
        match agency.own.as_ref() {
            Some(own) => {
                draw(layout, "btn_recruit_on", banner, ORIGIN);
                entry_row(layout, origin, 49.0, own, purposes);
            }
            None => {
                draw(layout, if hovered { "btn_recruit_press" } else { "btn_recruit" }, banner, ORIGIN);
                let label = &self.texts[15];
                text(layout, origin, 1.0 + (478.0 - text_width(label, FONT)) / 2.0, 54.0, label, Color::BLACK, FONT);
            }
        }

        let pages = agency.entries.len().div_ceil(PAGE_ROWS).max(1);
        let page = agency.page.clamp(1, pages);
        for (row, entry) in agency.entries.iter().skip((page - 1) * PAGE_ROWS).take(PAGE_ROWS).enumerate() {
            let y = 73.0 + 24.0 * row as f32;
            let hovered = clicks.area(layout, origin.at(1.0, y, 478.0, 22.0), party_event(PartyInput::AgencyRow(row)));
            draw(layout, if hovered { "btn_list_over" } else { "btn_list" }, origin.at(1.0, y, 478.0, 22.0), ORIGIN);
            entry_row(layout, origin, y, entry, purposes);
        }

        let (left, right) = (page > 1, page < pages);
        match left {
            true => {
                image_button(layout, origin, clicks, "btn_list_left", (199.0, 319.0, 16.0, 16.0), party_event(PartyInput::AgencyPage(page - 1)));
            }
            false => draw(layout, "btn_list_left_disable", origin.at(199.0, 319.0, 16.0, 16.0), ORIGIN),
        }
        match right {
            true => {
                image_button(layout, origin, clicks, "btn_list_right", (265.0, 319.0, 16.0, 16.0), party_event(PartyInput::AgencyPage(page + 1)));
            }
            false => draw(layout, "btn_list_right_disable", origin.at(265.0, 319.0, 16.0, 16.0), ORIGIN),
        }
        let counter = format!("{page} / {pages}");
        text(layout, origin, 240.0 - text_width(&counter, FONT) / 2.0, 320.0, &counter, Color::BLACK, FONT);

        let close_x = BOARD_DESIGN.0 - 42.0 - 10.0;
        text_button(layout, origin, clicks, (close_x, 317.0, 42.0), &self.texts[16], party_event(PartyInput::CloseAgency));
        if agency.own.is_some() {
            let label = &self.texts[17];
            let width = text_button_width(label, 0.0);
            text_button(layout, origin, clicks, (close_x - width - 5.0, 317.0, width), label, party_event(PartyInput::AgencyStop));
        }
    }
}

impl CustomWindow<ClientState> for AgencyWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyAgency)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct MinimumField;
        struct MaximumField;
        struct SearchField;

        let party = client_state().party();
        let elements = fixed_layout! {
            width: BOARD_DESIGN.0,
            height: BOARD_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(BOARD_DESIGN),
            children: (
                at(0.0, 0.0, BOARD_DESIGN.0, BOARD_DESIGN.1 - TITLE, Body::new(BoardBody { texts: self.texts })),
                at(10.0, 24.0 - TITLE, 25.0, 14.0, edit_box!(party.agency_minimum(), 3, MinimumField, "")),
                at(46.0, 24.0 - TITLE, 25.0, 14.0, edit_box!(party.agency_maximum(), 3, MaximumField, "")),
                at(238.0, 24.0 - TITLE, 116.0, 14.0, edit_box!(party.agency_search(), 36, SearchField, "")),
            ),
        };

        party_window!(String::new(), Self::window_class(), AGENCY_FRAME, BOARD_DESIGN, false, (elements,))
    }
}

/// UIRegisterPartyWnd.
pub struct RegisterWindow {
    /// msgstringtable 3368 (title), 3415, 408, 3369, 504, 3359, 3376 (edit) / 3371, 3370, 3045, the leader name, then the
    /// purposes 3377 3360..3365.
    pub texts: Vec<String>,
    pub edit: bool,
}

struct RegisterBody {
    texts: Vec<String>,
}

impl Draw for RegisterBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let party_path = client_state().party();
        let party = state.get(&party_path);
        let agency = &party.agency;
        let items = purpose_items(&self.texts[10..=16]);
        let open = party.booking.combo == Some(Combo::RegisterPurpose);
        let chosen = usize::from(agency.register_purpose);
        if open {
            layout.with_layer(|layout| {
                combo_list(
                    layout,
                    origin,
                    clicks,
                    (60.0, 70.0, 63.0, LIST_HEIGHT),
                    Combo::RegisterPurpose,
                    &items,
                    chosen,
                    party.booking.combo_scroll,
                )
            });
        }

        draw(layout, "bg_agency_register", origin.at(0.0, 0.0, 220.0, 190.0), ORIGIN);
        title(layout, origin, REGISTER_DESIGN.0, &self.texts[0]);
        for (index, label) in self.texts[1..=5].iter().enumerate() {
            text(layout, origin, 10.0, 23.0 + 24.0 * index as f32, label, Color::BLACK, FONT);
        }
        text(layout, origin, 86.0, 50.0, "~", Color::BLACK, FONT);
        text(layout, origin, 60.0, 23.0, &self.texts[9], Color::BLACK, FONT);
        fill(layout, origin.at(60.0, 47.0, 25.0, 16.0), REGISTER_FIELD);
        fill(layout, origin.at(96.0, 47.0, 25.0, 16.0), REGISTER_FIELD);
        fill(layout, origin.at(60.0, 119.0, 139.0, 14.0), REGISTER_FIELD);
        agency_combo(layout, origin, clicks, (60.0, 70.0, 63.0), Combo::RegisterPurpose, &items, chosen, open);
        for (index, on) in agency.register_roles.into_iter().enumerate() {
            let x = 60.0 + 18.0 * index as f32;
            clicks.area(layout, origin.at(x, 95.0, 16.0, 16.0), party_event(PartyInput::RegisterRole(index)));
            let art = format!("{}_{}", ROLE_ART[index], if on { "on" } else { "off" });
            draw(layout, &art, origin.at(x, 95.0, 16.0, 16.0), ORIGIN);
        }
        rules(layout, origin, &self.texts[7]);
        let label = &self.texts[6];
        text_button(layout, origin, clicks, (108.0, 165.0, text_button_width(label, 0.0)), label, party_event(PartyInput::AgencyRegister));
        image_button(layout, origin, clicks, "btn_close", (173.0, 165.0, 42.0, 20.0), party_event(PartyInput::CloseRegister));
    }
}

impl CustomWindow<ClientState> for RegisterWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyRegister)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct MinimumField;
        struct MaximumField;
        struct MemoField;

        let _ = self.edit;
        let party = client_state().party();
        let elements = fixed_layout! {
            width: REGISTER_DESIGN.0,
            height: REGISTER_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(REGISTER_DESIGN),
            children: (
                at(0.0, 0.0, REGISTER_DESIGN.0, REGISTER_DESIGN.1 - TITLE, Body::new(RegisterBody { texts: self.texts })),
                at(60.0, 48.0 - TITLE, 25.0, 14.0, edit_box!(party.register_minimum(), 3, MinimumField, "")),
                at(96.0, 48.0 - TITLE, 25.0, 14.0, edit_box!(party.register_maximum(), 3, MaximumField, "")),
                at(60.0, 119.0 - TITLE, 139.0, 14.0, edit_box!(party.register_memo(), 36, MemoField, "")),
            ),
        };

        party_window!(String::new(), Self::window_class(), AGENCY_SMALL_FRAME, REGISTER_DESIGN, false, (elements,))
    }
}

/// UIApplyForPartyWnd.
pub struct ApplyWindow {
    /// msgstringtable 3368 (title), 3415, 408, 3369, 504, 3359, 3374, 3373, 3045, 3370, then the purposes.
    pub texts: Vec<String>,
}

struct ApplyBody {
    texts: Vec<String>,
}

impl Draw for ApplyBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let party_path = client_state().party();
        let Some(entry) = state.get(&party_path).agency.apply.as_ref() else { return };
        draw(layout, "bg_agency_register", origin.at(0.0, 0.0, 220.0, 190.0), ORIGIN);
        title(layout, origin, APPLY_DESIGN.0, &self.texts[0]);
        for (index, label) in self.texts[1..=5].iter().enumerate() {
            text(layout, origin, 10.0, 25.0 + 24.0 * index as f32, label, Color::BLACK, FONT);
        }
        // 0xA94DF0 clips the name to 0x77.
        text(layout, origin, 60.0, 25.0, &clipped(&entry.name, 119.0), Color::BLACK, FONT);
        text(layout, origin, 60.0, 49.0, &format!("{}~{}", entry.minimum_level, entry.maximum_level), Color::BLACK, FONT);
        let purpose = self.texts.get(10 + usize::from(entry.purpose)).map_or("", String::as_str);
        text(layout, origin, 60.0, 73.0, purpose, Color::BLACK, FONT);
        roles(layout, origin, (60.0, 95.0), entry.roles);
        text(layout, origin, 60.0, 121.0, &entry.memo, Color::BLACK, FONT);
        rules(layout, origin, &self.texts[9]);
        let (whisper, join) = (&self.texts[6], &self.texts[7]);
        text_button(layout, origin, clicks, (51.0, 165.0, text_button_width(whisper, 52.0)), whisper, party_event(PartyInput::ApplyWhisper));
        text_button(layout, origin, clicks, (108.0, 165.0, text_button_width(join, 60.0)), join, party_event(PartyInput::ApplyJoin));
        // Class 0x521400 text button with msgstringtable 3045 (0xA2FFC0).
        let close = &self.texts[8];
        text_button(layout, origin, clicks, (173.0, 165.0, text_button_width(close, 0.0)), close, party_event(PartyInput::CloseApply));
    }
}

impl CustomWindow<ClientState> for ApplyWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyApply)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let elements = fixed_layout! {
            width: APPLY_DESIGN.0,
            height: APPLY_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(APPLY_DESIGN),
            children: (
                at(0.0, 0.0, APPLY_DESIGN.0, APPLY_DESIGN.1 - TITLE, Body::new(ApplyBody { texts: self.texts })),
            ),
        };

        party_window!(String::new(), Self::window_class(), AGENCY_SMALL_FRAME, APPLY_DESIGN, false, (elements,))
    }
}

/// UIRequestJoinPartyWnd: one 0x0AE7 request.
pub struct JoinRequestWindow {
    /// msgstringtable 3378 (filled), 3489, 3490, 3518, 3505 (title).
    pub texts: Vec<String>,
    pub job: u16,
    pub level: u16,
}

struct RequestBody {
    texts: Vec<String>,
    message: Vec<String>,
    block_lines: Vec<String>,
    job: u16,
    job_name: String,
    level: String,
}

/// UITextViewer [B4] 0: the box is cleared with [DC] before its lines.
const BLOCK_FIELD: Color = Color::rgb_u8(0xD7, 0xC6, 0xBC);

impl Draw for RequestBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let party_path = client_state().party();
        let block = state.get(&party_path).agency.block;
        draw(layout, "bg_agency_admit", origin.at(0.0, 0.0, REQUEST_DESIGN.0, REQUEST_DESIGN.1), ORIGIN);
        title(layout, origin, REQUEST_DESIGN.0, &self.texts[4]);
        // The job icon button (0xA31176: 25x25 at (12, 29)) with the job name as its tooltip (0xA337AD).
        let icon = origin.at(12.0, 29.0, 25.0, 25.0);
        if icon.check().run(layout) {
            layout.add_tooltip(&self.job_name, Tip.tooltip_id());
        }
        draw(layout, &format!("jobicon_{}", self.job), icon, ORIGIN);
        text(layout, origin, 25.0 - text_width(&self.level, FONT) / 2.0, 56.0, &self.level, Color::BLACK, FONT);
        // UITextViewer 167x60 at (43, 20) with exactly three lines, else (43, 30) (0xA3389D); lines of 18 at (3, 4).
        let top = if self.message.len() == 3 { 20.0 } else { 30.0 };
        fill(layout, origin.at(43.0, top, 167.0, 60.0), Color::WHITE);
        for (index, line) in self.message.iter().enumerate() {
            text(layout, origin, 46.0, top + 4.0 + 18.0 * index as f32, line, Color::BLACK, FONT);
        }
        image_button(
            layout,
            origin,
            clicks,
            if block { "btn_block_on" } else { "btn_block_off" },
            (7.0, 81.0, 24.0, 47.0),
            party_event(PartyInput::ToggleJoinBlock),
        );
        // UITextViewer 182x47 at (31, 81): 30 characters a line, lines of 15.
        fill(layout, origin.at(31.0, 81.0, 182.0, 47.0), BLOCK_FIELD);
        for (index, line) in self.block_lines.iter().enumerate() {
            text(layout, origin, 34.0, 85.0 + 15.0 * index as f32, line, Color::BLACK, FONT);
        }
        let (accept, refuse) = (&self.texts[1], &self.texts[2]);
        text_button(layout, origin, clicks, (122.0, 136.0, text_button_width(accept, 42.0)), accept, party_event(PartyInput::JoinAnswer { accept: true }));
        text_button(layout, origin, clicks, (169.0, 136.0, text_button_width(refuse, 42.0)), refuse, party_event(PartyInput::JoinAnswer { accept: false }));
    }
}

impl CustomWindow<ClientState> for JoinRequestWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyJoinRequest)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let message = char_lines(&self.texts[0], 0x23);
        let block_lines = char_lines(&self.texts[3], 0x1E);
        let body = RequestBody {
            texts: self.texts,
            message,
            block_lines,
            job: self.job,
            job_name: crate::interface::skin::strings::job_name(ragnarok_packets::JobId(self.job)),
            level: self.level.to_string(),
        };
        let elements = fixed_layout! {
            width: REQUEST_DESIGN.0,
            height: REQUEST_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(REQUEST_DESIGN),
            children: (
                at(0.0, 0.0, REQUEST_DESIGN.0, REQUEST_DESIGN.1 - TITLE, Body::new(body)),
            ),
        };

        party_window!(String::new(), Self::window_class(), AGENCY_SMALL_FRAME, REQUEST_DESIGN, false, (elements,))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_like_the_exe() {
        assert_eq!(word_lines("* Please respect the rules of the server.", 0x28), ["* Please respect the rules of the ", "server."]);
        assert_eq!(word_lines("short", 0x28), ["short"]);
        assert_eq!(word_lines("a\nb", 0x28), ["a", "b"]);
        assert_eq!(char_lines("Block party request from this player.", 0x1E), ["Block party request from this ", "player."]);
        assert_eq!(char_lines("[okbot2] has requested to join the party.", 0x23).len(), 2);
    }
}