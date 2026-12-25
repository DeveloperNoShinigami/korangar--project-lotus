//! Game Settings of the original skin (UIGraphicSettingWnd, 400x350 at (200, 200); Basic tab 0xAB7xxx, Advanced
//! tab 0xAB7999; captures social-92 / social-93). The checkboxes run the ON/OFF commands (SendMsg 0xAB7C40), the
//! sliders are UIScrollBar(0x7F, 1, 0x80) like the vertical bars (0x55C080).

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, EventQueue};
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{FONT, Flip, LINE, Origin, Send, TITLE, button, checkbox, fill, text, text_width};
use crate::features::options::{OptionsInput, OptionsStatePathExt};
use crate::graphics::Color;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::settings::GameSettings;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (400.0, 350.0);
/// msgstringtable 3163 / 3164; both tabs are 92 px wide (social-93: sides at x 0, 92 and 184).
const TABS: [&str; 2] = ["Basic Settings", "Advanced Settings"];
const TAB_WIDTH: f32 = 92.0;
/// Slider track: 181x13 from the left arrow to the right arrow.
const SLIDER: f32 = 181.0;

/// What a Basic tab checkbox shows and does: an ON/OFF command (`!` = the box shows the command inverted) or a
/// flag of the settings.
enum Check {
    Command(&'static str, bool),
    Flag(&'static str),
}

/// (x, y, label, what): the Basic tab boxes (labels msgstringtable 1999 2000 2001 3169-3174 3576 3577 2002 3089 3868).
const BASIC: [(f32, f32, &str, Check); 16] = [
    (95.0, 79.0, "attack", Check::Command("/snap", false)),
    (195.0, 79.0, "skill", Check::Command("/skillsnap", false)),
    (295.0, 79.0, "item", Check::Command("/itemsnap", false)),
    (95.0, 111.0, "Fog", Check::Command("/fog", false)),
    (195.0, 111.0, "Simplify aura", Check::Command("/aura", true)),
    (295.0, 111.0, "Enable aura", Check::Command("/aura2", true)),
    (95.0, 129.0, "Effect", Check::Command("/effect", false)),
    (195.0, 129.0, "Shadow", Check::Command("/lightmap", false)),
    (295.0, 129.0, "Expand Damage", Check::Flag("expand_damage")),
    (95.0, 147.0, "Display Map Name", Check::Flag("display_map_name")),
    (95.0, 175.0, "NoCtrl", Check::Command("/noctrl", false)),
    (195.0, 175.0, "No Shift", Check::Command("/noshift", false)),
    (331.0, 207.0, "on", Check::Command("/bgm", false)),
    (331.0, 239.0, "on", Check::Command("/sound", false)),
    (95.0, 271.0, "on", Check::Command("/zoom", false)),
    (95.0, 294.0, "Recieve RODEX from all users", Check::Flag("rodex_from_all")),
];

/// (x, y, label, flag): the Advanced tab boxes (labels 3183 3184 1998 3526, texts 3177 3178 1998 3089).
const ADVANCED: [(f32, f32, &str, &str, &str); 4] = [
    (150.0, 171.0, "Fullscreen", "Enable", "fullscreen"),
    (150.0, 203.0, "Fixed mouse", "Enable", "fixed_mouse"),
    (150.0, 235.0, "Trilinear", "Trilinear", "trilinear"),
    (150.0, 267.0, "Emblem Frame", "on", "emblem_frame"),
];

fn checked(settings: &GameSettings, check: &Check) -> bool {
    match check {
        Check::Command(name, inverted) => settings.command(name) != *inverted,
        Check::Flag(name) => settings.flag(name),

    }
}

struct SetTab(usize);

impl ClickHandler<ClientState> for SetTab {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        state.update_value(client_state().options().game_tab(), self.0);
    }
}

/// Click on a slider: the value under the mouse (the track between the arrows), or one step for an arrow.
struct Slider {
    bgm: bool,
    step: i16,
}

impl ClickHandler<ClientState> for Slider {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let settings_path = client_state().game_settings();
        let settings = state.get(&settings_path);
        let current = if self.bgm { settings.bgm_volume } else { settings.effect_volume };
        let value = (i16::from(current) + self.step).clamp(0, 127) as u8;
        let (bgm, effect) = match self.bgm {
            true => (Some(value), None),
            false => (None, Some(value)),
        };
        queue.queue(crate::input::InputEvent::Options(OptionsInput::SetVolume { bgm, effect }));
    }
}

