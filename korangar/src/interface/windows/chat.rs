use korangar_interface::application::Size;
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{Element, StateElement};
use korangar_interface::MouseMode;
use korangar_interface::event::{ClickHandler, DropHandler, EventQueue, ScrollHandler, Toggle};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, VerticalAlignment};
use korangar_interface::window::{CustomWindow, Window};
use korangar_networking::MessageColor;
use rust_state::{Path, PathExt, RustState, State};

use korangar_components::skin_image;

use super::WindowClass;
use crate::interface::skin::{recipe, selectors};
use crate::graphics::{Color, ScreenPosition};
use crate::input::InputEvent;
use crate::loaders::{FontSize, OverflowBehavior};
use crate::state::localization::LocalizationPathExt;
use crate::state::theme::{ChatThemePathExt, InterfaceThemePathExt, InterfaceThemeType};
use crate::state::{ChatMessage, ClientState, ClientStatePathExt, client_state, client_theme};

const MAXIMUM_CHAT_MESSAGE_LENGTH: usize = 80;

/// ZST for getting the focus id of the chat text box. This is only needed to
/// focus the chat when pressing enter.
pub struct ChatTextBox;

/// ZST for the focus id of the whisper name box of the original chat.
pub struct ChatNameBox;

struct ChatLayoutInfo {
    area: Area,
    // TODO: Don't allocate this every frame.
    message_heights: Vec<f32>,
}

struct ChatElement<A> {
    chat_messages_path: A,
}

impl<A> ChatElement<A> {
    fn new(chat_messages_path: A) -> Self {
        Self { chat_messages_path }
    }
}

impl<A> Element<ClientState> for ChatElement<A>
where
    A: Path<ClientState, Vec<ChatMessage>>,
{
    type LayoutInfo = ChatLayoutInfo;

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        _: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let chat_messages = state.get(&self.chat_messages_path);
            // TODO: Theme this.
            let message_spacing = 5.0;

            let mut total_height = 0.0;
            let message_heights = chat_messages
                .iter()
                .map(|chat_message| {
                    let color = match chat_message.color {
                        MessageColor::Rgb { red, green, blue } => Color::rgb_u8(red, green, blue),
                        // TODO: Make the color right.
                        MessageColor::Broadcast => Color::monochrome_u8(255),
                        // TODO: Make the color right.
                        MessageColor::Server => Color::monochrome_u8(255),
                        // TODO: Make the color right.
                        MessageColor::Error => Color::monochrome_u8(255),
                        // TODO: Make the color right.
                        MessageColor::Information => Color::monochrome_u8(255),
                    };

                    let (size, _) = resolver.get_text_dimensions(
                        &chat_message.text,
                        color,
                        Color::rgb_u8(255, 160, 60),
                        // TODO: Theme this.
                        FontSize(14.0),
                        HorizontalAlignment::Left { offset: 5.0, border: 3.0 },
                        OverflowBehavior::LineBreak,
                    );

                    if total_height != 0.0 {
                        total_height += message_spacing;
                    }

                    total_height += size.height();

                    size.height()
                })
                .collect();

            let area = resolver.with_height(total_height);

            Self::LayoutInfo { area, message_heights }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        let chat_messages = state.get(&self.chat_messages_path);
        // TODO: Theme this.
        let message_spacing = 5.0;

        let mut offset = 0.0;
        chat_messages
            .iter()
            .zip(layout_info.message_heights.iter())
            .for_each(|(chat_message, message_height)| {
                let color = match chat_message.color {
                    MessageColor::Rgb { red, green, blue } => Color::rgb_u8(red, green, blue),
                    // TODO: Make the color right.
                    MessageColor::Broadcast => Color::monochrome_u8(255),
                    // TODO: Make the color right.
                    MessageColor::Server => Color::monochrome_u8(255),
                    // TODO: Make the color right.
                    MessageColor::Error => Color::monochrome_u8(255),
                    // TODO: Make the color right.
                    MessageColor::Information => Color::monochrome_u8(255),
                };

                if offset != 0.0 {
                    offset += message_spacing;
                }

                let text_area = Area {
                    left: layout_info.area.left,
                    top: layout_info.area.top + offset,
                    width: layout_info.area.width,
                    height: *message_height,
                };

                layout.add_text(
                    text_area,
                    &chat_message.text,
                    // TODO: Theme this.
                    FontSize(14.0),
                    color,
                    Color::rgb_u8(255, 160, 60),
                    HorizontalAlignment::Left { offset: 5.0, border: 3.0 },
                    VerticalAlignment::Center { offset: 0.0 },
                    OverflowBehavior::LineBreak,
                );

                offset += message_height;
            });
    }
}

/// Original look (2022 client, `original-client/social` captures): 600 px wide, a 16 px tab row, a translucent body
/// with three 14 px lines and the `dialog_bg` input bar (24 px) at the bottom left of the screen.
const DESIGN_WIDTH: f32 = 600.0;
const TAB_ROW: f32 = 16.0;
const LINE_HEIGHT: f32 = 14.0;
const INPUT_BAR: f32 = 24.0;
/// Body heights (tab row and history box) per F10 step. The original (UINewChatWnd, kro_c1.exe) cycles its line count
/// 1 -> 4 -> 7 -> 10 -> 13 -> 0: window heights 96/138/180/222/264 and finally the 24 px input bar alone.
const BODY_HEIGHTS: [f32; 6] = [72.0, 114.0, 156.0, 198.0, 240.0, 0.0];
pub const CHAT_HEIGHT_STEPS: usize = BODY_HEIGHTS.len();
/// Most tabs the window takes; one more shows msgstringtable 1578 "Cannot add more." (0x5D8DD8).
const MAXIMUM_TABS: usize = 10;
/// Rows of the whisper name list above `dialog_btn0` (112 x min(80, (n + 1) * 16)).
const HISTORY_ROWS: usize = 4;

fn body_height(step: usize) -> f32 {
    BODY_HEIGHTS[step % CHAT_HEIGHT_STEPS]
}

/// Colour of a chat line in the original client (sampled from the captures).
fn original_color(message: &ChatMessage, _player_name: &str) -> Color {
    use crate::features::chat::ChatChannel;
    match message.channel {
        ChatChannel::Whisper => Color::rgb_u8(255, 255, 0),
        // Party lines carry their exe colour (0x0109 at kro_c1.exe 0x7C6920: own 255,200,0, others 255,200,200).
        // Guild lines carry their exe colour (0x017F 0xB4FFB4; result lines cyan / yellow / red, see features/guild).
        _ => match message.color {
            MessageColor::Rgb { red, green, blue } => Color::rgb_u8(red, green, blue),
            MessageColor::Broadcast => Color::rgb_u8(255, 255, 0),
            MessageColor::Error => Color::rgb_u8(255, 0, 0),
            MessageColor::Server | MessageColor::Information => Color::rgb_u8(0, 255, 255),
        },
    }
}

/// A tab of the original chat window: its name and the message categories it shows (bit n = `option<n+1>` of
/// `ChatWndInfo`, the 22 categories of the battle message option window).
#[derive(Clone, RustState, StateElement)]
pub struct ChatTab {
    pub name: String,
    pub categories: u32,
}

/// Whether a line goes to `tab` (UINewChatWnd SendMsg 0x25 at 0x5D818F): the tab shows its category, or the line is
/// category 22 or a red (0x0000FF) category 0 line, which every tab shows.
fn tab_shows(tab: &ChatTab, message: &ChatMessage) -> bool {
    let category = message.channel.category();
    let red = matches!(message.color, MessageColor::Error | MessageColor::Rgb { red: 255, green: 0, blue: 0 });
    tab.categories & (1 << category) != 0 || category == 22 || (category == 0 && red)
}

