//! Original UI skin layer: art-drawn windows and components that replace the flat look of the menus.
//!
//! * [`assets`]: the skin descriptor (`original.ron`) and its textures (`SkinAssets`).
//! * [`frame`]: window frame recipes (`WindowFrame::Custom`), called through the `Application` hooks.
//! * [`components`]: `skin_button!`, `skin_image!`, `skin_text!`, `skin_gauge!`, `skin_tabs!`, `skin_scroll!`,
//!   `skin_checkbox!`, `skin_slot_grid!` (macros in `korangar/components`).
//! * [`strings`]: the localization bridge for strings drawn by the skin.
//! * [`selectors`]: selectors that switch windows between the skin and the flat look and apply the skin scale.

use std::cell::Cell;
use std::sync::OnceLock;

use crate::loaders::TextureLoader;

/// A text box with the colours of the baked field art: dark text over nothing, so the field art of the window shows
/// through. Placed with `at(..)` over the art (`state`, `input_handler`, `focus_id`, `hidable`).
macro_rules! skin_text_box {
    ($state:expr, $handler:expr, $focus:expr, $hidable:expr, $ghost:expr $(,)?) => {
        text_box! {
            ghost_text: $ghost,
            state: $state,
            input_handler: $handler,
            focus_id: $focus,
            hidable: $hidable,
            foreground_color: crate::graphics::Color::BLACK,
            hovered_foreground_color: crate::graphics::Color::BLACK,
            focused_foreground_color: crate::graphics::Color::BLACK,
            background_color: crate::graphics::Color::TRANSPARENT,
            hovered_background_color: crate::graphics::Color::TRANSPARENT,
            focused_background_color: crate::graphics::Color::TRANSPARENT,
            hide_icon_color: crate::graphics::Color::TRANSPARENT,
            hovered_hide_icon_color: crate::graphics::Color::TRANSPARENT,
            shadow_color: crate::graphics::Color::TRANSPARENT,
            shadow_padding: crate::graphics::ShadowPadding::default(),
            height: crate::interface::skin::selectors::scaled(18.0),
            font_size: crate::interface::skin::selectors::scaled_font(12.0),
            corner_diameter: crate::graphics::CornerDiameter::uniform(0.0),
            horizontal_alignment: korangar_interface::prelude::HorizontalAlignment::Left { offset: 2.0, border: 2.0 },
            overflow_behavior: crate::loaders::OverflowBehavior::Shrink,
        }
    };
}

pub(crate) use skin_text_box;

pub mod assets;
pub mod components;
pub mod frame;
pub mod front_end;
pub mod preview;
pub mod selectors;
pub mod strings;

pub use assets::SkinAssets;
pub use front_end::{FrontEndState, FrontEndStatePathExt};

thread_local! {
    static MOUSE_DOWN: Cell<bool> = const { Cell::new(false) };
}

/// Told by the client every frame whether the left mouse button is down (buttons draw their pressed texture).
pub fn set_mouse_down(down: bool) {
    MOUSE_DOWN.with(|cell| cell.set(down));
}

pub(crate) fn mouse_down() -> bool {
    MOUSE_DOWN.with(Cell::get)
}

static ASSETS: OnceLock<Option<SkinAssets>> = OnceLock::new();

/// Loads the skin assets. Called once from the interface renderer, which owns the texture loader.
pub fn install(texture_loader: &TextureLoader) {
    ASSETS.get_or_init(|| SkinAssets::load(texture_loader));
}

/// The loaded skin, `None` before [`install`] or when the descriptor does not parse.
pub fn assets() -> Option<&'static SkinAssets> {
    ASSETS.get().and_then(Option::as_ref)
}