struct Body {
    tabs: [SetTab; 2],
    basic: Vec<Box<dyn ClickHandler<ClientState>>>,
    advanced: Vec<Flip>,
    sliders: [Slider; 4],
    reset: Send,
    more: Send,
    close: Send,
}

impl Body {
    fn new() -> Self {
        let basic = BASIC
            .iter()
            .map(|(.., check)| -> Box<dyn ClickHandler<ClientState>> {
                match check {
                    Check::Command(name, _) => Box::new(Send::options(OptionsInput::SetCommand {
                        name: (*name).to_owned(),
                        value: None,
                    })),
                    Check::Flag(flag) => Box::new(Flip(*flag)),
                }
            })
            .collect();
        Self {
            tabs: [SetTab(0), SetTab(1)],
            basic,
            advanced: ADVANCED.iter().map(|(.., flag)| Flip(*flag)).collect(),
            sliders: [
                Slider { bgm: true, step: -1 },
                Slider { bgm: true, step: 1 },
                Slider { bgm: false, step: -1 },
                Slider { bgm: false, step: 1 },
            ],
            reset: Send::options(OptionsInput::ResetGameSettings),
            more: Send::options(OptionsInput::ToggleCommandList),
            close: Send(crate::input::InputEvent::ToggleGameSettingsWindow),
        }
    }
}

/// UIScrollBar laid flat: scroll1left at x, scroll1mid every 13 px, scroll1right at x + 168, a thumb of
/// max(8, 155 * visible / total) px from scroll1bar_left, scroll1bar_mid every 4 px and scroll1bar_right.
fn slider(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, total: usize, position: usize) {
    let track = SLIDER - 26.0;
    draw(layout, "scroll1_left", origin.at(x, y, 13.0, 13.0), ORIGIN);
    let mut left = x + 13.0;
    while left < x + SLIDER - 26.0 {
        draw(layout, "scroll1_mid", origin.at(left, y, 13.0, 13.0), ORIGIN);
        left += 13.0;
    }
    draw(layout, "scroll1_mid", origin.at(x + SLIDER - 26.0, y, 13.0, 13.0), ORIGIN);
    draw(layout, "scroll1_right", origin.at(x + SLIDER - 13.0, y, 13.0, 13.0), ORIGIN);
    let range = total.saturating_sub(1).max(1);
    let length = ((track as usize / total) as f32).max(8.0);
    let thumb = x + 13.0 + (position.min(range) * (track - length) as usize / range) as f32;
    draw(layout, "scroll1_bar_left", origin.at(thumb, y, 4.0, 13.0), ORIGIN);
    let mut left = thumb + 4.0;
    while left < thumb + length - 4.0 {
        draw(layout, "scroll1_bar_mid", origin.at(left, y, 4.0, 13.0), ORIGIN);
        left += 4.0;
    }
    draw(layout, "scroll1_bar_right", origin.at(thumb + length - 4.0, y, 4.0, 13.0), ORIGIN);
}

/// Combo box: white field with a grey outline and txtbox_btn_a at its right end.
fn combo(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, width: f32, value: &str) {
    fill(layout, origin.at(x, y, width, 18.0), LINE);
    fill(layout, origin.at(x + 1.0, y + 1.0, width - 2.0, 16.0), Color::WHITE);
    draw(layout, "txtbox_btn_a", origin.at(x + width - 18.0, y, 18.0, 18.0), ORIGIN);
    text(layout, origin, x + 3.0, y + 4.0, value, Color::BLACK, FONT);
}

impl Element<ClientState> for Body {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let origin = Origin {
            area: info.area,
            scale: current_fixed_scale(),
        };
        let (w, h) = DESIGN;
        let tab = *state.get(&client_state().options().game_tab());
        let settings_path = client_state().game_settings();
        let settings = state.get(&settings_path);

