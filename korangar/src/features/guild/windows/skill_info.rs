//! UISkillDescribeWnd (MakeWindow 0x2E, vtable 0xD1E0F8, ctor 0x572E60), opened by the skill tab's "View Skill Info":
//! Create(280, 120), OnCreate 0x58C0C0 (UITextViewer at (3, 3, w - 6, h - 6) on colorchip (2, 2), the ESC button
//! sys_close_off / on, id 0xC1, at (w - 14, 3)), OnDraw 0x593A40 (C3C3C3 over the window, white at (2, 2, w - 4,
//! h - 4)). Msg 0x3D (0x5A7000) fills the viewer with GetSkillDescript and sizes the viewer to lines * 18 + 4 and the
//! window to lines * 18 + 10; the title (MSI 526) and the name are stored but not drawn. No title strip.

use std::cell::OnceCell;

use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use korangar_loaders::FileLoader;
use mlua::Lua;
use rust_state::State;

use super::{FONT, Origin, Send, TITLE, fill, text, texture_button};
use crate::features::guild::GuildInput;
use crate::graphics::Color;
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::color_code;
use crate::interface::skin::{recipe, selectors};
use crate::interface::windows::WindowClass;
use crate::loaders::GameFileLoader;
use crate::state::ClientState;
use crate::state::theme::InterfaceThemeType;

const WIDTH: f32 = 280.0;
/// UITextViewer line height [+0xB8].
const LINE: f32 = 18.0;
const BORDER: Color = Color::rgb_u8(0xC3, 0xC3, 0xC3);

/// The Lua files of the exe's one state (0x85CB00) that GetSkillDescript needs, in its load order. SkillID,
/// SkillDescript and SkillInfo_F are the English files of the exe's loose `data\` folder, kept in `archive/`. The
/// loose skillid.lub (44295 bytes, byte-identical) is stored as `skillid_loose.lub`, so the skill tree keeps reading
/// the GRF's skillid.lub with the rest of the GRF's skill files until that package moves to the loose set.
const SKILL_FILES: [&str; 5] = [
    "data\\luafiles514\\lua files\\msgstring_kr.lub",
    "data\\luafiles514\\lua files\\skillinfoz\\jobinheritlist.lub",
    "data\\luafiles514\\lua files\\skillinfoz\\skillid_loose.lub",
    "data\\luafiles514\\lua files\\skillinfoz\\skilldescript.lub",
    "data\\luafiles514\\lua files\\skillinfoz\\skillinfo_f.lub",
];

thread_local! {
    static SKILL_LUA: OnceCell<Lua> = const { OnceCell::new() };
}

fn load_skill_lua(files: impl IntoIterator<Item = Vec<u8>>) -> Lua {
    let state = Lua::new();
    // A file that fails leaves its globals unset, like the exe's state.
    for data in files {
        let _ = state.load(&data).exec();
    }
    state
}

fn call_get_skill_descript(state: &Lua, job: u16, skill_id: u16) -> Option<String> {
    let function: mlua::Function = state.globals().get("GetSkillDescript").ok()?;
    function
        .call::<mlua::String>((job, skill_id, 0))
        .ok()
        .map(|text| text.to_string_lossy())
}

/// Msg 0x3D (0x5A7000): `GetSkillDescript(job, skill, 0)` ("ddd>s"); a failed call shows "Unknown Skill" (0xD21200).
// ponytail: the "|%02x" prefix (0xB038E0) is only added with [0x1226948] set, which this client never sets.
pub(crate) fn skill_descript(loader: &GameFileLoader, job: u16, skill_id: u16) -> String {
    SKILL_LUA
        .with(|cell| {
            let state = cell.get_or_init(|| load_skill_lua(SKILL_FILES.iter().filter_map(|file| loader.get(file).ok())));
            call_get_skill_descript(state, job, skill_id)
        })
        .unwrap_or_else(|| "Unknown Skill".to_owned())
}

/// Wrap width of the viewer (msg 0x1D with a4 = 1, a3 = 0): its width 274 minus 4.
const WRAP_WIDTH: f32 = WIDTH - 6.0 - 4.0;

fn advance(character: char) -> f32 {
    crate::interface::skin::bitmap_font::glyph(character, FONT, false).map_or(0.0, |glyph| f32::from(glyph.advance))
}

/// 0xA93420: `^` + 6 characters through the hex table 0xEB7E60 (other characters 0); the wrap drops the width of
/// "^000000" for a non-zero value or exactly "^000000".
fn counts_as_code(chars: &[char]) -> bool {
    let digits = chars.iter().skip(1).take(6);
    digits.clone().any(|character| character.is_ascii_hexdigit() && *character != '0')
        || chars.iter().take(7).collect::<String>() == "^000000"
}

