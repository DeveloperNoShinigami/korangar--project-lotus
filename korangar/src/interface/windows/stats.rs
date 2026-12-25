use std::cell::{Cell, UnsafeCell};
use std::sync::atomic::{AtomicBool, Ordering};

use korangar_components::{skin_button, skin_image, skin_text};
use korangar_interface::window::{CustomWindow, Window};
use ragnarok_packets::StatUpType;
use rust_state::{Path, PathExt, Selector};

use crate::input::InputEvent;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, strings};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::{Player, PlayerPathExt};

struct StatTextSelector<A> {
    bonus_path: A,
    last_value: Cell<Option<i32>>,
    text: UnsafeCell<String>,
}

impl<A> StatTextSelector<A> {
    pub fn new(bonus_path: A) -> Self {
        Self {
            bonus_path,
            last_value: Cell::default(),
            text: UnsafeCell::default(),
        }
    }
}

impl<A> Selector<ClientState, String> for StatTextSelector<A>
where
    A: Path<ClientState, i32>,
{
    fn select<'a>(&'a self, state: &'a ClientState) -> Option<&'a String> {
        let bonus_value = self.bonus_path.follow_safe(state);

        unsafe {
            let last_value = self.last_value.get();

            if last_value.is_none() || last_value.as_ref().is_some_and(|last| *last != *bonus_value) {
                *self.text.get() = format!("^000001{bonus_value:+}^000000");
                self.last_value.set(Some(*bonus_value));
            }
        }

        unsafe { Some(self.text.as_ref_unchecked()) }
    }
}

struct CostTextSelector<A> {
    cost_path: A,
    last_value: UnsafeCell<Option<u8>>,
    text: UnsafeCell<String>,
}

impl<A> CostTextSelector<A> {
    pub fn new(cost_path: A) -> Self {
        Self {
            cost_path,
            last_value: UnsafeCell::default(),
            text: UnsafeCell::default(),
        }
    }
}

impl<A> Selector<ClientState, String> for CostTextSelector<A>
where
    A: Path<ClientState, u8>,
{
    fn select<'a>(&'a self, state: &'a ClientState) -> Option<&'a String> {
        let cost = self.cost_path.follow_safe(state);

        unsafe {
            let last_value = &mut *self.last_value.get();

            if last_value.is_none() || last_value.as_ref().is_some_and(|last| *last != *cost) {
                *self.text.get() = match *cost {
                    0 => "^000001max^000000".to_string(),
                    cost => format!("+1 (^000001{cost}^000000)"),
                };

                *last_value = Some(*cost);
            }
        }

        unsafe { Some(self.text.as_ref_unchecked()) }
    }
}

/// The design size of the 2022 Status window: the title strip over `statuswnd\w_ex_statwin_bg` (280x224: the stat
/// block, the "Trait Status" bar and the trait block, ss-01 / R23).
const DESIGN: Design = (280.0, 241.0);

/// The trait block is folded away (the expand bar), per client, not saved.
static TRAITS_FOLDED: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
pub struct StatsWindow<A> {
    player_path: A,
}

impl<A> StatsWindow<A> {
    pub fn new(player_path: A) -> Self {
        Self { player_path }
    }
}

