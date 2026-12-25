//! UISkillListWnd (kro_c1.exe OnCreate 0x609960, OnDraw 0x60F7F0, SendMsg 0x61F340): the skill window of the
//! homunculus (window 0x72, [+0x124] = 0) and of the mercenary (window 0x7E, [+0x124] = 1, title msgstringtable 1262).
//!
//! SHARED HELPER: both windows are the same class, so the drawing takes the flag as `SkillListKind` and the rows as
//! plain `SkillRow`s; the homunculus package passes its own rows, labels and events (the integrator can use this
//! file for both). The two kinds differ in the exe only in where the rows, the chosen levels (0x852E20 / 0x8541D0)
//! and the skill points (0x1135254 / 0x1135258) come from, and in the footer text only the homunculus draws.

use std::sync::Arc;

use crate::features::cart::windows::{draw_footer, draw_grid_sides, texture_size};
use crate::features::party::windows::widgets::Clicks;
use crate::features::party::windows::{FONT, Origin, TITLE, text, text_width};
use crate::graphics::{Color, Texture};
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::renderer::LayoutExt;
use crate::state::ClientState;

use korangar_interface::layout::WindowLayout;

/// The [+0x124] flag of the window (the homunculus variant is built by w4-r20-homunculus).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum SkillListKind {
    Homunculus,
    Mercenary,
}

#[allow(dead_code)]
impl SkillListKind {
    /// The title static of OnDraw 0x60FB5F: msgstringtable 937 (0x3A9) or 1262 (0x4EE).
    pub(crate) const fn title_message(self) -> u32 {
        match self {
            Self::Homunculus => 937,
            Self::Mercenary => 1262,
        }
    }
}

/// One row of the list (a node of [+0x10C]): the skill id, the 0x029D type (0 passive), the level, the SP cost, the
/// display name, the icon (`item\<resource>.bmp`), `bSeperateLv` of the skill table (the level can be chosen), the
/// 0x029D upgradable flag and the chosen level (0 = not chosen, the maximum).
#[derive(Clone, Debug, Default)]
pub struct SkillRow {
    pub id: u16,
    pub kind: u32,
    pub level: u16,
    pub spell_points: u16,
    pub name: String,
    pub icon: Option<Arc<Texture>>,
    pub selectable: bool,
    pub upgradable: bool,
    pub chosen: u16,
    /// The attack range of the 0x0235 / 0x029D record (the companion AI's `V_SKILLATTACKRANGE`).
    pub range: u16,
}

impl SkillRow {
    /// 0x61F7E9 / 0x60FE3D: the chosen level, 1 when it is below, the learned level when it is above or unset.
    pub fn chosen_level(&self) -> u16 {
        match self.chosen {
            1.. if self.chosen <= self.level => self.chosen,
            _ => self.level,
        }
    }

    /// The arrows 0xF5..0xFB (down, `cur - 1` with a floor of 1) and 0xFC..0x102 (up, `cur + 1`) of SendMsg 0x61F340,
    /// both clamped to the learned level.
    pub fn step_level(&mut self, delta: i8) {
        let current = i32::from(self.chosen_level());
        let wanted = (current + i32::from(delta)).max(1).min(i32::from(self.level));
        self.chosen = u16::try_from(wanted).unwrap_or(0);
    }
}

/// What the window says: the title (MSI 937 / 1262), the passive word (MSI 286, 0x60FF1E) and the homunculus footer
/// (MSI 284 with the skill points, 0x60FBAA..0x60FC42, drawn at (16, h - 20); the mercenary has none).
pub(crate) struct SkillListLabels {
    pub title: String,
    pub passive: String,
    pub footer: Option<String>,
}

/// The events of the controls; the caller turns them into its own input events.
pub(crate) struct SkillListEvents {
    /// Row click (the row is selected, [+0xF8]).
    pub select: fn(usize) -> InputEvent,
    /// The level arrows (ids 0xF5.. / 0xFC..), `-1` / `+1`.
    pub level: fn(usize, i8) -> InputEvent,
    /// skill_up (ids 0xE7..): spends a skill point. `None` for a list without skill points.
    pub skill_up: Option<fn(usize) -> InputEvent>,
    /// btn_use (id 0xB0).
    pub use_skill: InputEvent,
    /// btn_close (id 0xC1).
    pub close: InputEvent,
}

