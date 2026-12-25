//! Shared drawing of the package's windows: `^RRGGBB` colour runs (the exe's UI text control) and the 8 piece grey border.

use korangar_interface::layout::WindowLayout;

use crate::features::party::windows::{FONT, Origin, fill, text, text_width};
use crate::graphics::Color;
use crate::state::ClientState;

/// Splits `text` into runs at the `^RRGGBB` codes (the colour stays until the next code, black at the start).
pub(super) fn runs(text: &str) -> Vec<(String, Color)> {
    let mut out = vec![(String::new(), Color::BLACK)];
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '^' && chars.clone().take(6).filter(char::is_ascii_hexdigit).count() == 6 {
            let code: String = chars.by_ref().take(6).collect();
            let value = u32::from_str_radix(&code, 16).unwrap_or(0);
            out.push((String::new(), Color::rgb_u8((value >> 16) as u8, (value >> 8) as u8, value as u8)));
        } else if let Some(last) = out.last_mut() {
            last.0.push(ch);
        }
    }
    out
}

/// Width of the visible text (colour codes take none).
pub(super) fn rich_width(text: &str) -> f32 {
    runs(text).iter().map(|(run, _)| text_width(run, FONT)).sum()
}

/// Draws `text` with its colour runs at (x, y) of the window.
pub(super) fn rich(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, content: &str) {
    let mut left = x;
    for (run, color) in runs(content) {
        text(layout, origin, left, y, &run, color, FONT);
        left += text_width(&run, FONT);
    }
}

/// Centred in a `width` wide window like the exe: `(width - text width) / 2`, truncated.
pub(super) fn centered(width: f32, content: &str) -> f32 {
    ((width - rich_width(content)) / 2.0).trunc()
}

/// One character per step, a line breaks before the character that would pass `width` (colour codes take none).
pub(super) fn wrap(content: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let (mut line, mut sum) = (String::new(), 0.0);
    let mut chars = content.chars();
    while let Some(ch) = chars.next() {
        if ch == '^' && chars.clone().take(6).filter(char::is_ascii_hexdigit).count() == 6 {
            line.push(ch);
            line.extend(chars.by_ref().take(6));
            continue;
        }
        let advance = text_width(ch.encode_utf8(&mut [0; 4]), FONT);
        if sum + advance > width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            sum = 0.0;
        }
        line.push(ch);
        sum += advance;
    }
    lines.push(line);
    lines
}

/// The 1 px 0x8E8E8E border with its rounded corners (8 pieces, OnDraw 0x5CE01F-0x5CE0E8).
pub(super) fn grey_border(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, color: Color, (w, h): (f32, f32)) {
    for (x, y, width, height) in [
        (2.0, 0.0, w - 4.0, 1.0),
        (1.0, 1.0, 1.0, 1.0),
        (0.0, 2.0, 1.0, h - 4.0),
        (1.0, h - 2.0, 1.0, 1.0),
        (w - 2.0, 1.0, 1.0, 1.0),
        (w - 1.0, 2.0, 1.0, h - 4.0),
        (2.0, h - 1.0, w - 4.0, 1.0),
        (w - 2.0, h - 2.0, 1.0, 1.0),
    ] {
        fill(layout, origin.at(x, y, width, height), color);
    }
}

/// `%m/%d %H:%M` of a server time stamp in the local time zone (strftime(localtime), 0x5CDC51).
pub(super) fn stamp(format: &str, seconds: u32) -> String {
    chrono::DateTime::from_timestamp(i64::from(seconds), 0)
        .map(|time| time.with_timezone(&chrono::Local).format(format).to_string())
        .unwrap_or_default()
}
