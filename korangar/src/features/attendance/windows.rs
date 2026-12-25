//! The attendance window (UIAttendanceWnd, ctor 0xAA9FD0, OnCreate 0xAAA6C0, OnDraw 0xAAAA40, click 0xAAB1xx).
//! `check_attendance\attendance_bg.bmp` (488 x 413) is the whole window: the exe draws it at (0, 0) and has no title strip
//! or frame (the 17 px strip of the frame only drags it).
//!
//! OnCreate: the OK button (`bt_ok_normal` / `bt_ok_press`, 146 x 30) is moved to (0xAA, 0x178) (0xAAA91F..0xAAA92B); the
//! banner child (441 x 41, `accountlimit_default.bmp`) is centred at y 0x55 (0xAAA9E0..0xAAAA11).
//! OnDraw: msg 0xD89 centred over the window at (0, 0x29), size 13 bold, COLORREF 0x203F66; the period line (msg 0xD8A) at
//! (0, 0x46), size 12 bold, 0x3950A4; "D-day" (msg 0xD8E) at (0x159, 0x121) width 0x6D, size 14 bold, 0x595939; the
//! day counter at (0x170, 0x135) width 0x36, size 22 bold, white; msg 0xD8F at (0x1A9, 0x13E); the 5 x 4 day grid: the cell
//! of day i (0-based) is at column i % 5, row i / 5, the day label (msg 0xD8B, 0xA44F3B, size 12, bold, width 0x3A) at
//! (0x1A + 62 c, 0x8C + 64 r), the reward icon at (0x2B + 62 c, 0x6D + 64 r) and the slot highlight (`bt_slot_a / b / press`,
//! 58 x 60) of the day to claim at (0x1A + 62 c, 0x5F + 64 r) while the claim is open ([this + 0x98] == 1).
//!
//! Unproven (no value decoded): the event period and the D-day counter (the exe reads the event end date from a table
//! behind [0x115C5DC] + 0xC, 0xAAA6ED..0xAAA79F, that the server does not send), the reward icons of the day cells (items
//! of the same table, 0xAAAFF4 .. 0xAAB084), the number of days (the bitmap holds 5 x 4 cells, 20 are shown) and the vertical placement
//! of the wrapped claim prompt right of the grid (0xAAAE69..0xAAAEF7, x 0x157, width 0x70, size 12, 0x613CA5).

use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::AttendanceInput;
use crate::features::cash_shop::windows::{Align, colorref, put};
use crate::features::party::windows::widgets::{Clicks, image_button};
use crate::features::party::windows::{Body, Draw, Origin, TITLE, party_window};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::renderer::LayoutExt;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (488.0, 413.0);
const ATTENDANCE_FRAME: u32 = 2303;
pub(crate) const DAYS: usize = 20;
/// The prompt box right of the grid (0xAAAED2 / 0xAAAED6).
const PROMPT_X: f32 = 343.0;
const PROMPT_WIDTH: f32 = 112.0;

struct Attendance {
    /// msgstringtable 0xD89 with the server name filled in.
    title: String,
    /// msgstringtable 0xD8B (`day %d`).
    day: String,
    /// msgstringtable 0xD8C (`Click the item to claim day %d reward`).
    claim: String,
    /// msgstringtable 0xD8D (`You have claimed day %d reward`).
    claimed: String,
}

fn fill_day(template: &str, day: usize) -> String {
    template.replacen("%d", &day.to_string(), 1)
}

/// Greedy word wrap of the prompt into the 112 px box (0xA8FEC0).
fn wrap(text: &str, width: f32) -> Vec<String> {
    let extent = |value: &str| value.chars().map(|ch| crate::interface::skin::bitmap_font::glyph(ch, 9, false).map_or(0.0, |glyph| f32::from(glyph.advance))).sum::<f32>();
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if extent(&format!("{line} {word}")) <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

impl Draw for Attendance {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let attendance_path = client_state().attendance();
        let attendance = state.get(&attendance_path);
        // 0xAAAA9C..0xAAAABB: the bitmap at (0, 0), over the strip as well.
        draw(layout, "att_bg", origin.at(0.0, 0.0, 488.0, 413.0), ORIGIN);

        put(layout, origin, 0.0, 41.0, Align::Center(DESIGN.0), &self.title, colorref(0x203F66), 13, true);
        // The grid (0xAAAFC2..0xAAB154): the label of every day.
        for index in 0..DAYS {
            let (column, row) = ((index % 5) as f32, (index / 5) as f32);
            put(layout, origin, 26.0 + 62.0 * column, 140.0 + 64.0 * row, Align::Center(58.0), &fill_day(&self.day, index + 1), colorref(0xA44F3B), 12, true);
        }

        // The reward icon of every day (0xAAAFF4..0xAAB084): (0x2B + 62 (day - 1) % 5, 0x6D + 64 (day - 1) / 5), 0xA4B750.
        let shop_path = client_state().cash_shop();
        let shop = state.get(&shop_path);
        for (day, item_id, _count) in &attendance.rewards {
            let index = (*day as usize).saturating_sub(1);
            if let Some(texture) = shop.icon(*item_id).filter(|_| index < DAYS) {
                let area = origin.at(43.0 + 62.0 * (index % 5) as f32, 109.0 + 64.0 * (index / 5) as f32, 24.0, 24.0);
                layout.add_texture(area, texture.clone(), Color::WHITE, false);
            }
        }

        // The slot of the day to claim ([this + 0x9C], 0xAAAF40..0xAAAFBD); the claim button of the grid cell.
        let today = attendance.counter as usize;
        if !attendance.claimed && today < DAYS {
            let (column, row) = ((today % 5) as f32, (today / 5) as f32);
            image_button(layout, origin, clicks, "att_slot", (26.0 + 62.0 * column, 95.0 + 64.0 * row, 58.0, 60.0), InputEvent::Attendance(AttendanceInput::Claim));
        }

        // The prompt (msg 0xD8C while the claim is open, else 0xD8D with the claimed day).
        let prompt = match attendance.claimed {
            false => fill_day(&self.claim, today + 1),
            true => fill_day(&self.claimed, today),
        };
        for (line, text) in wrap(&prompt, PROMPT_WIDTH).iter().enumerate() {
            put(layout, origin, PROMPT_X, 80.0 + 12.0 * line as f32, Align::Center(PROMPT_WIDTH), text, colorref(0x613CA5), 12, true);
        }

        image_button(layout, origin, clicks, "att_ok", (170.0, 376.0, 146.0, 30.0), InputEvent::Attendance(AttendanceInput::Claim));
    }
}

/// The attendance window. `title`: msgstringtable 0xD89 with the server name; the other fields are 0xD8B / 0xD8C / 0xD8D.
pub struct AttendanceWindow {
    pub title: String,
    pub day: String,
    pub claim: String,
    pub claimed: String,
}

impl CustomWindow<ClientState> for AttendanceWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Attendance)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let body = Body::new(Attendance {
            title: self.title,
            day: self.day,
            claim: self.claim,
            claimed: self.claimed,
        });
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),),
        };
        party_window!(String::new(), Self::window_class(), ATTENDANCE_FRAME, DESIGN, true, (elements,))
    }
}