/// The viewer's rows of `text` (msg 0x1D, 0xA93C00), character by character: each character adds its width; a 1-byte
/// '\r' / '\n' ends the row and takes the next byte along; a '[' with a ']' after it breaks before the '[' when the
/// whole "[...]" would pass the width but fits a row; otherwise a character that passes the width starts the next row.
/// The row break characters are not drawn.
// ponytail: the 1000 characters / 1000 rows caps (0x3E8) are not built; descriptions stay far below them.
pub(crate) fn viewer_rows(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let code_width: f32 = "^000000".chars().map(advance).sum();
    let mut rows = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut width = 0.0;
        let mut index = start;
        let (end, next) = loop {
            let Some(&character) = chars.get(index) else {
                break (index, index);
            };
            width += advance(character);
            if character == '\r' || character == '\n' {
                break (index + 1, (index + 2).min(chars.len()));
            }
            if character == '^' && counts_as_code(&chars[index..]) {
                width -= code_width;
            }
            if character == '['
                && let Some(close) = chars[index..].iter().position(|&character| character == ']')
            {
                let token: f32 = chars[index..=index + close].iter().copied().map(advance).sum();
                if width - advance('[') + token > WRAP_WIDTH && token <= WRAP_WIDTH {
                    break (index, index);
                }
            }
            if width > WRAP_WIDTH {
                break (index, index);
            }
            index += 1;
        };
        // A row of nothing is not added and the exe's loop runs out on its caps.
        if end == start {
            break;
        }
        rows.push(chars[start..end].iter().filter(|&&character| character != '\r' && character != '\n').collect());
        start = next;
    }
    rows
}

/// The viewer's rows with the colour each starts in: UITextViewer (OnDraw 0x55D700) keeps the last `^RRGGBB` of a row
/// for the next one, starting black.
pub(crate) fn carried_lines(lines: &[String]) -> Vec<(String, Color)> {
    let mut color = Color::BLACK;
    lines
        .iter()
        .map(|line| {
            let start = color;
            for (at, _) in line.match_indices('^') {
                if let Some(code) = color_code(&line[at..]) {
                    color = code;
                }
            }
            (line.clone(), start)
        })
        .collect()
}

struct Body {
    rows: Vec<(String, Color)>,
    height: f32,
    close: Send,
}

impl Element<ClientState> for Body {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: crate::interface::skin::components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(&'a self, _: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        // `Origin` counts from the guild windows' title strip; this window has none.
        let origin = Origin {
            area: info.area,
            scale: current_fixed_scale(),
        };
        fill(layout, origin.at(0.0, TITLE, WIDTH, self.height), BORDER);
        fill(layout, origin.at(2.0, TITLE + 2.0, WIDTH - 4.0, self.height - 4.0), Color::WHITE);
        // Rows at (3, 4 + 18 i) of the viewer at (3, 3); bitmap text tops are the exe's y minus 1 (as on the skill tab).
        for (index, (row, color)) in self.rows.iter().enumerate() {
            text(layout, origin, 6.0, TITLE + 6.0 + LINE * index as f32, row, *color, FONT);
        }
        texture_button(layout, origin, "guild_esc", (WIDTH - 14.0, TITLE + 3.0, 11.0, 11.0), Some(&self.close));
    }
}

pub struct GuildSkillInfoWindow {
    /// The text of GetSkillDescript (or "Unknown Skill").
    pub text: String,
}

