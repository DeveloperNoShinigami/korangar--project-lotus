//! Input events of the quest windows (`UIRenewQuestWnd` SendMsg 0xAC87B0, LBtnDown 0xAC7DC0, wheel 0xAC7EE0; detail
//! 0xAC6F80; `UIQuestDisplay` RBtnUp 0xA696F0; `UINotifyQuestWnd` button 0xB8).

use std::sync::atomic::{AtomicBool, Ordering};

use super::data::{self, save_list_text};
use super::network::{RECOMMENDED_FILE, SIMPLE_VIEW_FILE, quest_event};
use super::state::Bar;
use super::windows::{DETAIL_SIZE, QUEST_SIZE, QuestDetailWindow, QuestDisplayWindow, QuestWindow, TRACKER_SIZE};
use super::{QuestStatePathExt, ROWS, TABS, tab_lists, thumb_rows};
use crate::Client;
use crate::features::party::windows::PartyMenuWindow;
use crate::graphics::ScreenPosition;
use crate::input::InputEvent;
use crate::interface::skin::selectors;
use crate::interface::windows::{ErrorWindow, WindowClass};
use crate::loaders::ImageType;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{ItemName, ItemNameKey, ItemResource, ItemResourceKey};

/// Height of the detail content view (0xAC6B20: 342x322 at (0, 62)).
pub const DETAIL_VIEW: f32 = 322.0;

/// An event triggered by the user through the quest windows (`InputEvent::Quest`).
#[derive(Clone, Debug, PartialEq)]
pub enum QuestInput {
    /// Alt+U (hotkey.lub QUESTWND_ONOFF) and the Basic Info quest icon: open or close the quest window.
    Toggle,
    /// The new quest button (0x5A24A0) and `kg_quest open`: MakeWindow 0x141.
    Open,
    /// btn_close (id 0xC1) of the quest window; its destructor 0xAC73B0 closes the detail window.
    Close,
    /// Tab (msg 0x16).
    Tab(usize),
    /// Left button down on visible row `row` (0xAC7DC0): press, select and show its detail.
    Press(usize),
    /// The left button is up (the pressed row art goes back).
    Release,
    /// The check button of visible row `row` (0x920B90, `OngoingSimpleViewList`).
    Check(usize),
    /// The eye button of visible row `row` (0x02B6, or the New Quests byte + `RecommendedActiveList`).
    Lock(usize),
    /// "Show Quest" (id 0xCD).
    ShowTracker,
    /// Scroll a bar by `delta` rows (detail: pixels).
    Scroll { bar: Bar, delta: isize },
    /// Left button down on a thumb at window y `y`.
    Thumb { bar: Bar, y: f32 },
    /// The mouse at window y `y` with a thumb held.
    ThumbMove { y: f32 },
    ThumbEnd,
    /// The detail window of a quest (0x142 + 0xAC6F80).
    Detail { quest_id: u32, recommended: bool },
    /// btn_close (id 0xC1) of the detail window.
    DetailClose,
    /// Right button release on a quest of the small quest window at screen point (`left`, `top`).
    TrackerMenu { quest_id: u32, left: f32, top: f32 },
    /// "Quest information" (MSI 1622, menu msg 0x31).
    MenuInfo,
    /// "Delete" (MSI 351, menu msg 0x30).
    MenuDelete,
    /// The left button went down on a release button (UIButton): it fires when the button goes up over it.
    Hold(Box<QuestInput>),
    /// The left button went up.
    Unhold,
    /// A link of a text box (msg 0x62, 0xAF7190): tag and INFO.
    Link { tag: String, info: String },
    /// The NPC view (+0x70, 0xAC4A80): navigation to NpcNavi, NpcPosX/Y.
    NpcNavi,
    /// 0x02B6: show or hide a quest (the eye of a row, "Delete" of the small window, `kg_quest active|inactive`).
    SetActive { quest_id: u32, active: bool },
    /// An event of the tipbox window 0x13B.
    Tipbox(super::tipbox::TipboxInput),
}

