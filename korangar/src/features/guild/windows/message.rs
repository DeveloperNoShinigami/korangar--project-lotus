//! The message box of the guild (0x62E260 type 0, UI class vtable 0xD6D5A0): title, white body, the text control at
//! (10, 22) of (w - 20, h - 55) and one btn_ok at (w - 46, h - 24). Sizes: 280x120 (MSI 2564 / 3037 / 3587 / 14),
//! 250x130 (0x0B2D, MSI 3632).

use korangar_components::skin_button;
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{Paint, TITLE, guild_window, wrap};
use crate::features::guild::GuildInput;
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

/// Frame of the 250 px message box (`original.ron`).
const FRAME_250: u32 = 115;
// ponytail: the text control's line pitch is not traced; 18 px like the R04 message box.
const LINE: f32 = 18.0;

pub struct GuildMessageWindow {
    pub title: String,
    pub text: String,
    pub size: (f32, f32),
}

/// The lines of a message: the msgstringtable rows carry a literal `\n` (and real line breaks), each part wrapped to
/// the text control's width; a tab draws nothing.
pub(crate) fn message_lines(text: &str, width: f32) -> Vec<String> {
    text.replace("\\n", "\n")
        .split('\n')
        .flat_map(|part| {
            let part = part.replace('\t', " ");
            match part.trim().is_empty() {
                true => vec![String::new()],
                false => wrap(&part, width),
            }
        })
        .collect()
}

impl CustomWindow<ClientState> for GuildMessageWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::GuildMessage)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let design = self.size;
        let paint = Paint {
            texts: message_lines(&self.text, design.0 - 20.0)
                .into_iter()
                .enumerate()
                .map(|(index, line)| (10.0, 24.0 + LINE * index as f32, line, Color::BLACK))
                .collect(),
            ..Paint::default()
        };
        let ok = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            queue.queue(InputEvent::Guild(GuildInput::Close {
                class: WindowClass::GuildMessage,
            }))
        };
        let elements = fixed_layout! {
            width: design.0,
            height: design.1 - TITLE,
            scale: selectors::scale_selector(design),
            children: (
                at(0.0, 0.0, design.0, design.1 - TITLE, paint),
                at(design.0 - 46.0, design.1 - 24.0 - TITLE, 42.0, 20.0, skin_button! { recipe: "ok", event: ok }),
            ),
        };
        let frame = match design.0 == 250.0 {
            true => FRAME_250,
            false => recipe::MESSAGE,
        };
        guild_window!(self.title, Self::window_class(), frame, design, false, (elements,))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn splits_the_castle_message() {
        let text = super::super::super::network::guild_fill(
            "\\nManagement Territory: \"%s\"\\n\t\\nDefense: %d / %d\\nCommercial: %d / %d",
            &["Kriemhild", "5", "100", "3", "100"],
        );
        let lines = super::message_lines(&text, 230.0);
        assert_eq!(lines, [
            "",
            "Management Territory: \"Kriemhild\"",
            "",
            "Defense: 5 / 100",
            "Commercial: 3 / 100"
        ]);
    }
}
