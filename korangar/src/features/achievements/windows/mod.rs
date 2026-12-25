//! UIAchievementWnd (MakeWindow 0x10E at 0x63AB2D, object 0xB8, ctor 0xA25560, Create 0xA27D40 / 750 x 468 via 0xA8D8C0).
//! Every position, size and colour below is read from the exe: the children are placed in Create 0xA27D40 (upper bar
//! (0, 17) 750 x 46, tab column (0, 63) 102 wide, list (102, 63) 320 x 405 with five 81 px rows, detail page (422, 63)
//! 328 x 405, summary (102, 63) 648 x 404), the drawing is UIAchUpperWnd 0xA2A350, the tab column 0xA26CB0, the list
//! 0xA29230 (scroll bar 0xA29880), the summary 0xA29A30, the detail page 0xA2A750 with its goal lines 0xA2C420 and the
//! progress bar 0xA2A990. Text sizes 12 (and 11 / 10) are drawn with the bitmap font heights 9 (and 8). COLORREFs are BGR.

use std::collections::HashMap;

use korangar_interface::layout::WindowLayout;
use korangar_interface::layout::area::Area;
use korangar_interface::layout::tooltip::TooltipExt;
use korangar_interface::prelude::HorizontalAlignment;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::AchievementsInput;
use super::data::{AchievementData, MAJORS};
use super::state::{LIST_ROWS, date};
use crate::features::party::windows::widgets::Clicks;
use crate::features::party::windows::{Body, Draw, FONT, Origin, SMALL, TITLE, party_window};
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

const DESIGN: Design = (750.0, 468.0);
/// `original.ron` frame 1810: title bar with text and the close button.
const FRAME: u32 = 1810;

/// msgstringtable ids of the window texts, in the order of [`AchievementWindow::texts`]: title 2646, score 2647,
/// Progress 2650, Recent completed 2651, Achieved 2679, Title 2685, Disable Title 2686, the seven tab names
/// (2656 2657 2661 2668 2671 2674 2678), then the sub tab names of the majors 1..=5 (3 + 6 + 2 + 2 + 3), then
/// Complete 3106 and Incomplete 3107 (UIAchUpperWnd 0xC22 / 0xC23).
pub const TEXT_IDS: [u32; 32] = [
    2646, 2647, 2650, 2651, 2679, 2685, 2686, 2656, 2657, 2661, 2668, 2671, 2674, 2678, 2658, 2659, 2660, 2662, 2663, 2664, 2665, 2666, 2667,
    2669, 2670, 2672, 2673, 2675, 2676, 2677, 3106, 3107,
];
/// (first text index, count) of the sub tabs per major 1..=6.
const SUB_TABS: [(usize, usize); MAJORS] = [(14, 3), (17, 6), (23, 2), (25, 2), (27, 3), (0, 0)];
/// The tab column shows at most three sub tabs (0xA27D40: `[tab + 0xC4] = 3`).
const SUB_VISIBLE: usize = 3;
const GROUP_ICONS: [&str; 23] = [
    "eat", "see", "adventure", "chatting", "battle", "hear", "goal_level", "job_change", "goal_status", "taming", "chatting_dying", "chatting20",
    "add_friend", "party", "marry", "baby", "spend_zeny", "spend_item", "enchant_success", "enchant_fail", "get_item", "get_zeny", "goal_achieve",
];

/// COLORREF (0xBBGGRR) of the exe.
const fn rgb(colorref: u32) -> Color {
    Color::rgb_u8((colorref & 0xFF) as u8, ((colorref >> 8) & 0xFF) as u8, (colorref >> 16) as u8)
}

const TEXT: Color = rgb(0xA55239);
const PALE: Color = rgb(0xA55A63);
const NAVY: Color = rgb(0x582708);
const BROWN: Color = rgb(0x044C58);
const LIGHT: Color = rgb(0xC9977D);
const DARK: Color = rgb(0x995736);
const ORANGE: Color = rgb(0x4189E6);
const BLACK: Color = Color::BLACK;

