//! The original 2022 Skill Tree window (exe UINewSkillListWnd: OnCreate 0xAFD6C0 560x400, OnDraw 0xAFE470, grid
//! 0xAFC220, LBtnDown 0xAFE960, LBtnUp 0xAFEA80; reference R24). Left of x = 18 a column of vertical tabs (one per
//! non-empty skill tab, then "Etc."), right of it the 7x6 grid: cell origin (72 + 68c, 56r), icon 24x24 at (+4,+44)
//! over `no_skill` when the slot is empty, the name centred in (-8,+30,48), the level centred under the icon at
//! (+4,+70,24), pending points "+n" at (+30,+44); the selected skill has a (173,198,247) box at (+3,+43,26,26).
//! Footer: "Skill Points : n" (or "%s^0000ff%d^000000(^ff0000%d^000000) / %d" while points are pending) at (80,377),
//! `btn_apply` at (460,373) and `btn_reset` at (510,373), the sitting character at the bottom left; "View Skill Info"
//! check box at (430,5).

use korangar_components::{skin_button, skin_character_preview, skin_checkbox, skin_text};
use korangar_interface::MouseMode;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, Event, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use ragnarok_packets::Sex;
use rust_state::{Path, State};

use super::{SkillTreeWindowState, SkillTreeWindowStatePathExt};
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::SkillSource;
use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::preview::PreviewKey;
use crate::interface::skin::selectors::Design;
use crate::renderer::LayoutExt;
use crate::state::skills::{LearnableSkill, LearnedSkill, SkillTabLayout, SkillTreeLayout};
use crate::state::{ClientState, this_player};

/// Window size of the exe (0x230 x 0x190).
pub const DESIGN: Design = (560.0, 400.0);
const COLUMNS: usize = 7;
const ROWS: usize = 6;
const CELLS: usize = COLUMNS * ROWS;
const ETC: &str = "Etc.";
const GRAY: Color = Color::rgb_u8(0x66, 0x66, 0x66);
const EDGE: Color = Color::rgb_u8(198, 198, 198);

fn cell_origin(slot: usize) -> (f32, f32) {
    (72.0 + 68.0 * (slot % COLUMNS) as f32, 56.0 * (slot / COLUMNS) as f32)
}

/// The tabs shown in the tab column: the non-empty skill tabs; "Etc." follows them.
fn visible_tabs(layout: &SkillTreeLayout) -> impl Iterator<Item = &SkillTabLayout> {
    layout.tabs.iter().filter(|tab| !tab.skills.is_empty())
}

fn cell_skill(layout: &SkillTreeLayout, selected_tab: usize, slot: usize) -> Option<&LearnableSkill> {
    // ponytail: "Etc." (quest / soul link skills) shows an empty grid; fill it when those skills are tracked.
    visible_tabs(layout).nth(selected_tab)?.skills.get(&slot)
}

fn pending_of(pending: &[ragnarok_packets::SkillId], id: ragnarok_packets::SkillId) -> u16 {
    pending.iter().filter(|pending| **pending == id).count() as u16
}

/// LBtnUp 0xAFEA80: the skill takes one more point while it is upgradable, below its maximum and points are left.
fn can_raise(skill: &LearnableSkill, skills: &[LearnedSkill], points: u32, pending: &[ragnarok_packets::SkillId]) -> bool {
    let Some(learned) = skills.iter().find(|learned| learned.skill_id == skill.skill_id) else {
        return false;
    };
    learned.upgradable && points > pending.len() as u32 && learned.skill_level.0 + pending_of(pending, skill.skill_id) < skill.maximum_level.0
}

fn text_width(text: &str, height: u8) -> f32 {
    text.chars().filter_map(|ch| glyph(ch, height, false)).map(|g| f32::from(g.advance)).sum()
}

struct TabHandler<A> {
    window: A,
    index: usize,
}

impl<A: Path<ClientState, SkillTreeWindowState>> ClickHandler<ClientState> for TabHandler<A> {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        state.update_value(self.window.selected_tab(), self.index);
    }
}

struct CellHandler<A, B, C, D> {
    window: A,
    layout: B,
    skills: C,
    points: D,
    slot: usize,
}

impl<A, B, C, D> ClickHandler<ClientState> for CellHandler<A, B, C, D>
where
    A: Path<ClientState, SkillTreeWindowState>,
    B: Path<ClientState, SkillTreeLayout>,
    C: Path<ClientState, Vec<LearnedSkill>>,
    D: Path<ClientState, u32>,
{
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let selected_tab = *state.get(&self.window.selected_tab());
        let Some(skill) = cell_skill(state.get(&self.layout), selected_tab, self.slot).cloned() else {
            return;
        };
        let raise = can_raise(&skill, state.get(&self.skills), *state.get(&self.points), state.get(&self.window.pending_skill_points()));
        state.update_value(self.window.selected_skill(), Some(skill.skill_id));
        if raise {
            let id = skill.skill_id;
            state.update_value(self.window.currently_skilling(), true);
            state.update_value_with(self.window.pending_skill_points(), move |pending| pending.push(id));
        } else {
            // ponytail: the exe drags on LBtnDown and raises on LBtnUp; one click handler does either, so a skill
            // that can still take a point is dragged once it is at its maximum.
            queue.queue(Event::SetMouseMode {
                mouse_mode: MouseMode::Custom {
                    mode: MouseInputMode::MoveSkill {
                        skill,
                        source: SkillSource::SkillTree,
                    },
                },
            });
        }
    }
}

