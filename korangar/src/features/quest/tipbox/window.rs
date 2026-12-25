//! The window body of `UITipboxWnd`: OnDraw 0x595C50 and its children, in exe
//! window points.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use korangar_interface::element::id::ElementId;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{ClickHandler, Event, EventQueue, InputHandler};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::{LIST, LIST_ROWS, TipboxInput, TipboxState, decode, text};
use crate::features::party::windows::Clicks;
use crate::features::quest::QuestInput;
use crate::graphics::{Color, CornerDiameter, ShadowPadding, Texture};
use crate::input::InputEvent;
use crate::interface::skin::bitmap_font::{color_code, colored_chars, glyph};
use crate::interface::skin::components::{self, ORIGIN, draw};
use crate::interface::skin::selectors::{self, Design};
use crate::interface::windows::WindowClass;
use crate::renderer::LayoutExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

pub const TIPBOX_SIZE: Design = (480.0, 365.0);
/// Frame recipe: a 480 wide strip window dragged by its 17 px title strip (the
/// builder adds it to original.ron).
const TIPBOX_FRAME: u32 = 122;
/// Exe font size 12 (GDI Gulim -9) and 13 (the title font).
pub const FONT: u8 = 9;
const FONT13: u8 = 13;
/// The statics colour 0x537E20(0x2C, 0x4D, 0xA0).
const BLUE: Color = Color::rgb_u8(44, 77, 160);
/// UIScrollBar width.
const BAR: f32 = 13.0;

thread_local! {
    static LEFT_DOWN: Cell<bool> = const { Cell::new(false) };
    /// The release button under the mouse this frame.
    static UNDER: RefCell<Option<TipboxInput>> = const { RefCell::new(None) };
    /// The mouse y in window points (a held thumb).
    static MOUSE_Y: Cell<f32> = const { Cell::new(0.0) };
}

fn event(input: TipboxInput) -> InputEvent {
    InputEvent::Quest(QuestInput::Tipbox(input))
}

/// The tipbox events of this frame's buttons, after the interface's clicks: a
/// held thumb follows the mouse until the left button is up, a held release
/// button fires when the button goes up over it (UIButton).
pub fn pointer_events(left_down: bool, tipbox: &TipboxState) -> Vec<QuestInput> {
    let mut events = Vec::new();
    LEFT_DOWN.set(left_down);
    let under = UNDER.take();
    if tipbox.thumb.is_some() {
        events.push(match left_down {
            true => TipboxInput::ThumbMove { y: MOUSE_Y.get() },
            false => TipboxInput::ThumbEnd,
        });
    }
    if let Some(held) = tipbox.held.as_ref()
        && !left_down
    {
        if under.as_ref() == Some(held) {
            events.push(held.clone());
        }
        events.push(TipboxInput::Unhold);
    }
    events.into_iter().map(QuestInput::Tipbox).collect()
}

/// UIScrollBar 0x55FAB0: the lines a thumb moved by `moved` points scrolls
/// (track h - 26, thumb (h - 26) * visible / total, at least 8).
pub fn thumb_rows(moved: f32, height: f32, visible: usize, total: usize) -> isize {
    let range = total.saturating_sub(visible);
    let track = height - 26.0;
    let length = ((track as usize * visible / total.max(1)) as f32).max(8.0);
    if range == 0 || track - length <= 0.0 {
        return 0;
    }
    (moved * range as f32 / (track - length)).round() as isize
}

/// Window coordinates of the exe to screen.
#[derive(Clone, Copy)]
struct Origin {
    area: Area,
    scale: f32,
}

impl Origin {
    fn at(&self, x: f32, y: f32, width: f32, height: f32) -> Area {
        Area {
            left: self.area.left + x * self.scale,
            top: self.area.top + y * self.scale,
            width: width * self.scale,
            height: height * self.scale,
        }
    }

    fn mouse(&self, layout: &WindowLayout<'_, ClientState>) -> (f32, f32) {
        let mouse = layout.get_mouse_position();
        (
            (mouse.left - self.area.left) / self.scale,
            (mouse.top - self.area.top) / self.scale,
        )
    }
}