pub(crate) struct SkillListView<'a> {
    /// [+0x124]: the homunculus draws the footer text, the mercenary does not (0x60FC1E).
    pub kind: SkillListKind,
    pub labels: &'a SkillListLabels,
    pub rows: &'a [SkillRow],
    pub selected: Option<usize>,
    /// The first shown row ([+0xFC]).
    pub scroll: usize,
    /// [0x1135254] / [0x1135258]: the skill_up buttons show while it is not 0 (0x61656F).
    pub skill_points: u32,
}

const CELL: f32 = 32.0;
/// colorchip.bmp (6, 2), (10, 2) and (14, 2) (0x51D7E0 with 6, 10 and 14 over row 2).
const SELECTED: Color = Color::rgb_u8(112, 159, 237);
const SELECTED_UNLEARNED: Color = Color::rgb_u8(180, 180, 180);
const SELECTED_FREE: Color = Color::rgb_u8(112, 215, 237);
/// 0x60FFE0: the name of an unlearned skill is drawn in 0x787878.
const UNLEARNED: Color = Color::rgb_u8(0x78, 0x78, 0x78);

/// The number of visible rows of a window `height` high: (h - 38) / 32 ([+0x104], 0x609F94).
pub(crate) fn visible_rows(height: f32) -> usize {
    (((height - 38.0) / CELL).floor().max(0.0)) as usize
}

/// The scroll offset that keeps the list inside its rows (0x616450).
pub(crate) fn clamp_scroll(scroll: usize, total: usize, visible: usize) -> usize {
    scroll.min(total.saturating_sub(visible))
}

/// The name cut to `limit` pixels (0xA92650).
fn fit(value: &str, limit: f32) -> String {
    let mut result = value.to_owned();
    while text_width(&result, FONT) > limit && result.pop().is_some() {}
    result
}

fn plain_button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    name: &str,
    (x, y): (f32, f32),
    event: InputEvent,
) {
    let (width, height) = texture_size(name);
    let area = origin.at(x, y, width, height);
    clicks.area(layout, area, event);
    draw(layout, name, area, ORIGIN);
}

