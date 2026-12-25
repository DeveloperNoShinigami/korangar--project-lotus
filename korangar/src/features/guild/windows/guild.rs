//! The guild tab windows (MakeWindow 0x3C..0x41, all 400x317 from globals 0xE8D4FC / 0xE8D500, moved to the 0x22
//! default layout (0, 34)), modelled as one window whose tab picks the content. Six tabs
//! of 66 px along y 18..40 (msgstringtable 340..345); tabs 0..4 send `CZ_REQ_GUILD_MENU`, the announcement tab is
//! client-side. Coordinates are measured on the captures social-35 / social-36-guild-tab-* (window coordinates):
//! content from y 41, separator at y 288, button band 289..315.

use std::cell::Cell;

use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::MouseMode;
use korangar_interface::event::{ClickHandler, Event, EventQueue, ScrollHandler};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{MouseButton, Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::current_fixed_scale;
use korangar_interface::window::{CustomWindow, Window};
use ragnarok_packets::JobId;
use rust_state::{PathExt, State};

use super::{FONT, GUILD_FRAME, Origin, Send, TITLE, fill, guild_window, text, text_width, texture_button};
use crate::features::guild::state::{
    GuildCombo, GuildPosition, GuildState, SKILL_ROWS, SKILL_TRACK, SKILL_WHEEL_ROWS, skill_highlight, skill_row_at, skill_thumb_length,
};
use crate::features::guild::{GuildInput, GuildStatePathExt};
use crate::loaders::OverflowBehavior;
use crate::renderer::LayoutExt;
use crate::graphics::Color;
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::SkillSource;
use crate::interface::skin::components::{ORIGIN, draw, scroll_bar};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

const DESIGN: Design = (400.0, 317.0);
const TAB_WIDTH: f32 = 66.0;
const SELECTED_TAB: Color = Color::rgb_u8(0xFF, 0xFF, 0xFF);
const TAB: Color = Color::rgb_u8(0xCE, 0xCE, 0xCE);
const TAB_SEPARATOR: Color = Color::rgb_u8(0xB5, 0xB5, 0xB5);
const LINE: Color = Color::rgb_u8(0xC6, 0xC6, 0xC6);
const BAND: Color = Color::rgb_u8(0xF7, 0xF7, 0xF7);
const BOX: Color = Color::rgb_u8(0xCE, 0xCE, 0xCE);
const EMBLEM_PLACEHOLDER: Color = Color::rgb_u8(0x73, 0x9C, 0xEF);
const OWN_ROW: Color = Color::rgb_u8(0xE7, 0xFF, 0xE7);
const EDIT_FIELD: Color = Color::rgb_u8(0xF7, 0xF7, 0xF7);
/// Member tab column lines and Position tab column lines.
const MEMBER_COLUMNS: [f32; 7] = [5.0, 104.0, 170.0, 224.0, 264.0, 304.0, 381.0];
const POSITION_COLUMNS: [f32; 7] = [4.0, 55.0, 156.0, 217.0, 278.0, 339.0, 386.0];
const EXPEL_COLUMNS: [f32; 3] = [4.0, 87.0, 380.0];
/// Capital top of the exe's 12 px text minus this is the bitmap text's y.
const CAP: f32 = 3.0;

/// msgstringtable rows the window draws, in [`guild_texts`] order.
const TEXT_IDS: [u32; 39] = [
    328, 329, 330, 331, 332, 333, 334, 335, 336, 337, 338, 339, // 0..11 info labels
    340, 341, 342, 343, 344, 345, // 12..17 tabs
    407, 503, 504, 408, 506, 507, // 18..23 member headers
    510, 511, 512, 513, 2499, 514, // 24..29 position headers
    462, 515, 516, 2864, // 30 expel reason, 31 title, 32 contents, 33 login status
    286, 3011, 3012, // 34 "Passive", 35 date format "%y.%m.%d", 36 "Access date: %s" (0x5ED82D / 0x5ED857)
    351,  // 37 "Delete" of the relation menu (0x5F7937)
    322,  // 38 "View Skill Info" of the skill menu (0x5FA0BB)
];

/// The window's texts, read once when it opens.
pub fn guild_texts(message: impl Fn(u32) -> String) -> Vec<String> {
    TEXT_IDS.iter().map(|id| message(*id)).collect()
}

/// Rows of the combo list window 0x1A (160 px emblem list / 80 px position list at 16 px a row).
const COMBO_ROWS: usize = 10;
const COMBO_ROW: f32 = 16.0;
const COMBO_HOVER: Color = Color::rgb_u8(0xD6, 0xE7, 0xFF);
/// Row height of UIMenuWnd 0x12 ([0x9C] = 14, 0x572491).
const MENU_ROW: f32 = 14.0;

struct Body {
    texts: Vec<String>,
    tabs: [Send; 6],
    disband: Send,
    emblem_edit: Send,
    notice_edit: Send,
    login: Send,
    apply: Send,
    dropdowns: [Send; 5],
    skill_left: SkillPress,
    skill_right: SkillPress,
    skill_ups: [Send; SKILL_ROWS],
    skill_use: Send,
    skill_close: Send,
    /// Scroll bar arrows (msg 7 by 1) and track above / below the thumb (msgs 9 / 0xA: 7 - 1 rows).
    skill_scrolls: [Send; 4],
    skill_wheel: SkillWheel,
    picks: [Send; COMBO_ROWS],
    close_combo: Send,
    skill_thumb: ThumbPress,
}

/// What a right button release over the guild window opens: UIWindowMgr 0x63F820 sends slot 30 to the window under
/// the mouse at the release (state 3, 0x63FED6); the press (slot 29) only selects.
#[derive(Clone, Copy)]
enum Release {
    /// Info tab 0x5F6520 over the relation boxes.
    Relation,
    /// Skill tab 0x5F6620 (msg 0x31) on the window itself.
    Skill,
}

thread_local! {
    /// The mouse in window points and what a right release there opens, written by the layout each frame.
    static POINTER: Cell<((f32, f32), Option<Release>)> = const { Cell::new(((0.0, 0.0), None)) };
}

/// The guild events of this frame's buttons, after the interface's clicks: the right button release over the guild
/// window (slot 30, 0x63FED6, sent even when the left button is let go in the same pass, 0x63FEEA) and the held skill
/// bar thumb (UIScrollBar slot 24 0x55FAB0 while the left button is down, let go when it is up).
pub fn pointer_events(right_released: bool, left_down: bool, guild_hovered: bool, thumb_held: bool) -> Vec<GuildInput> {
    let (at, release) = POINTER.get();
    let mut events = Vec::new();
    if thumb_held {
        events.push(match left_down {
            true => GuildInput::SkillThumbMove { y: at.1 },
            false => GuildInput::SkillThumbEnd,
        });
    }
    if right_released && guild_hovered {
        match release {
            Some(Release::Relation) => events.push(GuildInput::RelationMenu { at }),
            Some(Release::Skill) => events.push(GuildInput::SkillMenu { at }),
            None => {}
        }
    }
    events
}

fn set_release(release: Release) {
    POINTER.set((POINTER.get().0, Some(release)));
}

/// Left button down on the skill bar's thumb (UIScrollBar 0x55E220 part 2: capture, [+0x90] = y, [+0x94] = 0).
struct ThumbPress {
    y: Cell<f32>,
}

impl ClickHandler<ClientState> for ThumbPress {
    fn handle_click(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        queue.queue(InputEvent::Guild(GuildInput::SkillThumb { y: self.y.get() }));
    }
}

/// Skill tab button down at the mouse (window point, captured at layout): the left (UIGuildSkillWnd vtable 0xD24FBC
/// slot 22, 0x5F5E60) and right (slot 29, 0x5F6460) button select the row under it ([+0x114] = 0x5EDEB0); the right
/// button's release (slot 30, 0x5F6620) opens the menu (msg 0x31, [`Release::Skill`]). After the selection the left
/// button drags a
/// learned skill (level +0x10 != 0) with a type (+0xC != 0): the game mode's drag (0x795460 type 8 with id, name and
/// level; drag flag +0x380) that the hotbar takes on drop (0x78CE0F -> UIShortCutWnd -> 0x5B9FA0 -> 0x88BAC0 with the
/// level +0x36C).
/// - The replay guard [0x1119D38] (set by 0x675FE0 for modes 6..8) always passes: Korangar has no replay mode.
/// - 0x795460 first calls 0x644040(0xF, 0), which hides UIItemDropCntWnd (MakeWindow 0xF); Korangar has none.
/// - The level is the learned one: 0x8563C0 returns 0 for guild ids (it swaps ids above 10000 to the table +0x6B0,
///   which nothing writes: its setter 0x86CCF0 has no callers, 0x85C92A zeroes it), and 0x5F5F04 then takes +0x10.
struct SkillPress {
    mouse: Cell<(f32, f32)>,
    /// The left button: drags the skill after the selection.
    drag: bool,
}

impl ClickHandler<ClientState> for SkillPress {
    fn handle_click(&self, state: &State<ClientState>, queue: &mut EventQueue<ClientState>) {
        let at = self.mouse.get();
        queue.queue(InputEvent::Guild(GuildInput::SkillPress { at }));
        if !self.drag {
            return;
        }
        let path = client_state().guild();
        let guild = state.get(&path);
        let rows = guild.skill_rows();
        let Some(skill) = skill_row_at(at, guild.skill_scroll, rows.len()).and_then(|row| rows.get(row)) else {
            return;
        };
        if skill.level == 0 || skill.kind == 0 {
            return;
        }
        let mut learnable = skill.learnable.clone();
        learnable.maximum_level = ragnarok_packets::SkillLevel(skill.level);
        queue.queue(Event::SetMouseMode {
            mouse_mode: MouseMode::Custom {
                mode: MouseInputMode::MoveSkill {
                    skill: learnable,
                    source: SkillSource::SkillTree,
                },
            },
        });
    }
}

/// The mouse wheel over the skill tab (0x5F6AF0): msg 7 by [`SKILL_WHEEL_ROWS`] a notch, up for a positive delta; the
/// layout registers it only with a scroll range ([+0x124]).
struct SkillWheel;

impl ScrollHandler<ClientState> for SkillWheel {
    fn handle_scroll(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, delta: f32) -> bool {
        let delta = if delta > 0.0 { -SKILL_WHEEL_ROWS } else { SKILL_WHEEL_ROWS };
        queue.queue(InputEvent::Guild(GuildInput::SkillScroll { delta }));
        true
    }
}

/// `handler` when the window takes clicks (no combo list open).
fn active<'a>(handler: &'a Send, active: bool) -> Option<&'a dyn ClickHandler<ClientState>> {
    active.then_some(handler as &dyn ClickHandler<ClientState>)
}

