use korangar_interface::element::StateElement;
use rust_state::RustState;

/// One row of `stylingshopinfo.lub`: the slot of 0x0AFC it fills, the value to send (the Add* id) and the price.
#[derive(Clone, Copy, Debug, Default)]
pub struct StyleOption {
    /// 0 head palette, 1 head style, 2 body palette, 3 top, 4 mid, 5 bottom accessory, 6 second costume (body style): the
    /// order of 0x0AFC.
    pub slot: u8,
    pub id: i16,
    pub zeny: u32,
    /// The `AddDoram*` lists: shown instead of the human ones for a Doram.
    pub doram: bool,
}

/// The styling shop: window open (NPC UI open type 1), the last 0x0A47 answer and the dress room flag (0x0A02).
#[derive(Default, RustState, StateElement)]
pub struct StylistState {
    pub open: bool,
    /// `flag` of the last 0x0A47 (0 success, 1 failed).
    #[hidden_element]
    pub last_result: Option<u8>,
    pub dress_room: bool,
    /// The options of `data\luafiles514\lua files\stylingshop\stylingshopinfo.lub` (loaded when the window opens).
    #[hidden_element]
    pub catalog: Vec<StyleOption>,
    /// The chosen value of every 0x0AFC field (0 = unchanged), in the packet order.
    #[hidden_element]
    pub selected: [i16; 7],
    /// The tab (index into the shown tabs: hair, accessories, 2nd costume when listed, favorite).
    pub tab: u32,
    /// The page of the item cards.
    pub page: u32,
    /// The facing of the preview (ACT action 0..7).
    pub direction: u8,
    /// The favorite looks (`savedata\LikeListInfoFile.lua`): one 0x0AFC field set each.
    #[hidden_element]
    pub favorites: Vec<[i16; 7]>,
}
