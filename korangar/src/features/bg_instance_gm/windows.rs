//! UIMemorialDungeonWnd (MakeWindow 0x89, kro_c1.exe ctor 0x5B42A0, OnCreate 0x5C4370, OnDraw 0x5CDA50, SendMsg 0x5D6880):
//! 200 x 150, title msgstringtable 1336. Shows [0x11391C0]:
//! - 0 standby: "%s in Standby" at y 30 and "Your Standby Priority" at y (h - 17) / 2;
//! - 1 available (an entry time limit): "%s Available", the removal notice wrapped at 180 px (one line centred at y 55,
//!   else from y (h - 17 n - 72) / 2 + 40, 17 apart); the party leader also gets the "Destroy instance" text button
//!   (125 wide, id 0xCB) at (41, 115);
//! - 2 in progress: "%s in Progress", the time limit label at (10, 55) and the time in red centred at y 75.
//! State 3 is never stored by the exe's handlers (0x5CDE8F is dead code) and is not drawn.

use korangar_components::skin_button;
use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::input::BgInstanceGmInput;
use super::widgets::{centered, grey_border, rich, stamp, wrap};
use crate::features::party::windows::widgets::{Clicks, text_button, text_button_width};
use crate::features::party::windows::{Body, Draw, Origin, TITLE, party_window};
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (200.0, 150.0);
/// `original.ron` frame: title bar with sys_base, the text at (18, 3) and the close button.
const INSTANCE_FRAME: u32 = 2701;
const GREY: Color = Color::rgb_u8(0x8E, 0x8E, 0x8E);

struct Instance {
    /// msgstringtable 1337 1338 1339 1342 1343 1344 1260 3270.
    texts: [String; 8],
    leader: bool,
}

impl Draw for Instance {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let (width, height) = DESIGN;
        let path = client_state().bg_instance_gm();
        let panel = state.get(&path);
        let info = panel.instance.clone().unwrap_or_default();
        let view = panel.instance_view;
        let header = self.texts[usize::from(view.min(2))].replace("%s", &format!("^4169E1[{}]^000000", info.name));
        rich(layout, origin, centered(width, &header), 30.0, &header);
        match view {
            0 => {
                let line = self.texts[3].replace("%d", &info.waiting.to_string());
                rich(layout, origin, centered(width, &line), ((height - 17.0) / 2.0).trunc(), &line);
            }
            1 if info.idle_time != 0 => {
                let line = self.texts[4].replace("%s", &stamp(&self.texts[6], info.idle_time));
                let lines = wrap(&line, width - 20.0);
                match lines.len() {
                    0 | 1 => rich(layout, origin, centered(width, &line), 55.0, &line),
                    count => {
                        let top = ((height - 17.0 * count as f32 - 72.0).max(0.0) / 2.0).trunc() + 40.0;
                        for (index, line) in lines.iter().enumerate() {
                            rich(layout, origin, 10.0, top + 17.0 * index as f32, line);
                        }
                    }
                }
            }
            2 if info.limit_time != 0 => {
                rich(layout, origin, 10.0, 55.0, &self.texts[5]);
                let line = format!("^ff0000{}^ffffff", stamp(&self.texts[6], info.limit_time));
                rich(layout, origin, centered(width, &line), 75.0, &line);
            }
            _ => {}
        }
        if view == 1 && self.leader {
            let label = &self.texts[7];
            let button = text_button_width(label, 125.0);
            text_button(layout, origin, clicks, (41.0, 115.0, button), label, InputEvent::BgInstanceGm(BgInstanceGmInput::DestroyInstance));
        }
        grey_border(layout, origin, GREY, DESIGN);
    }
}

/// The memorial dungeon window. `texts`: msgstringtable 1336 (title), 1337 1338 1339 1342 1343 1344 1260 3270.
pub struct InstanceWindow {
    pub title: String,
    pub texts: [String; 8],
    pub leader: bool,
}

impl CustomWindow<ClientState> for InstanceWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::BgInstance)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let body = Body::new(Instance {
            texts: self.texts,
            leader: self.leader,
        });
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),),
        };

        party_window!(self.title, Self::window_class(), INSTANCE_FRAME, DESIGN, true, (elements,))
    }
}

const QUEUE_DESIGN: Design = (280.0, 120.0);
const READY_DESIGN: Design = (300.0, 250.0);
/// `original.ron` frame of UIBattleReady: the 280 wide message frame stretched to 300.
const READY_FRAME: u32 = 2702;
/// UIBattleReady OnProcess 0xB18330: 20 seconds to answer.
pub(crate) const READY_SECONDS: u64 = 20;

