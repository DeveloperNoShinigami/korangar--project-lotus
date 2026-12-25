//! The homunculus windows in the original look.
//!
//! - `UIHomunInfoWnd` (kro_c1.exe OnCreate 0xA4F070, OnDraw 0xA55C50, string "homuninfo_bg.bmp" at 0xD6ECE4): 280 x 180,
//!   the bitmap carries the title strip and the eight stat labels (Atk .. Aspd at x 8, 18 px apart from y 24). OnDraw
//!   draws the statics at: title MSI 0x3A8 (5, 2); Name 0x197 (100, 24); Level 0x198 (100, 47); EXP 0x3FB (100, 105);
//!   Hunger 0x249 (100, 131); Intimacy 0x24A (100, 159) with ":" (140, 159); the eight stat values "%d" at (79, 24 + 18 n);
//!   the level (135, 47); the experience "%lld" (205, 104); the hunger "%d / %d" (200, 130); the "Auto Feeding" label (225,
//!   136) with MSI 0xCCF and the tooltip 0xCD4. OnCreate makes the controls (Move via vtable +0x10, Resize 0xA8D8C0): the
//!   name edit 0x521B70 80 x 16 at (135, 22); the bitmap buttons 0x521490 btn_del (id 0x11B, 187, 44), btn_skill (0x119,
//!   232, 44), btn_rewrite (0xB0, 232, 21), btn_feed (0x11A, 210, 105) with the normal, `_a` and `_b` bitmaps of
//!   `...\btn_*`; the HP / SP gauges 0x53D410 157 x 9 at (117, 73) / (117, 88); the EXP bar 0x53E3A0 102 x 6 at (101,
//!   119); the hunger bar 0x53D340 (vtable 0xD6D418) 102 x 6 at (101, 145); the check box 0x521970 12 x 12 at (210, 142).
//!   Coordinates are the exe's window coordinates (the first 17 px are the title strip).
//! - The gauge OnDraw 0x5566E0: `gze_bg` left / mid / right over the width, the fill `gze` + red / blue (red under 25 %)
//!   from x 0 (left cap), x 4 (mid, (width - 8) * ratio px), cap at 4 + that, and the text "%3I64d  /  %3I64d" centred at
//!   y -2 (0xA95D70). The bars (0x559160 EXP, 0x556140 hunger) are rectangles: the border colorchip (26, 2) over the
//!   control, the inside (1, 1, w - 2, h - 2) colorchip (30, 2), the fill colorchip (2, 6) of `(w - 2) * ratio` px; the
//!   hunger bar goes red (255, 0, 0) under 25 %.
//! - The skill list (MSI 0x3A9) is a list of the 0x0235 rows.
//!
//! The skill list window 0x72 is the shared `features/mercenary/skill_list.rs` (UISkillListWnd, `SkillListKind::Homunculus`).

use korangar_components::{skin_button, skin_scroll};
use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, State};

use super::input::{HomunculusInput, HomunculusQuestion};
use super::state::HomunculusStatePathExt;
use crate::features::cart::windows::texture_size;
use crate::features::mercenary::skill_list::{SkillListEvents, SkillListKind, SkillListLabels, SkillListView, draw_skill_list, visible_rows};
use crate::features::party::windows::widgets::{Clicks, checkbox};
use crate::features::party::windows::{Body, Draw, FONT, Origin, TITLE, fill, message_box, party_window, text, text_width};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, PageState, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::renderer::TextureRegion;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// `original.ron` frames: the info window is a title strip over the bitmap; the skill list uses the shared frame 2602 of
/// the mercenary's skill window (the same UISkillListWnd class).
const INFO_FRAME: u32 = 2120;
const SKILL_FRAME: u32 = 2602;
/// homuninfo_bg.bmp.
const INFO: Design = (280.0, 180.0);
const SKILL: Design = (280.0, 120.0);
/// The HP gauge control (0xA4F070) 157 x 9 at (117, 73); the SP gauge 15 px below it.
const GAUGE: (f32, f32, f32, f32) = (117.0, 73.0, 157.0, 9.0);
const SP_SHIFT: f32 = 15.0;
/// colorchip.bmp (26, 2) / (30, 2) / (2, 6) through 0x51D7E0 on 0xE8C1D0.
const BAR_BORDER: Color = Color::rgb_u8(175, 175, 175);
const BAR_INSIDE: Color = Color::rgb_u8(255, 255, 255);
const BAR_FILL: Color = Color::rgb_u8(86, 127, 207);

