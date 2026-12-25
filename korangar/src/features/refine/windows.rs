//! The refine windows (kro_c1.exe classes, window coordinates are the exe's: the first 17 px are the title strip).
//!
//! - UIRefiningWnd (OnCreate 0xAC15C0, OnDraw 0xAC1920): 264 x 319, bitmaps `refining_renewal\bg_refining*_%02d` drawn at
//!   (1, 17) by the stage `[+0xA4]`, refine button (84, 262) `bt_refining_*`, Return (20, 267) and Again (142, 267), material
//!   slots `slot_select_blue%d` at (idx * 49 + 11, 55) and `slot_select_red` at (207, 55).
//! - UIGradeEnchantWnd (OnCreate 0xAB2D00, OnDraw 0xAB3030): 400 x 330 baked `grade_enchant\bg_grade_enchant`; start (35, 291),
//!   close text button (345, 299) 42 wide (msg 0x513), chance up / down (158, 225) / (158, 240), `btn_unbroken` (192, 225),
//!   material rows `btn_material` at x 158, y 102 / 142 / 182, `bg_gradeitem%d` (24, 54), `gradewheel%d` (56, 268), icon (64, 137).
//! - UIItemReformWnd (0x8E3AE0): 440 x 260 baked `itemreform\bg_reform`; Cancel (300, 236) msg 0xDA, Reform (365, 236) msg 0xF07,
//!   slots 24 x 24 at (54, 50) and (144, 50), list at (215, 21).
//! - UILapineBoxWnd (0x8E68F0) / UILapineUpgradeBoxWnd (0x8EAFA0): 400 x 250 baked `lapine\bg_lapine` / `bg_lapineupgrade`;
//!   Cancel (280, 226), Make (340, 226), `btn_moveitem` (213, 110), list at (241, 17).
//! - UIEnchantWnd (0x8D2A70): 690 x 470 baked `enchantui\bg_enchantui` (control positions not yet decoded: see the handoff).

use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::RefineInput;
use super::state::ListKind;
use crate::features::party::windows::widgets::{Clicks, text_button};
use crate::features::party::windows::{Body, Draw, FONT, Origin, TITLE, fill, party_window, text, text_width};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const REFINING: Design = (264.0, 319.0);
const GRADE: Design = (400.0, 330.0);
const ENCHANT: Design = (690.0, 470.0);
const REFORM: Design = (440.0, 260.0);
const LAPHINE: Design = (400.0, 250.0);
const LIST: Design = (280.0, 217.0);
const REFINING_FRAME: u32 = 2201;
const GRADE_FRAME: u32 = 2202;
const ENCHANT_FRAME: u32 = 2203;
const REFORM_FRAME: u32 = 2204;
const LAPHINE_FRAME: u32 = 2205;
const LAPHINE_UPGRADE_FRAME: u32 = 2206;
const LIST_FRAME: u32 = 2207;
const ROW: f32 = 16.0;
const ROWS: usize = 9;
/// Rows that fit the 217 px list window (the wheel scrolls the rest).
const LIST_ROWS: usize = 12;
const BLUE: Color = Color::rgb_u8(0x1B, 0x4B, 0xA0);

fn event(input: RefineInput) -> InputEvent {
    InputEvent::Refine(input)
}

/// A bitmap button with its hover bitmap (`hover` equals `normal` when the exe has none).
#[allow(clippy::too_many_arguments)]
fn button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    (normal, hover): (&str, &str),
    (x, y, w, h): (f32, f32, f32, f32),
    input: RefineInput,
    enabled: bool,
) {
    let area = origin.at(x, y, w, h);
    let hovered = match enabled {
        true => clicks.area(layout, area, event(input)),
        false => area.check().run(layout),
    };
    draw(layout, if hovered { hover } else { normal }, area, ORIGIN);
}