/// The lines of the text viewer at (10, 22): drawn from (3, 4 + 18 i) (UITextViewer OnDraw 0x55D700).
fn viewer_lines(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, lines: &[String]) {
    for (index, line) in lines.iter().enumerate() {
        rich(layout, origin, 13.0, 25.0 + 18.0 * index as f32, line);
    }
}

struct Queue {
    /// msgstringtable 2136 2137 2138.
    formats: [String; 3],
}

impl Draw for Queue {
    fn draw<'a>(&'a self, _: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().bg_instance_gm();
        let panel = state.get(&path);
        if let Some((name, people, position)) = panel.queue_view.as_ref() {
            let lines = [
                self.formats[0].replace("%s", name),
                self.formats[1].replace("%d", &people.to_string()),
                self.formats[2].replace("%d", &position.to_string()),
            ];
            viewer_lines(layout, origin, &lines);
        }
        grey_border(layout, origin, GREY, QUEUE_DESIGN);
    }
}

/// UIBattleQueue (MakeWindow 0xD1, ctor 0xB18430, OnCreate 0xB185C0): 280 x 120, title msgstringtable 2135, the text viewer
/// at (10, 22), "cancel_waiting" (id 1) at (159, 96) and btn_close (id 0) at (234, 96).
pub struct QueueWindow {
    pub title: String,
    pub formats: [String; 3],
}

impl CustomWindow<ClientState> for QueueWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::BgQueue)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let cancel = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::BgInstanceGm(BgInstanceGmInput::QueueCancel));
        let close = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::BgInstanceGm(BgInstanceGmInput::QueueClose));
        let elements = fixed_layout! {
            width: QUEUE_DESIGN.0,
            height: QUEUE_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(QUEUE_DESIGN),
            children: (
                at(0.0, 0.0, QUEUE_DESIGN.0, QUEUE_DESIGN.1 - TITLE, Body::new(Queue { formats: self.formats })),
                at(159.0, 96.0 - TITLE, 68.0, 20.0, skin_button! { recipe: "cancel_waiting", event: cancel }),
                at(234.0, 96.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "close", event: close }),
            ),
        };

        party_window!(self.title, Self::window_class(), crate::interface::skin::recipe::MESSAGE_BOX, QUEUE_DESIGN, false, (elements,))
    }
}

struct Ready {
    lines: Vec<String>,
    /// msgstringtable 2134.
    countdown: String,
}

impl Draw for Ready {
    fn draw<'a>(&'a self, _: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().bg_instance_gm();
        let panel = state.get(&path);
        viewer_lines(layout, origin, &self.lines);
        // The static text at (10, h - 20): the seconds left, 20 - elapsed (0xB18260).
        let elapsed = panel.ready_since.map_or(0, |since| since.elapsed().as_secs());
        let left = READY_SECONDS.saturating_sub(elapsed);
        rich(layout, origin, 10.0, READY_DESIGN.1 - 20.0, &self.countdown.replace("%d", &left.to_string()));
        grey_border(layout, origin, GREY, READY_DESIGN);
    }
}

/// UIBattleReady (MakeWindow 0xD2, ctor 0xB177E0, OnCreate 0xB17920): 300 x 250, title msgstringtable 2133, the text viewer,
/// btn_ok (id 0) at (209, 226) accepts, btn_cancel (id 1) at (254, 226) declines, the countdown text.
pub struct ReadyWindow {
    pub title: String,
    pub lines: Vec<String>,
    pub countdown: String,
}

impl CustomWindow<ClientState> for ReadyWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::BgReady)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let accept = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::BgInstanceGm(BgInstanceGmInput::ReadyAnswer(true)));
        let decline = move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(InputEvent::BgInstanceGm(BgInstanceGmInput::ReadyAnswer(false)));
        let elements = fixed_layout! {
            width: READY_DESIGN.0,
            height: READY_DESIGN.1 - TITLE,
            scale: selectors::scale_selector(READY_DESIGN),
            children: (
                at(0.0, 0.0, READY_DESIGN.0, READY_DESIGN.1 - TITLE, Body::new(Ready { lines: self.lines, countdown: self.countdown })),
                at(209.0, 226.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "ok", event: accept }),
                at(254.0, 226.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "cancel", event: decline }),
            ),
        };

        party_window!(self.title, Self::window_class(), READY_FRAME, READY_DESIGN, false, (elements,))
    }
}