/// [0xEBB7A8] (.data, 1 at start): the first New Quests tab shows a New Quest's detail once (0xAC89B9, cleared at
/// 0xAC8BE2).
static AUTO_DETAIL: AtomicBool = AtomicBool::new(true);

/// The New Quests tab has not shown its first detail yet.
#[cfg(feature = "mcp")]
pub fn auto_detail_pending() -> bool {
    AUTO_DETAIL.load(Ordering::Relaxed)
}

/// C `atoi` of an id: leading spaces, then digits up to the first other character (0 without digits).
pub(crate) fn atoi(text: &str) -> u32 {
    let text = text.trim_start();
    let end = text.find(|character: char| !character.is_ascii_digit()).unwrap_or(text.len());
    text[..end].parse().unwrap_or(0)
}

/// The address a URL link opens: field 0 when it is an http:// or https:// address (coordinator ruling; the exe hands
/// any field 0 to ShellExecuteA "open", 0xAF71FE).
pub(crate) fn web_address(field: &str) -> Option<&str> {
    let lower = field.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")).then_some(field)
}

/// Debug / MCP only (`kg_quest url_hook`): while armed, the addresses a URL link opens are recorded here instead of
/// going to the OS (so a test proves the open without starting a browser). Never armed in play.
#[cfg(feature = "mcp")]
pub(crate) static URL_HOOK: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);