/// The title strip close X (frame art `sys_close`, 11 px at 3 px from the right edge): the exe's windows send their close
/// packet from OnClose, so the windows are not `closable` and this click does both.
fn close<'a>(layout: &mut WindowLayout<'a, ClientState>, origin: Origin, clicks: &'a Clicks, width: f32, input: RefineInput) {
    let area = origin.at(width - 14.0, 3.0, 11.0, 11.0);
    clicks.area(layout, area, event(input));
}

fn outline(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, w, h): (f32, f32, f32, f32), color: Color) {
    fill(layout, origin.at(x, y, w, 1.0), color);
    fill(layout, origin.at(x, y + h - 1.0, w, 1.0), color);
    fill(layout, origin.at(x, y, 1.0, h), color);
    fill(layout, origin.at(x + w - 1.0, y, 1.0, h), color);
}

// ---------------------------------------------------------------------------------------------------------------
// UIRefiningWnd

pub struct RefiningWindow {
    /// msgstringtable 2973 Back (unused by the art), 2975 Return, 3713, 3712, 2969.
    pub texts: [String; 5],
}

struct Refining {
    texts: [String; 5],
    clock: std::time::Instant,
}

impl Refining {
    /// The animation frame of the stage: the exe advances `[+0xB4]` once per OnDraw tick (about 10 per second here).
    fn frame(&self, count: usize) -> usize {
        ((self.clock.elapsed().as_millis() / 100) as usize).min(count.saturating_sub(1))
    }
}

impl Draw for Refining {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let refine_path = client_state().refine();
        let refine = state.get(&refine_path);
        let blessed = if refine.refining_use_blessing { "b" } else { "a" };
        // OnDraw 0xAC1920: the bitmap of the stage at (1, 17).
        let name = match refine.refining_stage {
            0 => format!("rf_bg_refining_wait_{:02}", self.frame(4) % 4),
            1 => format!("rf_bg_refining{blessed}_ready_{:02}", self.frame(3)),
            2 => match self.frame(14) {
                frame @ 0..=8 => format!("rf_bg_refining{blessed}_process_{frame:02}"),
                frame => format!("rf_bg_refining_process_{frame:02}"),
            },
            3 => format!("rf_bg_refining_success_{:02}", self.frame(17)),
            _ => format!("rf_bg_refining_fail_{:02}", self.frame(20)),
        };
        draw(layout, &name, origin.at(1.0, 17.0, 262.0, 301.0), ORIGIN);
        outline(layout, origin, (0.0, 17.0, 264.0, 302.0), Color::rgb_u8(0xC2, 0xC2, 0xC2));
        close(layout, origin, clicks, REFINING.0, RefineInput::RefiningClose);

        match refine.refining_stage {
            1 => {
                for (slot, row) in refine.refining_rows.iter().enumerate().take(4) {
                    let x = slot as f32 * 49.0 + 11.0;
                    let area = origin.at(x, 55.0, 46.0, 53.0);
                    clicks.area(layout, area, event(RefineInput::RefiningMaterial(slot)));
                    if slot == refine.refining_choice {
                        draw(layout, &format!("rf_slot_select_blue{slot}"), area, ORIGIN);
                    }
                    text(layout, origin, x + 2.0, 112.0, &row.name, Color::BLACK, FONT);
                    text(layout, origin, x + 2.0, 126.0, &format!("{}%", row.chance), Color::BLACK, FONT);
                }
                let enabled = !refine.refining_rows.is_empty();
                button(
                    layout,
                    origin,
                    clicks,
                    (
                        if enabled { "rf_bt_refining_normal" } else { "rf_bt_refining_disable" },
                        if enabled { "rf_bt_refining_press" } else { "rf_bt_refining_disable" },
                    ),
                    (84.0, 262.0, 96.0, 48.0),
                    RefineInput::RefiningStart,
                    enabled,
                );
                text(layout, origin, 8.0, 200.0, &refine.refining_name, Color::BLACK, FONT);
                if refine.refining_blessing_owned > 0 {
                    let label = format!("{} {}", self.texts[4].replace("Not enough ", ""), refine.refining_blessing_owned);
                    clicks.area(layout, origin.at(8.0, 214.0, 150.0, 14.0), event(RefineInput::RefiningBlessing));
                    text(layout, origin, 8.0, 214.0, &format!("[{}] {label}", if refine.refining_use_blessing { "x" } else { " " }), BLUE, FONT);
                }
            }
            3 | 4 => {
                let kind = if refine.refining_stage == 3 { "success" } else { "fail" };
                button(
                    layout,
                    origin,
                    clicks,
                    (&format!("rf_bt_refining_return_{kind}_normal"), &format!("rf_bt_refining_return_{kind}_press")),
                    (20.0, 267.0, 101.0, 38.0),
                    RefineInput::RefiningReturn,
                    true,
                );
                button(
                    layout,
                    origin,
                    clicks,
                    (&format!("rf_bt_refining_again_{kind}_normal"), &format!("rf_bt_refining_again_{kind}_press")),
                    (142.0, 262.0, 101.0, 50.0),
                    RefineInput::RefiningAgain,
                    true,
                );
            }
            _ => {}
        }
    }
}

