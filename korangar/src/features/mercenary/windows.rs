//! UIMerInfoWnd (MakeWindow 0x7D, kro_c1.exe ctor 0xA50BE0 OnCreate, OnDraw 0xA565D0): 280 x 180 with the background
//! `basic_interface\homuninfo_bg.bmp` over the whole window, and its skill window 0x7E (UISkillListWnd, 280 x 120).

use std::fmt::Write;

use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, State};

use korangar_components::skin_scroll;
use super::MercenaryInput;
use super::state::MercenaryStatePathExt;
use super::skill_list::{SkillListEvents, SkillListKind, SkillListLabels, SkillListView, draw_skill_list, visible_rows};
use crate::features::party::windows::widgets::{Clicks, image_button};
use crate::features::party::windows::{Body, Draw, FONT, Origin, TITLE, fill, message_box, party_window, text, text_width};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, PageState, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (280.0, 180.0);
const SKILL_DESIGN: Design = (280.0, 120.0);
/// `original.ron` frames: a 17 px drag strip, everything else is drawn by the window.
const MERCENARY_FRAME: u32 = 2601;
const SKILLS_FRAME: u32 = 2602;
/// The numbers (left column, hp / sp, faith, calls, kills) are size 14 in OnDraw 0xA565D0.
const NUMBER: u8 = 14;
/// The contract end is drawn with colour 0xFF (push 0FFh at 0xA56A6B, a COLORREF: red).
const CONTRACT: Color = Color::rgb_u8(0xFF, 0, 0);
const SHADOW: Color = Color::rgb_u8(0x64, 0x64, 0x64);
const HP_BAR: Color = Color::rgb_u8(0x10, 0xEF, 0x21);
const SP_BAR: Color = Color::rgb_u8(0x10, 0x63, 0xEF);

fn event(input: MercenaryInput) -> InputEvent {
    InputEvent::Mercenary(input)
}

/// Right edge at `x` (0xA97510).
fn right(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, value: &str) {
    text(layout, origin, x - text_width(value, NUMBER), y, value, Color::BLACK, NUMBER);
}

/// UIBarGraphPlayer 85 x 9.
fn bar(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y): (f32, f32), value: u32, maximum: u32, color: Color) {
    let width = match maximum {
        0 => 0.0,
        maximum => (85.0 * value.min(maximum) as f32 / maximum as f32).trunc(),
    };
    fill(layout, origin.at(x, y, width, 9.0), color);
}

/// MSI 1260 is the strftime format of the contract end.
pub(crate) fn contract_end(format: &str, time: u32) -> String {
    let Some(date) = chrono::DateTime::from_timestamp(i64::from(time), 0) else {
        return String::new();
    };
    let mut result = String::new();
    // An invalid format must not panic.
    let _ = write!(result, "{}", date.with_timezone(&chrono::Local).format(format));
    result
}

struct Mercenary {
    title: String,
    labels: [String; 6],
    time_format: String,
}

impl Draw for Mercenary {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().mercenary();
        let mercenary = state.get(&path);
        draw(layout, "merc_bg", origin.at(0.0, 0.0, DESIGN.0, DESIGN.1), ORIGIN);
        text(layout, origin, 5.0, 2.0, &self.title, Color::BLACK, FONT);

        // Left column, right edge x 79, y 24 step 18: atk, matk, hit, crit, def, mdef, flee, then aspd (2000 - aspd) / 10.
        let aspd = (2000 - i32::from(mercenary.attack_speed)) / 10;
        let column = [
            i32::from(mercenary.attack),
            i32::from(mercenary.magic_attack),
            i32::from(mercenary.hit),
            i32::from(mercenary.critical),
            i32::from(mercenary.defense),
            i32::from(mercenary.magic_defense),
            i32::from(mercenary.flee),
            aspd,
        ];
        for (row, value) in column.iter().enumerate() {
            right(layout, origin, 79.0, 24.0 + 18.0 * row as f32, &value.to_string());
        }

        let [name_label, level_label, expire_label, faith_label, calls_label, kills_label] = &self.labels;
        for (x, y, label) in [
            (100.0, 24.0, name_label),
            (100.0, 47.0, level_label),
            (100.0, 111.0, expire_label),
            (100.0, 135.0, faith_label),
            (100.0, 159.0, calls_label),
            (230.0, 133.0, kills_label),
        ] {
            text(layout, origin, x, y, label, Color::BLACK, FONT);
        }
        text(layout, origin, 136.0, 24.0, &mercenary.name, SHADOW, FONT);
        text(layout, origin, 135.0, 24.0, &mercenary.name, Color::BLACK, FONT);
        text(layout, origin, 135.0, 47.0, &mercenary.level.to_string(), Color::BLACK, FONT);

        // The rectangles lie under the background texture unless they get their own layer.
        layout.with_layer(|layout| {
            bar(layout, origin, (117.0, 73.0), mercenary.health_points, mercenary.maximum_health_points, HP_BAR);
            bar(layout, origin, (117.0, 88.0), mercenary.spell_points, mercenary.maximum_spell_points, SP_BAR);
        });
        let hp = format!("{} / {}", mercenary.health_points, mercenary.maximum_health_points);
        let sp = format!("{} / {}", mercenary.spell_points, mercenary.maximum_spell_points);
        text(layout, origin, 218.0, 70.0, &hp, Color::BLACK, NUMBER);
        text(layout, origin, 218.0, 85.0, &sp, Color::BLACK, NUMBER);

