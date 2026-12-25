use korangar_components::{skin_button, skin_gauge, skin_image, skin_text, skin_track};
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use std::sync::atomic::{AtomicBool, Ordering};

use rust_state::{Path, Selector, State};

use crate::interface::skin::bitmap_font::glyph;
use crate::interface::skin::components::whole_area;
use crate::renderer::LayoutExt;

use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, strings};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, this_player};
use crate::world::Player;

/// The design size of the 2022 Basic Info window: `basewin_bg2` (220x135), the `bt_menu` strip (9) and the menu tray
/// with three rows of icons (wo-options, 220x329 at 1x).
const DESIGN: Design = (220.0, 329.0);

/// The menu tray icons (`menu_icon\bt_<name>.bmp`, 32x34) in the order of the original, five per row, their hover
/// tooltip (captures wo-menuicon-1..15) and what they open (UIMenuIconWnd 0x133, SendMsg 0xA43170 msg 6: each button
/// toggles its window, Bank sends 0x09AB). Every icon is wired; a `None` would be a dead button (D32).
const ICONS: [(&str, &str, Option<InputEvent>); 15] = [
    ("mi_status", "Status (Alt + A)", Some(InputEvent::ToggleStatsWindow)),
    ("mi_equip", "Equip (Alt + Q)", Some(InputEvent::ToggleEquipmentWindow)),
    ("mi_item", "Inventory (Alt + E)", Some(InputEvent::ToggleInventoryWindow)),
    ("mi_skill", "Skill Tree (Alt + S)", Some(InputEvent::ToggleSkillTreeWindow)),
    ("mi_party", "Party (Alt + Z)", Some(InputEvent::Friends(crate::features::friends::FriendsInput::ToggleLast))),
    ("mi_guild", "Guild (Alt + G)", Some(InputEvent::Guild(crate::features::guild::GuildInput::ToggleWindow))),
    ("mi_quest", "Quest List (Alt + U)", Some(InputEvent::Quest(crate::features::quest::QuestInput::Toggle))),
    ("mi_map", "World Map (Ctrl + `)", Some(InputEvent::Minimap(crate::features::minimap::MinimapInput::ToggleWorldMap))),
    ("mi_navigation", "Navigation", Some(InputEvent::Minimap(crate::features::minimap::MinimapInput::ToggleNavigation))),
    ("mi_option", "Option (Esc)", Some(InputEvent::ToggleGameSettingsWindow)),
    ("mi_bank", "Bank (Ctrl + B)", Some(InputEvent::Bank(crate::features::bank::BankInput::Open))),
    ("mi_mail", "Mail", Some(InputEvent::Rodex(crate::features::rodex::RodexInput::ToggleInbox))),
    ("mi_achievement", "Achievement Challenges", Some(InputEvent::Achievements(crate::features::achievements::AchievementsInput::ToggleWindow))),
    ("mi_booking", "Adventurer's Agency (Ctrl + Z)", Some(InputEvent::Party(crate::features::party::PartyInput::ToggleAgency))),
    ("mi_repute", "Reputation Status", Some(InputEvent::Reputation(crate::features::reputation::ReputationInput::ToggleWindow))),
];