impl CustomWindow<ClientState> for GuildSkillInfoWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::GuildSkillInfo)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let rows = viewer_rows(&self.text);
        let height = LINE * rows.len() as f32 + 10.0;
        let design = (WIDTH, height);
        let body = Body {
            rows: carried_lines(&rows),
            height,
            close: Send(InputEvent::Guild(GuildInput::Close {
                class: WindowClass::GuildSkillInfo,
            })),
        };
        let elements = fixed_layout! {
            width: design.0,
            height: design.1,
            scale: selectors::scale_selector(design),
            children: (at(0.0, 0.0, design.0, design.1, body),),
        };

        window! {
            title: "",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame(recipe::LOADING),
            title_height: selectors::sized(theme().window().title_height(), 0.0, design),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, design),
            gaps: selectors::sized(theme().window().gaps(), 0.0, design),
            border: selectors::sized(theme().window().border(), 0.0, design),
            minimum_width: selectors::sized(theme().window().minimum_width(), design.0, design),
            maximum_width: selectors::sized(theme().window().maximum_width(), design.0, design),
            minimum_height: selectors::sized(theme().window().minimum_height(), design.1, design),
            maximum_height: selectors::sized(theme().window().maximum_height(), design.1, design),
            elements: (elements,),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::graphics::Color;

    fn width(text: &str) -> f32 {
        text.chars().map(super::advance).sum()
    }

    #[test]
    fn describes_guild_skills_with_get_skill_descript() {
        // The English files of the client's loose data folder, SKID from its skillid.lub (no fallback table).
        use crate::loaders::Archive;
        let Some(client) = crate::loaders::test_archive() else { return };
        let read = |file: &str| {
            client
                .get_file_by_path(&format!("data\\luafiles514\\lua files\\{}", file.replace('/', "\\")))
                .unwrap()
        };
        let state = super::load_skill_lua([
            read("msgstring_kr.lub"),
            read("skillinfoz/skillid_loose.lub"),
            read("skillinfoz/skilldescript.lub"),
            read("skillinfoz/skillinfo_f.lub"),
        ]);
        let skid: mlua::Table = state.globals().get("SKID").unwrap();
        assert_eq!(skid.get::<u16>("GD_GUILD_STORAGE").unwrap(), 10016);
        assert!(skid.metatable().is_none(), "SKID needs no string-key fallback");

        let approval = super::call_get_skill_descript(&state, 0, 10000).unwrap();
        assert!(approval.starts_with("Official Guild Approval\r\n"));
        assert!(approval.ends_with("^000000\r\n"));
        // An empty entry and a skill without one give "", a state without the function fails ("Unknown Skill").
        assert_eq!(super::call_get_skill_descript(&state, 0, 10005).unwrap(), "");
        assert_eq!(super::call_get_skill_descript(&state, 0, 60000).unwrap(), "");
        assert!(super::call_get_skill_descript(&state, 0, 1).unwrap().starts_with("Basic Skill"));
        assert_eq!(super::call_get_skill_descript(&super::load_skill_lua([]), 0, 10000), None);

        let rows = super::viewer_rows(&approval);
        assert_eq!(rows.len(), approval.matches("\r\n").count());
        assert_eq!(rows[0], "Official Guild Approval");
        // The colour carries to the next row.
        let colored = super::carried_lines(&rows);
        assert_eq!(colored[3].1, Color::BLACK);
        assert_eq!(colored[4].1, Color::rgb_u8(0x77, 0x77, 0x77));

        // GD_GUILD_STORAGE: 9 lines, the description breaks once.
        let storage = super::call_get_skill_descript(&state, 0, 10016).unwrap();
        let rows = super::viewer_rows(&storage);
        assert_eq!(rows.len(), 10, "{rows:?}");
        assert!(rows[3].starts_with("Description: ^777777Allows the use of Guild Storage."));
        assert_eq!(rows[9], "[Lv 5]: ^777777500 Slots^000000");
    }

    #[test]
    fn wraps_like_the_text_viewer() {
        // A break character ends the row and takes the next byte along.
        assert_eq!(super::viewer_rows("a\r\nb\r\n"), ["a", "b"]);
        assert_eq!(super::viewer_rows("a\nbc"), ["a", "c"]);
        assert!(super::viewer_rows("").is_empty());

        // Character wrap: a row ends before the character that passes the width; spaces stay.
        let w = width("W");
        let fit = (super::WRAP_WIDTH / w) as usize;
        let rows = super::viewer_rows(&"W".repeat(fit + 2));
        assert_eq!(rows, ["W".repeat(fit), "WW".to_owned()]);
        let text = format!("{} WWWW", "W".repeat(fit - 1));
        let rows = super::viewer_rows(&text);
        assert_eq!((rows.len(), rows.concat()), (2, text));

        // A colour code counts the width of "^000000" less.
        let rows = super::viewer_rows(&format!("^ff0000{}", "W".repeat(fit)));
        assert_eq!(rows.len(), 1);
        let rows = super::viewer_rows(&format!("^zzzzzz{}", "W".repeat(fit)));
        assert_eq!(rows.len(), 2);

        // "[...]" moves whole to the next row when it would pass the width.
        let head = "W".repeat(fit - 1);
        assert!(width(&head) + width("[") <= super::WRAP_WIDTH);
        let rows = super::viewer_rows(&format!("{head}[WWW]"));
        assert_eq!(rows, [head.clone(), "[WWW]".to_owned()]);
    }
}