impl<A> CustomWindow<ClientState> for StatsWindow<A>
where
    A: Path<ClientState, Player>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Stats)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        fn disabled_cutoff<A, B>(stat_points_path: A, cost_path: B) -> impl Selector<ClientState, bool>
        where
            A: Path<ClientState, u32>,
            B: Path<ClientState, u8>,
        {
            ComputedSelector::new_default(move |state: &ClientState| {
                let stat_points = stat_points_path.follow_safe(state);
                let cost = cost_path.follow_safe(state);

                // The cost is 0 if the the player is at the maximum level.
                *cost == 0 || *stat_points < *cost as u32
            })
        }

        macro_rules! stat_row {
            ($text_name:expr, $name:ident, $bonus_name:ident, $cost_name:ident, $variant_name:ident) => {
                split! {
                    children: (
                        text! {
                            text: client_state().localization().$text_name(),
                            overflow_behavior: OverflowBehavior::Shrink,
                        },
                        split! {
                            children: (
                                text! {
                                    text: PartialEqDisplaySelector::new(self.player_path.$name()),
                                    horizontal_alignment: HorizontalAlignment::Right { offset: 5.0, border: 5.0 },
                                    overflow_behavior: OverflowBehavior::Shrink,
                                },
                                text! {
                                    text: StatTextSelector::new(self.player_path.$bonus_name()),
                                    horizontal_alignment: HorizontalAlignment::Left { offset: 5.0, border: 5.0 },
                                    overflow_behavior: OverflowBehavior::Shrink,
                                },
                            ),
                        },
                        button! {
                            text: CostTextSelector::new(self.player_path.$cost_name()),
                            disabled: disabled_cutoff(self.player_path.stat_points(), self.player_path.$cost_name()),
                            event: InputEvent::StatUp { stat_type: StatUpType::$variant_name { amount: 1 } },
                        },
                    ),
                }
            };
        }

        // The original Status window (ss-01): `statwin_bg` has the labels and the value boxes baked in. Each stat row
        // is 16 px apart from y = 6: the base value at x = 38, the bonus at x = 50, the `arw_right` button in the box at
        // x = 77 and the point cost right-aligned in the box ending at x = 101. The right half has two right-aligned
        // value columns ending at x = 190 and x = 274.
        let player = self.player_path;
        let value = move |text: fn(&Player) -> String| {
            ComputedSelector::new_default(move |state: &ClientState| text(player.follow_safe(state)))
        };
        let right = HorizontalAlignment::Right { offset: 0.0, border: 0.0 };
        macro_rules! skin_stat_row {
            ($row:expr, $name:ident, $bonus:ident, $cost:ident, $variant:ident) => {{
                let y = 7.0 + 16.0 * $row as f32;
                (
                    at(38.0, y, 12.0, 11.0, skin_text! { text: value(|player| player.$name.to_string()), font_size: 8.3 }),
                    at(50.0, y, 26.0, 11.0, skin_text! {
                        text: value(|player| match player.$bonus { 0 => String::new(), bonus => format!("{bonus:+}") }),
                        font_size: 8.3,
                    }),
                    at(77.0, y, 11.0, 11.0, skin_button! {
                        recipe: "stat_up",
                        disabled: disabled_cutoff(player.stat_points(), player.$cost()),
                        event: InputEvent::StatUp { stat_type: StatUpType::$variant { amount: 1 } },
                    }),
                    at(89.0, y, 12.0, 11.0, skin_text! {
                        text: value(|player| match player.$cost { 0 => String::new(), cost => cost.to_string() }),
                        horizontal_alignment: right,
                        font_size: 8.3,
                    }),
                )
            }};
        }
        let column = |x: f32, width: f32, row: usize, text: fn(&Player) -> String| {
            at(x, 7.0 + 16.0 * row as f32, width, 11.0, skin_text! {
                text: value(text),
                horizontal_alignment: right,
                font_size: 8.3,
            })
        };

        let stat_children = || (
                skin_stat_row!(0, strength, bonus_strength, strength_stat_points_cost, Strength),
                skin_stat_row!(1, agility, bonus_agility, agility_stat_points_cost, Agility),
                skin_stat_row!(2, vitality, bonus_vitality, vitality_stat_points_cost, Vitality),
                skin_stat_row!(3, intelligence, bonus_intelligence, intelligence_stat_points_cost, Intelligence),
                skin_stat_row!(4, dexterity, bonus_dexterity, dexterity_stat_points_cost, Dexterity),
                skin_stat_row!(5, luck, bonus_luck, luck_stat_points_cost, Luck),
                // Renewal display: Atk/Matk/Def/Mdef/Flee as "base + bonus", Hit and Critical plain.
                column(140.0, 50.0, 0, |player| format!("{} + {}", player.attack1, player.attack2)),
                column(140.0, 50.0, 1, |player| format!("{} + {}", player.magic_attack1, player.magic_attack2)),
                column(140.0, 50.0, 2, |player| player.hit.to_string()),
                column(140.0, 50.0, 3, |player| player.critical.to_string()),
                column(224.0, 50.0, 0, |player| format!("{} + {}", player.defense1, player.defense2)),
                column(224.0, 50.0, 1, |player| format!("{} + {}", player.magic_defense1, player.magic_defense2)),
                column(224.0, 50.0, 2, |player| format!("{} + {}", player.flee1, player.flee2)),
                // The server sends the attack motion (amotion); the original shows (2000 - amotion) / 10.
                column(230.0, 44.0, 3, |player| (2000u32.saturating_sub(player.attack_speed) / 10).to_string()),
                column(230.0, 44.0, 4, |player| player.stat_points.to_string()),
        );
        let fold = |_: &rust_state::State<ClientState>, _: &mut EventQueue<ClientState>| {
            TRAITS_FOLDED.fetch_xor(true, Ordering::Relaxed);
        };
        // The trait block (POW..CRT, P.Atk/S.Matk/H.Plus/C.Rate/T.Status Point, Res/Mres) lies 121 px below the stat
        // block (ss-01). Its rows use the columns of the stat rows: base, bonus, the stat-up arrow and the cost, which is
        // always printed. The exe (0x5A7AE2) hides every arrow below 1 trait point and the arrow of a stat whose cost is 0
        // (the maximum, what the capture shows for a Novice); a shown arrow is enabled. It sends 0x0B24
        // (`RequestTraitStatUpPacket`, exe sender 0x78B908).
        macro_rules! trait_row {
            ($index:expr, $variant:ident) => {{
                let y = 128.0 + 16.0 * $index as f32;
                (
                    at(38.0, y, 12.0, 11.0, skin_text! { text: value(|player| player.traits.base[$index].to_string()), font_size: 8.3 }),
                    at(50.0, y, 26.0, 11.0, skin_text! {
                        text: value(|player| match player.traits.bonus[$index] { 0 => String::new(), bonus => format!("{bonus:+}") }),
                        font_size: 8.3,
                    }),
                    either! {
                        selector: ComputedSelector::new_default(move |state: &ClientState| player.follow_safe(state).traits.arrow_shown($index)),
                        on_true: at(77.0, y, 11.0, 11.0, skin_button! {
                            recipe: "stat_up",
                            event: InputEvent::StatUp { stat_type: StatUpType::$variant { amount: 1 } },
                        }),
                        on_false: at(77.0, y, 0.0, 0.0, skin_text! { text: String::new() }),
                    },
                    at(89.0, y, 12.0, 11.0, skin_text! {
                        text: value(|player| player.traits.cost[$index].to_string()),
                        horizontal_alignment: right,
                        font_size: 8.3,
                    }),
                )
            }};
        }
        let trait_column = |x: f32, width: f32, row: usize, text: fn(&Player) -> String| {
            at(x, 128.0 + 16.0 * row as f32, width, 11.0, skin_text! {
                text: value(text),
                horizontal_alignment: right,
                font_size: 8.3,
            })
        };
        let expanded = fixed_layout! {
            width: DESIGN.0,
            height: 224.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, 280.0, 224.0, skin_image! { texture: String::from("w_ex_statwin_bg") }),
                stat_children(),
                at(2.0, 103.0, 276.0, 18.0, skin_button! { recipe: "trait_fold", event: fold }),
                at(20.0, 106.0, 120.0, 12.0, skin_text! { text: String::from("Trait Status"), font_size: 9.0 }),
                trait_row!(0, Power),
                trait_row!(1, Stamina),
                trait_row!(2, Wisdom),
                trait_row!(3, Spell),
                trait_row!(4, Concentration),
                trait_row!(5, Creativity),
                trait_column(140.0, 50.0, 0, |player| player.traits.physical_attack.to_string()),
                trait_column(140.0, 50.0, 1, |player| player.traits.spell_magic_attack.to_string()),
                trait_column(140.0, 50.0, 2, |player| player.traits.healing_plus.to_string()),
                trait_column(140.0, 50.0, 3, |player| player.traits.critical_damage_rate.to_string()),
                trait_column(230.0, 44.0, 4, |player| player.traits.points.to_string()),
                trait_column(224.0, 50.0, 0, |player| player.traits.resistance.to_string()),
                trait_column(224.0, 50.0, 1, |player| player.traits.magic_resistance.to_string()),
            ),
        };
        let folded = fixed_layout! {
            width: DESIGN.0,
            height: 121.0,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, 280.0, 103.0, skin_image! { texture: String::from("w_ex_statwin_bg") }),
                stat_children(),
                at(2.0, 103.0, 276.0, 18.0, skin_button! { recipe: "trait_unfold", event: fold }),
                at(20.0, 106.0, 120.0, 12.0, skin_text! { text: String::from("Trait Status"), font_size: 9.0 }),
            ),
        };
        let skin_elements = either! {
            selector: ComputedSelector::new_default(|_: &ClientState| TRAITS_FOLDED.load(Ordering::Relaxed)),
            on_true: folded,
            on_false: expanded,
        };

        window! {
            title: strings::title("Status", |state| client_state().localization().stats_window_title().follow_safe(state).clone()),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            frame: selectors::frame(recipe::STATUS),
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
                split! {
                    children: (
                        text! {
                            text: client_state().localization().available_stat_points_text(),
                            overflow_behavior: OverflowBehavior::Shrink,
                        },
                        text! {
                            text: PartialEqDisplaySelector::new(self.player_path.stat_points()),
                            horizontal_alignment: HorizontalAlignment::Right { offset: 5.0, border: 5.0 },
                            overflow_behavior: OverflowBehavior::Shrink,
                        },
                    ),
                },
                stat_row!(strength_text, strength, bonus_strength, strength_stat_points_cost, Strength),
                stat_row!(agility_text, agility, bonus_agility, agility_stat_points_cost, Agility),
                stat_row!(vitality_text, vitality, bonus_vitality, vitality_stat_points_cost, Vitality),
                stat_row!(intelligence_text, intelligence, bonus_intelligence, intelligence_stat_points_cost, Intelligence),
                stat_row!(dexterity_text, dexterity, bonus_dexterity, dexterity_stat_points_cost, Dexterity),
                stat_row!(luck_text, luck, bonus_luck, luck_stat_points_cost, Luck),
                ),
            },
        }
    }
}