/// The width of the drawn characters (`^RRGGBB` codes have none).
pub fn text_width(text: &str, size: u8, bold: bool) -> f32 {
    colored_chars(text, Color::BLACK)
        .into_iter()
        .filter_map(|(ch, _)| glyph(ch, size, bold))
        .map(|g| f32::from(g.advance))
        .sum()
}

/// A TextOut at exe (`x`, `y`): the bitmap glyph rows start one point lower
/// than GDI's for size 12, three for 13.
#[allow(clippy::too_many_arguments)]
fn text(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, text: &str, color: Color, size: u8, bold: bool) {
    let text: String = text.chars().filter(|character| !matches!(character, '\n' | '\r')).collect();
    let y = if size == FONT13 { y - 3.0 } else { y - 1.0 };
    let area = origin.at(x, y, text_width(&text, size, bold) + 2.0, f32::from(size) + 5.0);
    let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
    layout.add_bitmap_text(area, &text, color, left, size, bold, origin.scale);
}

fn texture(layout: &mut WindowLayout<'_, ClientState>, art: Option<&Arc<Texture>>, area: Area) {
    if let Some(art) = art {
        layout.add_texture(area, art.clone(), Color::WHITE, false);
    }
}

/// A texture at its own size.
fn native(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, art: Option<&Arc<Texture>>, (x, y): (f32, f32)) {
    if let Some(art) = art {
        let size = art.get_size();
        layout.add_texture(
            origin.at(x, y, size.width as f32, size.height as f32),
            art.clone(),
            Color::WHITE,
            false,
        );
    }
}

fn fill(layout: &mut WindowLayout<'_, ClientState>, area: Area, color: Color) {
    layout.add_rectangle(
        area,
        CornerDiameter::uniform(0.0),
        color,
        Color::TRANSPARENT,
        ShadowPadding::default(),
    );
}

/// The colour after the `^RRGGBB` codes of `text`, starting at `color`.
/// The runs of `text` between `^RRGGBB` codes and their colours (0xA93420).
fn color_runs(text: &str, mut color: Color) -> Vec<(&str, Color)> {
    let mut runs = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at < text.len() {
        if let Some(code) = color_code(&text[at..]) {
            runs.push((&text[start..at], color));
            color = code;
            at += 7;
            start = at;
        } else {
            at += text[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    runs.push((&text[start..], color));
    runs
}

fn carried(text: &str, mut color: Color) -> Color {
    for (index, _) in text.char_indices() {
        if let Some(code) = color_code(&text[index..]) {
            color = code;
        }
    }
    color
}

/// A click handler for one event (the double click of the result list).
#[derive(Default)]
struct Click(RefCell<Option<InputEvent>>);

impl ClickHandler<ClientState> for Click {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(event) = self.0.borrow().clone() {
            queue.queue(event);
        }
    }
}

/// The search edit: a click focuses it, typed characters go to the state (Enter
/// = search).
#[derive(Default)]
struct EditInput {
    element_id: Cell<Option<ElementId>>,
}

impl InputHandler<ClientState> for EditInput {
    fn handle_character(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, character: char) {
        match character {
            // Esc (0x63DF65): the tipbox is not in mgr list [+0x24] (chat tabs only), so
            // 0x63E054 closes the first window of list [+0x14], the tipbox (MakeWindow
            // 0x634AB2 put it in front).
            '\x1b' => queue.queue(event(TipboxInput::Close)),
            character => queue.queue(event(TipboxInput::Key(character))),
        }
    }
}

impl ClickHandler<ClientState> for EditInput {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        if let Some(element_id) = self.element_id.get() {
            queue.queue(Event::FocusElementPost { element_id });
        }
    }
}

/// `UITipboxWnd`: MSI 3238 "TIPBOX", 1299 "Close", 3253 (the edit's ghost
/// text), 3939 "Open on Startup".
pub struct TipboxWindow {
    pub title: String,
    pub close: String,
    pub ghost: String,
    pub startup: String,
}

struct Body {
    texts: TipboxWindow,
    clicks: Clicks,
    double: Click,
    edit: EditInput,
}

/// A button that fires on the left button's release over it: the press holds
/// `input`. Returns (hovered, pressed).
fn release_button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    clicks: &'a Clicks,
    tipbox: &TipboxState,
    area: Area,
    input: TipboxInput,
) -> (bool, bool) {
    let pressed = tipbox.held.as_ref() == Some(&input) && LEFT_DOWN.get();
    let hovered = clicks.area(layout, area, event(TipboxInput::Hold(Box::new(input.clone()))));
    if hovered {
        UNDER.set(Some(input));
    }
    (hovered, hovered && pressed)
}