/// Registers `handler` for `button` while the mouse is over `area`.
fn on_click<'a>(layout: &mut WindowLayout<'a, ClientState>, area: Area, button: MouseButton, handler: Option<&'a dyn ClickHandler<ClientState>>) {
    if let Some(handler) = handler
        && area.check().run(layout)
    {
        layout.register_click_handler(button, handler);
    }
}

/// The positions of the dropdown list and of the position tab: by id like the exe's sorted list (0x79B570).
fn sorted_positions(guild: &GuildState) -> Vec<&GuildPosition> {
    let mut positions: Vec<&GuildPosition> = guild.positions.iter().collect();
    positions.sort_by_key(|position| position.position_id);
    positions
}

fn line(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, width, height): (f32, f32, f32, f32)) {
    fill(layout, origin.at(x, y, width, height), LINE);
}

fn black(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, cap_top: f32, value: &str) {
    text(layout, origin, x, cap_top - CAP, value, Color::BLACK, FONT);
}

fn checkbox(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, x: f32, y: f32, checked: bool) {
    fill(layout, origin.at(x, y, 10.0, 10.0), LINE);
    fill(layout, origin.at(x + 1.0, y + 1.0, 8.0, 8.0), Color::WHITE);
    if checked {
        fill(layout, origin.at(x + 3.0, y + 3.0, 4.0, 4.0), Color::BLACK);
    }
}