/// Names of the reward items and buffs, resolved when the window opens (the detail page shows them like the exe).
#[derive(Default)]
pub struct RewardNames {
    pub items: HashMap<u32, String>,
    pub buffs: HashMap<u32, String>,
}

/// Marks the tooltip of the reward item box.
struct ItemTooltip;

fn event(input: AchievementsInput) -> InputEvent {
    InputEvent::Achievements(input)
}

/// A solid rectangle drawn in texture order (over the bitmaps drawn before it; `fill` would sit below them).
fn solid(layout: &mut WindowLayout<'_, ClientState>, area: Area, color: Color) {
    layout.add_fill(area, color);
}

/// Bitmap font height of an exe text size (12 -> 9, 11 and 10 -> 8).
fn height(size: u8) -> u8 {
    if size >= 12 { FONT } else { SMALL }
}

fn width(text: &str, size: u8, bold: bool) -> f32 {
    let size = height(size);
    text.chars().filter_map(|ch| glyph(ch, size, bold)).map(|glyph| f32::from(glyph.advance)).sum()
}

/// A95920 / A97510 / A95D70: text at `x`, `y` (window coordinates).
fn put(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str, color: Color, size: u8, bold: bool) {
    let area = origin.at(x, y, width(text, size, bold) + 2.0, f32::from(height(size)) + 4.0);
    let alignment = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
    layout.add_bitmap_text(area, text, color, alignment, height(size), bold, origin.scale);
}

/// A97510: right aligned at `x`.
fn right(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str, color: Color, size: u8) {
    put(layout, origin, x - width(text, size, false), y, text, color, size, false);
}

/// A95D70: centred in `box_width`.
fn centre(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, box_width): (f32, f32, f32), text: &str, color: Color, size: u8) {
    put(layout, origin, x + ((box_width - width(text, size, true)) / 2.0).trunc(), y, text, color, size, true);
}

/// UIAchProgress draw 0xA2A990: two one pixel frames, the white field and the fill (`width * percent / 100`).
fn bar(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, w, h): (f32, f32, f32, f32), (current, total): (u32, u32)) {
    let frame = rgb(0xDAA896);
    solid(layout, origin.at(x, y, w, h), Color::WHITE);
    solid(layout, origin.at(x + 1.0, y + 1.0, w - 2.0, h - 2.0), frame);
    solid(layout, origin.at(x + 2.0, y + 2.0, w - 4.0, h - 4.0), Color::WHITE);
    if total > 0 && current <= total {
        let percent = (current as f32 * 100.0 / total as f32).trunc();
        let filled = (w * percent / 100.0).trunc();
        if percent > 0.0 {
            solid(layout, origin.at(x + 2.0, y + 2.0, filled.min(w - 4.0), h - 4.0), rgb(0xC78A71));
        }
    }
}