/// The hit areas of a vertical UIScrollBar at (`x`, `y`) `height` high: the
/// arrows scroll 1 (msgs 0x12 / 0x13), the track a page of visible - 1 (msgs 9
/// / 0xA), the thumb drags.
#[allow(clippy::too_many_arguments)]
fn bar_hits<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    list: bool,
    (x, y, height): (f32, f32, f32),
    (visible, total, top): (usize, usize, usize),
    mouse_y: f32,
) {
    let range = total.saturating_sub(visible);
    if range == 0 {
        return;
    }
    let track = height - 26.0;
    let length = ((track as usize * visible / total) as f32).max(8.0);
    let thumb = 13.0 + (top.min(range) * (track - length).max(0.0) as usize / range) as f32;
    let page = visible as isize - 1;
    let scroll = |delta| event(TipboxInput::Scroll { list, delta });
    clicks.area(layout, origin.at(x, y, BAR, 13.0), scroll(-1));
    clicks.area(layout, origin.at(x, y + height - 13.0, BAR, 13.0), scroll(1));
    clicks.area(
        layout,
        origin.at(x, y + thumb, BAR, length),
        event(TipboxInput::Thumb { list, y: mouse_y }),
    );
    clicks.area(layout, origin.at(x, y + 13.0, BAR, thumb - 13.0), scroll(-page));
    clicks.area(
        layout,
        origin.at(x, y + thumb + length, BAR, height - 13.0 - thumb - length),
        scroll(page),
    );
}