impl Body {
    fn info<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, origin: Origin, guild: &GuildState, live: bool) {
        let t = &self.texts;
        let online = guild.members.iter().filter(|member| member.online).count();
        let rows = [
            format!("{} : {}", t[0], guild.name),
            format!("{} : {}", t[1], guild.level),
            format!("{} : {}", t[2], guild.master_name),
            format!("{} : {} / {}", t[3], guild.member_count, guild.maximum_members),
            format!("{} : {}", t[4], guild.average_level),
            format!("{} : {}", t[5], guild.manage_land),
        ];
        for (index, row) in rows.iter().enumerate() {
            black(layout, origin, 8.0, 52.0 + 16.0 * index as f32, row);
        }
        // Online count after the member line (0x5F3E14): basic_interface\grp_online.bmp at (0x80, 0x5F), then "   %d"
        // (0xD25760) at (0x8A, 0x61).
        draw(layout, "grp_online", origin.at(128.0, 95.0, 15.0, 15.0), ORIGIN);
        text(layout, origin, 138.0, 95.0, &format!("   {online}"), Color::BLACK, FONT);

        black(layout, origin, 200.0, 53.0, &format!("{} : {}", t[7], guild.experience));
        black(layout, origin, 200.0, 76.0, &t[8]);
        match &guild.emblem {
            Some(emblem) => {
                // ponytail: one rectangle per pixel (24x24); a texture upload is the upgrade if it ever shows in a profile.
                for y in 0..emblem.height.min(26) {
                    for x in 0..emblem.width.min(26) {
                        let index = ((y * emblem.width + x) * 4) as usize;
                        let pixel = &emblem.rgba[index..index + 4];
                        if pixel[3] != 0 {
                            let color = Color::rgb_u8(pixel[0], pixel[1], pixel[2]);
                            fill(layout, origin.at(300.0 + x as f32, 65.0 + y as f32, 1.0, 1.0), color);
                        }
                    }
                }
            }
            None => fill(layout, origin.at(299.0, 64.0, 26.0, 26.0), EMBLEM_PLACEHOLDER),
        }
        // Emblem "edit" (button 0x10E, 0x5F77F0): the emblem folder's files in a combo list. 0x5F7F6B moves it and
        // disband to (-200, -200) unless master.
        if guild.is_master {
            texture_button(layout, origin, "guild_edit", (350.0, 69.0, 42.0, 20.0), active(&self.emblem_edit, live));
        }

        for (relation, (label, top)) in [(t[10].as_str(), 142.0), (t[11].as_str(), 216.0)].into_iter().enumerate() {
            black(layout, origin, 200.0, top, label);
            fill(layout, origin.at(200.0, top + 13.0, 168.0, 48.0), BOX);
            let names = guild.relations.iter().filter(|entry| entry.relation == relation as u32);
            for (index, entry) in names.take(3).enumerate() {
                black(layout, origin, 204.0, top + 17.0 + 15.0 * index as f32, &entry.name);
            }
        }
        if guild.is_master {
            texture_button(layout, origin, "guild_disband", (321.0, 292.0, 64.0, 20.0), active(&self.disband, live));
        }
        // Right button release over the relation boxes (slot 30 0x5F6520: x 201..=287, y 158..278); the row is picked
        // at the release. It also runs with the relation menu open (0x5F6520 closes it and opens the new one), so the
        // check does not take the hover from the menu's row. Over the menu itself the release belongs to UIMenuWnd,
        // whose slot 30 (vtable 0xD1F7F0, 0x50F6C0) does nothing.
        let menu = match guild.combo {
            None => None,
            Some(GuildCombo::Relation { at, .. }) => Some(self.menu_rect(at, &self.texts[37])),
            Some(_) => return,
        };
        let at = POINTER.get().0;
        let on_menu = menu.is_some_and(|(x, y, width)| at.0 >= x && at.0 <= x + width && at.1 >= y && at.1 <= y + 14.0);
        if !on_menu && origin.at(201.0, 158.0, 87.0, 121.0).check().dont_mark().run(layout) {
            set_release(Release::Relation);
        }
    }

    fn members<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, origin: Origin, guild: &GuildState, own_account: u32, live: bool) {
        let t = &self.texts;
        const ROW: f32 = 44.0;
        let (top, header_bottom) = (46.0, 66.0);
        let shown = guild.member_rows();
        let rows = shown.iter().copied().take(5);
        for (index, member) in rows.clone().enumerate() {
            let y = header_bottom + ROW * index as f32;
            if member.account_id == own_account {
                fill(layout, origin.at(5.0, y + 1.0, 376.0, ROW - 1.0), OWN_ROW);
            }
        }
        for x in MEMBER_COLUMNS {
            line(layout, origin, (x, top, 1.0, 286.0 - top));
        }
        line(layout, origin, (5.0, top, 377.0, 1.0));
        for index in 0..=5 {
            line(layout, origin, (5.0, header_bottom + ROW * index as f32, 377.0, 1.0));
        }
        for (column, label) in t[18..24].iter().enumerate() {
            let center = (MEMBER_COLUMNS[column] + MEMBER_COLUMNS[column + 1]) / 2.0;
            black(layout, origin, center - text_width(label, FONT) / 2.0, 53.0, label);
        }
        for (index, member) in rows.enumerate() {
            let y = header_bottom + ROW * index as f32;
            let color = match member.online {
                true => Color::BLACK,
                false => Color::rgb_u8(0x80, 0x80, 0x80),
            };
            text(layout, origin, 44.0, y + 7.0, &member.name, color, FONT);
            // msgstringtable 3012 "Access date: %s" with the date in the 3011 format (strftime "%y.%m.%d").
            let date = chrono::DateTime::from_timestamp(i64::from(member.last_login), 0)
                .map(|date| {
                    // A bad format string is a fmt error, not a panic.
                    let mut out = String::new();
                    let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{}", date.format(&t[35])));
                    out
                })
                .unwrap_or_default();
            text(layout, origin, 44.0, y + 24.0, &t[36].replacen("%s", &date, 1), Color::BLACK, 8);
            let cells = [
                guild.position_name(guild.shown_position(member)).to_owned(),
                crate::interface::skin::strings::job_name(JobId(member.job)),
                member.level.to_string(),
                member.contribution.to_string(),
                // "%3.0f%%" (0xD25828) of the member float +0x68: 0x0B7D (0x7DF928) sets it to 0 and nothing else
                // writes it (0x66C293 only copies it), so the exe always draws 0.
                format!("{:3.0}%", 0.0),
            ];
            for (column, cell) in cells.iter().enumerate() {
                let center = (MEMBER_COLUMNS[column + 1] + MEMBER_COLUMNS[column + 2]) / 2.0;
                text(layout, origin, center - text_width(cell, FONT) / 2.0, y + 15.0, cell, Color::BLACK, FONT);
            }
            // Position dropdown (basic_interface txtbox_btn_a/b, 18x18 at x 0x8E, OnCreate 0x5F0640).
            // ponytail: the exe creates the buttons at y 82 + 36 i; placed on this tab's 44 px rows.
            texture_button(layout, origin, "guild_position_button", (142.0, y + 13.0, 18.0, 18.0), active(&self.dropdowns[index], live));
        }
        // "Show guild member login status" ([0x11399F4], off at start): online members first.
        checkbox(layout, origin, 8.0, 297.0, guild.login_sort);
        on_click(layout, origin.at(8.0, 297.0, 10.0, 10.0), MouseButton::Left, active(&self.login, live));
        black(layout, origin, 22.0, 299.0, &t[33]);
        // btn_ok at (w - 0x3D, h - 0x17) only for the master with changes waiting: sends them (0x0155).
        if guild.is_master && !guild.pending_positions.is_empty() {
            texture_button(layout, origin, "btn_ok", (339.0, 294.0, 42.0, 20.0), active(&self.apply, live));
        }
    }

    fn positions(&self, layout: &mut WindowLayout<'_, ClientState>, origin: Origin, guild: &GuildState) {
        let t = &self.texts;
        const ROW: f32 = 19.0;
        let top = 45.0;
        for x in POSITION_COLUMNS {
            line(layout, origin, (x, top, 1.0, ROW * 12.0));
        }
        for index in 0..=12 {
            line(layout, origin, (4.0, top + ROW * index as f32, 383.0, 1.0));
        }
        for (column, label) in t[24..30].iter().enumerate() {
            let center = (POSITION_COLUMNS[column] + POSITION_COLUMNS[column + 1]) / 2.0;
            black(layout, origin, center - text_width(label, FONT) / 2.0, top + 7.0, label);
        }
        // The rows of the 0x0160 list (0x7E13E0), sorted by position id; first column "%d" (0xD139C8) of the ranking
        // (node +8, 0x5F4D3D), the name from the 0x0166 names.
        let listed = sorted_positions(guild).into_iter().filter(|position| position.listed);
        for (row, position) in listed.take(11).enumerate() {
            let y = top + ROW * (row + 1) as f32;
            black(layout, origin, 8.0, y + 7.0, &position.ranking.to_string());
            fill(layout, origin.at(59.0, y + 3.0, 96.0, 13.0), EDIT_FIELD);
            black(layout, origin, 61.0, y + 7.0, &position.name);
            for (column, bit) in [(3, 0x01), (4, 0x10), (5, 0x100)] {
                checkbox(layout, origin, POSITION_COLUMNS[column - 1] + 4.0, y + 5.0, position.mode & bit != 0);
            }
            black(layout, origin, 343.0, y + 7.0, &format!("{} %", position.pay_rate));
        }
    }

    /// UIGuildSkillWnd (OnCreate 0x5F2280, OnDraw 0x5F5130): the list of msg 0x17 from row [+0x118], 7 rows of 34 px;
    /// the scroll bar at (w - 15, 41), h - 70 high; skill_up buttons at (78, 45 + 34 r) (refresh 0x5F6F70); use (0xB0)
    /// at (46, h - 24) and close (0xC1) at (92, h - 24). Each row: the selected row's fill at (104, 43) 164x28, the
    /// icon at (44, 45), the GetSkillName name at (0x70, 0x2E), grey 787878 while unlearned, and for a learned skill
    /// "Lv : %d" (0xD2591C) at (0x71, 0x3A) and msgstringtable 286 (passive) or "Sp : %d" (0xD25924) at (0xD4, 0x3A).
    /// Text tops are the exe's y minus 1 (name ink of social-36-guild-tab-skill.png).
    /// - The level arrows arw_left / arw_right (ids 0xF5.. / 0xFC.., OnCreate at (112 / 192, 58 + 34 r)) are always
    ///   moved to (-200, 34 + 34 r) by 0x5F6F70 (0x5F700F..0x5F702B), and their setter 0xA10250 only takes ids up to
    ///   0x157A, so they are never shown and not built.
    /// - "Lv" is "Nv" (0xD25914) only for service type [0x1226950] == 0xC, which this client is not.
    fn skills<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, origin: Origin, guild: &GuildState) {
        let at = POINTER.get().0;
        // With the skill menu open, a click off the menu still reaches the window (the menu closes, see `menu`).
        let on_menu = match guild.combo {
            None => false,
            Some(GuildCombo::Skill { at: menu_at }) => {
                let (x, y, width) = self.menu_rect(menu_at, &self.texts[38]);
                at.0 >= x && at.0 <= x + width && at.1 >= y && at.1 <= y + MENU_ROW
            }
            Some(_) => true,
        };
        let live = !on_menu;

        let rows = guild.skill_rows();
        let scroll = guild.skill_scroll;
        let mut on_button = false;
        for (index, skill) in rows.iter().skip(scroll).take(SKILL_ROWS).enumerate() {
            let y = 34.0 * index as f32;
            if guild.skill_selected == Some(scroll + index) {
                fill(layout, origin.at(104.0, 43.0 + y, 164.0, 28.0), skill_highlight(skill.level, skill.sp));
            }
            if let Some(icon) = &skill.icon {
                layout.add_texture(origin.at(44.0, 45.0 + y, 24.0, 24.0), icon.clone(), Color::WHITE, false);
            }
            let color = match skill.level {
                0 => Color::rgb_u8(0x78, 0x78, 0x78),
                _ => Color::BLACK,
            };
            text(layout, origin, 112.0, y + 45.0, &skill.name, color, FONT);
            if skill.level != 0 {
                text(layout, origin, 113.0, y + 57.0, &format!("Lv : {}", skill.level), Color::BLACK, FONT);
                let cost = match skill.kind {
                    0 => self.texts[34].clone(),
                    _ => format!("Sp : {}", skill.sp),
                };
                text(layout, origin, 212.0, y + 57.0, &cost, Color::BLACK, FONT);
            }
            if guild.skill_up_shown(skill.upgradable) {
                on_button |= origin.at(78.0, 45.0 + y, 24.0, 24.0).check().dont_mark().run(layout);
                texture_button(layout, origin, "guild_skill_up", (78.0, 45.0 + y, 24.0, 24.0), active(&self.skill_ups[index], live));
            }
        }

        // UIScrollBar at (385, 41), 247 high: arrows by one row, the track by a page (7 - 1 rows), the thumb drags
        // (guild input `SkillThumb*`).
        const BAR: (f32, f32, f32) = (385.0, 41.0, 247.0);
        scroll_bar(layout, |y, height| origin.at(BAR.0, BAR.1 + y, 13.0, height), BAR.2, rows.len(), SKILL_ROWS, scroll);
        let range = rows.len().saturating_sub(SKILL_ROWS);
        if range > 0 {
            let length = skill_thumb_length(rows.len());
            let thumb = 13.0 + (scroll.min(range) * (SKILL_TRACK - length).max(0.0) as usize / range) as f32;
            let parts = [
                (BAR.1 + 1.0, 13.0),
                (BAR.1 + BAR.2 - 14.0, 13.0),
                (BAR.1 + 13.0, thumb - 13.0),
                (BAR.1 + thumb + length, BAR.2 - 13.0 - thumb - length),
            ];
            for ((top, height), handler) in parts.into_iter().zip(&self.skill_scrolls) {
                if height > 0.0 {
                    on_click(layout, origin.at(BAR.0, top, 13.0, height), MouseButton::Left, active(handler, live));
                }
            }
            self.skill_thumb.y.set(at.1);
            let handler = live.then_some(&self.skill_thumb as &dyn ClickHandler<ClientState>);
            on_click(layout, origin.at(BAR.0, BAR.1 + thumb, 13.0, length), MouseButton::Left, handler);
        }

        // Presses on the window itself (not on a child control: the scroll bar, skill_up, use and close buttons):
        // OnLBtnDown sets [+0x114] = 0x5EDEB0(x, y), which is -1 off the rows (x < 40 or below them), so a press there
        // clears the selection. Registered only while the mouse is off the children, as every handler under the mouse
        // fires.
        // ponytail: the press area starts at the list top (y 41); the strip above it is not traced.
        let on_child = on_button
            || [(BAR.0, BAR.1, 13.0, BAR.2), (46.0, 293.0, 42.0, 20.0), (92.0, 293.0, 42.0, 20.0)]
                .iter()
                .any(|&(x, y, width, height)| at.0 >= x && at.0 < x + width && at.1 >= y && at.1 < y + height);
        let body = origin.at(0.0, 41.0, DESIGN.0, DESIGN.1 - 41.0);
        // The right button down (slot 29) selects the same way; its release on the window opens the menu (slot 30).
        if live && !on_child && body.check().dont_mark().run(layout) {
            self.skill_left.mouse.set(at);
            self.skill_right.mouse.set(at);
            layout.register_click_handler(MouseButton::Left, &self.skill_left);
            layout.register_click_handler(MouseButton::Right, &self.skill_right);
            set_release(Release::Skill);
        }
        if live && range > 0 && origin.at(0.0, TITLE, DESIGN.0, DESIGN.1 - TITLE).check().dont_mark().run(layout) {
            layout.register_scroll_handler(&self.skill_wheel);
        }

        texture_button(layout, origin, "guild_use", (46.0, 293.0, 42.0, 20.0), active(&self.skill_use, live));
        texture_button(layout, origin, "guild_close", (92.0, 293.0, 42.0, 20.0), active(&self.skill_close, live));
        // "SkillPoint : %d" is the exe's own string (0xD2592C), at (w - 100, h - 20); its ink top in the capture
        // social-36-guild-tab-skill.png is window y 299.
        black(layout, origin, 300.0, 299.0, &format!("SkillPoint : {}", guild.skill_point));
    }

    fn expel_list(&self, layout: &mut WindowLayout<'_, ClientState>, origin: Origin, guild: &GuildState) {
        const ROW: f32 = 19.0;
        let top = 45.0;
        for x in EXPEL_COLUMNS {
            line(layout, origin, (x, top, 1.0, ROW * 12.0));
        }
        for index in 0..=12 {
            line(layout, origin, (4.0, top + ROW * index as f32, 377.0, 1.0));
        }
        let name = &self.texts[18];
        let reason = &self.texts[30];
        black(layout, origin, (4.0 + 87.0) / 2.0 - text_width(name, FONT) / 2.0, top + 7.0, name);
        black(layout, origin, (87.0 + 380.0) / 2.0 - text_width(reason, FONT) / 2.0, top + 7.0, reason);
        for (index, entry) in guild.expelled.iter().take(11).enumerate() {
            let y = top + ROW * (index + 1) as f32;
            black(layout, origin, 8.0, y + 7.0, &entry.name);
            black(layout, origin, 91.0, y + 7.0, &entry.reason);
        }
    }

    fn announcement<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, origin: Origin, guild: &GuildState, live: bool) {
        let t = &self.texts;
        // The two edit boxes (subject +0xB0, body +0xB4) are text boxes of the window over these fields.
        black(layout, origin, 8.0, 70.0, &format!("{}:", t[31]));
        fill(layout, origin.at(50.0, 66.0, 339.0, 14.0), EDIT_FIELD);
        black(layout, origin, 8.0, 90.0, &t[32]);
        fill(layout, origin.at(5.0, 103.0, 384.0, 155.0), EDIT_FIELD);
        let counter = format!("[{}/119]", guild.notice_body_edit.len());
        black(layout, origin, 389.0 - text_width(&counter, FONT), 270.0, &counter);
        // "edit" (button 0x10D, 0x5F95A0) sends the two boxes (0x016E) while master.
        texture_button(layout, origin, "guild_edit", (354.0, 292.0, 42.0, 20.0), active(&self.notice_edit, live));
    }

    /// The combo list window 0x1A over the guild window: one 16 px row per entry; a click on a row picks it, a click
    /// anywhere else in the window closes the list.
    fn combo<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, origin: Origin, guild: &GuildState) {
        let Some(combo) = &guild.combo else { return };
        match combo {
            GuildCombo::Relation { at, .. } => return self.menu(layout, origin, *at, &self.texts[37]),
            GuildCombo::Skill { at } => return self.menu(layout, origin, *at, &self.texts[38]),
            _ => {}
        }
        let (x, y, width, maximum_height, items) = match combo {
            // Emblem list at (w - 0xA3, 0x56), 160 wide, at most 160 high (0x5F7C5E).
            GuildCombo::Emblem(files) => (DESIGN.0 - 163.0, 86.0, 160.0, 160.0, files.clone()),
            // Position list at (89, 110 + 44 row), 150 wide, at most 80 high.
            GuildCombo::Position { row } => (
                89.0,
                110.0 + 44.0 * *row as f32,
                150.0,
                80.0,
                sorted_positions(guild).iter().map(|position| position.name.clone()).collect(),
            ),
            GuildCombo::Relation { .. } | GuildCombo::Skill { .. } => return,
        };
        let visible = items.len().min((maximum_height / COMBO_ROW) as usize).min(COMBO_ROWS);
        let height = COMBO_ROW * visible as f32;
        fill(layout, origin.at(x - 1.0, y - 1.0, width + 2.0, height + 2.0), LINE);
        fill(layout, origin.at(x, y, width, height), Color::WHITE);
        let mut on_row = false;
        for (index, item) in items.iter().take(visible).enumerate() {
            let area = origin.at(x, y + COMBO_ROW * index as f32, width, COMBO_ROW);
            if area.check().run(layout) {
                on_row = true;
                fill(layout, area, COMBO_HOVER);
                layout.register_click_handler(MouseButton::Left, &self.picks[index]);
            }
            text(layout, origin, x + 3.0, y + COMBO_ROW * index as f32 + 2.0, item, Color::BLACK, FONT);
        }
        if !on_row {
            on_click(layout, origin.at(0.0, TITLE, DESIGN.0, DESIGN.1 - TITLE), MouseButton::Left, Some(&self.close_combo));
        }
    }
}