/// Opens `url` with the OS's handler for web addresses (ShellExecuteA "open").
pub(crate) fn open_web_address(url: &str) {
    #[cfg(feature = "mcp")]
    if let Some(opens) = URL_HOOK.lock().unwrap().as_mut() {
        opens.push(url.to_owned());
        return;
    }
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

impl Client {
    /// 0x7F53D0 mode 6 (QUEST link): MakeWindow 0x141, then its msg 0x17 with the quest id (0xAC8C02): id 0 rebuilds the
    /// lists and selects row 0 (0xAC8C78 -> 0xAC84C0(0, 0): [+0x118] = 0); else the first of the lists Active, New
    /// Quests, Pending holding the id gets the tab (msg 0x16), 0xAC84C0(0, id) selects it ([+0x118] = its index, index
    /// 9 or more scrolls to index - 8) and MakeWindow 0x142 + 0xAC6F80(list[tab][selected], tab == 1) shows it; none
    /// opens "not found quest info" (0xD768A8, title "Message" 0xCFD700).
    pub(crate) fn quest_open_id(&mut self, quest_id: u32) {
        self.quest_open_window();
        if quest_id == 0 {
            self.client_state.follow_mut(client_state().quest()).selected = 0;
            return;
        }
        let lists = self.quest_lists();
        let Some(tab) = (0..3).find(|tab| lists[*tab].iter().any(|(id, _)| *id == quest_id)) else {
            self.interface.open_window(ErrorWindow::new("not found quest info".to_owned()));
            return;
        };
        self.handle_quest_input(QuestInput::Tab(tab));
        let index = lists[tab].iter().position(|(id, _)| *id == quest_id).unwrap_or_default();
        let quest = self.client_state.follow_mut(client_state().quest());
        quest.selected = index;
        if index >= 9 {
            quest.scroll = index - 8;
        }
        self.quest_show_detail(quest_id, tab == 1);
    }

    /// The lists of the four tabs.
    pub(crate) fn quest_lists(&self) -> [Vec<(u32, bool)>; TABS] {
        let texts = data::texts(&self.game_file_loader);
        tab_lists(self.client_state.follow(client_state().quest()), |id| {
            texts.ongoing.get(&id).is_some_and(|info| info.cool_time)
        })
    }

    /// The quest of visible row `row` of the current tab (ids 0x17D + row: list[tab][scroll + row]).
    fn quest_row(&self, row: usize) -> Option<(u32, bool)> {
        let quest = self.client_state.follow(client_state().quest());
        self.quest_lists()[quest.tab].get(quest.scroll + row).copied()
    }

    /// One texture of the windows by short name (`art` of the state).
    fn quest_texture(&mut self, key: &str, path: &str) {
        if self.client_state.follow(client_state().quest().art()).contains_key(key) {
            return;
        }
        if let Ok(texture) = self.texture_loader.get_or_load(path, ImageType::Color) {
            self.client_state.follow_mut(client_state().quest().art()).insert(key.to_owned(), texture);
        }
    }

    /// The textures of `renew_questui`, the English tab backgrounds and the icons of every listed quest.
    pub(super) fn quest_load_art(&mut self) {
        const FIXED: &[&str] = &[
            "bg_questlist", "bg_questlist_check", "bg_questlist_press", "bg_questsub", "bg_questsub2", "bg_quest01", "bg_quest02",
            "bt_check_on", "bt_check_off", "bt_lock", "bt_lock_open", "bt_scrollbar_arrow_upper", "bt_scrollbar_arrow_down",
            "bt_scrollbar_up", "bt_scrollbar_down", "checkbox_on", "checkbox_off", "img_line", "img_poring", "img_questiocn", "ico_nq",
        ];
        for name in FIXED {
            self.quest_texture(name, &format!("유저인터페이스\\renew_questui\\{name}.bmp"));
        }
        for tab in 1..=TABS {
            self.quest_texture(&format!("bg_quest{tab}"), &format!("유저인터페이스\\w3_quest\\bg_quest{tab}.bmp"));
        }
        for name in ["quest_off", "quest_on"] {
            self.quest_texture(name, &format!("유저인터페이스\\basic_interface\\{name}.bmp"));
        }
        let texts = data::texts(&self.game_file_loader);
        let icons: Vec<String> = self
            .quest_lists()
            .iter()
            .flatten()
            .filter_map(|(id, recommended)| match recommended {
                true => texts.recommended.get(id).map(|info| info.icon.clone()),
                false => texts.ongoing.get(id).map(|info| info.icon.clone()),
            })
            .filter(|icon| !icon.is_empty())
            .collect();
        for icon in icons {
            let key = icon.to_lowercase();
            self.quest_texture(&key, &format!("유저인터페이스\\renew_questui\\{icon}"));
        }
    }

    /// The quest window (MakeWindow 0x141: centred, destroys the new quest button).
    fn quest_open_window(&mut self) {
        self.interface.close_window_with_class(WindowClass::QuestNotify);
        if self.interface.is_window_with_class_open(WindowClass::Quest) {
            return;
        }
        self.quest_load_saves();
        self.quest_load_art();
        let (width, height) = self.quest_screen();
        let window = QuestWindow {
            title: self.msg_text(3400),
            show_quest: self.msg_text(2019),
            tooltips: [self.msg_text(3407), self.msg_text(3408), self.msg_text(3409)],
        };
        // the window is drawn at it times its design size (smaller than the design on a screen it does not fit)
        // (at interface scaling 1 the window is placed by its design size as before)
        let fit = if self.interface_factor() == 1.0 { 1.0 } else { selectors::fit(self.client_state.follow(client_state()), QUEST_SIZE) };
        self.interface.open_window_at(window, ScreenPosition {
            left: ((width - QUEST_SIZE.0 * fit) / 2.0).floor(),
            top: ((height - QUEST_SIZE.1 * fit) / 2.0).floor(),
        });
    }

    fn quest_close_window(&mut self) {
        self.interface.close_window_with_class(WindowClass::Quest);
        self.interface.close_window_with_class(WindowClass::QuestDetail);
        let quest = self.client_state.follow_mut(client_state().quest());
        quest.detail = None;
        quest.pressed = None;
        quest.thumb = None;
    }

    /// The small quest window (MakeWindow 0xCC, 0x63540F: 250x400 at (W - 320, 150)).
    pub(super) fn quest_open_tracker(&mut self) {
        if self.interface.is_window_with_class_open(WindowClass::QuestDisplay) {
            return;
        }
        let (width, _) = self.quest_screen();
        let _ = TRACKER_SIZE;
        let window = QuestDisplayWindow { complete: self.msg_text(2030) };
        self.interface.open_window_at(window, ScreenPosition { left: width - 320.0, top: 150.0 });
    }

    /// 0xAC6F80: the detail of a quest; a quest without data opens "Not found Quest Info = %lu".
    fn quest_show_detail(&mut self, quest_id: u32, recommended: bool) {
        let texts = data::texts(&self.game_file_loader);
        let known = match recommended {
            true => texts.recommended.contains_key(&quest_id),
            false => self.client_state.follow(client_state().quest().quests()).contains_key(&quest_id),
        };
        if !known {
            self.interface.open_window(ErrorWindow::new(format!("Not found Quest Info = {quest_id}")));
            return;
        }
        // The NPC view and the reward icons of this quest.
        let (sprite, items, background) = match recommended {
            true => {
                let info = &texts.recommended[&quest_id];
                (info.npc_sprite.clone(), Vec::new(), info.background.clone())
            }
            false => texts
                .ongoing
                .get(&quest_id)
                .map(|info| (info.npc_sprite.clone(), info.reward_items.clone(), String::new()))
                .unwrap_or_default(),
        };
        let npc = (!sprite.is_empty())
            .then(|| {
                let sprite_file = self.sprite_loader.get_or_load(&format!("npc\\{sprite}.spr")).ok()?;
                let action_file = self.action_loader.get_or_load(&format!("npc\\{sprite}.act")).ok()?;
                Some(super::windows::npc_view_of(sprite_file, &action_file))
            })
            .flatten();
        if !background.is_empty() {
            self.quest_texture(&background.to_lowercase(), &format!("유저인터페이스\\renew_questui\\{background}"));
        }
        let mut names = Vec::new();
        for (item_id, _) in &items {
            let key = ItemResourceKey { item_id: ragnarok_packets::ItemId(*item_id), is_identified: true };
            let resource = self.library.get::<ItemResource>(key).to_string();
            self.quest_texture(&format!("item:{item_id}"), &format!("유저인터페이스\\item\\{resource}.bmp"));
            let name_key = ItemNameKey { item_id: ragnarok_packets::ItemId(*item_id), is_identified: true };
            names.push(self.library.get::<ItemName>(name_key).to_string());
        }
        let quest = self.client_state.follow_mut(client_state().quest());
        quest.detail = Some((quest_id, recommended));
        quest.detail_scroll = 0;
        quest.box_scroll = [0; 4];
        quest.npc = npc;
        quest.reward_names = names;
        // MakeWindow 0x142 keeps an open detail window where it is and only sets its quest.
        if self.interface.is_window_with_class_open(WindowClass::QuestDetail) {
            quest_event!(self, "quest_detail", ({ "quest_id": quest_id, "recommended": recommended }));
            return;
        }
        let at = self
            .interface
            .windows_info()
            .into_iter()
            .find(|(class, ..)| *class == Some(WindowClass::Quest))
            .map(|(_, _, area)| ScreenPosition { left: area.left + area.width, top: area.top })
            .unwrap_or_else(|| {
                let (width, height) = self.quest_screen();
                ScreenPosition {
                    left: ((width - DETAIL_SIZE.0) / 2.0).floor(),
                    top: ((height - DETAIL_SIZE.1) / 2.0).floor(),
                }
            });
        let labels = (3400..=3406).map(|id| self.msg_text(id)).collect();
        let window = QuestDetailWindow {
            labels,
            deadline: self.msg_text(2195),
            complete: self.msg_text(2030),
            each: self.msg_text(182),
        };
        self.interface.open_window_at(window, at);
        quest_event!(self, "quest_detail", ({ "quest_id": quest_id, "recommended": recommended }));
    }

    /// Writes `OngoingSimpleViewList` (0x921130): the quests hidden from the small window.
    fn quest_save_simple_view(&self) {
        let quest = self.client_state.follow(client_state().quest());
        let ids: Vec<u32> = quest.quests.values().filter(|record| !record.simple_view).map(|record| record.quest_id).collect();
        let _ = std::fs::create_dir_all("client/SaveData")
            .and_then(|_| std::fs::write(SIMPLE_VIEW_FILE, save_list_text("OngoingSimpleViewList", &ids)));
    }

    /// Writes `RecommendedActiveList` (0x921540): the hidden New Quests.
    fn quest_save_recommended(&self) {
        let quest = self.client_state.follow(client_state().quest());
        let ids: Vec<u32> = quest.recommended.iter().filter(|(_, shown)| !**shown).map(|(id, _)| *id).collect();
        let _ = std::fs::create_dir_all("client/SaveData")
            .and_then(|_| std::fs::write(RECOMMENDED_FILE, save_list_text("RecommendedActiveList", &ids)));
    }

    /// Rows and visible rows of a bar.
    fn quest_bar(&self, bar: Bar) -> (usize, usize) {
        let quest = self.client_state.follow(client_state().quest());
        match bar {
            Bar::List => (self.quest_lists()[quest.tab].len(), ROWS),
            Bar::Detail => (super::windows::detail_height().ceil() as usize, DETAIL_VIEW as usize),
            // 0xAF6FC0: range content - h; the description (3) is sized to its content.
            Bar::Box(index) => {
                let (content, height) = super::windows::box_extent(index);
                (content.ceil() as usize, height as usize)
            }
        }
    }

    /// The position of a bar.
    fn quest_bar_position(&self, bar: Bar) -> usize {
        let quest = self.client_state.follow(client_state().quest());
        match bar {
            Bar::List => quest.scroll,
            Bar::Detail => quest.detail_scroll,
            Bar::Box(index) => quest.box_scroll.get(index).copied().unwrap_or_default(),
        }
    }

    fn quest_scroll_to(&mut self, bar: Bar, position: isize) {
        let (total, visible) = self.quest_bar(bar);
        let position = position.clamp(0, total.saturating_sub(visible) as isize) as usize;
        let quest = self.client_state.follow_mut(client_state().quest());
        match bar {
            Bar::List => quest.scroll = position,
            Bar::Detail => quest.detail_scroll = position,
            Bar::Box(index) => {
                if let Some(scroll) = quest.box_scroll.get_mut(index) {
                    *scroll = position;
                }
            }
        }
    }

    /// Handles one `InputEvent::Quest`.
    pub(crate) fn handle_quest_input(&mut self, event: QuestInput) {
        match event {
            QuestInput::Toggle => match self.interface.is_window_with_class_open(WindowClass::Quest) {
                true => self.quest_close_window(),
                false => self.quest_open_window(),
            },
            QuestInput::Open => self.quest_open_window(),
            QuestInput::Close => self.quest_close_window(),
            QuestInput::Tab(tab) => {
                // Msg 0x16 (0xAC8977): the current tab does nothing (`cmp [edi+0x110], ebx; je 0xAC8C92`); another one is
                // clamped and resets the selection [+0x118] and the scroll [+0x114].
                if tab == *self.client_state.follow(client_state().quest().tab()) {
                    return;
                }
                let quest = self.client_state.follow_mut(client_state().quest());
                quest.tab = tab.min(TABS - 1);
                quest.selected = 0;
                quest.scroll = 0;
                quest_event!(self, "quest_tab", ({ "tab": tab.min(TABS - 1) }));
                // 0xAC8977: the first New Quests tab shows the first New Quest with byte 0 == 0, else the first one.
                if quest.tab == 1 && AUTO_DETAIL.swap(false, Ordering::Relaxed) {
                    let list = &self.quest_lists()[1];
                    let shown = &self.client_state.follow(client_state().quest().recommended());
                    let first = list.iter().find(|(id, _)| shown.get(id) == Some(&false)).or(list.first()).copied();
                    if let Some((quest_id, recommended)) = first {
                        self.quest_show_detail(quest_id, recommended);
                    }
                }
            }
            QuestInput::Press(row) => {
                let Some((quest_id, recommended)) = self.quest_row(row) else { return };
                let quest = self.client_state.follow_mut(client_state().quest());
                quest.pressed = Some(row);
                quest.selected = quest.scroll + row;
                self.quest_show_detail(quest_id, recommended);
            }
            QuestInput::Release => self.client_state.follow_mut(client_state().quest()).pressed = None,
            QuestInput::Check(row) => {
                let tab = *self.client_state.follow(client_state().quest().tab());
                let Some((quest_id, false)) = self.quest_row(row) else { return };
                if tab == 1 || tab == 3 {
                    return;
                }
                let quests = self.client_state.follow_mut(client_state().quest().quests());
                let Some(record) = quests.get_mut(&quest_id) else { return };
                record.simple_view = !record.simple_view;
                #[cfg_attr(not(feature = "mcp"), allow(unused_variables))] let shown = record.simple_view;
                self.quest_save_simple_view();
                quest_event!(self, "quest_simple_view", ({ "quest_id": quest_id, "shown": shown }));
            }
            QuestInput::Lock(row) => {
                let tab = *self.client_state.follow(client_state().quest().tab());
                let Some((quest_id, recommended)) = self.quest_row(row) else { return };
                match (tab, recommended) {
                    (1, true) => {
                        let recommended = self.client_state.follow_mut(client_state().quest().recommended());
                        let Some(shown) = recommended.get_mut(&quest_id) else { return };
                        *shown = !*shown;
                        #[cfg_attr(not(feature = "mcp"), allow(unused_variables))] let shown = *shown;
                        self.quest_save_recommended();
                        quest_event!(self, "quest_recommended", ({ "quest_id": quest_id, "shown": shown }));
                    }
                    (0 | 2, false) => {
                        let active = self.client_state.follow(client_state().quest().quests()).get(&quest_id).is_some_and(|record| record.active);
                        self.handle_quest_input(QuestInput::SetActive { quest_id, active: !active });
                    }
                    _ => {}
                }
            }
            QuestInput::ShowTracker => {
                let quest = self.client_state.follow_mut(client_state().quest());
                quest.tracker_hidden = !quest.tracker_hidden;
                match quest.tracker_hidden {
                    true => self.interface.close_window_with_class(WindowClass::QuestDisplay),
                    false => self.quest_open_tracker(),
                }
            }
            QuestInput::Scroll { bar, delta } => self.quest_scroll_to(bar, self.quest_bar_position(bar) as isize + delta),
            QuestInput::Thumb { bar, y } => self.client_state.follow_mut(client_state().quest()).thumb = Some((bar, y, 0)),
            QuestInput::ThumbMove { y } => {
                let Some((bar, grab, applied)) = *self.client_state.follow(client_state().quest().thumb()) else { return };
                let (total, visible) = self.quest_bar(bar);
                let moved = y.floor() as i32 - grab.floor() as i32;
                let target = match bar {
                    Bar::List => thumb_rows(moved, super::windows::LIST_BAR.3, visible, total),
                    Bar::Detail => thumb_rows(moved, DETAIL_VIEW, visible, total),
                    Bar::Box(index) => {
                        let (content, height) = super::windows::box_extent(index);
                        super::windows::box_thumb_moved(moved, height, content)
                    }
                };
                if target == applied {
                    return;
                }
                let old = self.quest_bar_position(bar) as isize;
                self.quest_scroll_to(bar, old + target - applied);
                let new = self.quest_bar_position(bar) as isize;
                self.client_state.follow_mut(client_state().quest()).thumb = Some((bar, grab, applied + new - old));
            }
            QuestInput::ThumbEnd => self.client_state.follow_mut(client_state().quest()).thumb = None,
            QuestInput::Detail { quest_id, recommended } => self.quest_show_detail(quest_id, recommended),
            QuestInput::DetailClose => {
                self.interface.close_window_with_class(WindowClass::QuestDetail);
                self.client_state.follow_mut(client_state().quest()).detail = None;
            }
            QuestInput::TrackerMenu { quest_id, left, top } => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                self.client_state.follow_mut(client_state().quest()).menu_quest = Some(quest_id);
                let items = vec![
                    (self.msg_text(1622), InputEvent::Quest(QuestInput::MenuInfo)),
                    (self.msg_text(351), InputEvent::Quest(QuestInput::MenuDelete)),
                ];
                self.interface.open_window_at(PartyMenuWindow { items }, ScreenPosition { left, top });
            }
            QuestInput::MenuInfo => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                if let Some(quest_id) = self.client_state.follow_mut(client_state().quest()).menu_quest.take() {
                    self.quest_show_detail(quest_id, false);
                }
            }
            QuestInput::MenuDelete => {
                self.interface.close_window_with_class(WindowClass::PartyMenu);
                let Some(quest_id) = self.client_state.follow_mut(client_state().quest()).menu_quest.take() else { return };
                // 0xA696F0 msg 0x30: 0x02B6 with (active == 0).
                let active = self.client_state.follow(client_state().quest().quests()).get(&quest_id).is_some_and(|record| record.active);
                self.handle_quest_input(QuestInput::SetActive { quest_id, active: !active });
            }
            QuestInput::SetActive { quest_id, active } => {
                let _ = self.networking_system.quest_set_active(quest_id, active);
                quest_event!(self, "quest_set_active", ({ "quest_id": quest_id, "active": active }));
            }
            QuestInput::Hold(event) => self.client_state.follow_mut(client_state().quest()).held = Some(*event),
            QuestInput::Unhold => self.client_state.follow_mut(client_state().quest()).held = None,
            QuestInput::Link { tag, info } => {
                // Msg 0x62 (0xAF7190, tag - 0x1AD through 0xAF75E4 / 0xAF75CC), INFO split at ",":
                // - ITEM (0xAF727A): name = field 0, id = atoi(field 1) (0x5501E0) to window 0xC msg 0x18, which shows
                //   the item atoi(name) (0x59E740 case 0x59E9F3): the item of field 0;
                // - NAVI (0xAF7378 -> 0xAF69A0 -> 0x685BE0, "$$DB " mob form 0x686020): the minimap's navigation;
                // - TIPBOX (0xAF73FE): MakeWindow 0x13B + 0x5783A0(atoi(INFO));
                // - QUEST (0xAF7383): 0x7F53D0(6, atoi(INFO)): MakeWindow 0x141, msg 0x17 with the id;
                // - URL (0xAF71FE): ShellExecuteA "open" field 0 (only http:// and https:// addresses, coordinator
                //   ruling).
                let field = |index: usize| info.split(',').nth(index).unwrap_or_default().trim().to_owned();
                match tag.as_str() {
                    "ITEM" => {
                        if let Ok(item_id) = field(0).parse::<u32>() {
                            self.items_open_info_window(ragnarok_packets::ItemId(item_id), true);
                        }
                    }
                    // 0xAF69A0 (wired at staging): map, x, y; three fields or fewer -> 0x685BE0(map, 2, 5, 0, x, y,
                    // 0x3EA); else type, flag (-222: 0x686020("$$DB " + map, type, 0)), hide = (field 5 == 0), mob.
                    "NAVI" => {
                        use crate::features::minimap::NavigationTarget;
                        use crate::features::minimap::navi_list::atoi as signed;

                        let number = |index: usize| signed(&field(index));
                        let (map, x, y) = (field(0), number(1) as u16, number(2) as u16);
                        let target = match info.split(',').count() > 3 {
                            false => Some(NavigationTarget {
                                kind: 2,
                                flags: 5,
                                hide_window: 0,
                                map_name: map,
                                x,
                                y,
                                monster_id: 0x3EA,
                            }),
                            // 0x686020(text, kind, 0): kind > 4 rejected, kind -> +0x1260 ([0x111F158], the combo the search
                            // groups by), the search, then hide 0 opens / raises window 0xCB like the world map click.
                            true if number(4) == -222 => {
                                let kind = number(3);
                                if (0..=4).contains(&kind) {
                                    let navi = &mut self.client_state.follow_mut(client_state().minimap()).navi;
                                    navi.combo = kind as usize;
                                    navi.minimized = false;
                                    self.navi_run_search(&format!("$$DB {map}"));
                                    match self.interface.is_window_with_class_open(WindowClass::Navigation) {
                                        true => self.handle_navi_input(crate::features::minimap::NaviInput::Maximize),
                                        false => self.navigation_open_window(),
                                    }
                                }
                                None
                            }
                            true => Some(NavigationTarget {
                                kind: number(3) as u8,
                                flags: crate::features::minimap::navigation::route_options(number(4).clamp(0, 255) as u8),
                                hide_window: u8::from(number(5) == 0),
                                map_name: map,
                                x,
                                y,
                                monster_id: number(6) as u16,
                            }),
                        };
                        if let Some(target) = target {
                            self.navigation_start(target);
                        }
                    }
                    "TIPBOX" => self.tipbox_open(atoi(&info)),
                    "QUEST" => self.quest_open_id(atoi(&info)),
                    "URL" => {
                        if let Some(url) = web_address(&field(0)) {
                            open_web_address(url);
                        }
                    }
                    _ => {}
                }
                quest_event!(self, "quest_link", ({ "tag": tag, "info": info }));
                self.client_state.follow_mut(client_state().quest()).link = Some((tag, info));
            }
            QuestInput::Tipbox(input) => self.handle_tipbox_input(input),
            QuestInput::NpcNavi => {
                // 0xAC4A80: with NpcNavi (SetNavi 0xAC4B30) 0x685BE0(NpcNavi, 0, 5, 0, NpcPosX, NpcPosY, 0x3EA).
                let texts = data::texts(&self.game_file_loader);
                let Some((quest_id, recommended)) = *self.client_state.follow(client_state().quest().detail()) else { return };
                let navi = match recommended {
                    true => texts.recommended.get(&quest_id).map(|info| (info.npc_navi.clone(), info.npc_x, info.npc_y)),
                    false => texts.ongoing.get(&quest_id).map(|info| (info.npc_navi.clone(), info.npc_x, info.npc_y)),
                };
                let Some((map, x, y)) = navi.filter(|(map, ..)| !map.is_empty()) else { return };
                let info = format!("{map},{x},{y}");
                quest_event!(self, "quest_link", ({ "tag": "NPC", "info": info }));
                self.client_state.follow_mut(client_state().quest()).link = Some(("NPC".to_owned(), info));
                // Wired at staging: the minimap's navigation (w3-r25-minimap).
                self.navigation_start(crate::features::minimap::NavigationTarget {
                    kind: 0,
                    flags: 5,
                    hide_window: 0,
                    map_name: map,
                    x: x as u16,
                    y: y as u16,
                    monster_id: 0x3EA,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{atoi, web_address};

    #[test]
    fn link_fields() {
        // TIPBOX / QUEST ids: C atoi of the INFO field (0xAF73FE / 0xAF7383).
        assert_eq!(atoi(" 12abc"), 12);
        assert_eq!(atoi("x1"), 0);
        assert_eq!(atoi(""), 0);
        // URL: only http:// and https:// open (coordinator ruling on 0xAF71FE).
        assert_eq!(web_address("HTTPS://ro.gnjoy.com"), Some("HTTPS://ro.gnjoy.com"));
        assert_eq!(web_address("http://a"), Some("http://a"));
        assert_eq!(web_address("file:///C:/Windows/notepad.exe"), None);
        assert_eq!(web_address("notepad.exe"), None);
    }
}