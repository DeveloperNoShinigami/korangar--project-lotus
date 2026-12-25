//! UIReputeWnd (MakeWindow 0x15A, kro_c1.exe ctor 0x9022A0, OnCreate 0x9024D0, OnDraw 0x902C50): 640 x 450, centred.
//! Every text of the window is bold.

use korangar_interface::layout::WindowLayout;
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::prelude::HorizontalAlignment;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::ReputationInput;
use super::data::ReputeData;
use super::state::{PER_PAGE, ReputationStatePathExt};
use crate::features::clan::windows::footer2;
use crate::features::party::windows::widgets::{Clicks, combo_rows, image_button, text_button};
use crate::features::party::windows::{Body, Draw, FONT, Origin, TITLE, edit_box, fill, party_window};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::renderer::LayoutExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (640.0, 450.0);
/// `original.ron` frame: title bar with text and the close button, no sys_base (0x57AF70 with 0).
const REPUTATION_FRAME: u32 = 1802;
/// The exe's size 15 text of the loading panel.
const LARGE: u8 = 11;
const FIELD: Color = Color::rgb_u8(239, 239, 239);
const FIELD_BORDER: Color = Color::rgb_u8(99, 99, 99);
const BLUE_GAUGE: Color = Color::rgb_u8(121, 146, 205);
const RED_GAUGE: Color = Color::rgb_u8(255, 0, 0);

struct Tip;

fn event(input: ReputationInput) -> InputEvent {
    InputEvent::Reputation(input)
}

fn bold_width(text: &str, size: u8) -> f32 {
    text.chars().filter_map(|ch| glyph(ch, size, true)).map(|glyph| f32::from(glyph.advance)).sum()
}

/// 0xA95920 with bold 1.
fn bold(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str, size: u8) {
    let area = origin.at(x, y, bold_width(text, size) + 2.0, f32::from(size) + 4.0);
    let alignment = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
    layout.add_bitmap_text(area, text, Color::BLACK, alignment, size, true, origin.scale);
}

/// 0xA97510: right edge at `x`.
fn bold_right(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str) {
    bold(layout, origin, x - bold_width(text, FONT), y, text, FONT);
}

/// 0xA8DCD0: 1 px outline.
fn outline(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, w, h): (f32, f32, f32, f32), color: Color) {
    fill(layout, origin.at(x, y, w, 1.0), color);
    fill(layout, origin.at(x, y + h - 1.0, w, 1.0), color);
    fill(layout, origin.at(x, y, 1.0, h), color);
    fill(layout, origin.at(x + w - 1.0, y, 1.0, h), color);
}

/// 0xA8E0A0: 1 px outline with stepped corners (12 rectangles).
fn chamfered_outline(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, w, h): (f32, f32, f32, f32), color: Color) {
    for (left, top, width, height) in [
        (x + 3.0, y, w - 6.0, 1.0),
        (x + 3.0, y + h - 1.0, w - 6.0, 1.0),
        (x, y + 3.0, 1.0, h - 6.0),
        (x + w - 1.0, y + 3.0, 1.0, h - 6.0),
        (x + 1.0, y + 1.0, 2.0, 1.0),
        (x + 1.0, y + h - 2.0, 2.0, 1.0),
        (x + w - 3.0, y + 1.0, 2.0, 1.0),
        (x + w - 3.0, y + h - 2.0, 2.0, 1.0),
        (x + 1.0, y + 2.0, 1.0, 1.0),
        (x + 1.0, y + h - 3.0, 1.0, 1.0),
        (x + w - 2.0, y + 2.0, 1.0, 1.0),
        (x + w - 2.0, y + h - 3.0, 1.0, 1.0),
    ] {
        fill(layout, origin.at(left, top, width, height), color);
    }
}

/// 0xA8E3F0: fill (x + 1, y + 1, w - 2, h - 2), then the chamfered outline.
fn chamfered_fill(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, w, h): (f32, f32, f32, f32), color: Color) {
    fill(layout, origin.at(x + 1.0, y + 1.0, w - 2.0, h - 2.0), color);
    chamfered_outline(layout, origin, (x, y, w, h), color);
}