/// Frame recipe numbers (`WindowFrame::Custom(n)`), as listed in `original.ron`.
pub mod recipe {
    /// Classic item window with title strip (Inventory).
    pub const ITEM_WIN: u32 = 1;
    /// `bg_login.tga`.
    pub const LOGIN: u32 = 2;
    /// Dialog: title strip, white body, button band (message box, please wait, select service).
    pub const DIALOG: u32 = 3;
    /// `select_character_ver3` background.
    pub const SELECT: u32 = 4;
    /// `make_character_ver2` background.
    pub const MAKE: u32 = 5;
    /// Input box (sysbox 3x3).
    pub const INPUT: u32 = 6;
    /// Frameless (loading screen).
    pub const LOADING: u32 = 7;
    /// Message box: like the dialog without the button band.
    pub const MESSAGE: u32 = 8;
    /// Whisper window (drawn by its element, dragged by the title strip).
    pub const WHISPER: u32 = 15;
    /// Status window: title strip with the minimize and close buttons (`statwin_bg` is drawn by the window).
    pub const STATUS: u32 = 9;
    /// Basic Info: 220 wide title strip window (`basewin_bg2` and the menu tray are drawn by the window).
    pub const BASIC_INFO: u32 = 10;
    /// Shortcut bar: the `shortcut_frame` rows are the whole window (dragged by the body).
    pub const SHORTCUT: u32 = 11;
    /// Settings windows: the original title strip around the flat controls (dark body).
    pub const SETTINGS: u32 = 12;
    /// Emoji List (Alt+L): the message box frame with the close button.
    pub const EMOTION: u32 = 13;
    /// Skill tree 2022 (UINewSkillListWnd 0xAFE470): tab column, skill_upbar / skill_botbar, outline rectangles.
    pub const SKILL_LIST: u32 = 14;
    pub const GAME_OPTION: u32 = 16;
    pub const HOTKEY: u32 = 17;
    pub const MACRO: u32 = 18;
    pub const COMMAND: u32 = 19;
    /// Storage window (UIItemStoreWnd): the item window frame with the grip at (w - 15, h - 15).
    pub const STORAGE: u32 = 30;
    /// Storage filter windows (UIItemStoreSubWnd, 140..320 wide): drawn by their element, dragged by the title strip.
    pub const STORAGE_FILTER: u32 = 31;
    /// Guild storage log (UIMerchantItemLogWnd 400 x 250).
    pub const STORAGE_LOG: u32 = 32;
    /// Cart window (UIMerchantItemWnd 248..312 x 120..216): no base button, drawn at the scale of 280 x 120.
    pub const CART: u32 = 33;
    /// Select cart window (UISelectCartWnd 385 wide, 98 per row of buttons).
    pub const SELECT_CART: u32 = 34;
    /// Vending setup (UIMerchantShopMakeWnd 0x29, 400 x 260).
    pub const VEND_MAKE: u32 = 35;
    /// Buying store setup (0xAE, 360 x 289).
    pub const VEND_MAKE_BUYING: u32 = 36;
    /// Vending lists (mirror, shop, purchase, own shop: 280 x 120).
    pub const VEND_LIST: u32 = 37;
    /// Vending / buying store history (0x101 / 0x102, 450 x 152).
    pub const VEND_LOG: u32 = 38;
    /// Buying store shop (0xB1, 350 x 120).
    pub const VEND_SHOP_BUYING: u32 = 39;
    /// Deal confirmation (UIMerchantPurchaseMSGWnd 0xE6, 300 x 150).
    pub const VEND_CONFIRM: u32 = 40;
    /// Store search (UISearchStoreWnd 0xB5, 445 x 380).
    pub const SEARCH_STORE: u32 = 41;
    /// Chat room window (UIChatRoomWnd): drawn by its element, dragged by the title strip, btn_resize at (w - 15, h - 15).
    pub const CHAT_ROOM: u32 = 120;
    /// Create / Room Setup window (UIChatRoomMakeWnd / UIChatRoomChangeWnd): drawn by its element.
    pub const CHAT_ROOM_FORM: u32 = 121;
    /// UIMessageBox (OnDraw 0xA56B40): the title bar 0x57AF70 at (18, 3), a white body with the 206 grey border from the
    /// window origin, no button band and no close button. 1805: renumbered at staging (33 is the cart).
    pub const MESSAGE_BOX: u32 = 1805;
    /// Chat block list (UIProhibitListWnd 0x67, 500 x 400): the message box body under the title strip, the whole window drags.
    pub const PROHIBIT_LIST: u32 = 2001;
    /// Pet info (UIPetInfoWnd 0x58, 280 x 160, w4-r19-pets): title strip with the close button, white body.
    pub const PET_INFO: u32 = 2601;
    /// w4-r26-charserver: UIChangeNameWnd (184x105 painted change_name.bmp, kro_c1.exe OnCreate 0x005C2A20).
    pub const CHANGE_NAME: u32 = 2200;
    /// w4-r26-charserver: the second password pad (540x320 painted 2ndpassword_bg.bmp, kro_c1.exe OnCreate 0x005ADCF0).
    pub const PINCODE: u32 = 2201;
}

/// The title picture `T_%d-%d.bmp` of the original client (3 x 4 tiles of 256x256 stitched into one texture), `None`
/// when the skin or a tile is missing.
pub fn title_picture() -> Option<std::sync::Arc<crate::graphics::Texture>> {
    assets()?.title_mosaic()
}
pub(crate) mod bitmap_font;
mod gdi_font;