impl CustomWindow<ClientState> for RefiningWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Refining)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;
        let body = Body::new(Refining {
            texts: self.texts,
            clock: std::time::Instant::now(),
        });
        let elements = fixed_layout! {
            width: REFINING.0,
            height: REFINING.1 - TITLE,
            scale: selectors::scale_selector(REFINING),
            children: (at(0.0, 0.0, REFINING.0, REFINING.1 - TITLE, body),),
        };
        party_window!(String::new(), Self::window_class(), REFINING_FRAME, REFINING, false, (elements,))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Baked windows: grade, enchant, reform, Laphine and Laphine upgrade. One body, one `kind`.

#[derive(Clone, Copy)]
enum Baked {
    Grade,
    Enchant,
    Reform,
    Laphine,
    LaphineUpgrade,
}

struct BakedBody {
    kind: Baked,
    texts: Vec<String>,
}

impl BakedBody {
}

impl Draw for BakedBody {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let refine_path = client_state().refine();
        let refine = state.get(&refine_path);
        match self.kind {
            Baked::Grade => {
                let grade = refine.grade_result.map_or(1, |(grade, _)| grade.clamp(1, 5));
                // 0xAB3030: the wheel, the item bar and the grade icon follow the equipment's grade.
                draw(layout, &format!("ge_bg_gradeitem{grade}"), origin.at(24.0, 54.0, 104.0, 208.0), ORIGIN);
                draw(layout, &format!("ge_gradewheel{}", ((grade - 1) % 3) + 1), origin.at(56.0, 268.0, 40.0, 23.0), ORIGIN);
                draw(layout, &format!("ge_grade_icon{}", grade.min(4)), origin.at(64.0, 137.0, 12.0, 12.0), ORIGIN);
                for (slot, row) in refine.grade_rows.iter().enumerate().take(3) {
                    let y = 102.0 + slot as f32 * 40.0;
                    let area = origin.at(158.0, y, 235.0, 37.0);
                    let hovered = clicks.area(layout, area, event(RefineInput::GradeMaterial(slot)));
                    let art = if slot == refine.grade_choice {
                        "ge_btn_material_pick"
                    } else if hovered {
                        "ge_btn_material_over"
                    } else {
                        "ge_btn_material"
                    };
                    draw(layout, art, area, ORIGIN);
                    text(layout, origin, 200.0, y + 6.0, &row.name, Color::BLACK, FONT);
                    text(layout, origin, 200.0, y + 20.0, &format!("{} / {}z", row.amount, row.zeny), Color::BLACK, FONT);
                    if row.breakable {
                        draw(layout, "ge_caution", origin.at(152.0, 46.0 + slot as f32 * 16.0, 12.0, 10.0), ORIGIN);
                    }
                }
                text(layout, origin, 158.0, 30.0, &refine.grade_name, Color::BLACK, FONT);
                text(layout, origin, 158.0, 48.0, &format!("{}%", refine.grade_chance), Color::BLACK, FONT);
                button(layout, origin, clicks, ("ge_btn_chance_up", "ge_btn_chance_up_over"), (158.0, 225.0, 32.0, 15.0), RefineInput::GradeBlessing { up: true }, true);
                button(layout, origin, clicks, ("ge_btn_chance_down", "ge_btn_chance_down_over"), (158.0, 240.0, 32.0, 15.0), RefineInput::GradeBlessing { up: false }, true);
                text(layout, origin, 158.0, 258.0, &refine.grade_blessing_use.to_string(), Color::BLACK, FONT);
                button(layout, origin, clicks, ("ge_btn_unbroken", "ge_btn_unbroken_over"), (192.0, 225.0, 30.0, 30.0), RefineInput::GradeProtect, true);
                let enabled = refine.grade_index.is_some() && !refine.grade_rows.is_empty();
                button(
                    layout,
                    origin,
                    clicks,
                    (
                        if enabled { "ge_btn_start" } else { "ge_btn_start_disable" },
                        if enabled { "ge_btn_start_over" } else { "ge_btn_start_disable" },
                    ),
                    (35.0, 291.0, 82.0, 28.0),
                    RefineInput::GradeStart,
                    enabled,
                );
                text_button(layout, origin, clicks, (345.0, 299.0, 42.0), &self.texts[0], event(RefineInput::GradeClose));
                close(layout, origin, clicks, GRADE.0, RefineInput::GradeClose);
            }
            Baked::Enchant => {
                enchant(layout, origin, clicks, refine, &self.texts);
                close(layout, origin, clicks, ENCHANT.0, RefineInput::EnchantClose);
            }
            Baked::Reform => {
                text(layout, origin, 20.0, 90.0, &refine.reform_name, Color::BLACK, FONT);
                text_button(layout, origin, clicks, (300.0, 236.0, 56.0), &self.texts[0], event(RefineInput::ReformClose));
                text_button(layout, origin, clicks, (365.0, 236.0, 56.0), &self.texts[1], event(RefineInput::ReformStart));
                close(layout, origin, clicks, REFORM.0, RefineInput::ReformClose);
            }
            Baked::Laphine => {
                for (row, name) in refine.laphine_names.iter().enumerate().take(ROWS) {
                    let area = origin.at(241.0, 17.0 + row as f32 * ROW, 150.0, ROW);
                    if clicks.area(layout, area, event(RefineInput::LaphineRemove(row))) {
                        fill(layout, area, Color::rgb_u8(0x70, 0x9F, 0xED));
                    }
                    text(layout, origin, 245.0, 18.0 + row as f32 * ROW, name, Color::BLACK, FONT);
                }
                button(layout, origin, clicks, ("lp_btn_cancel_out", "lp_btn_cancel_over"), (280.0, 226.0, 56.0, 20.0), RefineInput::LaphineClose, true);
                button(layout, origin, clicks, ("lp_btn_make_out", "lp_btn_make_over"), (340.0, 226.0, 56.0, 20.0), RefineInput::LaphineMake, !refine.laphine_picked.is_empty());
                button(layout, origin, clicks, ("lp_btn_moveitem_out", "lp_btn_moveitem_over"), (213.0, 110.0, 20.0, 20.0), RefineInput::LaphinePicker, true);
                close(layout, origin, clicks, LAPHINE.0, RefineInput::LaphineClose);
            }
            Baked::LaphineUpgrade => {
                text(layout, origin, 245.0, 22.0, &refine.laphine_name, Color::BLACK, FONT);
                button(layout, origin, clicks, ("lp_btn_cancel_out", "lp_btn_cancel_over"), (280.0, 226.0, 56.0, 20.0), RefineInput::UpgradeClose, true);
                button(layout, origin, clicks, ("lp_btn_make_out", "lp_btn_make_over"), (340.0, 226.0, 56.0, 20.0), RefineInput::UpgradeStart, refine.laphine_upgrade_index.is_some());
                close(layout, origin, clicks, LAPHINE.0, RefineInput::UpgradeClose);
            }
        }
    }
}

