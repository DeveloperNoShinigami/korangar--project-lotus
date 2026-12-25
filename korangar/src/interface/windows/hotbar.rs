use korangar_components::{skill_box, skin_button, skin_image, skin_text};

use crate::graphics::Color;
use crate::input::InputEvent;
use korangar_interface::window::{CustomWindow, Window};
use ragnarok_packets::HotbarSlot;
use rust_state::{ArrayLookupExt, OptionExt, Path, PathExt};

use crate::interface::resource::SkillSource;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::state::hotbar::HOTBAR_COLUMNS;
use crate::state::localization::LocalizationPathExt;
use crate::state::skills::{LearnableSkill, LearnedSkill, LearnedSkillPath};
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// One row of the 2022 shortcut bar (UIShortCutWnd): 290 wide, 33 px per row (exe 0x5DC8D8 sizes the window to
/// 33 * rows; `shortcut\shortcut_frame` is 290x34 and each row draws it 33 px below the last, exe 0x5D09C2).
const ROW: Design = (290.0, 33.0);

pub struct HotbarWindow<A, B, const N: usize> {
    hotbar_path: A,
    skills_path: B,
}

impl<A, B, const N: usize> HotbarWindow<A, B, N> {
    pub fn new(hotbar_path: A, skills_path: B) -> Self {
        Self { hotbar_path, skills_path }
    }
}

impl<A, B, const N: usize> CustomWindow<ClientState> for HotbarWindow<A, B, N>
where
    A: Path<ClientState, [Option<LearnableSkill>; N]>,
    B: Path<ClientState, Vec<LearnedSkill>>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Hotbar)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let slot_box = move |slot: usize, skin: bool| {
            let learnable_skill_path = self.hotbar_path.array_index(slot).unwrapped();
            let learned_skill_path = LearnedSkillPath::new(learnable_skill_path, self.skills_path);

            skill_box! {
                learnable_skill_path,
                learned_skill_path,
                source: SkillSource::Hotbar { slot: HotbarSlot(slot as u16) },
                skin: skin,
            }
        };

        // Layout of the 2022 exe: OnDraw 0x5D0960 (frame per row, icons at (16 + 29 c, 4 + 33 r), row digits "%d"
        // at (6, 13 + 33 r) in #4A4A2F size 11), OnCreate 0x5CBB90 (row selector `shortcut_1_bts` 10x26 at (3,4),
        // close `sys_close` at (width - 10, 0) via 0x578590), layout 0x5DC8D8 (btn_minus at (W - 13, H - 28) hidden
        // with one row, btn_plus at (W - 13, H - 13) disabled with four rows).
        let rows = N / HOTBAR_COLUMNS;
        let visible_rows = || client_state().hotbar();
        let shown = move |state: &ClientState| visible_rows().follow_safe(state).visible_row_count();
        let visible_height = ComputedSelector::new_default(move |state: &ClientState| shown(state) as f32 * ROW.1);
        let row_art = move |row: usize| {
            ComputedSelector::new_default(move |state: &ClientState| match row < shown(state) {
                true => String::from("shortcut_frame"),
                false => String::new(),
            })
        };
        let row_digit = move |row: usize| {
            ComputedSelector::new_default(move |state: &ClientState| match row < shown(state) {
                true => (row + 1).to_string(),
                false => String::new(),
            })
        };
        let queue_event = |event: InputEvent| {
            move |_: &rust_state::State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(event.clone())
        };
        // One copy of each row button per row count, shown only for that count (their position depends on it).
        let row_button = move |count: usize, recipe: &'static str| {
            ComputedSelector::new_default(move |state: &ClientState| match shown(state) == count {
                true => recipe,
                false => "",
            })
        };
        let row_button_off = move |count: usize, always_off: bool| {
            ComputedSelector::new_default(move |state: &ClientState| always_off || shown(state) != count)
        };
        let skin_elements = fixed_layout! {
            width: ROW.0,
            height: visible_height,
            scale: selectors::scale_selector(ROW),
            children: (
                // Row 1 is the frame art (recipe SHORTCUT bakes one shortcut_frame), rows 2..4 are drawn here.
                std::array::from_fn::<_, 3, _>(|index| {
                    let row = index + 1;
                    at(0.0, ROW.1 * row as f32, ROW.0, if row < rows { ROW.1 } else { 0.0 }, skin_image! { texture: row_art(row) })
                }),
                std::array::from_fn::<_, 3, _>(|index| {
                    let row = index + 1;
                    at(6.0, ROW.1 * row as f32 + 13.0, 12.0, 12.0, skin_text! {
                        text: row_digit(row),
                        color: Color::rgb_u8(0x4a, 0x4a, 0x2f),
                        font_size: 11.0,
                    })
                }),
                at(3.0, 4.0, 10.0, 26.0, skin_image! { texture: String::from("shortcut_1_bts") }),
                std::array::from_fn::<_, N, _>(|slot| {
                    let (row, column) = (slot / HOTBAR_COLUMNS, slot % HOTBAR_COLUMNS);
                    at(16.0 + 29.0 * column as f32, ROW.1 * row as f32 + 4.0, 24.0, 24.0, slot_box(slot, true))
                }),
                std::array::from_fn::<_, { crate::state::hotbar::HOTBAR_ROWS }, _>(|index| {
                    let count = index + 1;
                    let recipe = if count == crate::state::hotbar::HOTBAR_ROWS { "hotbar_plus_disabled" } else { "hotbar_plus" };
                    at(ROW.0 - 13.0, ROW.1 * count as f32 - 13.0, 11.0, 11.0, skin_button! {
                        recipe: row_button(count, recipe),
                        disabled: row_button_off(count, count == crate::state::hotbar::HOTBAR_ROWS),
                        event: queue_event(InputEvent::ChangeHotbarRows { delta: 1 }),
                    })
                }),
                std::array::from_fn::<_, { crate::state::hotbar::HOTBAR_ROWS - 1 }, _>(|index| {
                    let count = index + 2;
                    at(ROW.0 - 13.0, ROW.1 * count as f32 - 28.0, 11.0, 11.0, skin_button! {
                        recipe: row_button(count, "hotbar_minus"),
                        disabled: row_button_off(count, false),
                        event: queue_event(InputEvent::ChangeHotbarRows { delta: -1 }),
                    })
                }),
                at(ROW.0 - 10.0, 0.0, 11.0, 11.0, skin_button! { recipe: "hotbar_close", event: queue_event(InputEvent::CloseHotbar) }),
            ),
        };

        window! {
            title: client_state().localization().hotbar_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            frame: selectors::frame(recipe::SHORTCUT),
            title_height: selectors::sized(theme().window().title_height(), 0.0, ROW),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, ROW),
            gaps: selectors::sized(theme().window().gaps(), 0.0, ROW),
            border: selectors::sized(theme().window().border(), 0.0, ROW),
            minimum_width: selectors::sized(theme().window().minimum_width(), ROW.0, ROW),
            maximum_width: selectors::sized(theme().window().maximum_width(), ROW.0, ROW),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, ROW),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                // One split! per row: 36 cells in one split! shrink to <= 0 and hang the layout.
                // ponytail: flat shows all rows; gate on visible_row_count if flat needs the +/- rows too.
                on_false: (std::array::from_fn::<_, { crate::state::hotbar::HOTBAR_ROWS }, _>(|row| split! {
                    gaps: theme().window().gaps(),
                    children: std::array::from_fn::<_, HOTBAR_COLUMNS, _>(|column| slot_box(row * HOTBAR_COLUMNS + column, false)),
                }),),
            },
        }
    }
}