/// The two tabs of `Lua Files\ChatWndInfo\ChatWndInfo` (and the saved `SaveData\ChatWndInfo_U.lua`): "Regular Chat"
/// with options 1-14 and "Battle Log" with none.
fn default_tabs() -> Vec<ChatTab> {
    vec![
        ChatTab {
            name: String::from("Regular Chat"),
            categories: (1 << 14) - 1,
        },
        ChatTab {
            name: String::from("Battle Log"),
            categories: 0,
        },
    ]
}

/// Pixel width of `text` in the 9 px UI font.
fn text_width(text: &str) -> f32 {
    text.chars()
        .filter_map(|character| crate::interface::skin::bitmap_font::glyph(character, 9, false))
        .map(|glyph| f32::from(glyph.advance))
        .sum()
}

/// Width of every tab: the tab control gives each name 15 px of padding and shares the total out evenly
/// (`[0x118].width / count` at 0x5D8F11). "Regular Chat" and "Battle Log" give the 60 px of the captures.
fn tab_pitch(tabs: &[ChatTab]) -> f32 {
    let total: f32 = tabs.iter().map(|tab| text_width(&tab.name) + 15.0).sum();
    (total / tabs.len().max(1) as f32).floor()
}

/// Pen position of a tab name inside its tab, from the horizontal tab draw at 0x54F530: the exe's tab starts one
/// pixel left of our fill (on the outline) and centers the text with `ceil((width - text width) / 2)`.
/// Gives the social-12 ink columns 9 ("Regular Chat") and 75 ("Battle Log").
fn tab_text_offset(name: &str, pitch: f32) -> f32 {
    ((pitch - text_width(name)) / 2.0).ceil() - 1.0
}

/// Tab row, translucent body, chat lines and scroll bar of the original chat window (fills its `fixed_layout!`).
struct OriginalChatBody<A, S, T, I, B, D> {
    chat_messages_path: A,
    /// Lines scrolled back from the newest line (mouse wheel, dialscr arrows).
    scroll_path: S,
    up: ScrollBy<S>,
    down: ScrollBy<S>,
    tabs_path: T,
    active_path: I,
    select_tab: Vec<SetIndex<I>>,
    /// `battle_option` (+, 0x5D8DA0) and `wnd_mini` (-, 0x5D9052).
    add_tab: InputEvent,
    remove_tab: InputEvent,
    /// `battle_option2`: the message category window of the selected tab (UIBattleMsgOptionWnd).
    options: InputEvent,
    /// Icon states: chat mode (`chatmode_on/off`) and `CanDragWnd` (`unlock_dragwnd/lock_dragwnd`, the tab edit flag
    /// 0x113433C toggled at 0x5D1BAA).
    chat_mode: Toggle<B>,
    can_drag: Toggle<D>,
    /// `stickoff` (button 0x15E): tears the selected tab off into its own window (message 0x75).
    detach: InputEvent,
}

/// Moves the chat history by `lines` (positive = older lines). Clamped when drawing.
struct ScrollBy<S>(S, isize);

impl<S: Path<ClientState, usize>> ClickHandler<ClientState> for ScrollBy<S> {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let lines = self.1;
        state.update_value_with(self.0, move |scroll| *scroll = scroll.saturating_add_signed(lines));
    }
}

/// Sets a `usize` (selected tab, F10 step, popup) to a fixed value.
struct SetIndex<I>(I, usize);

impl<I: Path<ClientState, usize>> ClickHandler<ClientState> for SetIndex<I> {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        state.update_value(self.0, self.1);
        follow_selected_tab(state);
    }
}

/// Every change of the tab set or the selected tab goes through 0x5B94C0, which shows the selected tab in an open
/// option window (0x5B9528: message 6 / 0xB9, mode 2).
fn follow_selected_tab(state: &State<ClientState>) {
    state.update_value(client_state().chat_window().option_target(), None);
}

/// Advances the F10 step (the round button at x 586 does what F10 does).
struct NextHeight<H>(H);

impl<H: Path<ClientState, usize>> ClickHandler<ClientState> for NextHeight<H> {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        state.update_value_with(self.0, |step| *step = (*step + 1) % CHAT_HEIGHT_STEPS);
    }
}

/// Opens popup `.1` above the input bar, or closes it when it is open already.
struct TogglePopup<P>(P, usize);

impl<P: Path<ClientState, usize>> ClickHandler<ClientState> for TogglePopup<P> {
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        let popup = self.1;
        state.update_value_with(self.0, move |open| *open = if *open == popup { 0 } else { popup });
        // A new list scrolls its selected row into view (0x562C62): the send target past the three visible rows.
        state.update_value_with(client_state().chat_window(), |window| {
            window.popup_scroll = (window.send_target + 1).saturating_sub(SEND_TARGET_VISIBLE);
        });
    }
}

/// Rows the 48 px send target list shows at once (16 px rows).
const SEND_TARGET_VISIBLE: usize = 3;
const SEND_TARGETS: usize = 4;

/// Mouse wheel over the send target list (UIComboBox slot 0x80, 0x560740): its scroll bar moves by 3 rows per notch,
/// within 0..=rows - visible.
struct ScrollSendTargets;

impl ScrollHandler<ClientState> for ScrollSendTargets {
    fn handle_scroll(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>, delta: f32) -> bool {
        state.update_value_with(client_state().chat_window(), move |window| {
            window.popup_scroll = match delta > 0.0 {
                true => window.popup_scroll.saturating_sub(3),
                false => (window.popup_scroll + 3).min(SEND_TARGETS - SEND_TARGET_VISIBLE),
            }
        });
        true
    }
}

/// Picks entry `index` of a popup: a send target (popup 1) or a whisper name (popup 2).
struct PickEntry<P, N, G> {
    popup: P,
    name: N,
    target: G,
    index: usize,
}

impl<P, N, G> ClickHandler<ClientState> for PickEntry<P, N, G>
where
    P: Path<ClientState, usize>,
    N: Path<ClientState, String>,
    G: Path<ClientState, usize>,
{
    fn handle_click(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>) {
        use crate::features::chat::TalkStatePathExt;

        match *state.get(&self.popup) {
            1 => state.update_value(self.target, self.index),
            _ => {
                let whispers_path = client_state().chat().whispers();
                let whispers = state.get(&whispers_path);
                if let Some(conversation) = whispers.iter().rev().nth(self.index) {
                    let name = conversation.name.clone();
                    state.update_value(self.name, name);
                }
            }
        }
        state.update_value(self.popup, 0);
    }
}

impl<A, S: Path<ClientState, usize>, T, I, B, D> ScrollHandler<ClientState> for OriginalChatBody<A, S, T, I, B, D> {
    fn handle_scroll(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>, delta: f32) -> bool {
        match delta > 0.0 {
            true => self.up.handle_click(state, queue),
            false => self.down.handle_click(state, queue),
        }
        true
    }
}

/// Art and buttons over the `dialog_bg` input bar: the whisper name field, `dialog_btn0` (whisper name list), the two
/// round 11x11 buttons at x 572 (send target list) and 586 (F10), and the popup lists above the bar.
struct InputBarArt<H, P, N, G, B> {
    height_step: NextHeight<H>,
    popup_path: P,
    send_targets: TogglePopup<P>,
    names: TogglePopup<P>,
    picks: Vec<PickEntry<P, N, G>>,
    target_path: G,
    chat_mode: B,
}

