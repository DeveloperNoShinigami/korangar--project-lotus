//! `UITipboxWnd` (window 0x13B, 480x365), owned by the quest package: see
//! `work/phase2/exe-facts/tipbox.md`.

pub mod data;
pub mod text;
pub mod window;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, print_debug};

use self::data::{PageEffect, Tip};
use self::text::{ImageLayout, Link};
pub use self::window::TipboxWindow;
use super::QuestStatePathExt;
use crate::Client;
use crate::graphics::{ScreenPosition, Texture};
use crate::interface::windows::WindowClass;
use crate::loaders::{ImageType, Sprite};
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{Actions, ItemName, ItemNameKey};

/// Byte limit of the search edit (UIEditCtrl4 [+0x88] = 150).
const EDIT_LIMIT: usize = 150;
/// The fixed art of 0x58D2B0 / 0x595C50 (`유저인터페이스\tipbox\<name>.bmp`).
const ART: &[&str] = &[
    "TipboxBG",
    "img_loading",
    "img_NoSearchResults",
    "img_noImage",
    "bg_tipbox",
    "btnbar_bottom",
    "btn_searchbar_normal",
    "btn_searchbar_over",
    "btn_searchbar_press",
    "checkBox",
    "checkBox_check",
    "btn_close_normal",
    "btn_close_over",
    "btn_close_press",
    "bt_arrowL_on",
    "bt_arrowL_off",
    "bt_arrowR_on",
    "bt_arrowR_off",
    "ico_effect6",
];

/// An event of the tipbox window (`QuestInput::Tipbox`).
#[derive(Clone, Debug, PartialEq)]
pub enum TipboxInput {
    /// MakeWindow 0x13B + 0x5783A0(id) (`kg_quest tipbox_open`).
    Open(u32),
    /// btn_close / sys_close (id 0xC1): 0x62B6C0(0x13B).
    Close,
    /// The right arrow (id 0xD2).
    Next,
    /// The left arrow (id 0xEE).
    Prev,
    /// The search button (id 0x165) and Enter in the edit (frame msg 0 ->
    /// [+0x8C] = 0x165).
    Search,
    /// The edit text set to the text, then [`TipboxInput::Search`] (`kg_quest
    /// tipbox_search`).
    SearchText(String),
    /// "Open on Startup" (id 0xCD, toggles on the press).
    Startup,
    /// Left button down in the result list on a row (`None`: below the rows,
    /// selected -1; 0x55E0F0).
    ListPress(Option<usize>),
    /// Double click in the result list (0x55DD20 -> msg 6 id 0xB0).
    ListPick,
    /// A character typed into the focused edit.
    Key(char),
    /// Scroll the viewer (`list` false) or the result list by `delta` lines.
    Scroll {
        list: bool,
        delta: isize,
    },
    /// Left button down on the thumb of a bar at window y `y`.
    Thumb {
        list: bool,
        y: f32,
    },
    /// The mouse at window y `y` with a thumb held.
    ThumbMove {
        y: f32,
    },
    ThumbEnd,
    /// The left button went down on a release button: it fires when the button
    /// goes up over it.
    Hold(Box<TipboxInput>),
    Unhold,
    /// A link child of the viewer (msg 0x62, 0x56759C): tag and INFO.
    Link {
        tag: String,
        info: String,
    },
}

/// The sprite of image mode 1 (`sprite\<Image>.spr` / `.act`).
pub struct TipSprite {
    pub sprite: Arc<Sprite>,
    pub actions: Arc<Actions>,
}