/// The messages of the seven intimacy grades in the order of the ranges of [`intimacy_grade`].
pub(crate) const GRADES: [u32; 7] = [0x3FE, 0x3FD, 0x2A0, 0x2A1, 0x29D, 0x2A2, 0x2A3];

fn event(input: HomunculusInput) -> InputEvent {
    InputEvent::Homunculus(input)
}

/// The index into [`GRADES`] of an intimacy (0x0BA4 divides the server value by 100): Hate with a Passion, Hate,
/// Awkward, Shy, Neutral, Cordial, Loyal.
// ponytail: the limits are the rathena intimacy grades / 100 (homunculus.cpp intimacy_grades); the exe's own thresholds
// are not traced.
pub(crate) fn intimacy_grade(intimacy: u16) -> usize {
    match intimacy {
        0..=3 => 0,
        4..=10 => 1,
        11..=100 => 2,
        101..=250 => 3,
        251..=750 => 4,
        751..=910 => 5,
        _ => 6,
    }
}

/// The value of the ASPD row.
// ponytail: the client's own conversion of the 0x0BA4 attack motion is not traced; 200 - amotion / 10 is the usual ASPD.
pub(crate) fn aspd(attack_motion: u16) -> u16 {
    200u16.saturating_sub(attack_motion / 10)
}

/// A number centred on `x` (the exe's value statics at x 79 are 14 wide).
fn centred(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, value: &str) {
    text(layout, origin, x - text_width(value, FONT) / 2.0, y, value, Color::BLACK, FONT);
}

/// One gauge control (OnDraw 0x5566E0): the background, the fill and the "value  /  max" text. The mid pieces are 1 px steps
/// of the exe (0x556850); they are stretched here (one element instead of one per pixel).
fn gauge(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, y: f32, current: u32, maximum: u32) {
    let (x, top, width, height) = GAUGE;
    let top = top + y;
    let piece = |layout: &mut WindowLayout<'_, ClientState>, name: &str, at_x: f32, w: f32| {
        draw(layout, name, origin.at(x + at_x, top, w, height), ORIGIN);
    };
    let (bg_left, _) = texture_size("gauge_bg_left");
    let (bg_right, _) = texture_size("gauge_bg_right");
    piece(layout, "gauge_bg_left", 0.0, bg_left);
    draw(layout, "gauge_bg_mid", origin.at(x + bg_left, top, width - bg_left - bg_right, height), TextureRegion::Stretch);
    piece(layout, "gauge_bg_right", width - bg_right, bg_right);
    // 0x556790: the fill only draws while the current value does not pass the maximum.
    if maximum != 0 && current <= maximum {
        let ratio = current as f32 / maximum as f32;
        let colour = if ratio < 0.25 { "gauge_red" } else { "gauge_blue" };
        let filled = ((width - 8.0) * ratio).floor();
        let (left, _) = texture_size(&format!("{colour}_left"));
        let (right, _) = texture_size(&format!("{colour}_right"));
        piece(layout, &format!("{colour}_left"), 0.0, left);
        if filled > 0.0 {
            draw(layout, &format!("{colour}_mid"), origin.at(x + 4.0, top, filled, height), TextureRegion::Stretch);
        }
        piece(layout, &format!("{colour}_right"), 4.0 + filled, right);
    }
    let value = format!("{current:>3}  /  {maximum:>3}");
    text(layout, origin, x + (width - text_width(&value, FONT)) / 2.0, top - 2.0, &value, Color::BLACK, FONT);
}