impl<H, P, N, G, B> Element<ClientState> for InputBarArt<H, P, N, G, B>
where
    H: Path<ClientState, usize>,
    P: Path<ClientState, usize>,
    N: Path<ClientState, String>,
    G: Path<ClientState, usize>,
    B: Path<ClientState, bool>,
{
    type LayoutInfo = korangar_interface::element::BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            korangar_interface::element::BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        use korangar_interface::prelude::current_fixed_scale;

        use crate::features::chat::TalkStatePathExt;
        use crate::graphics::{CornerDiameter, ShadowPadding};
        use crate::interface::skin::components::{ORIGIN, draw, scroll_bar};

        // Chat mode off moves every input control off the bar (0x5D4100).
        if !*state.get(&self.chat_mode) {
            return;
        }

        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: info.area.left + x * scale,
            top: info.area.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        let fill = |layout: &mut WindowLayout<'a, ClientState>, area: Area, color: Color| {
            layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
        };

        // Whisper name edit control of the original: 90x16 at (6, 4) (0x5D4050), background RGB(240, 240, 240); its fill
        // covers one more column and row (x 6..96, y 76..92 on social-12-party-chat.png).
        fill(layout, at(6.0, 4.0, 91.0, 17.0), Color::rgb_u8(240, 240, 240));

        let button = |layout: &mut WindowLayout<'a, ClientState>, area: Area, normal: &str, hovered: &str, handler: &'a dyn ClickHandler<ClientState>| {
            let hovered_now = area.check().run(layout);
            if hovered_now {
                layout.register_click_handler(MouseButton::Left, handler);
            }
            draw(layout, if hovered_now { hovered } else { normal }, area, ORIGIN);
        };
        button(layout, at(97.0, 3.0, 8.0, 18.0), "dialog_btn0", "dialog_btn1", &self.names);
        button(layout, at(572.0, 7.0, 11.0, 11.0), "sys_base", "sys_base", &self.send_targets);
        button(layout, at(586.0, 7.0, 11.0, 11.0), "sys_base", "sys_base", &self.height_step);

        // Popup lists above the bar, UIComboBoxWnd (window 0x1A, vtable 0xD1F8B4) holding a UIComboBox (OnDraw
        // 0x5580B0): 112 px wide, the send targets (msgstringtable 85/86/437/2361, resized to 112 x 48 at 0x5D8650, right
        // aligned at w - 114) and the whisper names ("No Whisper List." (192) when there are none). 16 px rows (the list
        // default, 0x53E9F3), so the 48 px send target list shows three of its four rows and its scroll bar (0x562BB0:
        // a UIScrollBar 13 px wide over the right edge, created at 0x555460, on a white 16 px strip, 0x5582F7).
        let popup = *state.get(&self.popup_path);
        if popup == 0 {
            return;
        }
        let whispers_path = client_state().chat().whispers();
        let whispers = state.get(&whispers_path);
        const ROW: f32 = 16.0;
        const WIDTH: f32 = 112.0;
        let (left, rows): (f32, Vec<String>) = match popup {
            1 => (DESIGN_WIDTH - 114.0, ["Send to All", "Send to Party", "Send to Guild", "Send to Clan"].map(String::from).to_vec()),
            _ if whispers.is_empty() => (97.0, vec![String::from("No Whisper List.")]),
            _ => (97.0, whispers.iter().rev().take(HISTORY_ROWS).map(|conversation| conversation.name.clone()).collect()),
        };
        let height = match popup {
            1 => 48.0,
            _ => (80.0f32).min((rows.len() + 1) as f32 * ROW),
        };
        let top = -height + 1.0;
        // The current row (the send target set by message 0x28, or the hovered row) is the highlighted one.
        let visible = (height / ROW).floor() as usize;
        let first = match popup {
            1 => state.get(&client_state().chat_window()).popup_scroll.min(rows.len().saturating_sub(visible)),
            _ => 0,
        };
        let selected = *state.get(&self.target_path);
        // Checked before the rows, whose hover checks mark the area: on a layer above the window, so the wheel reaches
        // the list before the history under it (laid out first).
        if popup == 1 && rows.len() > visible && at(left, top, WIDTH, height).check().dont_mark().run(layout) {
            layout.with_layer(|layout| layout.register_scroll_handler(&ScrollSendTargets));
        }
        let mut hovered = None;
        for index in (first..rows.len()).take(visible) {
            let y = top + ROW * (index - first) as f32;
            if at(left, y, WIDTH, ROW).check().run(layout) {
                hovered = Some(index);
                if popup == 1 || !whispers.is_empty() {
                    layout.register_click_handler(MouseButton::Left, &self.picks[index]);
                }
            }
        }
        let list = |x: f32, y: f32, width: f32, height: f32| at(left + x, top + y, width, height);
        let highlighted = |index| hovered == Some(index) || (popup == 1 && index == selected);
        crate::interface::skin::components::combo_rows(layout, list, (WIDTH, height), &rows, first, highlighted, 9);
        if rows.len() > visible {
            let bar = |y: f32, bar_height: f32| at(left + WIDTH - 13.0, top + y, 13.0, bar_height);
            scroll_bar(layout, &bar, height, rows.len(), visible, first);
        }
    }
}