        text(layout, origin, 155.0, 111.0, &contract_end(&self.time_format, mercenary.expire_time), CONTRACT, FONT);
        text(layout, origin, 170.0, 133.0, &mercenary.faith.to_string(), Color::BLACK, NUMBER);
        text(layout, origin, 170.0, 157.0, &mercenary.calls.to_string(), Color::BLACK, NUMBER);
        text(layout, origin, 245.0, 157.0, &mercenary.kills.to_string(), Color::BLACK, NUMBER);

        // btn_fired id 0x156 at (187, 44), btn_skill id 0x155 at (232, 44), close id 0xC1 in the corner.
        image_button(layout, origin, clicks, "merc_fire", (187.0, 44.0, 42.0, 20.0), event(MercenaryInput::AskDismiss));
        image_button(layout, origin, clicks, "merc_skill", (232.0, 44.0, 42.0, 20.0), event(MercenaryInput::ToggleSkills));
        image_button(layout, origin, clicks, "sys_close", (262.0, 3.0, 13.0, 13.0), event(MercenaryInput::Close));
    }
}

/// The mercenary window (Ctrl+R). `labels`: msgstringtable 407 408 1184 1185 1186 1187.
pub struct MercenaryWindow {
    pub title: String,
    pub labels: [String; 6],
    pub time_format: String,
}

impl CustomWindow<ClientState> for MercenaryWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Mercenary)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let body = Body::new(Mercenary {
            title: self.title,
            labels: self.labels,
            time_format: self.time_format,
        });
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),),
        };

        party_window!(String::new(), Self::window_class(), MERCENARY_FRAME, DESIGN, false, (elements,))
    }
}

struct Skills {
    labels: SkillListLabels,
    offset: PageState,
}

/// The controls of the shared list (ids 0xB0, 0xC1, 0xE7.., 0xF5.. and 0xFC..); the mercenary has no skill points
/// (rAthena sends none, [0x1135258] stays 0), so it has no skill_up buttons.
fn skill_events() -> SkillListEvents {
    SkillListEvents {
        select: |index| event(MercenaryInput::SelectSkill(index)),
        level: |index, delta| event(MercenaryInput::SkillLevel { index, delta }),
        skill_up: None,
        use_skill: event(MercenaryInput::UseSkill),
        close: event(MercenaryInput::CloseSkills),
    }
}

impl Draw for Skills {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().mercenary();
        let mercenary = state.get(&path);
        let view = SkillListView {
            kind: SkillListKind::Mercenary,
            labels: &self.labels,
            rows: &mercenary.skills,
            selected: mercenary.skill_selected,
            scroll: self.offset.get(),
            skill_points: 0,
        };
        draw_skill_list(layout, origin, clicks, &view, &skill_events());
    }
}

/// The skill window 0x7E (UISkillListWnd with [+0x124] = 1, title MSI 1262, passive word MSI 286).
pub struct MercenarySkillsWindow {
    pub title: String,
    pub passive: String,
}

impl CustomWindow<ClientState> for MercenarySkillsWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::MercenarySkills)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let offset = PageState::default();
        let visible = PageState::default();
        visible.set(visible_rows(SKILL_DESIGN.1));
        let rows = move |state: &ClientState| client_state().mercenary().skills().follow_safe(state).len();
        let body = Body::new(Skills {
            labels: SkillListLabels {
                title: self.title,
                passive: self.passive,
                footer: None,
            },
            offset,
        });
        // The scroll bar 0x53F4A0 at (w - 15, 14), h - 38 high, like the other item grids of this base class.
        let elements = fixed_layout! {
            width: SKILL_DESIGN.0,
            height: SKILL_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(SKILL_DESIGN),
            children: (
                at(0.0, 0.0, SKILL_DESIGN.0, SKILL_DESIGN.1 - TITLE, body),
                at_relative(-15.0, -3.0, 14.0, -21.0, [1.0, 0.0, 0.0, 1.0], skin_scroll! {
                    recipe: "vertical",
                    offset: offset,
                    rows: ComputedSelector::new_default(rows),
                    visible: visible,
                }),
            ),
        };

        party_window!(String::new(), Self::window_class(), SKILLS_FRAME, SKILL_DESIGN, true, (elements,))
    }
}
/// The dismiss question (MSI 1370): OK sends 0x029F {2}.
pub struct MercenaryConfirmWindow {
    pub text: String,
}

impl CustomWindow<ClientState> for MercenaryConfirmWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::MercenaryConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        message_box(
            self.text,
            Self::window_class(),
            "Message",
            event(MercenaryInput::ConfirmDismiss),
            event(MercenaryInput::CancelDismiss),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn contract_end_formats_and_survives_a_bad_format() {
        assert_eq!(super::contract_end("%Y", 0).len(), 4);
        let _ = super::contract_end("%Q", 0);
    }
}