        // Tabs (social-93): the selected one 17 px high from y 17, the other from y 18 with the body line under it.
        for (index, label) in TABS.iter().enumerate() {
            let x0 = TAB_WIDTH * index as f32;
            let x1 = x0 + TAB_WIDTH;
            let top = if index == tab { 17.0 } else { 18.0 };
            fill(layout, origin.at(x0 + 2.0, top, TAB_WIDTH - 3.0, 1.0), LINE);
            fill(layout, origin.at(x0 + 1.0, top + 1.0, 1.0, 1.0), LINE);
            fill(layout, origin.at(x1 - 1.0, top + 1.0, 1.0, 1.0), LINE);
            if index > 0 {
                fill(layout, origin.at(x0, top + 2.0, 1.0, 34.0 - top - 2.0), LINE);
            }
            fill(layout, origin.at(x1, top + 2.0, 1.0, 34.0 - top - 2.0), LINE);
            if index != tab {
                fill(layout, origin.at(x0, 34.0, TAB_WIDTH, 1.0), LINE);
            }
            let tab_area = origin.at(x0, 17.0, TAB_WIDTH, 17.0);
            if tab_area.check().run(layout) {
                layout.register_click_handler(MouseButton::Left, &self.tabs[index]);
            }
            let label_x = x0 + ((TAB_WIDTH - text_width(label, FONT)) / 2.0).floor();
            text(layout, origin, label_x, 22.0, label, Color::BLACK, FONT);
        }
        fill(layout, origin.at(TAB_WIDTH * 2.0 + 1.0, 34.0, w - TAB_WIDTH * 2.0 - 1.0, 1.0), LINE);

        let label = |layout: &mut WindowLayout<'a, ClientState>, y: f32, label: &str| text(layout, origin, 18.0, y, label, Color::BLACK, FONT);
        match tab {
            0 => {
                label(layout, 46.0, "Skin");
                combo(layout, origin, 95.0, 43.0, 181.0, "<Basic Skin>");
                label(layout, 78.0, "Snap");
                label(layout, 110.0, "Effect");
                label(layout, 174.0, "Control");
                label(layout, 208.0, "Sound Settings");
                label(layout, 270.0, "Zoom Out");
                text(layout, origin, 95.0, 208.0, "BGM", Color::BLACK, FONT);
                text(layout, origin, 95.0, 240.0, "Effect", Color::BLACK, FONT);
                for (index, (x, y, label, check)) in BASIC.iter().enumerate() {
                    checkbox(layout, origin, *x, *y, checked(settings, check), label, self.basic[index].as_ref());
                }
                for (row, (y, value)) in [(207.0, settings.bgm_volume), (239.0, settings.effect_volume)].into_iter().enumerate() {
                    slider(layout, origin, 145.0, y, 128, usize::from(value));
                    for (arrow, x) in [145.0, 145.0 + SLIDER - 13.0].into_iter().enumerate() {
                        let area = origin.at(x, y, 13.0, 13.0);
                        if area.check().run(layout) {
                            layout.register_click_handler(MouseButton::Left, &self.sliders[row * 2 + arrow]);
                        }
                    }
                }
                button(layout, origin, "btn_reset", 5.0, h - 23.0, &self.reset);
                // ponytail: "More commands" (msgstringtable 3195) as text on a plain grey-edged button; the exe's
                // button art for it is not mapped yet.
                let more_width = text_width("More commands", FONT) + 10.0;
                let more = origin.at(52.0, h - 23.0, more_width, 20.0);
                fill(layout, more, LINE);
                fill(layout, origin.at(53.0, h - 22.0, more_width - 2.0, 18.0), Color::WHITE);
                if more.check().run(layout) {
                    layout.register_click_handler(MouseButton::Left, &self.more);
                }
                text(layout, origin, 57.0, h - 19.0, "More commands", Color::BLACK, FONT);
            }
            _ => {
                label(layout, 46.0, "Graphic Device");
                combo(layout, origin, 150.0, 43.0, 181.0, "");
                label(layout, 78.0, "Resolution");
                combo(layout, origin, 150.0, 75.0, 181.0, "");
                label(layout, 109.0, "Sprite Resolution");
                slider(layout, origin, 150.0, 107.0, 3, 2);
                label(layout, 141.0, "Texture Resolution");
                slider(layout, origin, 150.0, 139.0, 3, 2);
                for (index, (x, y, name, value, flag)) in ADVANCED.iter().enumerate() {
                    label(layout, *y, name);
                    checkbox(layout, origin, *x, *y, settings.flag(flag), value, &self.advanced[index]);

                }
            }
        }
        button(layout, origin, "btn_close", w - 46.0, h - 23.0, &self.close);
    }
}

/// The original Game Settings window (the flat skin keeps `interface::windows::GameSettingsWindow`).
#[derive(Default)]
pub struct OriginalGameSettingsWindow;

impl CustomWindow<ClientState> for OriginalGameSettingsWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::GameSettings)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, Body::new()),),
        };

        window! {
            // msgstringtable 2374.
            title: String::from("Game Settings"),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::GAME_OPTION),
            title_height: selectors::sized(theme().window().title_height(), TITLE, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            elements: (elements,),
        }
    }
}