/// Everything the tipbox window shows (`CTipBoxMgr` 0xEE8304 and the fields of
/// `UITipboxWnd`).
#[derive(Default)]
pub struct TipboxState {
    /// The tip `tipbox_open` asked for.
    pub requested: Option<u32>,
    /// The id of the current record (mgr+0x18..+0x60): an unknown id keeps it.
    pub current: Option<u32>,
    /// mgr+0xA4.
    pub page: i32,
    /// mgr+0x6C: 0 bitmap, 1 sprite, 2 no image (kept when the image cannot be
    /// loaded).
    pub mode: u8,
    /// mgr+0x70..+0x88 and the texture of mode 0 (mgr+0x8C).
    pub image: Option<ImageLayout>,
    /// Position 5 and Size 100: OnDraw 0x595E3C draws the bitmap unscaled at
    /// (1, 17).
    pub native: bool,
    pub image_texture: Option<Arc<Texture>>,
    pub sprite: Option<TipSprite>,
    /// The title statics [+0xA0] / [+0xA4] (CP949).
    pub title_lines: Vec<Vec<u8>>,
    /// The page statics [+0xA8] / [+0xAC].
    pub page_text: (String, String),
    /// The viewer lines (CP949), its link children and the top line.
    pub lines: Vec<Vec<u8>>,
    pub links: Vec<Link>,
    pub top: usize,
    /// The result list [+0x98]: shown, the rows (id, title), the selected row
    /// and the top row.
    pub list_visible: bool,
    pub rows: Vec<(u32, String)>,
    pub selected: Option<usize>,
    pub list_top: usize,
    /// mgr+0xC: the random pool or the search results.
    pub results: Vec<u32>,
    pub edit: String,
    /// The "Open on Startup" checkbox [+0x30] cleared; OnCreate 0x58D2DD sets
    /// it from SHOWTIPSATSTARTUP (`GameSettings::show_tips_at_startup`).
    pub startup_off: bool,
    /// (shown [+0x28], disabled [+0xAC]) of the left and the right arrow.
    pub arrows: [(bool, bool); 2],
    /// The 48-byte effects (+0xB8), the path points (+0xC4) and when 0x57B490
    /// built them.
    pub effects: Vec<PageEffect>,
    pub paths: Vec<(i32, i32)>,
    pub effects_start: Option<Instant>,
    /// The release button under the pressed left button.
    pub held: Option<TipboxInput>,
    /// The held thumb: the list (else the viewer), the press y and the top line
    /// then.
    pub thumb: Option<(bool, f32, usize)>,
    /// The textures by name (fixed art) or path (tip images, effect icons).
    pub art: HashMap<String, Arc<Texture>>,
}

impl TipboxState {
    /// The viewer area: (250, 70) 226 x 245 with one title line, (250, 90) 226
    /// x 225 with two (0x57FCF0).
    pub fn viewer(&self) -> (f32, f32, f32, f32) {
        match self.title_lines.len() <= 1 {
            true => (250.0, 70.0, 226.0, 245.0),
            false => (250.0, 90.0, 226.0, 225.0),
        }
    }

    /// Visible viewer lines: height / 18 (0x55D700).
    pub fn visible(&self) -> usize {
        (self.viewer().3 / 18.0) as usize
    }
}

/// The result list: 216 x 266 at (250, 50), rows of 16 px.
pub const LIST: (f32, f32, f32, f32) = (250.0, 50.0, 216.0, 266.0);
pub const LIST_ROWS: usize = (LIST.3 / 16.0) as usize;

/// CP949 text to show, converted like the exe's text calls (0x4DA1A0 /
/// 0x4DA040: MultiByteToWideChar(949, 0)): a lead byte 0x81..0xFE takes the
/// next byte with it, a pair that is no character (e.g. the tip bullet 0xA4
/// 0x20, or a lead byte at the end) becomes one '?'; 0x80 stays U+0080, 0xFF
/// becomes U+F8F7.
pub fn decode(text: &[u8]) -> String {
    let mut result = String::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        match text[at] {
            byte @ 0x00..=0x7F => result.push(byte as char),
            0x80 => result.push('\u{80}'),
            0xFF => result.push('\u{F8F7}'),
            _ => {
                let pair = &text[at..(at + 2).min(text.len())];
                let decoded = encoding_rs::EUC_KR.decode_without_bom_handling_and_without_replacement(pair);
                // ponytail: the user-defined area (e.g. 0xC9A1 -> U+E000) is '?' here; no tip uses it.
                match decoded.as_deref().map(|text| {
                    let mut chars = text.chars();
                    (chars.next(), chars.next())
                }) {
                    Some((Some(character), None)) if pair.len() == 2 => result.push(character),
                    _ => result.push('?'),
                }
                at += 2;
                continue;
            }
        }
        at += 1;
    }
    result
}