/// The hover tooltip of a tray icon, drawn over the icon it is given (wo-menuicon-1 / -7): a 20 px box whose left edge
/// is the icon's and whose bottom border is the row above the icon, translucent black (0xF7 strip -> 0x77) under a
/// 0x5A5A5A border with 3 px corners, white 9 px text (ink 7 px from the border on both sides) with a black shadow at
/// (+1, +1).
struct TrayTip(&'static str);

impl Element<ClientState> for TrayTip {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: whole_area(resolver),
        })
    }

    fn lay_out<'a>(
        &'a self,
        _: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        use crate::graphics::{CornerDiameter, ShadowPadding};

        // The first element that sees the mouse claims it: the tips come before the icons and do not claim it.
        if !layout_info.area.check().dont_mark().run(layout) {
            return;
        }
        let s = current_fixed_scale();
        let width = (self.0.chars().filter_map(|ch| glyph(ch, 9, false)).map(|g| f32::from(g.advance)).sum::<f32>() + 12.0).round();
        let (left, top) = (layout_info.area.left.round(), (layout_info.area.top - 20.0 * s).round());
        let at = |x: f32, y: f32, w: f32, h: f32| Area {
            left: left + x * s,
            top: top + y * s,
            width: w * s,
            height: h * s,
        };
        // Rectangles of a layer are drawn before its textures: a layer of its own keeps the box over the icons.
        layout.with_layer(|layout| {
            let mut rectangle = |area: Area, color: Color| {
                layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::uniform(0.0))
            };
            // The renderer blends in linear light: alpha 204 turns the 0xF7 strip into 0x77 as the original (which blends
            // in sRGB); over the dark tray it lands a few steps under the original (0x0E for 0x13).
            rectangle(at(0.0, 0.0, width, 20.0), Color::rgba_u8(0, 0, 0, 204));
            let border = Color::rgb_u8(0x5a, 0x5a, 0x5a);
            for (x, y, w, h) in [
                (3.0, 0.0, width - 6.0, 1.0),
                (3.0, 19.0, width - 6.0, 1.0),
                (0.0, 3.0, 1.0, 14.0),
                (width - 1.0, 3.0, 1.0, 14.0),
                (1.0, 1.0, 2.0, 1.0),
                (width - 3.0, 1.0, 2.0, 1.0),
                (1.0, 18.0, 2.0, 1.0),
                (width - 3.0, 18.0, 2.0, 1.0),
                (1.0, 2.0, 1.0, 1.0),
                (width - 2.0, 2.0, 1.0, 1.0),
                (1.0, 17.0, 1.0, 1.0),
                (width - 2.0, 17.0, 1.0, 1.0),
            ] {
                rectangle(at(x, y, w, h), border);
            }
            let left_aligned = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
            layout.add_bitmap_text(at(7.0, 5.0, width, 12.0), self.0, Color::BLACK, left_aligned, 9, false, s);
            layout.add_bitmap_text(at(6.0, 4.0, width, 12.0), self.0, Color::WHITE, left_aligned, 9, false, s);
        });
    }
}

/// `cur / max` as a fraction (0 when the maximum is 0).
fn ratio(current: f64, maximum: f64) -> f32 {
    if maximum > 0.0 { (current / maximum) as f32 } else { 0.0 }
}

/// Digits grouped by thousands like the original ("4,515").
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Player values the client does not keep yet (EXP, weight, zeny: `StatType` is dropped by `Player::update_stat`).
#[derive(Clone, Copy)]
enum Stat {
    BaseExperience,
    NextBaseExperience,
    JobExperience,
    NextJobExperience,
    Weight,
    MaximumWeight,
    Zeny,
}

/// The value of `kind`, `None` while the client state has no field for it (team note: U -> P request 1). Nothing is
/// drawn for an unknown value instead of a made-up number.
// Weight comes in tenths from the server.
fn stat(player: &Player, kind: Stat) -> Option<u64> {
    Some(match kind {
        Stat::BaseExperience => player.base_experience,
        Stat::NextBaseExperience => player.next_base_experience,
        Stat::JobExperience => player.job_experience,
        Stat::NextJobExperience => player.next_job_experience,
        Stat::Weight => player.weight as u64 / 10,
        Stat::MaximumWeight => player.maximum_weight as u64 / 10,
        Stat::Zeny => player.zeny as u64,
    })
}

fn pair(player: &Player, current: Stat, maximum: Stat, separator: &str) -> String {
    match (stat(player, current), stat(player, maximum)) {
        (Some(current), Some(maximum)) => format!("{current}{separator}{maximum}"),
        _ => String::new(),
    }
}

fn fill(player: &Player, current: Stat, maximum: Stat) -> f32 {
    match (stat(player, current), stat(player, maximum)) {
        (Some(current), Some(maximum)) => ratio(current as f64, maximum as f64),
        _ => 0.0,
    }
}