/// Tab column, grid and skill points text over the whole window.
struct SkillTreeBody<A, B, C, D> {
    window: A,
    layout: B,
    skills: C,
    points: D,
    tabs: Vec<TabHandler<A>>,
    cells: Vec<CellHandler<A, B, C, D>>,
}

impl<A, B, C, D> Element<ClientState> for SkillTreeBody<A, B, C, D>
where
    A: Path<ClientState, SkillTreeWindowState>,
    B: Path<ClientState, SkillTreeLayout>,
    C: Path<ClientState, Vec<LearnedSkill>>,
    D: Path<ClientState, u32>,
{
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, state: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        let tab_count = visible_tabs(state.get(&self.layout)).count() + 1;
        while self.tabs.len() < tab_count {
            let index = self.tabs.len();
            self.tabs.push(TabHandler { window: self.window, index });
        }
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let scale = current_fixed_scale();
        let origin = layout_info.area;
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: origin.left + x * scale,
            top: origin.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        let fill = |layout: &mut WindowLayout<'a, ClientState>, area: Area, color: Color| {
            layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::uniform(0.0));
        };
        let text = |layout: &mut WindowLayout<'a, ClientState>, area: Area, text: &str, color: Color, height: u8, center: bool| {
            let alignment = match center {
                true => HorizontalAlignment::Center { offset: 0.0, border: 0.0 },
                false => HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            };
            layout.add_bitmap_text(area, text, color, alignment, height, false, scale);
        };

        let tree = state.get(&self.layout);
        let skills = state.get(&self.skills);
        let window = state.get(&self.window);
        let pending = &window.pending_skill_points;
        let selected_tab = window.selected_tab;

        // Tabs (R24): 12 * characters + 15 high from y = 6, overlapping by one; the selected tab is one pixel further
        // left and open to the body, the others have a right edge at x = 17. Unselected first, the selected one over them.
        let names: Vec<&str> = visible_tabs(tree).map(|tab| tab.name.as_str()).chain(std::iter::once(ETC)).collect();
        let mut tops = Vec::with_capacity(names.len());
        let mut top = 6.0;
        for name in &names {
            let height = 12.0 * name.chars().count() as f32 + 15.0;
            tops.push((top, height));
            top += height - 1.0;
        }
        let order = (0..names.len()).filter(|index| *index != selected_tab).chain((selected_tab < names.len()).then_some(selected_tab));
        for index in order {
            let (top, height) = tops[index];
            let bottom = top + height - 1.0;
            let left = if index == selected_tab { 0.0 } else { 1.0 };
            fill(layout, at(left + 1.0, top + 1.0, 17.0 - left, height - 2.0), Color::WHITE);
            fill(layout, at(left + 2.0, top, 17.0 - left, 1.0), EDGE);
            fill(layout, at(left + 2.0, bottom, 17.0 - left, 1.0), EDGE);
            fill(layout, at(left + 1.0, top + 1.0, 1.0, 1.0), EDGE);
            fill(layout, at(left + 1.0, bottom - 1.0, 1.0, 1.0), EDGE);
            fill(layout, at(left, top + 2.0, 1.0, height - 4.0), EDGE);
            if index != selected_tab {
                fill(layout, at(17.0, top + 1.0, 1.0, height - 2.0), EDGE);
            }
            for (row, character) in names[index].chars().enumerate() {
                text(layout, at(left + 1.0, top + 8.0 + 12.0 * row as f32, 16.0, 12.0), &character.to_string(), Color::BLACK, 12, false);
            }
            let tab_area = at(left, top, 18.0 - left, height);
            if tab_area.check().run(layout)
                && let Some(handler) = self.tabs.get(index)
            {
                layout.register_click_handler(MouseButton::Left, handler);
            }
        }

        for slot in 0..CELLS {
            let (x0, y0) = cell_origin(slot);
            let Some(skill) = cell_skill(tree, selected_tab, slot) else {
                crate::interface::skin::components::draw(layout, "no_skill", at(x0 + 4.0, y0 + 44.0, 24.0, 24.0), crate::interface::skin::components::ORIGIN);
                continue;
            };
            let level = skills
                .iter()
                .find(|learned| learned.skill_id == skill.skill_id)
                .map_or(0, |learned| learned.skill_level.0);
            let raised = pending_of(pending, skill.skill_id);

            let icon = at(x0 + 4.0, y0 + 44.0, 24.0, 24.0);
            if window.selected_skill == Some(skill.skill_id) {
                fill(layout, at(x0 + 3.0, y0 + 43.0, 26.0, 26.0), Color::rgb_u8(173, 198, 247));
            }
            if let (Some(actions), Some(sprite)) = (&skill.actions, &skill.sprite) {
                // 0xAFC5BB: learned icons are drawn as they are (0xA8DC00), unlearned ones in grey scale (bitmap mode 0,
                // 0xAFC5D9 -> 0x9F3A60).
                if level > 0 {
                    layout.add_sprite(icon, actions, sprite, &skill.animation_state, Color::WHITE, scale);
                } else {
                    layout.add_sprite_greyscale(icon, actions, sprite, &skill.animation_state, scale);
                }
            }
            text(layout, at(x0 - 8.0, y0 + 30.0, 48.0, 12.0), &skill.skill_name, GRAY, 9, true);
            if level + raised > 0 {
                text(layout, at(x0 + 4.0, y0 + 70.0, 24.0, 12.0), &(level + raised).to_string(), GRAY, 9, true);
            }
            if raised > 0 {
                text(layout, at(x0 + 30.0, y0 + 44.0, 30.0, 12.0), &format!("+{raised}"), Color::rgb_u8(255, 0, 0), 9, false);
            }
            if icon.check().run(layout) {
                layout.register_click_handler(MouseButton::Left, &self.cells[slot]);
            }
        }

        // 0xAFE779: "Skill Points : n", or "%s^0000ff%d^000000(^ff0000%d^000000) / %d" while points are pending.
        let points = *state.get(&self.points);
        let label = "Skill Points : ";
        let segments: Vec<(String, Color)> = match pending.len() as u32 {
            0 => vec![(format!("{label}{points}"), Color::BLACK)],
            spent => vec![
                (label.to_owned(), Color::BLACK),
                (points.saturating_sub(spent).to_string(), Color::rgb_u8(0, 0, 255)),
                ("(".to_owned(), Color::BLACK),
                (spent.to_string(), Color::rgb_u8(255, 0, 0)),
                (format!(") / {points}"), Color::BLACK),
            ],
        };
        let mut left = 80.0;
        for (segment, color) in segments {
            let width = text_width(&segment, 12);
            text(layout, at(left, 377.0, width, 12.0), &segment, color, 12, false);
            left += width;
        }
    }
}

