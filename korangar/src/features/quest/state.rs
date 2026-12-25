use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use korangar_interface::element::StateElement;
use rust_state::RustState;

use crate::graphics::Texture;
use crate::loaders::Sprite;
use crate::world::Actions;

/// The scroll bars: the quest list (7x422 at (374, 17)), the detail content and the bars of the text boxes of the
/// detail (0..3 the New Quest boxes, 3 the description; 0xAF6730).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    List,
    Detail,
    Box(usize),
}

/// The NPC view of the detail (0xAC4660 / 0xAC48F0): the sprite, action 0 frame 0 cut to the layers the view shows
/// (positions 0, absolute image numbers), its size at Create (the first layer image, 75x145 without one; this places
/// the view) and its size after OnDraw (the last layer image).
#[derive(Debug)]
pub struct NpcView {
    pub sprite: Arc<Sprite>,
    pub actions: Actions,
    pub create: (f32, f32),
    pub size: (f32, f32),
}

/// One hunting objective of a quest record (`CRenewQuestMgr` record: 8-byte hunt id +0x188, condition flags +0x1A0,
/// mob id +0xD4, levels +0x1AC / +0x1B2, count +0xE0, total +0x180, name +0xE6 (0x33 bytes), 3 at most).
#[derive(Clone, Debug, Default)]
pub struct Objective {
    pub hunt_id: u64,
    pub objective_type: u32,
    pub mob_id: u32,
    pub minimum_level: i16,
    pub maximum_level: i16,
    pub count: u16,
    pub total: u16,
    pub name: String,
    /// 0x91E050(flags, min, max) of this objective (the record's values never change, so it is made once).
    pub condition: String,
}

/// One quest the server sent (record of 0x920100).
#[derive(Clone, Debug, Default)]
pub struct QuestRecord {
    pub quest_id: u32,
    /// `+0x0`: shown (the eye of the row, 0x02B6 / 0x02B7).
    pub active: bool,
    /// `+0xB4`: shown in the small quest window (the check of the row).
    pub simple_view: bool,
    /// `+0xC4..0xCC`: the deadline as localtime year, month, day, hour, minute (0x7B5F3C).
    pub deadline: Option<[i32; 5]>,
    pub objectives: Vec<Objective>,
}

/// Everything the quest windows show (`CRenewQuestMgr` 0x115C1C8 and the fields of `UIRenewQuestWnd`).
#[derive(Default, RustState, StateElement)]
pub struct QuestState {
    /// The quest map (+4), ordered by id like the exe's map.
    #[hidden_element]
    pub quests: BTreeMap<u32, QuestRecord>,
    /// The recommended map (+0xC): id -> shown (byte 0, the eye of a New Quests row).
    #[hidden_element]
    pub recommended: BTreeMap<u32, bool>,
    /// `+0x110`: 0 Active, 1 New Quests, 2 Pending, 3 Cooldown.
    #[hidden_element]
    pub tab: usize,
    /// `+0x114`: first visible row.
    #[hidden_element]
    pub scroll: usize,
    /// `+0x118`: the selected row (index into the list of the tab).
    #[hidden_element]
    pub selected: usize,
    /// The row under the pressed left button (bg_questList_press, drawn 1 px lower).
    #[hidden_element]
    pub pressed: Option<usize>,
    /// "Show Quest" (id 0xCD) unchecked: the small quest window `UIQuestDisplay` is hidden (shown by default).
    pub tracker_hidden: bool,
    /// The quest of the detail window and whether it is a recommended one (0xAC6F80).
    #[hidden_element]
    pub detail: Option<(u32, bool)>,
    /// Scroll offset of the detail content in pixels.
    #[hidden_element]
    pub detail_scroll: usize,
    /// The positions [+0x7C] of the text box bars ([`Bar::Box`]).
    #[hidden_element]
    pub box_scroll: [usize; 4],
    /// The quest of the open right-click menu of the small quest window (`+0x80`).
    #[hidden_element]
    pub menu_quest: Option<u32>,
    /// The save files were read (once, at the first quest packet).
    #[hidden_element]
    pub saves_loaded: bool,
    /// Ids of `SaveData\OngoingSimpleViewList.lua` (start hidden from the small window).
    #[hidden_element]
    pub hidden_simple: Vec<u32>,
    /// The textures of the windows (`renew_questui`, quest icons, reward item icons) by short name.
    #[hidden_element]
    pub art: HashMap<String, Arc<Texture>>,
    /// The NPC sprite of the detail window (`npc\<NpcSpr>`).
    #[hidden_element]
    pub npc: Option<NpcView>,
    /// The held thumb: which bar, the press y and the rows already applied (UIScrollBar 0x55E220 / 0x55FAB0).
    #[hidden_element]
    pub thumb: Option<(Bar, f32, isize)>,
    /// Names of the reward items of the detail quest (0x92D620 +4).
    #[hidden_element]
    pub reward_names: Vec<String>,
    /// The release button under the pressed left button (UIButton: it fires on the release over it).
    #[hidden_element]
    pub held: Option<super::QuestInput>,
    /// The last link of a text box or NPC view that fired: tag and INFO (msg 0x62, 0xAF7190).
    #[hidden_element]
    pub link: Option<(String, String)>,
    /// The tipbox window 0x13B.
    #[hidden_element]
    pub tipbox: super::tipbox::TipboxState,
}