/// The character name (from the character select data).
fn name() -> impl rust_state::Selector<ClientState, String> {
    korangar_interface::prelude::ComputedSelector::new_default(|state: &ClientState| {
        crate::state::this_player().follow(state).map(|player| player.name.clone()).unwrap_or_default()
    })
}

/// Small window (`sys_mini`) and hidden menu tray (bt_menu strip): per client, not saved.
static SMALL_MODE: AtomicBool = AtomicBool::new(false);
static TRAY_HIDDEN: AtomicBool = AtomicBool::new(false);

/// Alt+V: the `sys_mini` button.
pub fn toggle_small_mode() {
    SMALL_MODE.fetch_xor(true, Ordering::Relaxed);
}

/// Alt+`: the bt_menu strip.
pub fn toggle_menu_tray() {
    TRAY_HIDDEN.fetch_xor(true, Ordering::Relaxed);
}

#[derive(Default)]
pub struct BasicInfoWindow;

impl CustomWindow<ClientState> for BasicInfoWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::BasicInfo)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        fn text(text: fn(&Player) -> String) -> impl Selector<ClientState, String> {
            ComputedSelector::new_default(move |state: &ClientState| this_player().follow(state).map(text).unwrap_or_default())
        }
        fn fraction(value: fn(&Player) -> f32) -> impl Selector<ClientState, f32> {
            ComputedSelector::new_default(move |state: &ClientState| this_player().follow(state).map_or(0.0, value))
        }
        fn gauge_recipe(value: fn(&Player) -> f32) -> impl Selector<ClientState, &'static str> {
            // The original switches to the red bar at 25% and below.
            ComputedSelector::new_default(move |state: &ClientState| match this_player().follow(state).map_or(1.0, value) {
                fraction if fraction <= 0.25 => "red_bare",
                _ => "blue_bare",
            })
        }
        fn hp(player: &Player) -> f32 {
            let common = player.get_common();
            ratio(common.health_points as f64, common.maximum_health_points as f64)
        }
        fn sp(player: &Player) -> f32 {
            ratio(player.spell_points as f64, player.maximum_spell_points as f64)
        }

        let centre = HorizontalAlignment::Center { offset: 0.0, border: 0.0 };
        let right = HorizontalAlignment::Right { offset: 0.0, border: 0.0 };
        let blue = Color::rgb_u8(0x10, 0x18, 0xff);
        // GDI -9 (name, job, numbers) and -12 (labels, percent, footer) as measured on R16.
        const SMALL: f32 = 8.3;
        const LABEL: f32 = 12.0;

        let toggle = |flag: &'static AtomicBool| {
            move |_: &rust_state::State<ClientState>, _: &mut EventQueue<ClientState>| {
                flag.fetch_xor(true, Ordering::Relaxed);
            }
        };
        let flag = |flag: &'static AtomicBool| ComputedSelector::new_default(move |_: &ClientState| flag.load(Ordering::Relaxed));

        // The y values are below the title strip (17 design pixels); `basewin_bg2` starts with its own strip, so it is
        // drawn 17 px higher (the frame draws the strip, the title and the system buttons). Positions from
        // ui-reference.md (Basic Info), roBrowser BasicInfo.css and R16. `sys_mini` switches to the small window
        // (basewin_bg2 cut to 53 px, three lines), the bt_menu strip shows and hides the menu tray.
        let large = fixed_layout! {
            width: DESIGN.0,
            height: 118.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, -17.0, 220.0, 135.0, skin_image! { texture: String::from("basewin_bg2") }),
                // basewin_bg2 brings its own strip over the frame strip, so the title and the system buttons go on top.
                at(4.0, -14.0, 11.0, 11.0, skin_image! { texture: String::from("sys_base") }),
                at(18.0, -15.0, 150.0, 12.0, skin_text! { text: String::from("Basic Information"), font_size: SMALL }),
                at(207.0, -14.0, 11.0, 11.0, skin_button! { recipe: "sys_mini", event: toggle(&SMALL_MODE) }),
                at(10.0, 3.0, 200.0, 12.0, skin_text! { text: name(), font_size: SMALL }),
                at(10.0, 16.0, 200.0, 12.0, skin_text! {
                    text: text(|player| strings::job_name(player.get_common().job_id)),
                    font_size: SMALL,
                }),
                at(15.0, 34.0, 20.0, 12.0, skin_text! { text: String::from("HP"), font_size: LABEL }),
                at(35.0, 36.0, 135.0, 8.0, skin_gauge! { value: fraction(hp), recipe: gauge_recipe(hp) }),
                at(35.0, 34.0, 127.0, 12.0, skin_text! {
                    text: text(|player| format!("{}  /  {}", player.get_common().health_points, player.get_common().maximum_health_points)),
                    horizontal_alignment: centre,
                    font_size: SMALL,
                }),
                at(172.0, 34.0, 45.0, 12.0, skin_text! { text: text(|player| format!("{}%", (hp(player) * 100.0) as u32)), font_size: LABEL }),
                at(15.0, 48.0, 20.0, 12.0, skin_text! { text: String::from("SP"), font_size: LABEL }),
                at(35.0, 51.0, 135.0, 8.0, skin_gauge! { value: fraction(sp), recipe: gauge_recipe(sp) }),
                at(35.0, 49.0, 127.0, 12.0, skin_text! {
                    text: text(|player| format!("{}  /  {}", player.spell_points, player.maximum_spell_points)),
                    horizontal_alignment: centre,
                    font_size: SMALL,
                }),
                at(172.0, 48.0, 45.0, 12.0, skin_text! { text: text(|player| format!("{}%", (sp(player) * 100.0) as u32)), font_size: LABEL }),
                at(15.0, 66.0, 70.0, 12.0, skin_text! { text: text(|player| format!("Base Lv. {}", player.base_level)), font_size: LABEL }),
                at(84.0, 63.0, 110.0, 10.0, skin_text! {
                    text: text(|player| pair(player, Stat::BaseExperience, Stat::NextBaseExperience, " / ")),
                    color: blue,
                    font_size: SMALL,
                }),
                at(84.0, 72.0, 110.0, 4.0, skin_track! {
                    value: fraction(|player| fill(player, Stat::BaseExperience, Stat::NextBaseExperience)),
                }),
                at(15.0, 78.0, 70.0, 12.0, skin_text! { text: text(|player| format!("Job Lv. {}", player.job_level)), font_size: LABEL }),
                at(84.0, 84.0, 110.0, 4.0, skin_track! {
                    value: fraction(|player| fill(player, Stat::JobExperience, Stat::NextJobExperience)),
                }),
                at(84.0, 88.0, 110.0, 10.0, skin_text! {
                    text: text(|player| pair(player, Stat::JobExperience, Stat::NextJobExperience, " / ")),
                    color: blue,
                    font_size: SMALL,
                }),
                at(5.0, 99.0, 210.0, 14.0, skin_text! {
                    text: text(|player| match (stat(player, Stat::Weight), stat(player, Stat::MaximumWeight), stat(player, Stat::Zeny)) {
                        (Some(weight), Some(maximum), Some(zeny)) => format!("Weight : {weight} / {maximum}  Zeny : {}", grouped(zeny)),
                        _ => String::new(),
                    }),
                    horizontal_alignment: right,
                    font_size: LABEL,
                }),
            ),
        };

        // roBrowser small mode: the name on the strip, "Lv.b / job / Lv.j / Exp. n %" and "HP. a / b | SP. c / d".
        let small = fixed_layout! {
            width: DESIGN.0,
            height: 36.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, -17.0, 220.0, 53.0, skin_image! { texture: String::from("basewin_bg2") }),
                at(4.0, -14.0, 11.0, 11.0, skin_image! { texture: String::from("sys_base") }),
                at(18.0, -15.0, 150.0, 12.0, skin_text! { text: name(), font_size: SMALL }),
                at(207.0, -14.0, 11.0, 11.0, skin_button! { recipe: "sys_mini", event: toggle(&SMALL_MODE) }),
                at(10.0, 3.0, 205.0, 12.0, skin_text! {
                    text: text(|player| format!(
                        "Lv.{} / {} / Lv.{} / Exp. {:.1} %",
                        player.base_level,
                        strings::job_name(player.get_common().job_id),
                        player.job_level,
                        fill(player, Stat::BaseExperience, Stat::NextBaseExperience) * 100.0
                    )),
                    font_size: SMALL,
                }),
                at(10.0, 19.0, 205.0, 12.0, skin_text! {
                    text: text(|player| format!(
                        "HP. {} / {} | SP. {} / {}",
                        player.get_common().health_points,
                        player.get_common().maximum_health_points,
                        player.spell_points,
                        player.maximum_spell_points
                    )),
                    font_size: SMALL,
                }),
            ),
        };

        let strip = |recipe: &'static str| at(0.0, 0.0, 219.0, 9.0, skin_button! { recipe: recipe, event: toggle(&TRAY_HIDDEN) });
        let tray = fixed_layout! {
            width: DESIGN.0,
            height: 194.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                strip("menu_strip_close"),
                at(0.0, 9.0, 220.0, 185.0, skin_image! { texture: String::from("menu_tray") }),
                // Before the icons so they see the mouse first (they do not claim it); drawn on a layer above the
                // icons, so a tooltip covers the row above it. Every icon has one, wired or not.
                std::array::from_fn::<_, 15, _>(|index| {
                    at(9.0 + 42.0 * (index % 5) as f32, 17.0 + 43.0 * (index / 5) as f32, 32.0, 34.0, TrayTip(ICONS[index].1))
                }),
                std::array::from_fn::<_, 15, _>(|index| {
                    let (name, _, event) = ICONS[index].clone();
                    let disabled = event.is_none();
                    at(9.0 + 42.0 * (index % 5) as f32, 17.0 + 43.0 * (index / 5) as f32, 32.0, 34.0, skin_button! {
                        recipe: name,
                        disabled: disabled,
                        event: move |_: &rust_state::State<ClientState>, queue: &mut EventQueue<ClientState>| {
                            if let Some(event) = event.clone() {
                                queue.queue(event);
                            }
                        },
                    })
                }),
                // RODEX unread mail (UIMenuIconWnd msg 0x116 id 0x1D4): bt_mail_new over the Mail icon, 5 px higher
                // (capture social-50: window y 233).
                at(51.0, 98.0, 35.0, 40.0, crate::features::rodex::windows::MailBadge),
            ),
        };
        let strip_only = fixed_layout! {
            width: DESIGN.0,
            height: 9.0,
            scale: selectors::scale_selector(DESIGN),
            children: (strip("menu_strip"),),
        };

        let skin_elements = (
            either! { selector: flag(&SMALL_MODE), on_true: small, on_false: large },
            either! { selector: flag(&TRAY_HIDDEN), on_true: strip_only, on_false: tray },
        );

        window! {
            title: String::from("Basic Information"),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame(recipe::BASIC_INFO),
            title_height: selectors::sized(theme().window().title_height(), 17.0, DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN.0, DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN.0, DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin_elements,
                on_false: (
                    text! { text: name(), overflow_behavior: OverflowBehavior::Shrink },
                    text! {
                        text: text(|player| format!(
                            "Base Lv. {}  Job Lv. {}  HP {} / {}  SP {} / {}",
                            player.base_level,
                            player.job_level,
                            player.get_common().health_points,
                            player.get_common().maximum_health_points,
                            player.spell_points,
                            player.maximum_spell_points
                        )),
                        overflow_behavior: OverflowBehavior::Shrink,
                    },
                ),
            },
        }
    }
}