impl Body {
    /// UIMenuWnd 0x12 (OnDraw 0x592470) with one item (MSI 351 of the relation menu, MSI 322 of the skill menu) at the
    /// mouse + 1: one 14 px row, width max(20, label) + 6, white with the sysboxs corners, hover colorchip (6, 2); kept
    /// inside the guild window. A click elsewhere closes it.
    /// Window rectangle (x, y, width) of the 14 px relation menu at t.
    fn menu_rect(&self, at: (f32, f32), label: &str) -> (f32, f32, f32) {
        let width = (text_width(label, FONT).max(20.0) + 6.0).ceil();
        (at.0.min(DESIGN.0 - width), at.1.min(DESIGN.1 - MENU_ROW), width)
    }

    fn menu<'a>(&'a self, layout: &mut WindowLayout<'a, ClientState>, origin: Origin, at: (f32, f32), label: &str) {
        const ROW: f32 = MENU_ROW;
        const HIGHLIGHT: Color = Color::rgb_u8(0x70, 0x9F, 0xED);
        let (x, y, width) = self.menu_rect(at, label);
        fill(layout, origin.at(x, y, width, ROW), Color::WHITE);
        draw(layout, "sysboxs_lu", origin.at(x, y, 7.0, 7.0), ORIGIN);
        draw(layout, "sysboxs_ld", origin.at(x, y + ROW - 7.0, 7.0, 7.0), ORIGIN);
        draw(layout, "sysboxs_ru", origin.at(x + width - 7.0, y, 7.0, 7.0), ORIGIN);
        draw(layout, "sysboxs_rd", origin.at(x + width - 7.0, y + ROW - 7.0, 7.0, 7.0), ORIGIN);
        if origin.at(x, y, width, ROW).check().run(layout) {
            fill(layout, origin.at(x + 3.0, y + 1.0, width - 6.0, ROW - 2.0), HIGHLIGHT);
            layout.register_click_handler(MouseButton::Left, &self.picks[0]);
        } else {
            on_click(layout, origin.at(0.0, TITLE, DESIGN.0, DESIGN.1 - TITLE), MouseButton::Left, Some(&self.close_combo));
        }
        text(layout, origin, x + 3.0, y + 1.0, label, Color::BLACK, FONT);
    }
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
        let guild_path = client_state().guild();
        let guild = state.get(&guild_path);
        let own_path = crate::state::this_entity();
        let own_account = state.try_get(&own_path).map_or(0, |entity| entity.get_common().entity_id.0);

        // An open combo list takes the clicks.
        let live = guild.combo.is_none();
        let mouse = layout.get_mouse_position();
        let at = (
            (mouse.left - origin.area.left) / origin.scale,
            (mouse.top - origin.area.top) / origin.scale + TITLE,
        );
        POINTER.set((at, None));

        // Tabs.
        fill(layout, origin.at(0.0, 17.0, DESIGN.0, 24.0), TAB_SEPARATOR);
        for (index, handler) in self.tabs.iter().enumerate() {
            let x = TAB_WIDTH * index as f32;
            let area = origin.at(x, 18.0, TAB_WIDTH - 2.0, 22.0);
            on_click(layout, area, MouseButton::Left, active(handler, live));
            let selected = guild.tab as usize == index;
            fill(layout, area, if selected { SELECTED_TAB } else { TAB });
            black(layout, origin, x + 4.0, 25.0, &self.texts[12 + index]);
        }
        fill(layout, origin.at(0.0, 40.0, DESIGN.0, 1.0), TAB_SEPARATOR);

        // Button band; the tabs draw their buttons into it.
        line(layout, origin, (0.0, 288.0, DESIGN.0, 1.0));
        fill(layout, origin.at(1.0, 289.0, DESIGN.0 - 2.0, 27.0), BAND);

        match guild.tab {
            0 => self.info(layout, origin, guild, live),
            1 => self.members(layout, origin, guild, own_account, live),
            2 => self.positions(layout, origin, guild),
            3 => self.skills(layout, origin, guild),
            4 => self.expel_list(layout, origin, guild),
            _ => self.announcement(layout, origin, guild, live),
        }
        self.combo(layout, origin, guild);
    }
}

