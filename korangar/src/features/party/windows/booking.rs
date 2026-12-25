//! Party booking windows of kro_c1.exe:
//!
//! - UISeekPartyListWnd (MakeWindow 0xA9, 550x350; OnCreate 0x5C7D70, OnDraw 0x5CF140, SendMsg 0x5DA1A0): labels at
//!   (10, 23 / 45 / 70), the level box (40x16) at (50, 20), combos region (50, 43) 150, map (220, 43) 200, group (50, 68)
//!   150, job (220, 68) 200 (lists 80 high), Notice (430, 43), btn_find (480, 37); headers at y 104, five rows of 40 from
//!   y 125 (frame CECECE at (20, y - 1, 510, 40), selected 739CEF); Recruit link (10, 328), direct_chat (70, 326) with
//!   msgstringtable 1834 at (100, 330), btn_help (440, 326), btn_ok (505, 326).
//! - UISeekPartyMBWnd (0xA8, 360x350; 0x5C91C0 / 0x5CF490 / 0x5DACA0): level box (50, 20), region (50, 43) 100, map
//!   (155, 43) 190, group (50, 68) 150, job checkboxes at (54, 99 + 25 i) and (180, 99 + 25 (i - 8)); OK (267, 326),
//!   cancel (314, 326).
//! - UISeekPartyWnd (0xA4, 152x199; 0x5C9D60 / 0x5CF560 / 0x5DB330): the seekparty animation at (1, 18) (a frame per
//!   1000 ms), the elapsed "%02d:%02d:%02d" at (10, 179), btn_rewrite (60, 175), btn_cancel (106, 175).
//! - UISeekPartyUpdateWnd (0xAA, 152x199, SendMsg 0x5D62C0): grp_online / grp_offline per wanted job at (10, 25 + 25 i),
//!   btn_ok (60, 175).
//! - UIPartyBookingHelpWnd (0xAD, 320x199; 0x5C6E40 / 0x5CE8B0): `GetPartyBookingHelp()` at (10, 25) in 300 x 164.

use korangar_interface::layout::WindowLayout;
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::widgets::{BORDER, Clicks, FIELD, checkbox, combo, combo_list, image_button};
use super::{
    BOOKING_FRAME, BOOKING_HELP_FRAME, BOOKING_LIST_FRAME, Body, Draw, FONT, Origin, RECRUIT_FRAME, TITLE, edit_box, fill, party_window,
    text, text_width,
};
use crate::features::party::booking::{self, NO_JOB, group_codes};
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

const LIST_DESIGN: Design = (550.0, 350.0);
const RECRUIT_DESIGN: Design = (360.0, 350.0);
const SMALL_DESIGN: Design = (152.0, 199.0);
const HELP_DESIGN: Design = (320.0, 199.0);
const ROWS: usize = 5;
const ROW_HEIGHT: f32 = 40.0;
const ROWS_TOP: f32 = 125.0;
const ROW_FRAME: Color = Color::rgb_u8(0xCE, 0xCE, 0xCE);
const ROW_SELECTED: Color = Color::rgb_u8(0x73, 0x9C, 0xEF);
/// The Recruit link (0xEFB700 as BGR).
const LINK: Color = Color::rgb_u8(0x00, 0xB7, 0xEF);
const GHOST: Color = Color::rgb_u8(0x99, 0x99, 0x99);
const LIST_HEIGHT: f32 = 80.0;
/// Frames of the five seekparty animations (type_00 .. type_04).
const ANIMATION_FRAMES: [u64; 5] = [6, 6, 18, 12, 12];

struct Tip;

fn party_event(event: PartyInput) -> InputEvent {
    InputEvent::Party(event)
}

/// Job labels by code (0..=63), then "Select All" and the groups 1..8 (index 64 + group).
fn group_label(labels: &[String], group: usize) -> String {
    labels.get(64 + group).cloned().unwrap_or_default()
}

fn plain(items: impl IntoIterator<Item = String>) -> Vec<(String, Color)> {
    items.into_iter().map(|item| (item, Color::BLACK)).collect()
}