/// A rectangle bar (EXP 0x559160, hunger 0x556140): `ratio` of the inside; `red` below 25 %.
fn bar(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, width, height): (f32, f32, f32, f32), ratio: f32, red: bool) {
    fill(layout, origin.at(x, y, width, height), BAR_BORDER);
    fill(layout, origin.at(x + 1.0, y + 1.0, width - 2.0, height - 2.0), BAR_INSIDE);
    let filled = ((width - 2.0) * ratio.clamp(0.0, 1.0)).floor();
    if filled > 0.0 {
        let colour = if red && ratio * 100.0 < 25.0 { Color::rgb_u8(255, 0, 0) } else { BAR_FILL };
        fill(layout, origin.at(x + 1.0, y + 1.0, filled, height - 2.0), colour);
    }
}

struct Info {
    title: String,
    /// MSI 0x197, 0x198, 0x3FB, 0x249, 0x24A.
    labels: [String; 5],
    auto_feeding: String,
    /// The messages of [`GRADES`].
    grades: [String; 7],
}

impl Draw for Info {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().homunculus();
        let homunculus = state.get(&path);
        draw(layout, "homun_bg", origin.at(0.0, 0.0, INFO.0, INFO.1), ORIGIN);

        text(layout, origin, 5.0, 2.0, &self.title, Color::BLACK, FONT);

        // The eight values of the bitmap's labels.
        let stats = [
            homunculus.attack,
            homunculus.magic_attack,
            homunculus.hit,
            homunculus.critical,
            homunculus.defense,
            homunculus.magic_defense,
            homunculus.flee,
            aspd(homunculus.attack_motion),
        ];
        for (index, value) in stats.iter().enumerate() {
            centred(layout, origin, 86.0, 24.0 + 18.0 * index as f32, &value.to_string());
        }

        let [name, level, experience, hunger, intimacy] = &self.labels;
        text(layout, origin, 100.0, 24.0, name, Color::BLACK, FONT);
        text(layout, origin, 100.0, 47.0, level, Color::BLACK, FONT);
        text(layout, origin, 135.0, 47.0, &homunculus.level.to_string(), Color::BLACK, FONT);
        gauge(layout, origin, 0.0, homunculus.health_points, homunculus.maximum_health_points);
        gauge(layout, origin, SP_SHIFT, homunculus.spell_points, homunculus.maximum_spell_points);
        text(layout, origin, 100.0, 105.0, experience, Color::BLACK, FONT);
        text(layout, origin, 205.0, 104.0, &homunculus.experience.to_string(), Color::BLACK, FONT);
        text(layout, origin, 100.0, 131.0, hunger, Color::BLACK, FONT);
        text(layout, origin, 100.0, 159.0, intimacy, Color::BLACK, FONT);
        text(layout, origin, 140.0, 159.0, ":", Color::BLACK, FONT);
        let grade = self.grades.get(intimacy_grade(homunculus.intimacy)).map_or("", String::as_str);
        text(layout, origin, 150.0, 159.0, grade, Color::BLACK, FONT);

        bar(layout, origin, (101.0, 119.0, 102.0, 6.0), match homunculus.experience_next {
            next if next > 0 && homunculus.experience <= next => homunculus.experience as f32 / next as f32,
            _ => 0.0,
        }, false);
        bar(layout, origin, (101.0, 145.0, 102.0, 6.0), f32::from(homunculus.hunger) / 100.0, true);