/// UIEnchantWnd (0x8D2A70). OnCreate sizes: item list 220 x 400 at (0, 17), tab strip 260 x 23 at (240, 17) (g_enc_menu%d, labels msgs
/// 3833-3836 at 247 + 63 * tab), the panel 469 x 377 at (220, 40), the option column 169 x 377 at panel x 300, the button 140 x 40 at
/// panel (80, 330) (tn_enc, labels msgs 3838-3841), caution text 675 x 45 at (10, 422), sockets 24 x 24. The socket centres
/// are the four diamonds of g_enchantui (measured from the art), their slot order is not decoded from the draw code.
const SOCKETS: [(f32, f32); 4] = [(308.0, 111.0), (432.0, 111.0), (332.0, 171.0), (406.0, 171.0)];
const OPTION_ROWS: usize = 22;

fn clip(text: &str, chars: usize) -> String {
    match text.chars().count() > chars {
        true => text.chars().take(chars.saturating_sub(1)).chain(['~']).collect(),
        false => text.to_owned(),
    }
}

fn enchant<'a>(layout: &mut WindowLayout<'a, ClientState>, origin: Origin, clicks: &'a Clicks, refine: &super::state::RefineState, texts: &[String]) {
    let tab = usize::from(refine.enchant_tab.min(3));
    let data = refine.enchant_data.as_ref();
    let name_of = |aegis: &str| data.and_then(|data| data.names.get(aegis)).cloned().unwrap_or_else(|| aegis.to_owned());

    // The item list (0, 17, 220 x 400).
    for (row, candidate) in refine.enchant_candidates.iter().enumerate().take(24) {
        let area = origin.at(2.0, 19.0 + row as f32 * ROW, 216.0, ROW);
        let hovered = clicks.area(layout, area, event(RefineInput::EnchantSelect(candidate.index)));
        if refine.enchant_index == Some(candidate.index) {
            fill(layout, area, Color::rgb_u8(0xB9, 0xCC, 0xEC));
        } else if hovered {
            fill(layout, area, Color::rgb_u8(0xD6, 0xE1, 0xF3));
        }
        text(layout, origin, 6.0, 20.0 + row as f32 * ROW, &clip(&format!("+{} {}", candidate.refine, candidate.name), 34), Color::BLACK, FONT);
    }

    // The tab strip.
    draw(layout, &format!("en_bg_enc_menu{tab}"), origin.at(240.0, 17.0, 260.0, 23.0), ORIGIN);
    for index in 0..4usize {
        let area = origin.at(240.0 + index as f32 * 65.0, 17.0, 65.0, 23.0);
        clicks.area(layout, area, event(RefineInput::EnchantTab(index as u8)));
        text(layout, origin, 247.0 + index as f32 * 63.0, 22.0, &texts[index], if index == tab { Color::BLACK } else { BLUE }, FONT);
    }

    // The chosen item and its four sockets.
    let selected = refine.enchant_index.is_some();
    if selected {
        text(layout, origin, 228.0, 44.0, &clip(&refine.enchant_name, 40), Color::BLACK, FONT);
    }
    for (slot, (cx, cy)) in SOCKETS.iter().enumerate() {
        let area = origin.at(cx - 12.0, cy - 12.0, 24.0, 24.0);
        clicks.area(layout, area, event(RefineInput::EnchantPickSlot(slot as u8)));
        let card = refine.enchant_cards[slot];
        let aegis = data.and_then(|data| data.ids.iter().find(|(_, id)| **id == card).map(|(name, _)| name.clone()));
        if refine.enchant_pick_slot == Some(slot as u8) && selected {
            outline(layout, origin, (cx - 12.0, cy - 12.0, 24.0, 24.0), Color::rgb_u8(0x27, 0x6B, 0xD1));
        }
        if card != 0 {
            let label = aegis.map_or_else(|| card.to_string(), |aegis| name_of(&aegis));
            text(layout, origin, cx - 36.0, cy + 14.0, &clip(&label, 14), Color::BLACK, FONT);
        }
    }

    // The option column (x 520, width 169): what the tab offers for the chosen socket.
    let slot = refine.enchant_pick_slot.and_then(|slot| data.and_then(|data| data.slots.get(&slot)));
    let mut rows: Vec<(String, Option<usize>)> = Vec::new();
    let mut cost = None;
    if selected {
        match tab {
            0 => {
                cost = slot.map(|slot| slot.require.clone());
                if let Some(slot) = slot {
                    let first = slot.enchants.first().map_or(0, |row| row.0);
                    for (grade, aegis, rate) in &slot.enchants {
                        if *grade == first {
                            rows.push((format!("{} {:.1}%", name_of(aegis), *rate as f32 / 1000.0), None));
                        }
                    }
                }
            }
            1 => {
                if let Some(slot) = slot {
                    for (position, perfect) in slot.perfect.iter().enumerate() {
                        rows.push((name_of(&perfect.item), Some(position)));
                    }
                    cost = refine.enchant_pick_option.and_then(|row| slot.perfect.get(row)).map(|perfect| perfect.cost.clone());
                }
            }
            2 => {
                let card = refine.enchant_pick_slot.map_or(0, |slot| refine.enchant_cards[usize::from(slot)]);
                if let Some(slot) = slot {
                    let upgrade = slot.upgrade.iter().find(|row| data.and_then(|data| data.ids.get(&row.from)) == Some(&card));
                    if let Some(upgrade) = upgrade {
                        rows.push((format!("{} > {}", name_of(&upgrade.from), name_of(&upgrade.to)), None));
                    }
                    cost = upgrade.map(|upgrade| upgrade.cost.clone());
                }
            }
            _ => {
                if let Some((rate, reset)) = data.and_then(|data| data.reset.as_ref()) {
                    rows.push((format!("{:.0}%", *rate as f32 / 1000.0), None));
                    cost = Some(reset.clone());
                }
            }
        }
    }
    let area = origin.at(520.0, 40.0, 169.0, 377.0);
    clicks.wheel(layout, area, event(RefineInput::EnchantScroll(-1)), event(RefineInput::EnchantScroll(1)));
    let first = refine.enchant_scroll.min(rows.len().saturating_sub(1));
    for (line, (label, pick)) in rows.iter().enumerate().skip(first).take(OPTION_ROWS).map(|(position, row)| (position - first, row)) {
        let row_area = origin.at(522.0, 44.0 + line as f32 * ROW, 165.0, ROW);
        if let Some(position) = pick {
            let hovered = clicks.area(layout, row_area, event(RefineInput::EnchantPickOption(*position)));
            if refine.enchant_pick_option == Some(*position) {
                fill(layout, row_area, Color::rgb_u8(0xB9, 0xCC, 0xEC));
            } else if hovered {
                fill(layout, row_area, Color::rgb_u8(0xD6, 0xE1, 0xF3));
            }
        }
        text(layout, origin, 526.0, 45.0 + line as f32 * ROW, &clip(label, 26), Color::BLACK, FONT);
    }

    // The cost: materials in the panel, zeny in the TAX box of the grey bar.
    if let Some(cost) = &cost {
        for (line, (aegis, amount)) in cost.materials.iter().enumerate().take(6) {
            text(layout, origin, 232.0, 262.0 + line as f32 * ROW, &clip(&format!("{} x {amount}", name_of(aegis)), 40), Color::BLACK, FONT);
        }
        text(layout, origin, 366.0, 349.0, &cost.zeny.to_string(), Color::BLACK, FONT);
    }

    // The answer of the server (0x0B9F).
    if !refine.enchant_message.is_empty() {
        text(layout, origin, 232.0, 236.0, &refine.enchant_message, BLUE, FONT);
    }

    // The button (panel (80, 330) = (300, 370)).
    let ready = selected
        && match tab {
            1 => refine.enchant_pick_option.is_some(),
            2 => cost.is_some(),
            0 => slot.is_some(),
            _ => data.is_some_and(|data| data.reset.is_some()),
        };
    button(layout, origin, clicks, (if ready { "en_btn_enc" } else { "en_btn_enc_dis" }, if ready { "en_btn_enc_over" } else { "en_btn_enc_dis" }), (300.0, 370.0, 140.0, 40.0), RefineInput::EnchantGo, ready);
    let label = &texts[4 + tab];
    text(layout, origin, 300.0 + (140.0 - text_width(label, FONT)) / 2.0, 384.0, label, if ready { Color::BLACK } else { Color::rgb_u8(0x64, 0x64, 0x64) }, FONT);

    // The caution text (10, 422, 675 x 45).
    if let Some(data) = data {
        for (line, caution) in data.caution.lines().take(3).enumerate() {
            text(layout, origin, 10.0, 422.0 + line as f32 * 14.0, caution, Color::BLACK, FONT);
        }
    }
}