/// GetTextExtentPoint32W of drawn CP949 bytes at size 12: an LF counts 6
/// (Gulim -9) although TextOutW draws it with no advance; a CR counts 0.
pub fn width(text: &[u8]) -> f32 {
    window::text_width(&decode(text), window::FONT, false) + 6.0 * text.iter().filter(|byte| **byte == b'\n').count() as f32
}

fn tipbox_state(client: &mut Client) -> &mut TipboxState {
    client.client_state.follow_mut(client_state().quest().tipbox())
}

impl Client {
    /// MakeWindow 0x13B (0x63B9B3: a new window is created 480 x 365 and moved
    /// to Exe640(120, 120) = (trunc((W - 640) / 2) + 120, trunc(H * 120 /
    /// 480)); an open one is only shown) + 0x5783A0(`tip_id`) (TIPBOX link
    /// 0xAF73FE / 0x567614).
    pub(crate) fn tipbox_open(&mut self, tip_id: u32) {
        tipbox_state(self).requested = Some(tip_id);
        if !self.interface.is_window_with_class_open(WindowClass::Tipbox) {
            self.tipbox_create();
            self.tipbox_make_window();
        }
        self.tipbox_select(tip_id);
        self.tipbox_selected();
    }

    /// 0x771C12 on a map entry: once per run ([0x11219E4], set to 1 and never
    /// reset; never while replaying, which Korangar has not) and only with
    /// SHOWTIPSATSTARTUP set, MakeWindow(0x13B) alone: OnCreate's random tip,
    /// no 0x5783A0.
    pub(crate) fn tipbox_startup(&mut self) {
        static SHOWN: AtomicBool = AtomicBool::new(false);
        if SHOWN.swap(true, Ordering::Relaxed) || !self.client_state.follow(client_state().game_settings()).show_tips_at_startup {
            return;
        }
        tipbox_state(self).requested = None;
        if !self.interface.is_window_with_class_open(WindowClass::Tipbox) {
            self.tipbox_create();
            self.tipbox_make_window();
        }
    }

    /// SHOWTIPSATSTARTUP written by the tip window checkbox (0x5A929F) and the
    /// unreachable UITipOfTheDayWnd (window 0x26, 0x5A90D5): the exe stores it
    /// in HKLM; Korangar saves its client settings right away.
    pub(crate) fn tipbox_set_show_tips(&mut self, on: bool) {
        let settings = self.client_state.follow_mut(client_state().game_settings());
        settings.show_tips_at_startup = on;
        settings.save();
    }

    /// The window of 0x63B9B3: 480 x 365 at Exe640(120, 120).
    fn tipbox_make_window(&mut self) {
        let (width, height) = self.quest_screen();
        let window = TipboxWindow {
            title: self.msg_text(3238),
            close: self.msg_text(1299),
            ghost: self.msg_text(3253),
            startup: self.msg_text(3939),
        };
        self.interface.open_window_at(window, ScreenPosition {
            left: ((width as i32 - 640) / 2 + 120) as f32,
            top: (height as i32 * 120 / 480) as f32,
        });
    }