impl<A, S, T, I, B, D> Element<ClientState> for OriginalChatBody<A, S, T, I, B, D>
where
    A: Path<ClientState, Vec<ChatMessage>>,
    S: Path<ClientState, usize>,
    T: Path<ClientState, Vec<ChatTab>>,
    I: Path<ClientState, usize>,
    B: Path<ClientState, bool>,
    D: Path<ClientState, bool>,
{
    type LayoutInfo = korangar_interface::element::BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            korangar_interface::element::BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        _: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        use korangar_interface::prelude::current_fixed_scale;

        use crate::graphics::{CornerDiameter, ShadowPadding};
        use crate::interface::skin::components::{ORIGIN, draw};
        use crate::renderer::{LayoutExt, TextureRegion};

        let scale = current_fixed_scale();
        let origin = layout_info.area;
        let height = origin.height / scale;
        // Last F10 step: only the input bar is shown.
        if height < TAB_ROW + 1.0 {
            return;
        }
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: origin.left + x * scale,
            top: origin.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        let fill = |layout: &mut WindowLayout<'a, ClientState>, area: Area, color: Color| {
            layout.add_rectangle(area, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
        };
        let white = Color::WHITE;
        let grey = Color::rgb_u8(140, 140, 140);

        // Tabs: the selected one 50 % black with a white outline, the others 75 % black with a grey outline.
        let tabs = state.get(&self.tabs_path);
        let active = (*state.get(&self.active_path)).min(tabs.len().saturating_sub(1));
        let pitch = tab_pitch(tabs);
        let left_of = |index: usize| 4.0 + pitch * index as f32;
        for index in 0..tabs.len() {
            let x = left_of(index);
            if index != active {
                fill(layout, at(x, 3.0, pitch - 1.0, 13.0), Color::rgba_u8(0, 0, 0, 191));
                fill(layout, at(x, 2.0, pitch - 1.0, 1.0), grey);
                fill(layout, at(x + pitch - 1.0, 3.0, 1.0, 13.0), grey);
            }
            let tab_area = at(x, 0.0, pitch, TAB_ROW);
            if tab_area.check().run(layout) {
                if let Some(handler) = self.select_tab.get(index) {
                    layout.register_click_handler(MouseButton::Left, handler);
                }
            }
        }
        let x = left_of(active);
        fill(layout, at(x, 1.0, pitch - 1.0, 16.0), Color::rgba_u8(0, 0, 0, 128));
        fill(layout, at(x + 1.0, 0.0, pitch - 3.0, 1.0), white);
        fill(layout, at(x - 1.0, 2.0, 1.0, 14.0), white);
        fill(layout, at(x + pitch - 1.0, 2.0, 1.0, 14.0), white);
        for (index, tab) in tabs.iter().enumerate() {
            let text_left = left_of(index) + tab_text_offset(&tab.name, pitch);
            let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
            // 0x54F530: text top (h - 12) / 2 for the selected tab, one lower for the others.
            let text_top = if index == active { 2.0 } else { 3.0 };
            layout.add_bitmap_text(at(text_left, text_top, pitch, 12.0), &tab.name, white, left, 9, false, scale);
        }

        // Tab row icons (matched pixel for pixel against social-12); the buttons show their `_b` art when hovered.
        let icon = |layout: &mut WindowLayout<'a, ClientState>, area: Area, normal: &str, hovered: &str, handler: &'a dyn ClickHandler<ClientState>| {
            let hovered_now = area.check().run(layout);
            if hovered_now {
                layout.register_click_handler(MouseButton::Left, handler);
            }
            draw(layout, if hovered_now { hovered } else { normal }, area, ORIGIN);
        };
        let chat_mode = match *state.get(&self.chat_mode.0) {
            true => "chatmode_on",
            false => "chatmode_off",
        };
        let drag = match *state.get(&self.can_drag.0) {
            true => "unlock_dragwnd",
            false => "lock_dragwnd",
        };
        icon(layout, at(517.0, 4.0, 14.0, 9.0), chat_mode, chat_mode, &self.chat_mode);
        // With the tab edit flag off, battle_option2, stickoff and battle_option are moved away (0x5D3EC0).
        if *state.get(&self.can_drag.0) {
            icon(layout, at(533.0, 4.0, 9.0, 9.0), "battle_option2_a", "battle_option2_b", &self.options);
            // stickoff_a/_b are the same picture as stickoff.
            icon(layout, at(544.0, 4.0, 14.0, 9.0), "stickoff", "stickoff", &self.detach);
            icon(layout, at(560.0, 4.0, 8.0, 8.0), "battle_option_a", "battle_option_b", &self.add_tab);
        }
        icon(layout, at(570.0, 4.0, 8.0, 8.0), "wnd_mini_a", "wnd_mini_b", &self.remove_tab);
        let drag_width = if *state.get(&self.can_drag.0) { 15.0 } else { 9.0 };
        icon(layout, at(580.0, 4.0, drag_width, 9.0), drag, drag, &self.can_drag);

        // Body: black 50 %, white left / top border (open below the selected tab), grey right border.
        fill(layout, at(4.0, 17.0, 592.0, height - 17.0), Color::rgba_u8(0, 0, 0, 128));
        if x > 4.0 {
            fill(layout, at(3.0, 16.0, x - 3.0, 1.0), white);
        }
        fill(layout, at(x + pitch - 1.0, 16.0, 593.0 - (x + pitch - 1.0), 1.0), white);
        fill(layout, at(3.0, 16.0, 1.0, height - 16.0), white);
        fill(layout, at(596.0, 17.0, 1.0, height - 17.0), grey);

        // The lines of the selected tab; history position `scroll` lines back from the newest one (0 follows).
        let messages: Vec<&ChatMessage> = match tabs.get(active) {
            Some(tab) => state.get(&self.chat_messages_path).iter().filter(|message| tab_shows(tab, message)).collect(),
            None => Vec::new(),
        };
        let visible = ((height - 17.0 - 6.0) / LINE_HEIGHT).floor() as usize;
        let maximum = messages.len().saturating_sub(visible);
        let scroll = (*state.get(&self.scroll_path)).min(maximum);
        let end = messages.len() - scroll;
        let first = end.saturating_sub(visible);

        // Wheel over the body and clicks on the dialscr arrows scroll the history.
        if at(4.0, 17.0, 592.0, height - 17.0).check().dont_mark().run(layout) {
            layout.register_scroll_handler(self);
        }
        let up_area = at(584.0, 18.0, 10.0, 10.0);
        let down_area = at(584.0, height - 13.0, 10.0, 10.0);
        if up_area.check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &self.up);
        }
        if down_area.check().run(layout) {
            layout.register_click_handler(MouseButton::Left, &self.down);
        }

        // Scroll bar (dialscr): arrows, track and the thumb (at the bottom while following the newest line).
        let track = height - 13.0 - 28.0;
        draw(layout, "scroll_up", up_area, ORIGIN);
        draw(layout, "scroll_bg", at(584.0, 28.0, 10.0, track), TextureRegion::Repeat);
        draw(layout, "scroll_down", down_area, ORIGIN);
        let thumb = match maximum {
            0 => track - 4.0,
            _ => (track - 4.0) * (maximum - scroll) as f32 / maximum as f32,
        };
        draw(layout, "scroll_bar", at(584.0, 28.0 + thumb, 10.0, 4.0), ORIGIN);

        // Lines, newest at the bottom, 1 px black shadow.
        let player_name_path = client_state().player_name();
        let player_name = state.get(&player_name_path);
        let bottom = height - 10.0 - LINE_HEIGHT * (end - first) as f32;
        for (row, message) in messages[first..end].iter().enumerate() {
            let y = bottom + LINE_HEIGHT * row as f32;
            let color = original_color(message, player_name);
            let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
            layout.add_bitmap_text(at(9.0, y + 1.0, 570.0, LINE_HEIGHT), &message.text, Color::BLACK, left, 9, false, scale);
            layout.add_bitmap_text(at(8.0, y, 570.0, LINE_HEIGHT), &message.text, color, left, 9, false, scale);
        }
    }
}

/// Internal state of the chat window.
#[derive(RustState, StateElement)]
pub struct ChatWindowState {
    current_text: String,
    /// Whisper target (the name box of the original input bar).
    whisper_name: String,
    /// F10 height step (see [`CHAT_HEIGHT_STEPS`]).
    pub height_step: usize,
    /// Lines scrolled back in the original chat history.
    scroll: usize,
    /// Tabs of the original window and the selected one.
    pub tabs: Vec<ChatTab>,
    pub active_tab: usize,
    /// Popup above the input bar: 0 none, 1 send targets, 2 whisper names.
    popup: usize,
    /// First row shown by the send target list (its scroll bar position).
    popup_scroll: usize,
    /// Channel of lines without a prefix: 0 all, 1 party, 2 guild, 3 clan.
    pub send_target: usize,
    /// Tab row toggles (`ChangeChatMode` and `CanDragWnd` are 1 in the original's saved options).
    pub chat_mode: bool,
    pub can_drag: bool,
    /// Tabs torn off into their own windows (the exe's second tab map, 0x1134334) and the id of the next one.
    pub detached: Vec<DetachedTab>,
    pub next_detached: u32,
    /// Battle message option window: the selected category and the first visible row.
    pub option_row: usize,
    pub option_scroll: usize,
    /// Tab the option window edits (`[E4]` / `[EC]` of UIBattleMsgOptionWnd): `None` the selected tab of the chat
    /// window, `Some(id)` the detached tab `id`.
    pub option_target: Option<u32>,
}

impl ChatWindowState {
    /// The tab the battle message option window edits.
    pub fn option_tab(&self) -> Option<&ChatTab> {
        match self.option_target {
            None => self.tabs.get(self.active_tab),
            Some(id) => self.detached.iter().find(|detached| detached.id == id).map(|detached| &detached.tab),
        }
    }