pub fn content<A, B, C, D>(window_state_path: A, layout_path: B, skills_path: C, points_path: D) -> impl Element<ClientState>
where
    A: Path<ClientState, SkillTreeWindowState>,
    B: Path<ClientState, SkillTreeLayout>,
    C: Path<ClientState, Vec<LearnedSkill>>,
    D: Path<ClientState, u32>,
{
    use korangar_interface::prelude::*;

    let body = SkillTreeBody {
        window: window_state_path,
        layout: layout_path,
        skills: skills_path,
        points: points_path,
        tabs: Vec::new(),
        cells: (0..CELLS)
            .map(|slot| CellHandler {
                window: window_state_path,
                layout: layout_path,
                skills: skills_path,
                points: points_path,
                slot,
            })
            .collect(),
    };

    fixed_layout! {
        width: DESIGN.0,
        height: DESIGN.1,
        scale: crate::interface::skin::selectors::scale_selector(DESIGN),
        children: (
            at(0.0, 0.0, DESIGN.0, DESIGN.1, body),
            // The sitting character (ACT action 23), feet at (48,375).
            at(8.0, 275.0, 80.0, 100.0, skin_character_preview! {
                key: ComputedSelector::new_default(|state: &ClientState| {
                    let common = this_player().follow(state)?.get_common();
                    Some(PreviewKey {
                        job: common.job_id.0,
                        female: common.sex == Sex::Female,
                        look: common.look,
                        direction: 23,
                        motion: 0,
                        card: false,
                    })
                }),
                foot_margin: 0.0,
            }),
            at(430.0, 5.0, 10.0, 10.0, skin_checkbox! {
                checked: window_state_path.view_skill_info(),
                recipe: "skill_info",
            }),
            at(443.0, 4.0, 100.0, 12.0, skin_text! {
                text: String::from("View Skill Info"),
                font_size: 12.0,
            }),
            at(460.0, 373.0, 42.0, 20.0, skin_button! {
                recipe: "apply",
                event: move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                    let skill_ids = state.get(&window_state_path.pending_skill_points()).clone();
                    state.update_value(window_state_path.currently_skilling(), false);
                    state.update_value_with(window_state_path.pending_skill_points(), Vec::clear);
                    if !skill_ids.is_empty() {
                        queue.queue(InputEvent::LevelUpSkills { skill_ids });
                    }
                },
            }),
            at(510.0, 373.0, 42.0, 20.0, skin_button! {
                recipe: "reset",
                event: move |state: &State<ClientState>, _: &mut EventQueue<ClientState>| {
                    state.update_value(window_state_path.currently_skilling(), false);
                    state.update_value_with(window_state_path.pending_skill_points(), Vec::clear);
                },
            }),
        ),
    }
}