        // The auto feeding label (225, 136) wraps at its line feed (MSI 0xCCF "Auto \nFeeding"); the check box 12 x 12 at
        // (210, 142).
        for (line, part) in self.auto_feeding.split('\n').enumerate() {
            text(layout, origin, 225.0, 134.0 + 12.0 * line as f32, part.trim_end(), Color::BLACK, FONT);
        }
        checkbox(
            layout,
            origin,
            clicks,
            (210.0, 142.0, 12.0, 12.0),
            ("checkbox_1", "checkbox_0", 12.0),
            homunculus.auto_feed,
            "",
            event(HomunculusInput::ToggleAutoFeed),
        );
        text(layout, origin, 200.0, 130.0, &format!("{} / 100", homunculus.hunger), Color::BLACK, FONT);
    }
}

/// The info window. `labels`: MSI 0x197 0x198 0x3FB 0x249 0x24A; `grades`: MSI of [`GRADES`].
pub struct HomunculusWindow {
    pub title: String,
    pub labels: [String; 5],
    pub auto_feeding: String,
    pub grades: [String; 7],
}

impl CustomWindow<ClientState> for HomunculusWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Homunculus)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct NameField;

        let name = client_state().homunculus().name_edit();
        let body = Body::new(Info {
            title: self.title,
            labels: self.labels,
            auto_feeding: self.auto_feeding,
            grades: self.grades,
        });
        // Enter in the name edit asks to rename (the question 0xBA1).
        let on_enter = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(event(HomunculusInput::Rename));
        let press = |input: HomunculusInput| move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(event(input.clone()));
        let elements = fixed_layout! {
            width: INFO.0,
            height: INFO.1 - TITLE,
            scale: selectors::scale_selector(INFO),
            children: (
                at(0.0, 0.0, INFO.0, INFO.1 - TITLE, body),
                at(135.0, 22.0 - TITLE, 80.0, 16.0, text_box! {
                    ghost_text: "",
                    state: name,
                    input_handler: korangar_interface::components::text_box::DefaultHandler::<_, _, 23>::new(name, on_enter),
                    focus_id: NameField,
                    hidable: false,
                    foreground_color: crate::features::party::windows::widgets::BORDER,
                    hovered_foreground_color: crate::features::party::windows::widgets::BORDER,
                    focused_foreground_color: crate::features::party::windows::widgets::BORDER,
                    background_color: crate::graphics::Color::TRANSPARENT,
                    hovered_background_color: crate::graphics::Color::TRANSPARENT,
                    focused_background_color: crate::graphics::Color::TRANSPARENT,
                    hide_icon_color: crate::graphics::Color::TRANSPARENT,
                    hovered_hide_icon_color: crate::graphics::Color::TRANSPARENT,
                    shadow_color: crate::graphics::Color::TRANSPARENT,
                    shadow_padding: crate::graphics::ShadowPadding::default(),
                    height: crate::interface::skin::selectors::scaled(16.0),
                    font_size: crate::interface::skin::selectors::scaled_font(12.0),
                    corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
                    horizontal_alignment: korangar_interface::prelude::HorizontalAlignment::Left { offset: 1.0, border: 1.0 },
                    overflow_behavior: crate::loaders::OverflowBehavior::Shrink,
                }),
                // OnCreate 0xA4F070: btn_rewrite 0xB0 (232, 21), btn_del 0x11B (187, 44), btn_skill 0x119 (232, 44),
                // btn_feed 0x11A (210, 105).
                at(232.0, 21.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "homun_rewrite", event: press(HomunculusInput::Rename) }),
                at(187.0, 44.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "homun_del", event: press(HomunculusInput::Delete) }),
                at(232.0, 44.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "homun_skill", event: press(HomunculusInput::ToggleSkillWindow) }),
                at(210.0, 105.0 - TITLE, 64.0, 20.0, skin_button! { recipe: "homun_feed", event: press(HomunculusInput::Feed) }),
            ),
        };

        party_window!(String::new(), Self::window_class(), INFO_FRAME, INFO, true, (elements,))
    }
}

struct Skills {
    title: String,
    passive: String,
    /// MSI 284 "Skill Point: %d".
    footer: String,
    offset: PageState,
}