/// Greedy word wrap to `limit` px (12 px text).
fn wrap(text: &str, limit: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if width(&candidate, 12, false) > limit && !line.is_empty() {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn icon_key(group: &str) -> Option<String> {
    let lower = group.to_lowercase();
    GROUP_ICONS.contains(&lower.as_str()).then(|| format!("ach_icon_{lower}"))
}

struct Achievement {
    /// See [`TEXT_IDS`].
    texts: [String; 32],
    table: &'static AchievementData,
    names: RewardNames,
}

impl Achievement {
    /// The upper bar (UIAchUpperWnd, window y 17): level, experience, score; the list tabs add the trophy and the
    /// progress of the shown tab.
    fn upper<'a>(&'a self, state: &State<ClientState>, clicks: &'a Clicks, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().achievements();
        let achievements = state.get(&path);
        let top = 17.0;
        draw(layout, "ach_bg_upper", origin.at(0.0, top, 750.0, 46.0), ORIGIN);
        bar(layout, origin, (47.0, top + 24.0, 84.0, 10.0), (achievements.exp, achievements.exp_to_next));
        right(layout, origin, 130.0, top + 13.0, &format!("{}/{}", achievements.exp, achievements.exp_to_next), BLACK, 11);
        centre(layout, origin, (353.0, top + 6.0, 46.0), &achievements.score.to_string(), NAVY, 12);
        centre(layout, origin, (16.0, top + 19.0, 15.0), &achievements.level.to_string(), BROWN, 12);
        if achievements.tab != 0 {
            let (done, total) = achievements.progress(self.table, achievements.tab);
            draw(layout, "ach_upper_trophy", origin.at(575.0, top + 3.0, 39.0, 40.0), ORIGIN);
            // The two UIRadioBtn (0x522400, 12 x 12) at (150, 10) and (150, 25) of the bar (loop 0xA27694) and their labels.
            for (index, label) in [30usize, 31].into_iter().enumerate() {
                let y = top + 10.0 + 15.0 * index as f32;
                clicks.area(layout, origin.at(150.0, y, 12.0, 12.0), event(AchievementsInput::Radio(index as u8)));
                let key = if usize::from(achievements.radio) == index { "radiobtn_on" } else { "radiobtn_off" };
                draw(layout, key, origin.at(150.0, y, 12.0, 12.0), ORIGIN);
                put(layout, origin, 169.0, y + 1.0, &self.texts[label], BLACK, 12, false);
            }
            put(layout, origin, 614.0, top + 15.0, &self.texts[7 + achievements.tab], NAVY, 11, false);
            right(layout, origin, 737.0, top + 15.0, &format!("({done}/{total})"), NAVY, 11);
            bar(layout, origin, (613.0, top + 29.0, 124.0, 8.0), (done as u32, total as u32));
        }
    }

    /// The tab column (UIAchTab 0xA26CB0): 100 x 40 tabs at y 63, the shown tab opens up to three 100 x 26 sub tabs.
    fn tabs<'a>(&'a self, state: &State<ClientState>, clicks: &'a Clicks, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().achievements();
        let achievements = state.get(&path);
        let tab = achievements.tab;
        draw(layout, "ach_bg_tab", origin.at(0.0, 63.0, 102.0, 405.0), ORIGIN);
        let (first, count) = if tab == 0 { (0, 0) } else { SUB_TABS[tab - 1] };
        let offset = achievements.sub_scroll.min(count.saturating_sub(SUB_VISIBLE));
        let visible = (count - offset).min(SUB_VISIBLE);
        clicks.wheel(layout, origin.at(0.0, 63.0, 102.0, 405.0), event(AchievementsInput::SubScroll(-1)), event(AchievementsInput::SubScroll(1)));
        for index in 0..=MAJORS {
            let shift = if tab != 0 && index > tab { 26.0 * visible as f32 } else { 0.0 };
            let y = 63.0 + 40.0 * index as f32 + shift;
            let area = origin.at(0.0, y, 100.0, 40.0);
            let hovered = clicks.area(layout, area, event(AchievementsInput::Tab(index)));
            let (art, color) = match (index == tab, hovered) {
                (true, _) => ("ach_tab_press", rgb(0x9C1810)),
                (false, true) => ("ach_tab_over", rgb(0x9C6B5A)),
                (false, false) => ("ach_tab_out", rgb(0x9C6B5A)),
            };
            draw(layout, art, area, ORIGIN);
            put(layout, origin, 11.0, y + 14.0, &self.texts[7 + index], color, 12, true);
            if index == tab && tab != 0 {
                for row in 0..visible {
                    let sub = offset + row;
                    let y = 63.0 + 40.0 * (index + 1) as f32 + 26.0 * row as f32;
                    let area = origin.at(0.0, y, 100.0, 26.0);
                    let hovered = clicks.area(layout, area, event(AchievementsInput::Minor(sub as u8)));
                    let selected = usize::from(achievements.minor) == sub;
                    let art = match (selected, hovered) {
                        (true, _) => "ach_tab_sub_press",
                        (false, true) => "ach_tab_sub_over",
                        (false, false) => "ach_tab_sub_out",
                    };
                    draw(layout, art, area, ORIGIN);
                    if selected {
                        draw(layout, "ach_tab_subarrow", origin.at(12.0, y + 7.0, 10.0, 11.0), ORIGIN);
                    }
                    put(layout, origin, 26.0, y + 7.0, &self.texts[first + sub], rgb(0x9B6A59), 12, false);
                }
            }
        }
    }

    /// UIAchSummaryWnd 0xA29A30 (window y 63, x 102).
    fn summary(&self, state: &State<ClientState>, origin: Origin, layout: &mut WindowLayout<'_, ClientState>) {
        let path = client_state().achievements();
        let achievements = state.get(&path);
        let (ox, oy) = (102.0, 63.0);
        draw(layout, "ach_bg_summary", origin.at(ox, oy, 648.0, 404.0), ORIGIN);
        let total = achievements.progress(self.table, 0);
        put(layout, origin, ox + 82.0, oy + 27.0, &self.texts[4], TEXT, 12, true);
        right(layout, origin, ox + 600.0, oy + 28.0, &format!("{}/{}", total.0, total.1), PALE, 11);
        bar(layout, origin, (ox + 43.0, oy + 49.0, 558.0, 10.0), (total.0 as u32, total.1 as u32));
        // Six categories (the majors 1..=6) in two columns of three.
        for slot in 0..6usize {
            let (column, row) = ((slot % 2) as f32, (slot / 2) as f32);
            let progress = achievements.progress(self.table, slot + 1);
            put(layout, origin, ox + 82.0 + 302.0 * column, oy + 107.0 + 50.0 * row, &self.texts[8 + slot], TEXT, 12, true);
            right(layout, origin, ox + 296.0 + 304.0 * column, oy + 108.0 + 50.0 * row, &format!("{}/{}", progress.0, progress.1), PALE, 11);
            bar(layout, origin, (ox + 43.0 + 304.0 * column, oy + 123.0 + 50.0 * row, 254.0, 10.0), (progress.0 as u32, progress.1 as u32));
        }
        put(layout, origin, ox + 9.0, oy + 292.0, &self.texts[3], rgb(0x9C6B5A), 12, true);
        // Recent completed: cards 316 px apart.
        for (slot, record) in achievements.recent().into_iter().enumerate() {
            let Some(info) = self.table.info(record.id) else { continue };
            let base = ox + 260.0 + 316.0 * slot as f32;
            if let Some(key) = icon_key(&info.group) {
                draw(layout, &key, origin.at(base - 242.0, oy + 314.0, 38.0, 32.0), ORIGIN);
            }
            draw(layout, "ach_badge_complete", origin.at(base, oy + 316.0, 20.0, 30.0), ORIGIN);
            put(layout, origin, base + 23.0, oy + 325.0, &info.score.to_string(), TEXT, 12, true);
            put(layout, origin, base - 241.0, oy + 365.0, &info.title, LIGHT, 12, false);
            let has_reward = info.reward_item + info.reward_title + info.reward_buff != 0;
            if has_reward && !record.rewarded {
                draw(layout, "ach_list_rewardbox_not_receive", origin.at(base + 12.0, oy + 360.0, 30.0, 23.0), ORIGIN);
            }
            put(layout, origin, base - 3.0, oy + 366.0, &date(record.completed_at), PALE, 10, false);
        }
    }

    /// UIAchListWnd 0xA29230 (320 wide, five 81 px rows) with its scroll bar 0xA29880, and the detail page.
    fn list<'a>(&'a self, state: &State<ClientState>, clicks: &'a Clicks, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().achievements();
        let achievements = state.get(&path);
        let listed = achievements.listed(self.table);
        let (ox, oy) = (102.0, 63.0);
        draw(layout, "ach_bg_list", origin.at(ox, oy, 309.0, 405.0), ORIGIN);
        clicks.wheel(layout, origin.at(ox, oy, 320.0, 405.0), event(AchievementsInput::Scroll(-1)), event(AchievementsInput::Scroll(1)));
        for (row, info) in listed.iter().skip(achievements.scroll).take(LIST_ROWS).enumerate() {
            let y = oy + 81.0 * row as f32;
            let record = achievements.record(info.id);
            let (done, rewarded) = record.map_or((false, false), |record| (record.completed, record.rewarded));
            let area = origin.at(ox, y, 309.0, 81.0);
            let hovered = clicks.area(layout, area, event(AchievementsInput::Select(info.id)));
            let selected = achievements.selected == info.id;
            let art = match (done, selected || hovered) {
                (true, true) => "ach_list_complete_press",
                (true, false) => "ach_list_complete_out",
                (false, true) => "ach_list_press",
                (false, false) => "ach_list_out",
            };
            draw(layout, art, area, ORIGIN);
            if let Some(key) = icon_key(&info.group) {
                draw(layout, &key, origin.at(ox + 8.0, y + 3.0, 38.0, 32.0), ORIGIN);
            }
            put(layout, origin, ox + 53.0, y + 14.0, &info.title, TEXT, 12, true);
            centre(layout, origin, (ox + 258.0, y + 14.0, 40.0), &format!("{:3}", info.score), TEXT, 12);
            put(layout, origin, ox + 10.0, y + 54.0, &info.summary, TEXT, 12, false);
            if done {
                draw(layout, "ach_badge_complete", origin.at(ox + 250.0, y + 5.0, 20.0, 30.0), ORIGIN);
            }
            if info.reward_item + info.reward_title + info.reward_buff != 0 && !rewarded {
                let key = if done { "ach_list_rewardbox_not_receive" } else { "ach_list_rewardbox_default" };
                draw(layout, key, origin.at(ox + 263.0, y + 49.0, 30.0, 23.0), ORIGIN);
            }
            if let Some(record) = record.filter(|record| record.completed) {
                let stamp = date(record.completed_at);
                put(layout, origin, ox + 276.0 - (width(&stamp, 10, false) / 2.0).trunc(), y + 55.0, &stamp, PALE, 10, false);
            }
        }
        // The scroll bar (UIAchScroll 0xA29880: 11 px wide at the right edge of the 320 px list).
        if listed.len() > LIST_ROWS {
            let (x, track) = (ox + 309.0, 405.0);
            for tile in 0..(track / 11.0) as usize {
                draw(layout, "lscroll_bg", origin.at(x, oy + 11.0 * tile as f32, 11.0, 11.0), ORIGIN);
            }
            draw(layout, "ach_scroll_bg_down", origin.at(x, oy + track - 11.0, 11.0, 11.0), ORIGIN);
            for (name, y, delta) in [("lscroll_up", oy, -1), ("lscroll_down", oy + track - 11.0, 1)] {
                let area = origin.at(x, y, 11.0, 11.0);
                clicks.area(layout, area, event(AchievementsInput::Scroll(delta)));
                draw(layout, name, area, ORIGIN);
            }
            let free = track - 22.0;
            let length = ((free * LIST_ROWS as f32 / listed.len() as f32) / 4.0).floor().max(3.0) * 4.0;
            let maximum = (listed.len() - LIST_ROWS) as f32;
            let top = oy + 11.0 + ((free - length) * achievements.scroll as f32 / maximum).trunc();
            draw(layout, "ach_scroll_thumb_up", origin.at(x, top, 11.0, 4.0), ORIGIN);
            let mut y = top + 4.0;
            while y < top + length - 4.0 {
                draw(layout, "lscroll_bar", origin.at(x, y, 11.0, 4.0), ORIGIN);
                y += 4.0;
            }
            draw(layout, "ach_scroll_thumb_down", origin.at(x, top + length - 4.0, 11.0, 4.0), ORIGIN);
        }
        self.detail(achievements.selected, state, clicks, origin, layout);
    }

    /// UIAchViewWnd 0xA2A750 at (422, 63): title, stamp, description, the goal lines, the rewards, the receive button.
    fn detail<'a>(&'a self, id: u32, state: &State<ClientState>, clicks: &'a Clicks, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().achievements();
        let achievements = state.get(&path);
        let (ox, oy) = (422.0, 63.0);
        draw(layout, "ach_bg_detail", origin.at(ox, oy, 328.0, 405.0), ORIGIN);
        let Some(info) = self.table.info(id) else { return };
        let record = achievements.record(id).cloned().unwrap_or_default();
        if record.completed {
            draw(layout, "ach_detail_stamp", origin.at(ox + 264.0, oy + 3.0, 64.0, 54.0), ORIGIN);
        }
        put(layout, origin, ox + 15.0, oy + 14.0, &info.title, TEXT, 12, true);
        // The description control (12, 34, 300 x 60), its text starts 3 px right and 4 px down in the control.
        let description = if info.details.is_empty() { &info.summary } else { &info.details };
        for (row, line) in wrap(description, 294.0).iter().take(4).enumerate() {
            put(layout, origin, ox + 15.0, oy + 38.0 + 14.0 * row as f32, line, LIGHT, 12, false);
        }
        // Goal lines (0xA2C420): type 0 one line each (19 px apart), type 1 a line with "%s ( %d / %d )" and a bar (36 px apart).
        for (index, resource) in info.resources.iter().enumerate().take(10) {
            let count = record.counts.get(index).copied().unwrap_or(0);
            let i = index as f32;
            if info.ui_type == 1 {
                let color = if count == resource.count {
                    LIGHT
                } else if count == 0 {
                    DARK
                } else {
                    ORANGE
                };
                let top = oy + 105.0 + 36.0 * i;
                draw(layout, "ach_detail_bullet", origin.at(ox + 20.0, oy + 111.0 + 36.0 * i, 5.0, 5.0), ORIGIN);
                let line = format!("{} ( {} / {} )", resource.text, count, resource.count);
                put(layout, origin, ox + 31.0, top + 4.0, &line, color, 12, false);
                if count == resource.count {
                    solid(layout, origin.at(ox + 30.0, top + 10.0, width(&line, 12, false) + 1.0, 1.0), color);
                }
                bar(layout, origin, (ox + 28.0, oy + 123.0 + 36.0 * i, 254.0, 10.0), (count, resource.count));
            } else {
                let done = count > 0;
                let color = if done { LIGHT } else { DARK };
                let top = oy + 97.0 + 19.0 * i;
                draw(layout, "ach_detail_bullet", origin.at(ox + 20.0, oy + 103.0 + 19.0 * i, 5.0, 5.0), ORIGIN);
                put(layout, origin, ox + 31.0, top + 4.0, &resource.text, color, 12, false);
                if done {
                    solid(layout, origin.at(ox + 30.0, top + 10.0, width(&resource.text, 12, false) + 1.0, 1.0), color);
                }
            }
        }
        // Rewards: title, buff, item (62 px boxes, 70 px apart, centred in the page, y 304); the exe prints the title and
        // the buff description above the box, the item name is the hover tooltip of its box (0xA2AE60).
        let rewards = [
            ("ach_reward_title", (info.reward_title != 0).then(|| self.table.title(info.reward_title).unwrap_or("").to_owned())),
            ("ach_reward_buff", (info.reward_buff != 0).then(|| self.names.buffs.get(&info.reward_buff).cloned().unwrap_or_default())),
            ("ach_reward_item", (info.reward_item != 0).then(|| self.names.items.get(&info.reward_item).cloned().unwrap_or_default())),
        ];
        let shown = rewards.iter().filter(|(_, label)| label.is_some()).count();
        if shown > 0 {
            let mut x = ((328.0 - 8.0 * shown as f32 - 62.0 * shown as f32 + 8.0) * 0.5).trunc();
            for (key, label) in rewards {
                let Some(label) = label else { continue };
                let area = origin.at(ox + x, oy + 304.0, 62.0, 62.0);
                draw(layout, key, area, ORIGIN);
                if key == "ach_reward_item" {
                    let name = self.names.items.get(&info.reward_item).filter(|name| !name.is_empty());
                    if let Some(name) = name && area.check().dont_mark().run(layout) {
                        layout.add_tooltip(name, ItemTooltip.tooltip_id());
                    }
                } else {
                    put(layout, origin, ox + x, oy + 284.0, &label, BLACK, 12, false);
                }
                x += 70.0;
            }
        }
        // The receive button (148 x 20 at (90, 372)): live for a completed record whose reward is not taken yet.
        let live = record.completed && !record.rewarded && !achievements.waiting;
        let area = origin.at(ox + 90.0, oy + 372.0, 148.0, 20.0);
        let key = match live {
            false => "ach_btn_receive_disable",
            true if clicks.area(layout, area, event(AchievementsInput::Reward(id))) => "ach_btn_receive_over",
            true => "ach_btn_receive_out",
        };
        draw(layout, key, area, ORIGIN);
    }
}