/// The maps of lua region `region` with their row colours.
fn map_items(region: usize) -> Vec<(String, Color)> {
    booking::data().regions.get(region).map_or_else(Vec::new, |region| {
        region
            .maps
            .iter()
            .map(|map| {
                let color = map.color.map_or(Color::BLACK, |(red, green, blue)| Color::rgb_u8(red, green, blue));
                (map.name.clone(), color)
            })
            .collect()
    })
}

/// A box drawn under a transparent text box: border in the text colour, E8E8E8 inside.
fn field(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, width, height): (f32, f32, f32, f32)) {
    fill(layout, origin.at(x, y, width, height), BORDER);
    fill(layout, origin.at(x + 1.0, y + 1.0, width - 2.0, height - 2.0), FIELD);
}

/// The combo list of `open` (one of `lists`), drawn in a layer above the window and hit-tested first.
fn open_list<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    open: Option<Combo>,
    scroll: usize,
    lists: Vec<(Combo, (f32, f32, f32), Vec<(String, Color)>, usize)>,
) {
    let Some(open) = open else { return };
    let Some((combo, (x, y, width), items, chosen)) = lists.into_iter().find(|list| list.0 == open) else {
        return;
    };
    layout.with_layer(|layout| combo_list(layout, origin, clicks, (x, y, width, LIST_HEIGHT), combo, &items, chosen, scroll));
}

/// UISeekPartyListWnd.
pub struct BookingListWindow {
    /// msgstringtable 1689 (title), 408, 1698, 504, 1694, 1697, 407, 1834, 1763, 1764, 1766.
    pub texts: Vec<String>,
    pub labels: Vec<String>,
}

struct ListBody {
    texts: Vec<String>,
    labels: Vec<String>,
}