    pub fn option_tab_mut(&mut self) -> Option<&mut ChatTab> {
        match self.option_target {
            None => self.tabs.get_mut(self.active_tab),
            Some(id) => self.detached.iter_mut().find(|detached| detached.id == id).map(|detached| &mut detached.tab),
        }
    }

    /// Message 0x76 of the chat window (0x5D7783): the detached tab `id` goes back behind the other tabs when one more
    /// tab still leaves 90 px of the tab row, and becomes the selected tab (the old tab count, 0x5D77EB, is stored as
    /// the selection at 0x5D7B45; 0x5B94C0 then shows it in an open option window). `Err(1776)` (msgstringtable, shown
    /// in red) when its name does not fit, `Ok(false)` when nothing happened.
    pub fn reattach(&mut self, id: u32) -> Result<bool, u32> {
        let Some(index) = self.detached.iter().position(|detached| detached.id == id) else {
            return Ok(false);
        };
        let room = DESIGN_WIDTH - 90.0;
        let count = self.tabs.len() as f32;
        if !self.can_drag || tab_pitch(&self.tabs) * (count + 1.0) > room {
            return Ok(false);
        }
        if text_width(&self.detached[index].tab.name) * (count + 1.0) > room {
            return Err(1776);
        }
        let detached = self.detached.remove(index);
        self.tabs.push(detached.tab);
        self.active_tab = self.tabs.len() - 1;
        self.option_target = None;
        Ok(true)
    }

    /// `battle_option` (+, 0x5D8DA0): a new tab "NewTab_<n>" showing nothing, n counting the detached tabs too.
    /// `Err(1578)` ("Cannot add more.") when the main and detached tabs reach the limit. When one more tab leaves less
    /// than 90 px of the tab row (0x5D8EA6) it goes to the detached tabs and `Ok(Some(id))` asks for its sub chat
    /// window (MakeWindow 0x6346A0 at 0x5D9009); otherwise it becomes the selected tab (0x5D8FEE) and 0x5B94C0 shows it
    /// in an open option window (`Ok(None)`).
    pub fn add_tab(&mut self) -> Result<Option<u32>, u32> {
        let total = self.tabs.len() + self.detached.len();
        if total >= MAXIMUM_TABS {
            return Err(1578);
        }
        let tab = ChatTab {
            name: format!("NewTab_{}", total + 1),
            categories: 0,
        };
        let count = self.tabs.len() as f32;
        if tab_pitch(&self.tabs) * (count + 1.0) > DESIGN_WIDTH - 90.0 {
            let id = self.next_detached;
            self.next_detached += 1;
            self.detached.push(DetachedTab { id, tab, scroll: 0 });
            return Ok(Some(id));
        }
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
        self.option_target = None;
        Ok(None)
    }

    /// `wnd_mini` (-, 0x5D9052): removes the selected tab while more than one is left and selects the one before it
    /// (0x5D91E3). `true` when a tab was removed: the option window then closes (0x5B94C0 retargets it to the selection,
    /// then message 6 / 0xB9 mode 1 for the same tab, 0x5D920D).
    pub fn remove_tab(&mut self) -> bool {
        if self.tabs.len() <= 1 {
            return false;
        }
        let active = self.active_tab.min(self.tabs.len() - 1);
        self.tabs.remove(active);
        self.active_tab = active.saturating_sub(1);
        self.option_target = None;
        true
    }

    /// Where a tab torn off at `index` puts its window (0x5D7746): Move to the corner of the chat window at `chat` (the
    /// area of `Interface::windows_info`), then OnLBtnDown with the mouse less `index` tab pitches of the remaining
    /// tabs, so the first mouse move shifts it right by that much. Returns the position and the shift.
    pub fn detached_position(&self, state: &ClientState, chat: Area, index: usize) -> (ScreenPosition, ScreenPosition) {
        let scale = selectors::fit(state, (DESIGN_WIDTH, INPUT_BAR));
        let shift = ScreenPosition {
            left: tab_pitch(&self.tabs) * index as f32 * scale,
            top: 0.0,
        };
        (ScreenPosition { left: chat.left, top: chat.top }, shift)
    }
}

impl Default for ChatWindowState {
    fn default() -> Self {
        Self {
            current_text: String::new(),
            whisper_name: String::new(),
            height_step: 0,
            scroll: 0,
            tabs: default_tabs(),
            active_tab: 0,
            popup: 0,
            send_target: 0,
            chat_mode: true,
            can_drag: true,
            detached: Vec::new(),
            next_detached: 0,
            option_row: 0,
            option_scroll: 0,
            option_target: None,
            popup_scroll: 0,
        }
    }
}

pub struct ChatWindow<A, B> {
    chat_window_state: A,
    chat_messages_path: B,
}

impl<A, B> ChatWindow<A, B> {
    pub fn new(chat_window_state: A, chat_messages_path: B) -> Self {
        Self {
            chat_window_state,
            chat_messages_path,
        }
    }
}