impl Draw for Achievement {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().achievements();
        let tab = state.get(&path).tab;
        self.upper(state, clicks, origin, layout);
        self.tabs(state, clicks, origin, layout);
        match tab {
            0 => self.summary(state, origin, layout),
            _ => self.list(state, clicks, origin, layout),
        }
    }
}

/// The achievement window. `texts`: msgstringtable [`TEXT_IDS`].
pub struct AchievementWindow {
    pub texts: [String; 32],
    pub table: &'static AchievementData,
    pub names: RewardNames,
}

impl CustomWindow<ClientState> for AchievementWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Achievement)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let title = self.texts[0].clone();
        let body = Body::new(Achievement { texts: self.texts, table: self.table, names: self.names });
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),),
        };

        party_window!(title, Self::window_class(), FRAME, DESIGN, true, (elements,))
    }
}

/// Rows of the title list box of the Equip window (UIListBoxTitle 0x1D8: 274 x 105 at (3, 42), rows of 15 px).
pub const TITLE_ROWS: usize = 7;
const TITLE_ROW: f32 = 15.0;

/// The Title page of UIEquipWnd (OnDraw 0x590BB1, list fill 0x599C20): the worn title centred under the tabs, and the
/// list box with "Disable Title" (value 0) followed by the owned titles; a click sends 0x0A2E with the row's value.
pub struct TitleList;