impl Draw for ListBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let party_path = client_state().party();
        let party = state.get(&party_path);
        let booking = &party.booking;
        let data = booking::data();
        let [region, map, group, job] = booking.search;

        let regions = plain(data.regions.iter().map(|region| region.name.clone()));
        let maps = if region == 0 { Vec::new() } else { map_items(region) };
        let groups = plain((0..=8).map(|group| group_label(&self.labels, group)));
        let jobs = plain(group_codes(group).map(|code| self.labels[usize::from(code)].clone()));
        open_list(layout, origin, clicks, booking.combo, booking.combo_scroll, vec![
            (Combo::SearchRegion, (50.0, 43.0, 150.0), regions.clone(), region),
            (Combo::SearchMap, (220.0, 43.0, 200.0), maps.clone(), map),
            (Combo::SearchGroup, (50.0, 68.0, 150.0), groups.clone(), group),
            (Combo::SearchJob, (220.0, 68.0, 200.0), jobs.clone(), job),
        ]);

        for (y, label) in [(23.0, &self.texts[1]), (45.0, &self.texts[2]), (70.0, &self.texts[3])] {
            text(layout, origin, 10.0, y, label, Color::BLACK, FONT);
        }
        field(layout, origin, (50.0, 20.0, 40.0, 16.0));
        let open = booking.combo;
        combo(layout, origin, clicks, (50.0, 43.0, 150.0), Combo::SearchRegion, &regions, region, open == Some(Combo::SearchRegion));
        combo(layout, origin, clicks, (220.0, 43.0, 200.0), Combo::SearchMap, &maps, map, open == Some(Combo::SearchMap));
        combo(layout, origin, clicks, (50.0, 68.0, 150.0), Combo::SearchGroup, &groups, group, open == Some(Combo::SearchGroup));
        combo(layout, origin, clicks, (220.0, 68.0, 200.0), Combo::SearchJob, &jobs, job, open == Some(Combo::SearchJob));
        checkbox(
            layout,
            origin,
            clicks,
            (430.0, 43.0, 13.0 + text_width(&self.texts[4], FONT), 12.0),
            ("checkbox_1", "checkbox_0", 10.0),
            booking.notice,
            &self.texts[4],
            party_event(PartyInput::ToggleNotice),
        );
        image_button(layout, origin, clicks, "btn_find", (480.0, 37.0, 42.0, 20.0), party_event(PartyInput::BookingSearch));

        for (x, label) in [(33.0, &self.texts[5]), (106.0, &self.texts[6]), (220.0, &self.texts[1]), (365.0, &self.texts[2])] {
            text(layout, origin, x, 104.0, label, Color::BLACK, FONT);
        }

        // Five slots per page; the "more" row (more_info.bmp) follows the last entry.
        let slots = booking.results.len() + usize::from(booking.more);
        let pages = slots.div_ceil(ROWS).max(1);
        let page = booking.page.min(pages - 1);
        let list_area = origin.at(20.0, ROWS_TOP - 1.0, 510.0, ROW_HEIGHT * ROWS as f32);
        clicks.wheel(
            layout,
            list_area,
            party_event(PartyInput::BookingPage(page.saturating_sub(1))),
            party_event(PartyInput::BookingPage((page + 1).min(pages - 1))),
        );
        for slot in 0..ROWS {
            let index = page * ROWS + slot;
            let y = ROWS_TOP + ROW_HEIGHT * slot as f32;
            match booking.results.get(index) {
                Some(entry) => {
                    clicks.area(layout, origin.at(20.0, y - 1.0, 510.0, ROW_HEIGHT), party_event(PartyInput::BookingSelect(index)));
                    fill(layout, origin.at(20.0, y - 1.0, 510.0, ROW_HEIGHT), ROW_FRAME);
                    let inner = if booking.selected == Some(index) { ROW_SELECTED } else { Color::WHITE };
                    fill(layout, origin.at(21.0, y, 508.0, ROW_HEIGHT - 2.0), inner);
                    text(layout, origin, 22.0, y + 4.0, &booking::entry_time(entry.expire_time), Color::BLACK, FONT);
                    text(layout, origin, 76.0, y + 4.0, &entry.name, Color::BLACK, FONT);
                    text(layout, origin, 215.0, y + 4.0, &booking::level_range(entry.level, booking::maximum_level()), Color::BLACK, FONT);
                    text(layout, origin, 280.0, y + 4.0, &data.map_text(entry.map_id), Color::BLACK, FONT);
                    let jobs = booking::jobs_text(&entry.jobs, |code| self.labels.get(usize::from(code)).cloned().unwrap_or_default());
                    text(layout, origin, 22.0, y + 22.0, &jobs, Color::BLACK, FONT);
                }
                None if booking.more && index == booking.results.len() => {
                    image_button(layout, origin, clicks, "more_info", (22.0, y + 1.0, 200.0, 30.0), party_event(PartyInput::BookingMore));
                }
                None => {}
            }
        }

        let link_width = text_width(&self.texts[8], FONT);
        if clicks.area(layout, origin.at(10.0, 328.0, link_width, 14.0), party_event(PartyInput::OpenRecruit)) {
            layout.add_tooltip(&self.texts[9], Tip.tooltip_id());
        }
        text(layout, origin, 10.0, 328.0, &self.texts[8], LINK, FONT);
        image_button(layout, origin, clicks, "direct_chat", (70.0, 326.0, 30.0, 20.0), party_event(PartyInput::BookingWhisper));
        text(layout, origin, 100.0, 330.0, &self.texts[7], Color::BLACK, FONT);
        image_button(layout, origin, clicks, "btn_booking_help", (440.0, 326.0, 54.0, 20.0), party_event(PartyInput::OpenBookingHelp));
        image_button(layout, origin, clicks, "btn_ok", (505.0, 326.0, 42.0, 20.0), party_event(PartyInput::CloseBookingList));
    }
}

impl CustomWindow<ClientState> for BookingListWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyBookingList)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct LevelField;

        // [edi+0x94]: msgstringtable 1689 until a search sets the status (0x5DA517).
        let title = client_state().party().booking_title();
        let level_path = client_state().party().seek_level();
        let elements = fixed_layout! {
            width: LIST_DESIGN.0,
            height: LIST_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(LIST_DESIGN),
            children: (
                at(0.0, 0.0, LIST_DESIGN.0, LIST_DESIGN.1 - TITLE, Body::new(ListBody { texts: self.texts, labels: self.labels })),
                at(51.0, 21.0 - TITLE, 38.0, 14.0, edit_box!(level_path, 3, LevelField, "")),
            ),
        };

        party_window!(title, Self::window_class(), BOOKING_LIST_FRAME, LIST_DESIGN, true, (elements,))
    }
}

/// UISeekPartyMBWnd.
pub struct RecruitWindow {
    /// msgstringtable 1688 (title), 408, 1698, 504, 1949.
    pub texts: Vec<String>,
    pub labels: Vec<String>,
}