impl<A, B> CustomWindow<ClientState> for ChatWindow<A, B>
where
    A: Path<ClientState, ChatWindowState>,
    B: Path<ClientState, Vec<ChatMessage>>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Chat)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let current_text_path = self.chat_window_state.current_text();
        let send_action = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            let text = state.get(&current_text_path);

            if !text.is_empty() {
                // Clear the text box.
                state.update_value_with(current_text_path, |current_text| current_text.clear());
                queue.queue(InputEvent::SendMessage { text: text.clone() });
                queue.queue(Event::Unfocus);
            }
        };

        // The original input bar: the name box sends a whisper to that name, an empty name box a line on the send
        // target picked with the round button at x 572 (all, party, guild, clan).
        let whisper_name_path = self.chat_window_state.whisper_name();
        let send_target_path = self.chat_window_state.send_target();
        let original_send = move |state: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
            use korangar_networking::SendChannel;

            let text = state.get(&current_text_path).clone();
            if text.is_empty() {
                return;
            }
            state.update_value_with(current_text_path, |current_text| current_text.clear());
            let name = state.get(&whisper_name_path).trim().to_owned();
            let channel = match *state.get(&send_target_path) {
                1 => Some(SendChannel::Party),
                2 => Some(SendChannel::Guild),
                3 => Some(SendChannel::Clan),
                _ => None,
            };
            let prefixed = text.starts_with(['%', '$', '/']);
            match (name.is_empty(), channel) {
                (false, _) => queue.queue(InputEvent::Talk(crate::features::chat::TalkInput::Whisper { name, text })),
                (true, Some(channel)) if !prefixed => queue.queue(InputEvent::Talk(crate::features::chat::TalkInput::Channel { channel, text })),
                _ => queue.queue(InputEvent::SendMessage { text }),
            }
            queue.queue(Event::Unfocus);
        };
        let name_done = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(Event::Unfocus);

        let height_step_path = self.chat_window_state.height_step();
        let scroll_path = self.chat_window_state.scroll();
        let tabs_path = self.chat_window_state.tabs();
        let active_path = self.chat_window_state.active_tab();
        let popup_path = self.chat_window_state.popup();
        let chat_mode_path = self.chat_window_state.chat_mode();
        // Input colours of the original: `%` party #840084, `$` guild #008484, otherwise black.
        let input_color = move || {
            ComputedSelector::new_default(move |state: &ClientState| match current_text_path.follow_safe(state).chars().next() {
                _ if !*chat_mode_path.follow_safe(state) => Color::TRANSPARENT,
                Some('%') => Color::rgb_u8(0x84, 0x00, 0x84),
                Some('$') => Color::rgb_u8(0x00, 0x84, 0x84),
                _ => Color::BLACK,
            })
        };
        let exact_height = move |flat: f32| {
            ComputedSelector::new_default(move |state: &ClientState| match selectors::original(state) {
                true => {
                    let design = body_height(*height_step_path.follow_safe(state)) + INPUT_BAR;
                    design * selectors::fit(state, (DESIGN_WIDTH, INPUT_BAR))
                }
                false => flat,
            })
        };
        let body = fixed_layout! {
            width: DESIGN_WIDTH,
            height: ComputedSelector::new_default(move |state: &ClientState| body_height(*height_step_path.follow_safe(state))),
            scale: selectors::scale_selector((DESIGN_WIDTH, INPUT_BAR)),
            children: OriginalChatBody {
                chat_messages_path: self.chat_messages_path,
                scroll_path,
                up: ScrollBy(scroll_path, 1),
                down: ScrollBy(scroll_path, -1),
                tabs_path,
                active_path,
                select_tab: (0..MAXIMUM_TABS).map(|index| SetIndex(active_path, index)).collect(),
                add_tab: InputEvent::Talk(crate::features::chat::TalkInput::AddTab),
                remove_tab: InputEvent::Talk(crate::features::chat::TalkInput::RemoveTab),
                options: InputEvent::Talk(crate::features::chat::TalkInput::BattleOptions { detached: None }),
                chat_mode: Toggle(chat_mode_path),
                can_drag: Toggle(self.chat_window_state.can_drag()),
                detach: InputEvent::Talk(crate::features::chat::TalkInput::DetachTab),
            },
        };
        // Chat mode off moves the edit controls off the bar (0x5D4100): their text is not drawn.
        let name_color = move || {
            ComputedSelector::new_default(move |state: &ClientState| match *chat_mode_path.follow_safe(state) {
                true => Color::BLACK,
                false => Color::TRANSPARENT,
            })
        };
        let input_bar = fixed_layout! {
            width: DESIGN_WIDTH,
            height: INPUT_BAR,
            scale: selectors::scale_selector((DESIGN_WIDTH, INPUT_BAR)),
            children: (
                at(0.0, 0.0, DESIGN_WIDTH, INPUT_BAR, skin_image! { texture: String::from("dialog_bg") }),
                at(0.0, 0.0, DESIGN_WIDTH, INPUT_BAR, InputBarArt {
                    height_step: NextHeight(height_step_path),
                    popup_path,
                    send_targets: TogglePopup(popup_path, 1),
                    names: TogglePopup(popup_path, 2),
                    picks: (0..HISTORY_ROWS)
                        .map(|index| PickEntry {
                            popup: popup_path,
                            name: whisper_name_path,
                            target: send_target_path,
                            index,
                        })
                        .collect(),
                    target_path: send_target_path,
                    chat_mode: chat_mode_path,
                }),
                // Edit controls of the original (0x5D4050): the whisper name at (6, 4), 90 x 16, the line at (110, 4).
                at(6.0, 4.0, 90.0, 16.0, text_box! {
                    ghost_text: "",
                    state: whisper_name_path,
                    input_handler: DefaultHandler::<_, _, 24>::new(whisper_name_path, name_done),
                    focus_id: ChatNameBox,
                    hidable: false,
                    foreground_color: name_color(),
                    hovered_foreground_color: name_color(),
                    focused_foreground_color: name_color(),
                    background_color: Color::TRANSPARENT,
                    hovered_background_color: Color::TRANSPARENT,
                    focused_background_color: Color::TRANSPARENT,
                    hide_icon_color: Color::TRANSPARENT,
                    hovered_hide_icon_color: Color::TRANSPARENT,
                    shadow_color: Color::TRANSPARENT,
                    shadow_padding: crate::graphics::ShadowPadding::default(),
                    height: selectors::scaled(16.0),
                    font_size: selectors::scaled_font(12.0),
                    corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
                    horizontal_alignment: HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                    overflow_behavior: OverflowBehavior::Shrink,
                }),
                at(110.0, 4.0, 458.0, 16.0, text_box! {
                    ghost_text: "",
                    state: current_text_path,
                    input_handler: DefaultHandler::<_, _, MAXIMUM_CHAT_MESSAGE_LENGTH>::new(current_text_path, original_send),
                    focus_id: ChatTextBox,
                    hidable: false,
                    foreground_color: input_color(),
                    hovered_foreground_color: input_color(),
                    focused_foreground_color: input_color(),
                    background_color: Color::TRANSPARENT,
                    hovered_background_color: Color::TRANSPARENT,
                    focused_background_color: Color::TRANSPARENT,
                    hide_icon_color: Color::TRANSPARENT,
                    hovered_hide_icon_color: Color::TRANSPARENT,
                    shadow_color: Color::TRANSPARENT,
                    shadow_padding: crate::graphics::ShadowPadding::default(),
                    height: selectors::scaled(16.0),
                    font_size: selectors::scaled_font(12.0),
                    corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
                    horizontal_alignment: HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                    overflow_behavior: OverflowBehavior::Shrink,
                }),
            ),
        };

        window! {
            title: client_state().localization().chat_window_title(),
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            background_color: client_theme().chat().window_color(),
            frame: selectors::frame(recipe::LOADING),
            resizable: ComputedSelector::new_default(|state: &ClientState| !selectors::original(state)),
            border: selectors::sized(3.0, 0.0, (DESIGN_WIDTH, INPUT_BAR)),
            gaps: selectors::sized(2.0, 0.0, (DESIGN_WIDTH, INPUT_BAR)),
            title_height: selectors::sized(theme().window().title_height(), 0.0, (DESIGN_WIDTH, INPUT_BAR)),
            title_gap: 0.0,
            minimum_width: selectors::sized(theme().window().minimum_width(), DESIGN_WIDTH, (DESIGN_WIDTH, INPUT_BAR)),
            maximum_width: selectors::sized(theme().window().maximum_width(), DESIGN_WIDTH, (DESIGN_WIDTH, INPUT_BAR)),
            // The original window is pinned to the bottom edge, so it reports its exact height.
            minimum_height: exact_height(150.0),
            maximum_height: exact_height(800.0),
            elements: either! {
                selector: selectors::is_original(),
                on_true: (body, input_bar),
                on_false: (
                text_box! {
                    ghost_text: client_state().localization().chat_text_box_message(),
                    state: current_text_path,
                    input_handler: DefaultHandler::<_, _, MAXIMUM_CHAT_MESSAGE_LENGTH>::new(current_text_path, send_action),
                    background_color: client_theme().chat().text_box_background_color(),
                    focused_background_color: Color::rgba(0.0, 0.0, 0.0, 0.8),
                    focus_id: ChatTextBox,
                },
                scroll_view! {
                    follow: true,
                    children: ChatElement::new(self.chat_messages_path),
                },
                ),
            },
        }
    }
}

/// A chat tab torn off the chat window with `stickoff` (UINewChatWnd message 0x75, kro_c1.exe 0x5D74C4), shown by its
/// own `UISubChatHisWnd` (vtable 0xD22C0C) until `stickon` puts it back (message 0x76, 0x5D7783) or `wnd_mini`
/// drops it (button 0xC2, 0x5DD116).
#[derive(Clone, RustState, StateElement)]
pub struct DetachedTab {
    pub id: u32,
    pub tab: ChatTab,
    /// Lines scrolled back from the newest line.
    pub scroll: usize,
}