struct Reputation {
    /// msgstringtable 3827 title, 3828 "%u / 1000 P", 3829 "Entire", 3830 "NOW LOADING..", 3777 "Search", 1053 "Prev",
    /// 1054 "Next", 3045 "Close".
    texts: [String; 8],
    data: &'static ReputeData,
}

impl Draw for Reputation {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().reputation();
        let reputation = state.get(&path);
        let (width, height) = DESIGN;
        let items: Vec<(String, Color)> = std::iter::once(self.texts[2].clone())
            .chain(self.data.groups.iter().map(|group| group.name.clone()))
            .map(|name| (name, Color::BLACK))
            .collect();

        // The open combo list lies over everything and takes the mouse first.
        if reputation.combo_open {
            layout.with_layer(|layout| {
                combo_rows(
                    layout,
                    origin,
                    clicks,
                    (8.0, 25.0, 122.0, 160.0),
                    &items,
                    reputation.combo,
                    0,
                    |index| event(ReputationInput::PickCombo(index)),
                    None,
                )
            });
        }

        footer2(layout, origin, width, height);
        outline(layout, origin, (0.0, 16.0, width, height - 29.0 - 17.0 + 2.0), Color::rgb_u8(198, 198, 198));
        fill(layout, origin.at(0.0, 17.0, width, 1.0), Color::BLACK);

        // Children: the group combo (8, 25) 122 x 18, the search edit (136, 25) 200 x 18, Search (336, 25), the arrows
        // (567, 402) / (623, 402) and Close (589, 425).
        let hovered = clicks.area(layout, origin.at(8.0, 25.0, 122.0, 18.0), event(ReputationInput::ToggleCombo));
        fill(layout, origin.at(8.0, 25.0, 122.0, 18.0), FIELD_BORDER);
        fill(layout, origin.at(9.0, 26.0, 120.0, 16.0), FIELD);
        if let Some((label, _)) = items.get(reputation.combo) {
            crate::features::party::windows::text(layout, origin, 10.0, 28.0, label, FIELD_BORDER, FONT);
        }
        let arrow = if hovered || reputation.combo_open { "txtbox_btn_b" } else { "txtbox_btn_a" };
        draw(layout, arrow, origin.at(112.0, 25.0, 18.0, 18.0), ORIGIN);
        fill(layout, origin.at(136.0, 25.0, 200.0, 18.0), FIELD_BORDER);
        fill(layout, origin.at(137.0, 26.0, 198.0, 16.0), FIELD);
        if image_button(layout, origin, clicks, "repute_search", (336.0, 25.0, 33.0, 18.0), event(ReputationInput::Search)) {
            layout.add_tooltip(&self.texts[4], Tip.tooltip_id());
        }
        for (x, name, next, tip) in [(567.0, "repute_arrow_prev", false, 5), (623.0, "repute_arrow_next", true, 6)] {
            let enabled = match next {
                true => reputation.pages > reputation.page,
                false => reputation.page > 1,
            };
            let area = origin.at(x, 402.0, 7.0, 11.0);
            // A disabled arrow keeps its art (no disabled bitmap is set) and ignores clicks.
            let hovered = match enabled {
                true => clicks.area(layout, area, event(ReputationInput::Page { next })),
                false => area.check().run(layout),
            };
            if hovered {
                layout.add_tooltip(&self.texts[tip], Tip.tooltip_id());
            }
            draw(layout, name, area, ORIGIN);
        }
        text_button(layout, origin, clicks, (589.0, 425.0, 42.0), &self.texts[7], event(ReputationInput::Close));

        // 0x902D1A: no successful 0x0B8D yet.
        if reputation.loading {
            chamfered_outline(layout, origin, (225.0, 155.0, 190.0, 140.0), Color::rgb_u8(132, 148, 206));
            chamfered_fill(layout, origin, (226.0, 156.0, 188.0, 138.0), Color::rgb_u8(222, 231, 255));
            chamfered_fill(layout, origin, (231.0, 161.0, 178.0, 128.0), Color::WHITE);
            draw(layout, "notice_poring", origin.at(288.0, 182.0, 65.0, 49.0), ORIGIN);
            let loading = &self.texts[3];
            let x = 225.0 + ((190.0 - bold_width(loading, LARGE)) / 2.0).trunc();
            let area = origin.at(x, 260.0, bold_width(loading, LARGE) + 2.0, f32::from(LARGE) + 4.0);
            let alignment = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
            layout.add_bitmap_text(area, loading, Color::rgb_u8(130, 148, 200), alignment, LARGE, true, origin.scale);
            return;
        }