struct RecruitBody {
    texts: Vec<String>,
    labels: Vec<String>,
}

impl Draw for RecruitBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let party_path = client_state().party();
        let party = state.get(&party_path);
        let booking = &party.booking;
        let data = booking::data();
        let [region, map, group] = booking.recruit;

        let regions = plain(data.recruit_regions().map(|(_, region)| region.name.clone()));
        let maps = data.recruit_regions().nth(region).map_or_else(Vec::new, |(index, _)| map_items(index));
        let groups = plain((1..=8).map(|group| group_label(&self.labels, group)));
        open_list(layout, origin, clicks, booking.combo, booking.combo_scroll, vec![
            (Combo::RecruitRegion, (50.0, 43.0, 100.0), regions.clone(), region),
            (Combo::RecruitMap, (155.0, 43.0, 190.0), maps.clone(), map),
            (Combo::RecruitGroup, (50.0, 68.0, 150.0), groups.clone(), group),
        ]);

        for (y, label) in [(23.0, &self.texts[1]), (45.0, &self.texts[2]), (70.0, &self.texts[3])] {
            text(layout, origin, 10.0, y, label, Color::BLACK, FONT);
        }
        field(layout, origin, (50.0, 20.0, 40.0, 16.0));
        if party.recruit_level.is_empty() {
            text(layout, origin, 95.0, 22.0, &self.texts[4], GHOST, FONT);
        }
        let open = booking.combo;
        combo(layout, origin, clicks, (50.0, 43.0, 100.0), Combo::RecruitRegion, &regions, region, open == Some(Combo::RecruitRegion));
        combo(layout, origin, clicks, (155.0, 43.0, 190.0), Combo::RecruitMap, &maps, map, open == Some(Combo::RecruitMap));
        combo(layout, origin, clicks, (50.0, 68.0, 150.0), Combo::RecruitGroup, &groups, group, open == Some(Combo::RecruitGroup));

        for (index, code) in group_codes(group + 1).enumerate() {
            let (x, y) = match index < 8 {
                true => (54.0, 99.0 + 25.0 * index as f32),
                false => (180.0, 99.0 + 25.0 * (index - 8) as f32),
            };
            let label = &self.labels[usize::from(code)];
            checkbox(
                layout,
                origin,
                clicks,
                (x, y, 13.0 + text_width(label, FONT), 12.0),
                ("checkbox_1", "checkbox_0", 10.0),
                booking.recruit_jobs.contains(&code),
                label,
                party_event(PartyInput::ToggleRecruitJob(code)),
            );
        }

        image_button(layout, origin, clicks, "btn_ok", (267.0, 326.0, 42.0, 20.0), party_event(PartyInput::RecruitOk));
        image_button(layout, origin, clicks, "btn_cancel", (314.0, 326.0, 42.0, 20.0), party_event(PartyInput::CloseRecruit));
    }
}

impl CustomWindow<ClientState> for RecruitWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyRecruit)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct LevelField;

        let title = self.texts[0].clone();
        let level_path = client_state().party().recruit_level();
        let elements = fixed_layout! {
            width: RECRUIT_DESIGN.0,
            height: RECRUIT_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(RECRUIT_DESIGN),
            children: (
                at(0.0, 0.0, RECRUIT_DESIGN.0, RECRUIT_DESIGN.1 - TITLE, Body::new(RecruitBody { texts: self.texts, labels: self.labels })),
                at(51.0, 21.0 - TITLE, 38.0, 14.0, edit_box!(level_path, 3, LevelField, "")),
            ),
        };

        party_window!(title, Self::window_class(), RECRUIT_FRAME, RECRUIT_DESIGN, true, (elements,))
    }
}

/// UISeekPartyWnd: the own recruitment.
pub struct BookingWindow {
    /// "%s - %d~%d" of msgstringtable 1754 and the level range.
    pub title: String,
}

struct OwnBody;