/// Size a new sub chat window opens with (MakeWindow 0x6346A0 without a size: 300 x 95) and the limits of its
/// btn_resize (message 0xE of button 7, 0x5DCF84: 280..=512 x 74..=384 in 32 px steps).
pub const SUB_CHAT_SIZE: (f32, f32) = (300.0, 95.0);
const SUB_CHAT_MINIMUM: (f32, f32) = (280.0, 74.0);
const SUB_CHAT_MAXIMUM: (f32, f32) = (512.0, 384.0);
/// Tab row height (`[C8]` = 16) of the sub chat window.
const SUB_TAB_ROW: f32 = 16.0;

/// Body of the sub chat window: OnDraw 0x5D1200 (tab outline, name), the 40 % black body (0x66000000 below the tab
/// row), the buttons placed by 0x5D3FC0 and the UIChatHisBox at (5, 20), (w - 8) x (h - 35) (OnDraw 0x557EC0).
struct SubChatBody<A, M> {
    chat: A,
    chat_messages_path: M,
    id: u32,
    /// `stickon` (button 0x15D -> chat message 0x76), `wnd_mini` (button 0xC2, 0x5DD116), `battle_option` (button 0xB9,
    /// 0x5DD0B4) and the left button released over the window (OnLBtnUp 0x5D24A0).
    attach: InputEvent,
    drop: InputEvent,
    options: InputEvent,
    released: InputEvent,
    pressed: InputEvent,
    window_id: u64,
}

impl<A, M> DropHandler<ClientState> for SubChatBody<A, M> {
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        // OnLBtnUp only: a left press on the window (not on its buttons) is what moves it.
        if matches!(mouse_mode, MouseMode::MovingWindow { window_id } if *window_id == self.window_id) {
            queue.queue(self.released.clone());
        }
    }
}

/// The base OnLBtnDown (0xA57F40) that 0x5D2090 goes on to: a press on the body starts moving the window.
impl<A, M> ClickHandler<ClientState> for SubChatBody<A, M> {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(korangar_interface::event::Event::SetMouseMode {
            mouse_mode: MouseMode::MovingWindow { window_id: self.window_id },
        });
    }
}

impl<A, M> ScrollHandler<ClientState> for SubChatBody<A, M>
where
    A: Path<ClientState, ChatWindowState>,
    M: Path<ClientState, Vec<ChatMessage>>,
{
    fn handle_scroll(&self, state: &State<ClientState>, _: &mut EventQueue<ClientState>, delta: f32) -> bool {
        let id = self.id;
        state.update_value_with(self.chat, move |window| {
            if let Some(detached) = window.detached.iter_mut().find(|detached| detached.id == id) {
                detached.scroll = match delta > 0.0 {
                    true => detached.scroll.saturating_add(1),
                    false => detached.scroll.saturating_sub(1),
                }
            }
        });
        true
    }
}

impl<A, M> Element<ClientState> for SubChatBody<A, M>
where
    A: Path<ClientState, ChatWindowState>,
    M: Path<ClientState, Vec<ChatMessage>>,
{
    type LayoutInfo = korangar_interface::element::BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, store: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        use crate::features::chat::TalkInput;

        let (id, window_id) = (self.id, store.get_window_id());
        self.window_id = window_id;
        self.pressed = InputEvent::Talk(TalkInput::PressSubChat { id });
        self.attach = InputEvent::Talk(TalkInput::AttachTab { id, window_id, released: false });
        self.released = InputEvent::Talk(TalkInput::AttachTab { id, window_id, released: true });
        self.drop = InputEvent::Talk(TalkInput::DropTab { id, window_id });
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            korangar_interface::element::BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        use korangar_interface::prelude::current_fixed_scale;

        use crate::graphics::{CornerDiameter, ShadowPadding};
        use crate::interface::skin::components::{ORIGIN, draw};
        use crate::renderer::LayoutExt;

        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: info.area.left + x * scale,
            top: info.area.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        let fill = |layout: &mut WindowLayout<'a, ClientState>, x: f32, y: f32, width: f32, height: f32, color: Color| {
            layout.add_rectangle(at(x, y, width, height), CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::default());
        };
        let (w, h) = (info.area.width / scale, info.area.height / scale);
        let Some(detached) = state.get(&self.chat).detached.iter().find(|detached| detached.id == self.id) else {
            return;
        };
        let name = &detached.tab.name;
        let left = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };

        // Body below the tab row, 40 % black.
        fill(layout, 0.0, SUB_TAB_ROW, w, h - SUB_TAB_ROW, Color::rgba_u8(0, 0, 0, 0x66));

        // The tab is as wide as its name + 10 (at least 25, 0x5CC4D7); name at (4, 3) with a black copy at (5, 4).
        let tab = (text_width(name) + 10.0).max(25.0);
        layout.add_bitmap_text(at(5.0, 4.0, tab, 12.0), name, Color::BLACK, left, 9, false, scale);
        layout.add_bitmap_text(at(4.0, 3.0, tab, 12.0), name, Color::WHITE, left, 9, false, scale);

        // Outline (0x5D1200): white top / left of the tab and the body top, 0x8E8E8E right and bottom.
        let white = Color::WHITE;
        let grey = Color::rgb_u8(0x8E, 0x8E, 0x8E);
        let row = SUB_TAB_ROW;
        fill(layout, 2.0, 0.0, tab - 5.0, 1.0, white);
        fill(layout, 1.0, 1.0, 1.0, 1.0, white);
        fill(layout, 0.0, 2.0, 1.0, h - 4.0, white);
        fill(layout, tab, row, w - tab - 3.0, 1.0, white);
        for (x, y, width, height) in [
            (tab - 3.0, 0.0, 1.0, 1.0),
            (tab - 2.0, 1.0, 1.0, 1.0),
            (tab - 1.0, 2.0, 1.0, row - 1.0),
            (w - 3.0, row, 1.0, 1.0),
            (w - 2.0, row + 1.0, 1.0, 1.0),
            (w - 1.0, row + 2.0, 1.0, h - row - 4.0),
            (1.0, h - 2.0, 1.0, 1.0),
            (w - 2.0, h - 2.0, 1.0, 1.0),
            (2.0, h - 1.0, w - 4.0, 1.0),
        ] {
            fill(layout, x, y, width, height, grey);
        }

        // Lines of the tab's categories, top down from the first visible one: 14 px rows at (2, 3) of the list box with
        // a black copy at (3, 4).
        let messages: Vec<&ChatMessage> = state
            .get(&self.chat_messages_path)
            .iter()
            .filter(|message| tab_shows(&detached.tab, message))
            .collect();
        let (list_left, list_top, list_height) = (5.0, 20.0, h - 35.0);
        let rows = (list_height / LINE_HEIGHT).floor().max(0.0) as usize;
        let end = messages.len() - detached.scroll.min(messages.len().saturating_sub(rows));
        let first = end.saturating_sub(rows);
        let player_name_path = client_state().player_name();
        let player_name = state.get(&player_name_path);
        for (index, message) in messages[first..end].iter().enumerate() {
            let y = list_top + LINE_HEIGHT * index as f32;
            let color = original_color(message, player_name);
            layout.add_bitmap_text(at(list_left + 3.0, y + 4.0, w - 8.0, 12.0), &message.text, Color::BLACK, left, 9, false, scale);
            layout.add_bitmap_text(at(list_left + 2.0, y + 3.0, w - 8.0, 12.0), &message.text, color, left, 9, false, scale);
        }
        if at(list_left, list_top, w - 8.0, list_height).check().dont_mark().run(layout) {
            layout.register_scroll_handler(self);
        }
        // The release ends this window's own move, outside the default mouse mode: the window marks itself hovered.
        let moving = matches!(layout.get_mouse_mode(), MouseMode::MovingWindow { window_id } if *window_id == self.window_id);
        if moving && at(0.0, 0.0, w, h).check().any_mouse_mode().dont_mark().run(layout) {
            layout.set_hovered();
            layout.register_drop_handler(self);
        }

        // Buttons from the right at y 4 (0x5D3FC0): wnd_mini, stickon and battle_option, 2 px apart; with the tab edit
        // flag off only battle_option is left, at the right edge.
        let button = |layout: &mut WindowLayout<'a, ClientState>, area: Area, normal: &str, hovered: &str, handler: Option<&'a dyn ClickHandler<ClientState>>| {
            let hovered_now = area.check().run(layout);
            if let Some(handler) = handler.filter(|_| hovered_now) {
                layout.register_click_handler(MouseButton::Left, handler);
            }
            draw(layout, if hovered_now { hovered } else { normal }, area, ORIGIN);
        };
        let mut right = w - 2.0;
        if *state.get(&self.chat.can_drag()) {
            right -= 8.0;
            button(layout, at(right, 4.0, 8.0, 8.0), "wnd_mini_a", "wnd_mini_b", Some(&self.drop));
            right -= 2.0 + 14.0;
            button(layout, at(right, 4.0, 14.0, 9.0), "stickon", "stickon", Some(&self.attach));
            right -= 2.0;
        }
        button(layout, at(right - 8.0, 4.0, 8.0, 8.0), "battle_option_a", "battle_option_b", Some(&self.options));

        draw(layout, "grip", at(w - 15.0, h - 15.0, 14.0, 14.0), ORIGIN);

        // OnLBtnDown 0x5D2090 (a press on the window, not on a button or btn_resize, whose checks came first): with the
        // tab edit flag it shows this tab in an open option window (mode 2) and goes on to the base 0xA57F40, which
        // starts the drag (the frame's drag area is only the title strip). Without the flag it returns at once: the
        // marking check keeps the drag area from taking the press.
        let body = at(0.0, 0.0, w, h);
        if *state.get(&self.chat.can_drag()) {
            if body.check().dont_mark().run(layout) {
                layout.register_click_handler(MouseButton::Left, &self.pressed);
                layout.register_click_handler(MouseButton::Left, self);
            }
        } else {
            body.check().run(layout);
        }
    }
}