        for (slot, id) in reputation.page_ids().iter().enumerate().take(PER_PAGE) {
            let Some(info) = self.data.info(*id) else { continue };
            let (x, y) = (316.0 * (slot & 1) as f32, 86.0 * (slot >> 1) as f32);
            let panel = match reputation.highlights.contains(id) {
                true => "repute_bg_highlight",
                false => "repute_bg_info",
            };
            draw(layout, panel, origin.at(x + 7.0, y + 50.0, 310.0, 82.0), ORIGIN);
            bold(layout, origin, x + 12.0, y + 56.0, &info.name, FONT);

            let points = reputation.points_of(*id);
            let (amount, slots, light, gauge) = match points < 0 {
                true => (points.unsigned_abs(), info.max_negative / 1000, "repute_light_red", RED_GAUGE),
                false => (points as u64, info.max_positive / 1000, "repute_light_blue", BLUE_GAUGE),
            };
            for light in 0..slots.max(0) {
                draw(layout, "repute_light_empty", origin.at(x + 12.0 + 14.0 * light as f32, y + 72.0, 12.0, 12.0), ORIGIN);
            }
            let full = amount / 1000;
            // Not clamped to the slots (0x902FB0).
            for index in 0..full {
                draw(layout, light, origin.at(x + 12.0 + 14.0 * index as f32, y + 72.0, 12.0, 12.0), ORIGIN);
            }
            let rest = amount - full * 1000;
            fill(layout, origin.at(x + 12.0, y + 100.0, (rest as f32 / 1000.0 * 299.0).trunc(), 6.0), gauge);
            bold_right(layout, origin, x + 311.0, y + 114.0, &self.texts[1].replacen("%u", &rest.to_string(), 1));
        }

        if reputation.group_row {
            fill(layout, origin.at(375.0, 26.0, 256.0, 16.0), FIELD);
            outline(layout, origin, (374.0, 25.0, 258.0, 18.0), FIELD_BORDER);
            bold(layout, origin, 377.0, 29.0, "GROUP :", FONT);
            bold_right(layout, origin, 627.0, 29.0, &format!("{} P", reputation.group_total));
            let icon = match reputation.group_total {
                0 => "repute_light_empty",
                total if total > 0 => "repute_light_blue",
                _ => "repute_light_red",
            };
            draw(layout, icon, origin.at(439.0, 28.0, 12.0, 12.0), ORIGIN);
        }

        // 0x903440: " / " centred in 49 px at 574, the page right of it, the count left.
        let slash = bold_width(" / ", FONT);
        bold(layout, origin, 574.0 + ((49.0 - slash) / 2.0).trunc(), 402.0, " / ", FONT);
        bold_right(layout, origin, (574.0 + (49.0 - slash) * 0.5).trunc(), 402.0, &reputation.page.to_string());
        bold(layout, origin, (574.0 + (49.0 + slash) * 0.5).trunc(), 402.0, &reputation.pages.to_string(), FONT);
    }
}

/// The reputation window. `texts`: msgstringtable 3827 3828 3829 3830 3777 1053 1054 3045.
pub struct ReputationWindow {
    pub texts: [String; 8],
    pub data: &'static ReputeData,
}

impl CustomWindow<ClientState> for ReputationWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Reputation)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct SearchField;

        let title = self.texts[0].clone();
        let search = client_state().reputation().search();
        let body = Body::new(Reputation {
            texts: self.texts,
            data: self.data,
        });
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),
                at(138.0, 27.0 - TITLE, 196.0, 14.0, edit_box!(search, 20, SearchField, "")),
            ),
        };

        party_window!(title, Self::window_class(), REPUTATION_FRAME, DESIGN, true, (elements,))
    }
}