macro_rules! baked_window {
    ($name:ident, $class:ident, $kind:expr, $frame:expr, $design:expr) => {
        pub struct $name {
            pub texts: Vec<String>,
        }

        impl CustomWindow<ClientState> for $name {
            fn window_class() -> Option<WindowClass> {
                Some(WindowClass::$class)
            }

            fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
                use korangar_interface::prelude::*;
                let design: Design = $design;
                let body = Body::new(BakedBody { kind: $kind, texts: self.texts });
                let elements = fixed_layout! {
                    width: design.0,
                    height: design.1 - TITLE,
                    scale: selectors::scale_selector(design),
                    children: (at(0.0, 0.0, design.0, design.1 - TITLE, body),),
                };
                party_window!(String::new(), Self::window_class(), $frame, design, false, (elements,))
            }
        }
    };
}

baked_window!(GradeWindow, GradeEnchant, Baked::Grade, GRADE_FRAME, GRADE);
baked_window!(EnchantWindow, Enchant, Baked::Enchant, ENCHANT_FRAME, ENCHANT);
baked_window!(ReformWindow, ItemReform, Baked::Reform, REFORM_FRAME, REFORM);
baked_window!(LaphineWindow, Laphine, Baked::Laphine, LAPHINE_FRAME, LAPHINE);
baked_window!(LaphineUpgradeWindow, LaphineUpgrade, Baked::LaphineUpgrade, LAPHINE_UPGRADE_FRAME, LAPHINE);