/// The sub chat window of one detached tab.
pub struct SubChatWindow<A, M> {
    chat: A,
    chat_messages_path: M,
    id: u32,
    title: String,
}

impl<A, M> SubChatWindow<A, M> {
    pub fn new(chat: A, chat_messages_path: M, id: u32, title: String) -> Self {
        Self {
            chat,
            chat_messages_path,
            id,
            title,
        }
    }
}

impl<A, M> CustomWindow<ClientState> for SubChatWindow<A, M>
where
    A: Path<ClientState, ChatWindowState>,
    M: Path<ClientState, Vec<ChatMessage>>,
{
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::SubChat)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        use crate::features::chat::TalkInput;

        let design = SUB_CHAT_SIZE;
        let body = fixed_layout! {
            width: 0.0,
            height: 0.0,
            scale: selectors::scale_selector(design),
            children: (
                at_relative(0.0, 0.0, 0.0, 0.0, [0.0, 0.0, 1.0, 1.0], SubChatBody {
                    chat: self.chat,
                    chat_messages_path: self.chat_messages_path,
                    id: self.id,
                    attach: InputEvent::Talk(TalkInput::RedLine { id: 0 }),
                    drop: InputEvent::Talk(TalkInput::RedLine { id: 0 }),
                    options: InputEvent::Talk(TalkInput::BattleOptions { detached: Some(self.id) }),
                    released: InputEvent::Talk(TalkInput::RedLine { id: 0 }),
                    pressed: InputEvent::Talk(TalkInput::RedLine { id: 0 }),
                    window_id: 0,
                }),
            ),
        };

        window! {
            title: self.title,
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            frame: selectors::frame(recipe::WHISPER),
            closable: false,
            title_height: selectors::sized(theme().window().title_height(), 0.0, design),
            title_gap: 0.0,
            gaps: selectors::sized(theme().window().gaps(), 0.0, design),
            border: selectors::sized(theme().window().border(), 0.0, design),
            minimum_width: selectors::sized(theme().window().minimum_width(), SUB_CHAT_MINIMUM.0, design),
            maximum_width: selectors::sized(theme().window().maximum_width(), SUB_CHAT_MAXIMUM.0, design),
            minimum_height: selectors::sized(theme().window().minimum_height(), SUB_CHAT_MINIMUM.1, design),
            maximum_height: selectors::sized(theme().window().maximum_height(), SUB_CHAT_MAXIMUM.1, design),
            resizable: true,
            elements: body,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{ChatWindowState, DetachedTab};

    #[test]
    fn add_tab_selects_counts_detached_and_overflows() {
        let mut window = ChatWindowState::default();
        window.option_target = Some(3);
        assert_eq!(window.add_tab(), Ok(None));
        assert_eq!(window.tabs[2].name, "NewTab_3");
        assert_eq!(window.active_tab, 2, "the new tab is selected (0x5D8FEE)");
        assert_eq!(window.option_target, None, "an open option window moves to it");
        let tab = window.tabs.remove(2);
        window.detached.push(DetachedTab { id: 9, tab, scroll: 0 });
        window.next_detached = 10;
        window.active_tab = 0;
        assert_eq!(window.add_tab(), Ok(None));
        assert_eq!(window.tabs[2].name, "NewTab_4", "detached tabs count for the name");
        // Fill the row (a wide first tab makes the pitch large): the next tab goes to its own sub chat window.
        window.tabs[0].name = "W".repeat(40);
        let overflow = loop {
            match window.add_tab() {
                Ok(None) => continue,
                other => break other,
            }
        };
        let id = overflow.expect("room runs out before the limit").expect("overflow window");
        assert_eq!(id, 10);
        assert_eq!(window.detached.last().map(|detached| detached.tab.name.clone()), Some(format!("NewTab_{}", window.tabs.len() + window.detached.len())));
        while window.tabs.len() + window.detached.len() < super::MAXIMUM_TABS {
            window.add_tab().unwrap();
        }
        assert_eq!(window.add_tab(), Err(1578), "main and detached tabs count for the limit");
    }

    #[test]
    fn remove_tab_selects_the_previous_one() {
        let mut window = ChatWindowState::default();
        window.add_tab().unwrap();
        window.active_tab = 1;
        window.option_target = Some(4);
        assert!(window.remove_tab());
        assert_eq!(window.active_tab, 0, "selection - 1 (0x5D91E3)");
        assert_eq!(window.option_target, None);
        assert_eq!(window.tabs.iter().map(|tab| tab.name.as_str()).collect::<Vec<_>>(), ["Regular Chat", "NewTab_3"]);
        window.active_tab = 0;
        assert!(window.remove_tab());
        assert_eq!(window.active_tab, 0);
        assert!(!window.remove_tab(), "the last tab stays");
    }

    #[test]
    fn reattach_needs_the_lock_and_room() {
        let mut window = ChatWindowState::default();
        let tab = window.tabs.remove(1);
        window.detached.push(DetachedTab { id: 7, tab, scroll: 0 });
        window.can_drag = false;
        assert_eq!(window.reattach(7), Ok(false));
        window.can_drag = true;
        window.option_target = Some(7);
        assert_eq!(window.reattach(7), Ok(true));
        assert_eq!(window.tabs.len(), 2);
        assert_eq!(window.active_tab, 1, "the returned tab is selected");
        assert_eq!(window.option_target, None, "an open option window follows the selected tab");
        assert!(window.detached.is_empty());
        assert_eq!(window.reattach(7), Ok(false));
    }
}