/// A notice edit box over the announcement tab's field (only while that tab shows).
macro_rules! notice_box {
    ($path:expr, $length:literal, $focus:expr, $height:expr, $overflow:expr) => {
        either! {
            selector: ComputedSelector::new_default(|state: &ClientState| client_state().guild().tab().follow_safe(state) == &5),
            on_true: text_box! {
                ghost_text: "",
                state: $path,
                input_handler: DefaultHandler::<_, _, $length>::new($path, |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {}),
                focus_id: $focus,
                foreground_color: Color::BLACK,
                hovered_foreground_color: Color::BLACK,
                focused_foreground_color: Color::BLACK,
                background_color: Color::TRANSPARENT,
                hovered_background_color: Color::TRANSPARENT,
                focused_background_color: Color::TRANSPARENT,
                hide_icon_color: Color::TRANSPARENT,
                hovered_hide_icon_color: Color::TRANSPARENT,
                shadow_color: Color::TRANSPARENT,
                shadow_padding: crate::graphics::ShadowPadding::default(),
                height: selectors::scaled($height),
                font_size: selectors::scaled_font(12.0),
                corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
                horizontal_alignment: HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
                overflow_behavior: $overflow,
            },
            on_false: (),
        }
    };
}

/// The guild window (Alt+G).
pub struct GuildWindow {
    /// [`guild_texts`].
    pub texts: Vec<String>,
}