impl Draw for TitleList {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().achievements();
        let achievements = state.get(&path);
        let table = super::data::loaded();
        let name = |id: u32| table.and_then(|table| table.title(id)).unwrap_or("").to_owned();
        // Window y = body y + 17; the page offset [+0xD0] is 3 in body rows.
        let top = TITLE + 3.0;
        // OnDraw 0x590BB1: the white page (A8DE00 at (1, 15) 278 x 131) and the 1 px 0x646464 frame (A8DCD0 at (2, 38) 276 x 107) over the art.
        solid(layout, origin.at(1.0, top + 15.0, 278.0, 131.0), Color::WHITE);
        let frame = rgb(0x646464);
        for (fx, fy, fw, fh) in [(2.0, 38.0, 276.0, 1.0), (2.0, 144.0, 276.0, 1.0), (2.0, 38.0, 1.0, 107.0), (277.0, 38.0, 1.0, 107.0)] {
            solid(layout, origin.at(fx, top + fy, fw, fh), frame);
        }
        centre(layout, origin, (1.0, top + 20.0, 278.0), &name(achievements.own_title), BLACK, 13);
        let (x, y) = (3.0, top + 39.0);
        solid(layout, origin.at(x, y, 274.0, TITLE_ROWS as f32 * TITLE_ROW), rgb(0xE1E1E1));
        clicks.wheel(layout, origin.at(x, y, 274.0, TITLE_ROWS as f32 * TITLE_ROW), event(AchievementsInput::TitleScroll(-1)), event(AchievementsInput::TitleScroll(1)));
        let rows = std::iter::once((0, achievements.disable_title.clone())).chain(achievements.titles.iter().map(|id| (*id, name(*id))));
        for (row, (id, text)) in rows.skip(achievements.title_scroll).take(TITLE_ROWS).enumerate() {
            let area = origin.at(x, y + TITLE_ROW * row as f32, 274.0, TITLE_ROW);
            let hovered = clicks.area(layout, area, event(AchievementsInput::WearTitle(id)));
            if hovered {
                solid(layout, area, rgb(0xFBDFCA));
            } else if id != 0 && achievements.new_titles.contains(&id) {
                solid(layout, area, rgb(0x92C0FA));
            }
            put(layout, origin, x + 2.0, y + TITLE_ROW * row as f32 + 2.0, &text, BLACK, 12, false);
        }
    }
}