impl Element<ClientState> for Body {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(
        &mut self,
        _: &State<ClientState>,
        store: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        self.edit.element_id.set(Some(store.get_element_id()));
        with_single_resolver(resolvers, |resolver| BaseLayoutInfo {
            area: components::whole_area(resolver),
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        store: ElementStore<'a>,
        info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let origin = Origin {
            area: info.area,
            scale: current_fixed_scale(),
        };
        let tipbox = &state.follow(client_state().quest()).tipbox;
        let texts = &self.texts;
        let clicks = &self.clicks;
        let art = |name: &str| tipbox.art.get(name);
        let (_, mouse_y) = origin.mouse(layout);
        MOUSE_Y.set(mouse_y);
        let (view_x, view_y, view_width, view_height) = tipbox.viewer();
        let visible = tipbox.visible();
        let list_bar = (LIST.0 + LIST.2 - BAR, LIST.1, LIST.3);

        // Hit areas, the top child first; the wheels do not take the mouse.
        if tipbox.lines.len() > visible {
            let area = origin.at(view_x, view_y, view_width, view_height);
            clicks.wheel(
                layout,
                area,
                event(TipboxInput::Scroll { list: false, delta: -3 }),
                event(TipboxInput::Scroll { list: false, delta: 3 }),
            );
        }
        if tipbox.list_visible && tipbox.rows.len() > LIST_ROWS {
            let area = origin.at(LIST.0, LIST.1, LIST.2, LIST.3);
            clicks.wheel(
                layout,
                area,
                event(TipboxInput::Scroll { list: true, delta: -3 }),
                event(TipboxInput::Scroll { list: true, delta: 3 }),
            );
        }
        let sys_close = release_button(layout, clicks, tipbox, origin.at(465.0, 3.0, 11.0, 11.0), TipboxInput::Close);
        if tipbox.list_visible {
            // The list's bar (UIListBoxID OnCreate 0x555700): 13 wide at (w - 13, 0).
            bar_hits(
                layout,
                origin,
                clicks,
                true,
                list_bar,
                (LIST_ROWS, tipbox.rows.len(), tipbox.list_top),
                mouse_y,
            );
            let area = origin.at(LIST.0, LIST.1, LIST.2, LIST.3);
            let row = ((mouse_y - LIST.1) / 16.0).floor().max(0.0) as usize + tipbox.list_top;
            let row = (row < tipbox.rows.len()).then_some(row);
            if clicks.area(layout, area, event(TipboxInput::ListPress(row))) {
                *self.double.0.borrow_mut() = Some(event(TipboxInput::ListPick));
                layout.register_click_handler(MouseButton::DoubleLeft, &self.double);
            }
        }
        let arrows = [
            ((415.0, 319.0), TipboxInput::Prev, "bt_arrowL"),
            ((462.0, 319.0), TipboxInput::Next, "bt_arrowR"),
        ];
        for (index, ((x, y), input, _)) in arrows.iter().enumerate() {
            let (shown, disabled) = tipbox.arrows[index];
            if shown && !disabled {
                release_button(layout, clicks, tipbox, origin.at(*x, *y, 11.0, 12.0), input.clone());
            }
        }
        let close = release_button(layout, clicks, tipbox, origin.at(415.0, 341.0, 60.0, 20.0), TipboxInput::Close);
        let edit_area = origin.at(253.0, 22.0, 193.0, 15.0);
        if edit_area.check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &self.edit);
        }
        let element_id = store.get_element_id();
        let focused = layout.is_element_focused(element_id);
        if focused {
            layout.register_input_handler(&self.edit);
        }
        let search = release_button(layout, clicks, tipbox, origin.at(448.0, 21.0, 26.0, 18.0), TipboxInput::Search);
        let startup_width = text_width(&texts.startup, FONT, false) + 12.0;
        clicks.area(layout, origin.at(9.0, 347.0, startup_width, 14.0), event(TipboxInput::Startup));
        let mut link_hover = Vec::new();
        for link in &tipbox.links {
            let shown = link.line >= tipbox.top && link.line < tipbox.top + visible;
            let at = (
                view_x + link.x,
                view_y + (link.line - tipbox.top.min(link.line)) as f32 * 18.0 + 3.0,
            );
            let hovered = shown && {
                let input = TipboxInput::Link {
                    tag: link.tag.to_owned(),
                    info: link.info.clone(),
                };
                release_button(layout, clicks, tipbox, origin.at(at.0, at.1, link.width, 14.0), input).0
            };
            link_hover.push((shown, at, hovered));
        }
        bar_hits(
            layout,
            origin,
            clicks,
            false,
            (view_x + view_width - BAR, view_y, view_height),
            (visible, tipbox.lines.len(), tipbox.top),
            mouse_y,
        );

        // OnDraw 0x595C50: the title strip 0x57AF70 (titlebar tiles, the title white at
        // (19, 4) then black at (18, 3), sys_base at (3, 3)).
        draw(layout, "titlebar_left", origin.at(0.0, 0.0, 12.0, 17.0), ORIGIN);
        let mut x = 12.0;
        while x < TIPBOX_SIZE.0 - 12.0 {
            draw(layout, "titlebar_mid", origin.at(x, 0.0, 12.0, 17.0), ORIGIN);
            x += 12.0;
        }
        draw(
            layout,
            "titlebar_right",
            origin.at(TIPBOX_SIZE.0 - 12.0, 0.0, 12.0, 17.0),
            ORIGIN,
        );
        text(layout, origin, 19.0, 4.0, &texts.title, Color::WHITE, FONT, false);
        text(layout, origin, 18.0, 3.0, &texts.title, Color::BLACK, FONT, false);
        draw(layout, "sys_base", origin.at(3.0, 3.0, 11.0, 11.0), ORIGIN);
        texture(layout, art("TipboxBG"), origin.at(0.0, 17.0, 241.0, 320.0));
        let mut frame_art = true;
        if tipbox.list_visible {
            let name = if tipbox.results.is_empty() {
                "img_NoSearchResults"
            } else {
                "img_loading"
            };
            texture(layout, art(name), origin.at(1.0, 17.0, 240.0, 320.0));
        } else {
            match (tipbox.mode, tipbox.image) {
                (2, _) => texture(layout, art("img_noImage"), origin.at(1.0, 17.0, 240.0, 320.0)),
                (0, Some(_)) if tipbox.native => native(layout, origin, tipbox.image_texture.as_ref(), (1.0, 17.0)),
                (0, Some(image)) => {
                    // Surface blit 0x4D0FB0 (vfunc +0x34, 0x595F0F): the region (int x, int y)
                    // int w x int h, nothing at all when it leaves the 480 x 365 surface; dest
                    // pixel (c, r) takes source texel (clip x + int(c / scale), clip y + int(r /
                    // scale)), so the clip offsets are source texels.
                    let (x, y) = (image.x.trunc(), image.y.trunc());
                    let (width, height) = (image.width.trunc(), image.height.trunc());
                    let (clip_x, clip_y) = (image.clip.0 as f32 * image.scale, image.clip.1 as f32 * image.scale);
                    let inside = x + width <= TIPBOX_SIZE.0 && y + height <= TIPBOX_SIZE.1;
                    let shown = origin.at(x, y, width, height);
                    let at = origin.at(x - clip_x, y - clip_y, image.width, image.height);
                    // ponytail: the exe reads past a row's end into the next row (linear index);
                    // here texels past the image are empty.
                    if let (true, Some(art)) = (inside, tipbox.image_texture.clone()) {
                        layout.with_clip(shown, |layout| layout.add_texture(at, art.clone(), Color::WHITE, false));
                    }
                }
                (1, Some(image)) => match tipbox.sprite.as_ref() {
                    Some(sprite) => {
                        // 0xA8D280 from 0x595E32: the first spr image (palette spr+0x110), its
                        // top-left at (int x, int y), scaled by Size / 100; the act offsets are
                        // zeroed (0x595DDA), angle 0.
                        if let Some(texture) = sprite.sprite.textures.first() {
                            let size = texture.get_size();
                            let area = origin.at(
                                image.x.trunc(),
                                image.y.trunc(),
                                size.width as f32 * image.scale,
                                size.height as f32 * image.scale,
                            );
                            layout.add_texture(area, texture.clone(), Color::WHITE, false);
                        }
                    }
                    // 0x595D3F: a missing act / spr returns before the effects and the frame art.
                    None => frame_art = false,
                },
                _ => {}
            }
        }
        if frame_art {
            // 0x5962F0: the visible effects at (int x, int y), then the visible path
            // points.
            let elapsed = tipbox.effects_start.map_or(0, |start| start.elapsed().as_millis() as u64);
            for effect in &tipbox.effects {
                let (shown, (x, y)) = text::effect_state(effect, elapsed);
                if shown {
                    let path = format!("유저인터페이스\\tipbox\\ico_effect{}.bmp", effect.number);
                    native(layout, origin, art(&path), (x.trunc(), y.trunc()));
                }
            }
            for (x, y) in tipbox.paths.iter().take(text::path_visible(tipbox.paths.len(), elapsed)) {
                native(layout, origin, art("ico_effect6"), (*x as f32, *y as f32));
            }
            texture(layout, art("bg_tipbox"), origin.at(241.0, 17.0, 239.0, 320.0));
            texture(layout, art("btnbar_bottom"), origin.at(0.0, 337.0, 480.0, 28.0));
        }

        // The viewer (0x55D700): white, lines at (3, 18 i + 4), the colour carried from
        // the lines above, its bar at (w - 13, 0) and the link children.
        let view = origin.at(view_x, view_y, view_width, view_height);
        fill(layout, view, Color::WHITE);
        let mut color = Color::BLACK;
        for line in tipbox.lines.iter().take(tipbox.top) {
            color = carried(&decode(line), color);
        }
        layout.with_clip(view, |layout| {
            let mut color = color;
            for (index, line) in tipbox.lines.iter().skip(tipbox.top).take(visible).enumerate() {
                let line = decode(line);
                // 0xA96320: one TextOut per colour run, x advanced by the run's extent (an
                // LF counts 6 there but draws nothing).
                let mut x = view_x + 3.0;
                let y = view_y + 18.0 * index as f32 + 4.0;
                for (run, run_color) in color_runs(&line, color) {
                    text(layout, origin, x, y, run, run_color, FONT, false);
                    x += text_width(run, FONT, false) + 6.0 * run.matches('\n').count() as f32;
                }
                color = carried(&line, color);
            }
            components::scroll_bar(
                layout,
                |top, length| origin.at(view_x + view_width - BAR, view_y + top, BAR, length),
                view_height,
                tipbox.lines.len(),
                visible,
                tipbox.top,
            );
            for (link, (shown, (x, y), hovered)) in tipbox.links.iter().zip(&link_hover) {
                if !shown {
                    continue;
                }
                let (normal, over) = match link.tag {
                    "URL" => (Color::rgb_u8(0, 163, 230), Color::rgb_u8(0, 183, 239)),
                    _ => (Color::rgb_u8(74, 147, 244), Color::rgb_u8(100, 120, 255)),
                };
                let color = if *hovered { over } else { normal };
                text(layout, origin, x + 1.0, y + 1.0, &decode(&link.label), color, FONT, false);
                fill(layout, origin.at(*x, y + 13.0, link.width, 1.0), color);
            }
        });

        // Title statics (0x58D3C3: size 13 bold) and page statics (0x5992D0); UIStaticText
        // OnDraw 0x52E7E0 draws at (0, 0) of the static (no shadow / outline here).
        for (index, line) in tipbox.title_lines.iter().enumerate() {
            text(
                layout,
                origin,
                254.0,
                50.0 + 20.0 * index as f32,
                &decode(line),
                BLUE,
                FONT13,
                true,
            );
        }
        let (number, total) = &tipbox.page_text;
        let positions = text::page_positions(text_width(number, FONT, true) as i32, text_width(total, FONT, false) as i32);
        text(layout, origin, positions.0 as f32, 320.0, number, BLUE, FONT, true);
        text(layout, origin, positions.1 as f32, 320.0, total, BLUE, FONT, false);

        let button = |name: &str, (hovered, pressed): (bool, bool)| match (hovered, pressed) {
            (_, true) => format!("{name}_press"),
            (true, false) => format!("{name}_over"),
            _ => format!("{name}_normal"),
        };
        texture(
            layout,
            art(&button("btn_searchbar", search)),
            origin.at(448.0, 21.0, 26.0, 18.0),
        );
        // The checkbox (0x52D2F0): the box at (0, 2), the label at (13, 0).
        let check = if tipbox.startup_off { "checkBox" } else { "checkBox_check" };
        texture(layout, art(check), origin.at(9.0, 349.0, 10.0, 10.0));
        text(layout, origin, 22.0, 347.0, &texts.startup, Color::BLACK, FONT, false);
        // The close text button (0x52C880): the label centred; 0xA920A0 gives the GDI cell
        // height 12 for size 12 (CreateFontA nHeight 12, 0x4D7A9E); no label entries
        // (OnCreate block 0x58D729).
        texture(layout, art(&button("btn_close", close)), origin.at(415.0, 341.0, 60.0, 20.0));
        let label_x = 415.0 + ((60.0 - text_width(&texts.close, FONT, false)) * 0.5).trunc();
        let label_y = 341.0 + ((20.0 - 12.0) * 0.5f32).trunc();
        let (back, front, front_offset) = match close {
            (_, true) => (Color::WHITE, Color::BLACK, 1.0),
            (true, false) => (Color::rgb_u8(150, 167, 199), Color::BLACK, 0.0),
            _ => (Color::rgb_u8(0xD7, 0xD7, 0xD7), Color::BLACK, 0.0),
        };
        let back_offset = 1.0 - front_offset;
        text(
            layout,
            origin,
            label_x + back_offset,
            label_y + back_offset,
            &texts.close,
            back,
            FONT,
            false,
        );
        text(
            layout,
            origin,
            label_x + front_offset,
            label_y + front_offset,
            &texts.close,
            front,
            FONT,
            false,
        );
        // The edit (0x52D670 / 0x5284B0): white, the text at (3, 2), black only while
        // focused, the ghost text (0xB1B1B1) when empty and not focused, the
        // caret every other 500 ms.
        fill(layout, edit_area, Color::WHITE);
        match (focused, tipbox.edit.is_empty()) {
            (false, true) => text(
                layout,
                origin,
                256.0,
                24.0,
                &texts.ghost,
                Color::rgb_u8(0xB1, 0xB1, 0xB1),
                FONT,
                false,
            ),
            (false, false) => text(
                layout,
                origin,
                256.0,
                24.0,
                &tipbox.edit,
                Color::rgb_u8(0xB1, 0xB1, 0xB1),
                FONT,
                false,
            ),
            (true, _) => {
                text(layout, origin, 256.0, 24.0, &tipbox.edit, Color::BLACK, FONT, false);
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |time| time.as_millis());
                if (now / 500) % 2 == 0 {
                    text(
                        layout,
                        origin,
                        256.0 + text_width(&tipbox.edit, FONT, false) - 2.0,
                        24.0,
                        "|",
                        Color::BLACK,
                        FONT,
                        false,
                    );
                }
            }
        }
        // The arrows: states 0..2 `_on`, disabled (state 3) `_off`; hidden ones are not
        // drawn.
        for (index, ((x, y), _, name)) in arrows.iter().enumerate() {
            let (shown, disabled) = tipbox.arrows[index];
            if shown {
                texture(
                    layout,
                    art(&format!("{name}_{}", if disabled { "off" } else { "on" })),
                    origin.at(*x, *y, 11.0, 12.0),
                );
            }
        }
        // The result list (0x559EB0): (240, 240, 240), rows of 16 px, the selected row
        // (202, 223, 251) 15 high, the text at (3, 16 r) in black carrying
        // colour codes.
        if tipbox.list_visible {
            let list = origin.at(LIST.0, LIST.1, LIST.2, LIST.3);
            fill(layout, list, Color::rgb_u8(240, 240, 240));
            layout.with_clip(list, |layout| {
                let mut color = Color::BLACK;
                for (row, (_, title)) in tipbox.rows.iter().enumerate().skip(tipbox.list_top).take(LIST_ROWS) {
                    let y = LIST.1 + 16.0 * (row - tipbox.list_top) as f32;
                    if tipbox.selected == Some(row) {
                        fill(layout, origin.at(LIST.0, y, LIST.2, 15.0), Color::rgb_u8(202, 223, 251));
                    }
                    text(layout, origin, LIST.0 + 3.0, y, title, color, FONT, false);
                    color = carried(title, color);
                }
                components::scroll_bar(
                    layout,
                    |top, length| origin.at(list_bar.0, list_bar.1 + top, BAR, length),
                    LIST.3,
                    tipbox.rows.len(),
                    LIST_ROWS,
                    tipbox.list_top,
                );
            });
        }
        draw(
            layout,
            if sys_close.0 { "sys_close_hover" } else { "sys_close" },
            origin.at(465.0, 3.0, 11.0, 11.0),
            ORIGIN,
        );
    }
}

/// The window of `UITipboxWnd`, drawn by its body.
fn tipbox_window<'a>(body: Body) -> impl Window<ClientState> + 'a {
    use korangar_interface::prelude::*;

    let design = TIPBOX_SIZE;
    let elements = fixed_layout! {
        width: design.0,
        height: design.1,
        scale: selectors::scale_selector(design),
        children: (at(0.0, 0.0, design.0, design.1, body),),
    };

    window! {
        title: "",
        class: Some(WindowClass::Tipbox),
        theme: InterfaceThemeType::InGame,
        closable: false,
        frame: selectors::frame(TIPBOX_FRAME),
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

impl CustomWindow<ClientState> for TipboxWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Tipbox)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        tipbox_window(Body {
            texts: self,
            clicks: Clicks::default(),
            double: Click::default(),
            edit: EditInput::default(),
        })
    }
}