impl CustomWindow<ClientState> for GuildWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Guild)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct SubjectField;
        struct BodyField;

        let send = |input: GuildInput| Send(InputEvent::Guild(input));
        let tab = |tab: u8| send(GuildInput::SelectTab { tab });
        let body = Body {
            texts: self.texts,
            tabs: [tab(0), tab(1), tab(2), tab(3), tab(4), tab(5)],
            disband: send(GuildInput::Disband),
            emblem_edit: send(GuildInput::EmblemEdit),
            notice_edit: send(GuildInput::NoticeEdit),
            login: send(GuildInput::ToggleLoginSort),
            apply: send(GuildInput::ApplyPositions),
            dropdowns: std::array::from_fn(|row| send(GuildInput::PositionDropdown { row })),
            skill_left: SkillPress {
                mouse: Cell::new((0.0, 0.0)),
                drag: true,
            },
            skill_right: SkillPress {
                mouse: Cell::new((0.0, 0.0)),
                drag: false,
            },
            skill_ups: std::array::from_fn(|row| send(GuildInput::SkillUp { row })),
            skill_use: send(GuildInput::UseSkill),
            skill_close: send(GuildInput::Close { class: WindowClass::Guild }),
            skill_scrolls: [-1, 1, -(SKILL_ROWS as isize - 1), SKILL_ROWS as isize - 1].map(|delta| send(GuildInput::SkillScroll { delta })),
            skill_wheel: SkillWheel,
            picks: std::array::from_fn(|index| send(GuildInput::ComboPick { index })),
            close_combo: send(GuildInput::CloseCombo),
            skill_thumb: ThumbPress { y: Cell::new(0.0) },
        };
        let subject_path = client_state().guild().notice_subject_edit();
        let body_path = client_state().guild().notice_body_edit();
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, body),
                // Subject 60 bytes and body 120 bytes of 0x016E, NUL included.
                at(50.0, 66.0 - TITLE, 339.0, 14.0, notice_box!(subject_path, 59, SubjectField, 14.0, OverflowBehavior::Shrink)),
                at(5.0, 103.0 - TITLE, 384.0, 155.0, notice_box!(body_path, 119, BodyField, 155.0, OverflowBehavior::LineBreak)),
            ),
        };

        // The exe's title strip has no text.
        guild_window!("", Self::window_class(), GUILD_FRAME, DESIGN, true, (elements,))
    }
}

#[cfg(test)]
mod tests {
    use super::{GuildInput, POINTER, Release, pointer_events};

    #[test]
    fn right_release_opens_the_menu_with_a_left_release_in_the_same_frame() {
        // 0x63FED6 sends the right release (slot 30) before the left one (0x63FEEA): the relation menu opens either way.
        POINTER.set(((40.0, 60.0), Some(Release::Relation)));
        let events = pointer_events(true, false, true, false);
        assert!(matches!(events[..], [GuildInput::RelationMenu { at: (40.0, 60.0) }]), "{events:?}");
        POINTER.set(((5.0, 6.0), Some(Release::Skill)));
        assert!(matches!(pointer_events(true, false, true, false)[..], [GuildInput::SkillMenu { at: (5.0, 6.0) }]));
        // No right release, or not over the guild window: nothing.
        assert!(pointer_events(false, false, true, false).is_empty());
        assert!(pointer_events(true, false, false, false).is_empty());
    }
}