impl Draw for OwnBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let party_path = client_state().party();
        let Some(own) = state.get(&party_path).booking.own.as_ref() else { return };
        let elapsed = own.since.elapsed();
        let frames = ANIMATION_FRAMES[own.kind % 5];
        let frame = (elapsed.as_millis() as u64 / 1000) % frames;
        draw(layout, &format!("seekparty_{}_{frame}", own.kind % 5), origin.at(1.0, 18.0, 150.0, 150.0), ORIGIN);
        let seconds = elapsed.as_secs();
        let time = format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60);
        text(layout, origin, 10.0, 179.0, &time, Color::BLACK, FONT);
        image_button(layout, origin, clicks, "btn_rewrite", (60.0, 175.0, 42.0, 20.0), party_event(PartyInput::OpenBookingEdit));
        image_button(layout, origin, clicks, "btn_cancel", (106.0, 175.0, 42.0, 20.0), party_event(PartyInput::CancelBooking));
    }
}

impl CustomWindow<ClientState> for BookingWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyBooking)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let elements = fixed_layout! {
            width: SMALL_DESIGN.0,
            height: SMALL_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(SMALL_DESIGN),
            children: (
                at(0.0, 0.0, SMALL_DESIGN.0, SMALL_DESIGN.1 - TITLE, Body::new(OwnBody)),
            ),
        };

        party_window!(self.title, Self::window_class(), BOOKING_FRAME, SMALL_DESIGN, false, (elements,))
    }
}

/// UISeekPartyUpdateWnd: which wanted jobs stay.
pub struct BookingEditWindow {
    pub title: String,
    pub labels: Vec<String>,
}

struct EditBody {
    labels: Vec<String>,
}

impl Draw for EditBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let party_path = client_state().party();
        let booking = &state.get(&party_path).booking;
        let Some(own) = booking.own.as_ref() else { return };
        for (index, code) in own.jobs.iter().enumerate().filter(|(_, code)| **code != NO_JOB) {
            let label = self.labels.get(usize::from(*code)).map_or("", String::as_str);
            let y = 25.0 + 25.0 * index as f32;
            checkbox(
                layout,
                origin,
                clicks,
                (10.0, y, 18.0 + text_width(label, FONT), 15.0),
                ("grp_online", "grp_offline", 15.0),
                booking.edit_jobs[index],
                label,
                party_event(PartyInput::ToggleEditJob(index)),
            );
        }
        image_button(layout, origin, clicks, "btn_ok", (60.0, 175.0, 42.0, 20.0), party_event(PartyInput::EditOk));
    }
}

impl CustomWindow<ClientState> for BookingEditWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyBookingEdit)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let elements = fixed_layout! {
            width: SMALL_DESIGN.0,
            height: SMALL_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(SMALL_DESIGN),
            children: (
                at(0.0, 0.0, SMALL_DESIGN.0, SMALL_DESIGN.1 - TITLE, Body::new(EditBody { labels: self.labels })),
            ),
        };

        party_window!(self.title, Self::window_class(), BOOKING_FRAME, SMALL_DESIGN, true, (elements,))
    }
}

/// UIPartyBookingHelpWnd.
pub struct BookingHelpWindow {
    /// msgstringtable 1716.
    pub title: String,
}

/// `text` broken into lines of at most `width` px (at spaces where possible).
fn wrap(text: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split(['\r', '\n']).filter(|line| !line.is_empty()) {
        let mut line = String::new();
        for word in paragraph.split_inclusive(' ') {
            if !line.is_empty() && text_width(&(line.clone() + word), FONT) > width {
                lines.push(std::mem::take(&mut line));
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    lines
}

struct HelpBody {
    lines: Vec<String>,
}

impl Draw for HelpBody {
    fn draw<'a>(&'a self, _: &'a Clicks, _: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        for (index, line) in self.lines.iter().enumerate().take(11) {
            text(layout, origin, 10.0, 25.0 + 14.0 * index as f32, line, Color::BLACK, FONT);
        }
    }
}

impl CustomWindow<ClientState> for BookingHelpWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::PartyBookingHelp)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let lines = wrap(&booking::data().help, 300.0);
        let elements = fixed_layout! {
            width: HELP_DESIGN.0,
            height: HELP_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(HELP_DESIGN),
            children: (
                at(0.0, 0.0, HELP_DESIGN.0, HELP_DESIGN.1 - TITLE, Body::new(HelpBody { lines })),
            ),
        };

        party_window!(self.title, Self::window_class(), BOOKING_HELP_FRAME, HELP_DESIGN, true, (elements,))
    }
}