// ---------------------------------------------------------------------------------------------------------------
// The list window: repair (0x6B), weapon refine (0x6F), crafting lists and the equipment pickers (item list look).

pub struct RefineListWindow {
    pub title: String,
}

struct List;

impl Draw for List {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let refine_path = client_state().refine();
        let refine = state.get(&refine_path);
        fill(layout, origin.at(0.0, 17.0, LIST.0, LIST.1 - 17.0), Color::WHITE);
        clicks.wheel(layout, origin.at(0.0, 17.0, LIST.0, LIST.1 - 17.0), event(RefineInput::ListScroll(-1)), event(RefineInput::ListScroll(1)));
        for (position, line) in refine.list_rows.iter().enumerate().skip(refine.list_scroll).take(LIST_ROWS) {
            let (row, slot) = (position, (position - refine.list_scroll) as f32);
            let area = origin.at(4.0, 22.0 + slot * ROW, LIST.0 - 8.0, ROW);
            if clicks.area(layout, area, event(RefineInput::ListPick(row))) {
                fill(layout, area, Color::rgb_u8(0x70, 0x9F, 0xED));
            }
            text(layout, origin, 8.0, 24.0 + slot * ROW, &line.name, Color::BLACK, FONT);
        }
        let _ = ListKind::Repair;
        close(layout, origin, clicks, LIST.0, RefineInput::ListClose);
    }
}

impl CustomWindow<ClientState> for RefineListWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::RefineList)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;
        let body = Body::new(List);
        let elements = fixed_layout! {
            width: LIST.0,
            height: LIST.1 - TITLE,
            scale: selectors::scale_selector(LIST),
            children: (at(0.0, 0.0, LIST.0, LIST.1 - TITLE, body),),
        };
        party_window!(self.title, Self::window_class(), LIST_FRAME, LIST, false, (elements,))
    }
}