/// The controls of the shared list (ids 0xB0, 0xC1, 0xE7.., 0xF5.. and 0xFC..).
fn skill_events() -> SkillListEvents {
    SkillListEvents {
        select: |index| event(HomunculusInput::SelectSkill(index)),
        level: |index, delta| event(HomunculusInput::SkillLevel { index, delta }),
        skill_up: Some(|index| event(HomunculusInput::SkillUpRow(index))),
        use_skill: event(HomunculusInput::UseSkill),
        close: event(HomunculusInput::CloseSkills),
    }
}

impl Draw for Skills {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().homunculus();
        let homunculus = state.get(&path);
        let labels = SkillListLabels {
            title: self.title.clone(),
            passive: self.passive.clone(),
            // 0x60FBAA..0x60FC42: the homunculus footer, the skill points ([0x1135254]).
            footer: Some(super::network::fill(&self.footer, &[homunculus.skill_points.to_string()])),
        };
        let view = SkillListView {
            kind: SkillListKind::Homunculus,
            labels: &labels,
            rows: &homunculus.skills,
            selected: homunculus.skill_selected,
            scroll: self.offset.get(),
            skill_points: u32::from(homunculus.skill_points),
        };
        draw_skill_list(layout, origin, clicks, &view, &skill_events());
    }
}

/// The skill list window 0x72 (UISkillListWnd with [+0x124] = 0, title MSI 0x3A9): the shared helper of the mercenary.
pub struct HomunculusSkillWindow {
    pub title: String,
    pub passive: String,
    pub footer: String,
}

impl CustomWindow<ClientState> for HomunculusSkillWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::HomunculusSkill)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let offset = PageState::default();
        let visible = PageState::default();
        visible.set(visible_rows(SKILL.1));
        let rows = move |state: &ClientState| client_state().homunculus().skills().follow_safe(state).len();
        let body = Body::new(Skills {
            title: self.title,
            passive: self.passive,
            footer: self.footer,
            offset,
        });
        // The scroll bar 0x53F4A0 at (w - 15, 14), h - 38 high, like the other item grids of this base class.
        let elements = fixed_layout! {
            width: SKILL.0,
            height: SKILL.1 - TITLE,
            scale: selectors::scale_selector(SKILL),
            children: (
                at(0.0, 0.0, SKILL.0, SKILL.1 - TITLE, body),
                at_relative(-15.0, -3.0, 14.0, -21.0, [1.0, 0.0, 0.0, 1.0], skin_scroll! {
                    recipe: "vertical",
                    offset: offset,
                    rows: ComputedSelector::new_default(rows),
                    visible: visible,
                }),
            ),
        };

        party_window!(String::new(), Self::window_class(), SKILL_FRAME, SKILL, true, (elements,))
    }
}

/// The question boxes (MSI 0x3BB delete, 0xBA1 rename; caption "Message", 0xA5B9D3 / 0xA5B7CD).
pub struct HomunculusConfirmWindow {
    pub text: String,
    pub question: HomunculusQuestion,
}

impl CustomWindow<ClientState> for HomunculusConfirmWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::HomunculusConfirm)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        message_box(
            self.text,
            Self::window_class(),
            "Message",
            event(HomunculusInput::Confirm(self.question)),
            event(HomunculusInput::Cancel(self.question)),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn intimacy_grades() {
        assert_eq!(super::intimacy_grade(0), 0);
        assert_eq!(super::intimacy_grade(10), 1);
        assert_eq!(super::intimacy_grade(11), 2);
        assert_eq!(super::intimacy_grade(250), 3);
        assert_eq!(super::intimacy_grade(500), 4);
        assert_eq!(super::intimacy_grade(910), 5);
        assert_eq!(super::intimacy_grade(1000), 6);
    }

    #[test]
    fn aspd_is_clamped() {
        assert_eq!(super::aspd(500), 150);
        assert_eq!(super::aspd(5000), 0);
    }
}