    /// OnCreate 0x58D2B0: the art, the random pick 0x51B5D0, the controls and
    /// 0x57FCF0; the right arrow is disabled with one page, the left one
    /// always.
    fn tipbox_create(&mut self) {
        for name in ART {
            self.tipbox_texture(name, &format!("유저인터페이스\\tipbox\\{name}.bmp"));
        }
        let tips = data::tips(&self.game_file_loader);
        let (pool, pick) = data::random_pick(tips);
        let show_tips = self.client_state.follow(client_state().game_settings()).show_tips_at_startup;
        let state = tipbox_state(self);
        state.startup_off = !show_tips;
        state.results = pool;
        state.list_visible = false;
        state.rows.clear();
        state.selected = None;
        state.list_top = 0;
        state.edit.clear();
        state.held = None;
        state.thumb = None;
        state.arrows = [(true, true), (true, false)];
        state.page = 0;
        if pick.is_some() {
            state.current = pick;
        }
        self.tipbox_layout_image();
        self.tipbox_refresh();
        let pages = self.tipbox_pages().len();
        tipbox_state(self).arrows[1].1 = pages == 1;
    }

    /// The current record.
    fn tipbox_tip(&self) -> Option<&'static Tip> {
        let current = self.client_state.follow(client_state().quest().tipbox()).current?;
        data::tips(&self.game_file_loader).get(&current)
    }

    fn tipbox_pages(&self) -> &'static [Vec<u8>] {
        self.tipbox_tip().map_or(&[], |tip| tip.pages.as_slice())
    }

    fn tipbox_texture(&mut self, key: &str, path: &str) -> Option<Arc<Texture>> {
        if let Some(texture) = tipbox_state(self).art.get(key) {
            return Some(texture.clone());
        }
        let texture = self.texture_loader.get_or_load(path, ImageType::Color).ok()?;
        tipbox_state(self).art.insert(key.to_owned(), texture.clone());
        Some(texture)
    }

    /// 0x51C230: page 0; a known id becomes the current record (an unknown one
    /// keeps it); 0x51B780.
    fn tipbox_select(&mut self, tip_id: u32) {
        let known = data::tips(&self.game_file_loader).contains_key(&tip_id);
        let state = tipbox_state(self);
        state.page = 0;
        if known {
            state.current = Some(tip_id);
        }
        self.tipbox_layout_image();
    }

    /// 0x51B780: no image -> mode 2; a "유저인터페이스\" image is the bitmap
    /// `<Image>.bmp` (mode 0), else the sprite `sprite\<Image>` (mode 1);
    /// one that does not load leaves the mode.
    fn tipbox_layout_image(&mut self) {
        let Some(tip) = self.tipbox_tip() else { return };
        tipbox_state(self).native = tip.position == 5 && tip.size == 100;
        if tip.image.is_empty() {
            tipbox_state(self).mode = 2;
            return;
        }
        let name = decode(&tip.image);
        if name.contains("유저인터페이스\\") {
            let path = format!("{name}.bmp");
            let Some(texture) = self.tipbox_texture(&path, &path) else { return };
            let size = texture.get_size();
            let state = tipbox_state(self);
            state.image = Some(text::image_layout(
                tip.position,
                tip.size,
                (size.width as f32, size.height as f32),
                false,
            ));
            state.image_texture = Some(texture);
            state.mode = 0;
            return;
        }
        let (Ok(sprite), Ok(actions)) = (
            self.sprite_loader.get_or_load(&format!("{name}.spr")),
            self.action_loader.get_or_load(&format!("{name}.act")),
        ) else {
            return;
        };
        let size = sprite.textures.first().map_or((0.0, 0.0), |texture| {
            (texture.get_size().width as f32, texture.get_size().height as f32)
        });
        let state = tipbox_state(self);
        state.image = Some(text::image_layout(tip.position, tip.size, size, true));
        state.sprite = Some(TipSprite { sprite, actions });
        state.mode = 1;
    }

    /// Msg 0x217 (0x5A93BD): the right arrow disabled on the last page, the
    /// left one disabled; 0x57FCF0.
    fn tipbox_selected(&mut self) {
        let last = self.tipbox_pages().len() as i32 - 1;
        let state = tipbox_state(self);
        state.arrows[1].1 = state.page == last;
        state.arrows[0].1 = true;
        self.tipbox_refresh();
    }

    /// 0x57FCF0: the page statics (0x5992D0), the effects (0x57B490), the list
    /// hidden, the title (cut at "#", split at 30 bytes, two lines at most)
    /// and the page text (OnProcess 0x59896D: split at LF, each piece through
    /// msg 0x1D).
    fn tipbox_refresh(&mut self) {
        let tip = self.tipbox_tip();
        let pages = self.tipbox_pages();
        let page = tipbox_state(self).page.max(0) as usize;
        let text = pages.get(page).cloned().unwrap_or_default();
        let mut lines = Vec::new();
        let mut links = Vec::new();
        for range in text::split(&text, 1000) {
            let item_name = |item_id: u32| {
                let key = ItemNameKey {
                    item_id: ragnarok_packets::ItemId(item_id),
                    is_identified: true,
                };
                encoding_rs::EUC_KR
                    .encode(&self.library.get::<ItemName>(key).to_string())
                    .0
                    .into_owned()
            };
            let Some((wrapped, placed)) = text::viewer_text(&text[range], lines.len(), &item_name, &width) else {
                // Not reached with the shipped data: the pages that leave a tag open are fixed
                // in the data (fixes.lua, user ruling D32; unit test
                // `tipbox_shipped_pages_with_open_tags_are_fixed`). The exe dies here
                // (0xA915F0 / 0xA90EC0), so only a text this build cannot show lands here.
                #[cfg(feature = "debug")]
                print_debug!("[{}] tipbox page with an unclosed tag", "error".red());
                break;
            };
            lines.extend(wrapped);
            links.extend(placed);
        }
        let title = tip.map(|tip| text::cut_at(&tip.title, b'#').to_vec()).unwrap_or_default();
        let title_lines: Vec<Vec<u8>> = text::split(&title, 30)
            .into_iter()
            .take(2)
            .map(|range| title[range].to_vec())
            .collect();
        let effects = tip.map(|tip| tip.effects.clone()).unwrap_or_default();
        for number in effects
            .iter()
            .filter(|effect| effect.number != 6)
            .map(|effect| effect.number)
            .collect::<Vec<_>>()
        {
            let path = format!("유저인터페이스\\tipbox\\ico_effect{number}.bmp");
            self.tipbox_texture(&path, &path);
        }
        let state = tipbox_state(self);
        state.page_text = ((page + 1).to_string(), format!("/{}", pages.len()));
        state.paths = effects
            .iter()
            .filter(|effect| effect.number == 6)
            .flat_map(text::path_points)
            .collect();
        state.effects = effects.into_iter().filter(|effect| effect.number != 6).collect();
        state.effects_start = Some(Instant::now());
        state.list_visible = false;
        state.title_lines = title_lines;
        state.lines = lines;
        state.links = links;
        state.top = 0;
    }

    /// Scrolls the viewer or the list to `top` (clamped to 0..lines - visible,
    /// 0x565C5B).
    fn tipbox_scroll_to(&mut self, list: bool, top: isize) {
        let state = tipbox_state(self);
        let (total, visible) = match list {
            true => (state.rows.len(), LIST_ROWS),
            false => (state.lines.len(), state.visible()),
        };
        let top = top.clamp(0, total.saturating_sub(visible) as isize) as usize;
        match list {
            true => state.list_top = top,
            false => state.top = top,
        }
    }

    /// Handles one [`TipboxInput`].
    pub(crate) fn handle_tipbox_input(&mut self, input: TipboxInput) {
        match input {
            TipboxInput::Open(tip_id) => self.tipbox_open(tip_id),
            TipboxInput::Close => {
                self.interface.close_window_with_class(WindowClass::Tipbox);
            }
            TipboxInput::Next => {
                let state = tipbox_state(self);
                if !state.arrows[1].0 || state.arrows[1].1 {
                    return;
                }
                state.page = state.page.max(0) + 1;
                let last = self.tipbox_pages().len() as i32 - 1;
                let state = tipbox_state(self);
                if state.page == last {
                    state.arrows[1].1 = true;
                }
                state.arrows[0].1 = false;
                self.tipbox_refresh();
            }
            TipboxInput::Prev => {
                let state = tipbox_state(self);
                if !state.arrows[0].0 || state.arrows[0].1 {
                    return;
                }
                let old = state.page.max(0);
                state.page = old - 1;
                state.arrows[1].1 = false;
                if old == 1 {
                    state.arrows[0].1 = true;
                }
                self.tipbox_refresh();
            }
            TipboxInput::Search => {
                // 0x5A94AB: nothing for an empty edit; else the list shown and emptied, the
                // viewer, titles and page statics emptied, both arrows hidden,
                // the edit emptied, no effects; 0x57B750 fills the list.
                let query = std::mem::take(&mut tipbox_state(self).edit);
                if query.is_empty() {
                    return;
                }
                let tips = data::tips(&self.game_file_loader);
                let results = data::search(tips, &encoding_rs::EUC_KR.encode(&query).0);
                let rows = results
                    .iter()
                    .map(|id| (*id, decode(text::cut_at(&tips[id].title, b'#'))))
                    .filter(|(_, title)| !title.is_empty())
                    .collect();
                let state = tipbox_state(self);
                state.list_visible = true;
                state.selected = None;
                state.list_top = 0;
                state.lines.clear();
                state.links.clear();
                state.top = 0;
                state.title_lines.clear();
                state.page_text = Default::default();
                state.arrows = [(false, true), (false, true)];
                state.effects.clear();
                state.paths.clear();
                state.results = results;
                state.rows = rows;
            }
            TipboxInput::SearchText(text) => {
                tipbox_state(self).edit = text;
                self.handle_tipbox_input(TipboxInput::Search);
            }
            TipboxInput::Startup => {
                // 0x52F4B0 flips the box, then msg 6 0xCD -> 0x5A929F: [+0xDC] and
                // [0xE9678C] = the new state, saved.
                let state = tipbox_state(self);
                state.startup_off = !state.startup_off;
                let on = !state.startup_off;
                self.tipbox_set_show_tips(on);
            }
            TipboxInput::ListPress(row) => tipbox_state(self).selected = row,
            TipboxInput::ListPick => {
                // 0x5A931A: both arrows shown and enabled, 0x51C230(id), then msg 0x217.
                let state = tipbox_state(self);
                let Some(tip_id) = state.selected.and_then(|row| state.rows.get(row)).map(|(id, _)| *id) else {
                    return;
                };
                state.arrows = [(true, false), (true, false)];
                self.tipbox_select(tip_id);
                self.tipbox_selected();
            }
            TipboxInput::Key(character) => {
                let state = tipbox_state(self);
                match character {
                    '\x0d' => self.handle_tipbox_input(TipboxInput::Search),
                    '\x08' => _ = state.edit.pop(),
                    character if !character.is_control() => {
                        let mut edit = state.edit.clone();
                        edit.push(character);
                        if encoding_rs::EUC_KR.encode(&edit).0.len() <= EDIT_LIMIT {
                            state.edit = edit;
                        }
                    }
                    _ => {}
                }
            }
            TipboxInput::Scroll { list, delta } => {
                let state = tipbox_state(self);
                let top = if list { state.list_top } else { state.top };
                self.tipbox_scroll_to(list, top as isize + delta);
            }
            TipboxInput::Thumb { list, y } => {
                let state = tipbox_state(self);
                state.thumb = Some((list, y, if list { state.list_top } else { state.top }));
            }
            TipboxInput::ThumbMove { y } => {
                let state = tipbox_state(self);
                let Some((list, start_y, start_top)) = state.thumb else { return };
                let (height, total, visible) = match list {
                    true => (LIST.3, state.rows.len(), LIST_ROWS),
                    false => (state.viewer().3, state.lines.len(), state.visible()),
                };
                let rows = window::thumb_rows(y - start_y, height, visible, total);
                self.tipbox_scroll_to(list, start_top as isize + rows);
            }
            TipboxInput::ThumbEnd => tipbox_state(self).thumb = None,
            TipboxInput::Hold(input) => tipbox_state(self).held = Some(*input),
            TipboxInput::Unhold => tipbox_state(self).held = None,
            TipboxInput::Link { tag, info } => self.handle_quest_input(super::QuestInput::Link { tag, info }),
        }
    }

    /// The tipbox for `kg_quest`: what the window shows, in window points.
    #[cfg(feature = "mcp")]
    pub(crate) fn mcp_tipbox_json(&self) -> serde_json::Value {
        use serde_json::json;

        let state = self.client_state.follow(client_state().quest().tipbox());
        let (x, y, view_width, view_height) = state.viewer();
        let visible = state.visible();
        let title = self.client_state.follow(client_state().quest().tipbox()).current;
        let title = title
            .and_then(|id| data::tips(&self.game_file_loader).get(&id))
            .map(|tip| decode(text::cut_at(&tip.title, b'#')))
            .unwrap_or_default();
        let shown = |line: usize| line >= state.top && line < state.top + visible;
        json!({
            "open": self.interface.is_window_with_class_open(WindowClass::Tipbox),
            "tip_id": state.requested,
            "current": state.current,
            "title": title,
            "title_lines": state.title_lines.iter().map(|line| decode(line)).collect::<Vec<_>>(),
            "page": state.page,
            "page_count": self.tipbox_pages().len(),
            "page_text": [state.page_text.0.clone(), state.page_text.1.clone()],
            "mode": state.mode,
            "image": state.image.map(|image| json!({ "x": image.x, "y": image.y, "width": image.width, "height": image.height, "clip": [image.clip.0, image.clip.1], "scale": image.scale })),
            "viewer": { "x": x, "y": y, "width": view_width, "height": view_height, "top": state.top, "visible": visible, "bar": state.lines.len() > visible },
            "lines": state.lines.iter().map(|line| decode(line)).collect::<Vec<_>>(),
            "shown_lines": state.lines.iter().enumerate().filter(|(index, _)| shown(*index)).map(|(index, line)| json!({
                "line": index, "text": decode(line), "x": x + 3.0, "y": y + 18.0 * (index - state.top) as f32 + 4.0,
            })).collect::<Vec<_>>(),
            "links": state.links.iter().map(|link| json!({
                "tag": link.tag, "info": link.info, "text": decode(&link.label), "line": link.line, "visible": shown(link.line),
                "x": x + link.x, "y": y + (link.line as f32 - state.top as f32) * 18.0 + 3.0, "width": link.width, "height": 14.0,
            })).collect::<Vec<_>>(),
            "list": {
                "visible": state.list_visible, "selected": state.selected, "top": state.list_top,
                "results": state.results,
                "rows": state.rows.iter().enumerate().map(|(index, (id, text))| json!({
                    "row": index, "tip_id": id, "text": text, "x": LIST.0 + 3.0, "y": LIST.1 + 16.0 * (index as f32 - state.list_top as f32),
                })).collect::<Vec<_>>(),
            },
            "edit": state.edit,
            "open_on_startup": !state.startup_off,
            "show_tips_at_startup": self.client_state.follow(client_state().game_settings()).show_tips_at_startup,
            "arrows": {
                "left": { "shown": state.arrows[0].0, "enabled": !state.arrows[0].1 },
                "right": { "shown": state.arrows[1].0, "enabled": !state.arrows[1].1 },
            },
            "effects": state.effects.iter().map(|effect| json!({ "number": effect.number, "twinkle": effect.twinkle, "start": [effect.start.0, effect.start.1] })).collect::<Vec<_>>(),
            "path_points": state.paths,
        })
    }
}