/// Draws the list and registers its controls on the body of a window; `origin` is the body below the title strip.
pub(crate) fn draw_skill_list<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    view: &SkillListView<'_>,
    events: &SkillListEvents,
) {
    let width = origin.area.width / origin.scale;
    let height = origin.area.height / origin.scale + TITLE;
    let at = |x: f32, y: f32, w: f32, h: f32| origin.at(x, y, w, h);
    let columns = ((width - 40.0) / CELL).floor().max(0.0);
    let visible = visible_rows(height);

    // 0x60F8xx..0x60FA94: itemwin_left / right, the colorchip fills, the footer 0x579790(2, 0, 1); the title strip
    // is the ItemWin frame's.
    draw_grid_sides(layout, &at, width, height);
    draw_footer(layout, &at, width, height, 2, 1);
    // 0x60FAD7: one itemwin_mid cell at (40, 17 + 32 r) per row, then the white list area (72, 17, 32 c - 32, 32 r).
    let (mid_width, mid_height) = texture_size("itemwin_mid");
    for row in 0..visible {
        draw(layout, "itemwin_mid", at(40.0, 17.0 + CELL * row as f32, mid_width, mid_height), ORIGIN);
    }
    layout.add_fill(at(72.0, 17.0, CELL * columns - CELL, CELL * visible as f32), Color::WHITE);

    // 0x60FB61 / 0x60FBE9: the title in white at (17, 4) under black at (16, 3).
    text(layout, origin, 17.0, 4.0, &view.labels.title, Color::WHITE, FONT);
    text(layout, origin, 16.0, 3.0, &view.labels.title, Color::BLACK, FONT);
    if view.kind == SkillListKind::Homunculus
        && let Some(footer) = &view.labels.footer
    {
        text(layout, origin, 16.0, height - 20.0, footer, Color::BLACK, FONT);
    }

    // btn_use / btn_close (0x609B0x loop; SendMsg 3 moves them to (w - 107, h - 24) and (w - 61, h - 24)).
    plain_button(layout, origin, clicks, "guild_use", (width - 107.0, height - 24.0), events.use_skill.clone());
    plain_button(layout, origin, clicks, "guild_close", (width - 61.0, height - 24.0), events.close.clone());

    let first = clamp_scroll(view.scroll, view.rows.len(), visible);
    for (slot, (index, row)) in view.rows.iter().enumerate().skip(first).take(visible).enumerate() {
        let top = CELL * slot as f32;
        if view.selected == Some(index) {
            let color = match (row.level, row.spell_points) {
                (0, _) => SELECTED_UNLEARNED,
                (_, 0) => SELECTED_FREE,
                _ => SELECTED,
            };
            layout.add_fill(at(104.0, 19.0 + top, 164.0, 28.0), color);
        }
        if let Some(icon) = &row.icon {
            layout.add_texture(at(44.0, 21.0 + top, 24.0, 24.0), icon.clone(), Color::WHITE, false);
        }

        if row.level != 0 {
            let chosen = row.chosen_level();
            if row.selectable {
                text(layout, origin, 124.0, 34.0 + top, "Lv :", Color::BLACK, FONT);
                let color = if chosen == row.level { Color::BLACK } else { Color::rgb_u8(255, 0, 0) };
                text(layout, origin, 149.0, 34.0 + top, &format!("{chosen:>2}"), color, FONT);
                text(layout, origin, 168.0, 34.0 + top, &format!("/ {:>2}", row.level), Color::BLACK, FONT);
                plain_button(layout, origin, clicks, "arw_left", (112.0, 34.0 + top), (events.level)(index, -1));
                plain_button(layout, origin, clicks, "arw_right", (192.0, 34.0 + top), (events.level)(index, 1));
            } else {
                text(layout, origin, 113.0, 34.0 + top, &format!("Lv : {}", row.level), Color::BLACK, FONT);
            }
            if row.kind == 0 {
                text(layout, origin, 212.0, 34.0 + top, &view.labels.passive, Color::BLACK, FONT);
            } else {
                text(layout, origin, 212.0, 34.0 + top, &format!("Sp : {}", row.spell_points), Color::BLACK, FONT);
            }
        }
        let name_color = if row.level != 0 { Color::BLACK } else { UNLEARNED };
        text(layout, origin, 112.0, 22.0 + top, &fit(&row.name, width - 112.0 - 20.0), name_color, FONT);

        // 0x616510: skill_up at (78, 21 + 32 r) while there are skill points and the skill is upgradable.
        if let Some(skill_up) = events.skill_up
            && view.skill_points != 0
            && row.upgradable
        {
            let area = at(78.0, 21.0 + top, 24.0, 24.0);
            let hovered = clicks.area(layout, area, skill_up(index));
            draw(layout, if hovered { "guild_skill_up_hover" } else { "guild_skill_up" }, area, ORIGIN);
        }
        // The click area of a row is not stored in the exe's draw code (the handler is not decoded): the icon cell and
        // the list area of the row, registered after the controls inside it.
        clicks.area(layout, at(40.0, 17.0 + top, width - 64.0, CELL), (events.select)(index));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(level: u16, chosen: u16) -> SkillRow {
        SkillRow {
            level,
            chosen,
            ..SkillRow::default()
        }
    }

    #[test]
    fn the_chosen_level_stays_between_one_and_the_learned_level() {
        // 0x61F7E9: unset or above the learned level shows the learned level.
        assert_eq!(row(5, 0).chosen_level(), 5);
        assert_eq!(row(5, 9).chosen_level(), 5);
        assert_eq!(row(5, 3).chosen_level(), 3);
        assert_eq!(row(0, 0).chosen_level(), 0);
    }

    #[test]
    fn the_arrows_step_the_chosen_level() {
        let mut skill = row(3, 0);
        skill.step_level(-1);
        assert_eq!(skill.chosen_level(), 2);
        skill.step_level(-1);
        skill.step_level(-1);
        assert_eq!(skill.chosen_level(), 1);
        skill.step_level(1);
        skill.step_level(1);
        skill.step_level(1);
        assert_eq!(skill.chosen_level(), 3);
    }

    #[test]
    fn the_window_shows_the_rows_that_fit() {
        // 280 x 120 shows 2 rows ((120 - 38) / 32), a window grown by 32 one more.
        assert_eq!(visible_rows(120.0), 2);
        assert_eq!(visible_rows(152.0), 3);
        assert_eq!(clamp_scroll(5, 3, 2), 1);
        assert_eq!(clamp_scroll(1, 1, 2), 0);
    }
}
