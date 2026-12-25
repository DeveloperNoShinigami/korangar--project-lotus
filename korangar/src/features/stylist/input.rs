//! Input events of the styling shop.

use super::state::{StyleOption, StylistStatePathExt};
use crate::Client;
use crate::interface::skin::preview::DORAM_JOB;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state, this_player};

/// An event of the styling shop window (`InputEvent::Stylist`).
#[derive(Clone, Debug)]
pub enum StylistInput {
    /// CZ_REQ_STYLE_CHANGE2 0x0AFC: head palette, head style, body palette, top, mid, bottom accessory, body style.
    Buy { values: [i16; 7] },
    /// The buy button: 0x0AFC from the chosen cards and swatches.
    BuySelected,
    /// A card or swatch: chooses (or, on the chosen one, clears) `id` for the 0x0AFC field `slot`.
    Select { slot: usize, id: i16 },
    /// A checkbox of the list / the no-colour button: clears the field `slot`.
    Clear(usize),
    /// The arrows of the preview: the previous (-1) / next (1) option of `slot`.
    Step { slot: usize, delta: i32 },
    /// The rotate buttons of the preview.
    Rotate(i8),
    /// The refresh button: back to the unchanged look.
    Refresh,
    /// The favorite button: saves the chosen fields to the favorite list.
    Favorite,
    /// A row of the favorite tab: chooses its fields.
    LoadFavorite(usize),
    /// The delete button of a favorite row.
    DeleteFavorite(usize),
    /// A tab button.
    Tab(u32),
    /// The page arrows of the cards.
    Page(i32),
    /// CZ_REQ_STYLE_CLOSE 0x0A48.
    Close,
    /// CZ_REQ_CHANGE_DRESS 0x0AE8.
    DressRoom,
}

/// `AddHeadStyle` and `AddBodyPalette` have a Doram twin; a Doram sees only its own two lists.
pub(super) fn visible(option: &StyleOption, doram: bool) -> bool {
    !matches!(option.slot, 1 | 2) || option.doram == doram
}

/// `data\luafiles514\lua files\stylingshop\stylingshopinfo.lub`: the exe (0xAE0E70 and the list classes) fills its lists from the
/// `StylingShop.Add*` calls of this file (`AddHeadPalette(id, { zeny }, ...)`); the id is the value 0x0AFC carries (rAthena
/// `db/stylist.yml` Index).
fn load_catalog(loader: &crate::loaders::GameFileLoader) -> Option<Vec<StyleOption>> {
    use korangar_loaders::FileLoader;
    use std::sync::{Arc, Mutex};

    let data = loader.get("data\\luafiles514\\lua files\\stylingshop\\stylingshopinfo.lub").ok()?;
    let data = match data.first() {
        Some(0x1B) => lunify::unify(&data, &lunify::Format::default(), &lunify::Settings::default()).ok()?,
        _ => data,
    };
    let lua = mlua::Lua::new();
    let found: Arc<Mutex<Vec<StyleOption>>> = Arc::default();
    let table = lua.create_table().ok()?;
    for (name, slot, doram) in [
        ("AddHeadPalette", 0u8, false),
        ("AddHeadStyle", 1, false),
        ("AddBodyPalette", 2, false),
        ("AddTopAccessory", 3, false),
        ("AddMidAccessory", 4, false),
        ("AddBottomAccessory", 5, false),
        ("AddSecondCostume", 6, false),
        ("AddDoramHeadStyle", 1, true),
        ("AddDoramBodyPalette", 2, true),
    ] {
        let sink = found.clone();
        let function = lua
            .create_function(move |_, (id, info): (i64, Option<mlua::Table>)| {
                let zeny = info.and_then(|info| info.get::<u32>("zeny").ok()).unwrap_or(0);
                if let (Ok(id), Ok(mut list)) = (i16::try_from(id), sink.lock()) {
                    list.push(StyleOption { slot, id, zeny, doram });
                }
                Ok(())
            })
            .ok()?;
        table.set(name, function).ok()?;
    }
    lua.globals().set("StylingShop", table).ok()?;
    lua.load(&data).exec().ok()?;
    let list = found.lock().ok()?.clone();
    Some(list)
}

/// The favorite list of the local `savedata\LikeListInfoFile.lua`: `LikeList = { { 7 numbers }, ... }`.
const FAVORITES_FILE: &str = "savedata\\LikeListInfoFile.lua";

fn load_favorites() -> Vec<[i16; 7]> {
    let Ok(text) = std::fs::read_to_string(FAVORITES_FILE) else { return Vec::new() };
    text.split('{')
        .skip(2)
        .filter_map(|group| {
            let numbers: Vec<i16> = group.split('}').next()?.split(',').filter_map(|part| part.trim().parse().ok()).collect();
            <[i16; 7]>::try_from(numbers).ok()
        })
        .collect()
}

fn save_favorites(favorites: &[[i16; 7]]) {
    let rows: Vec<String> = favorites
        .iter()
        .map(|row| format!("\t{{ {} }}", row.iter().map(i16::to_string).collect::<Vec<_>>().join(", ")))
        .collect();
    let _ = std::fs::create_dir_all("savedata");
    let _ = std::fs::write(FAVORITES_FILE, format!("LikeList = {{\n{}\n}}\n", rows.join(",\n")));
}

impl Client {
    fn stylist_is_doram(&self) -> bool {
        self.client_state
            .try_follow(this_player())
            .is_some_and(|player| player.get_common().job_id.0 == DORAM_JOB)
    }

    /// Opens the styling shop window (the NPC UI open of type 1).
    pub(crate) fn stylist_open_window(&mut self) {
        *self.client_state.follow_mut(client_state().stylist().open()) = true;
        if !self.interface.is_window_with_class_open(WindowClass::Stylist) {
            if self.client_state.follow(client_state().stylist().catalog()).is_empty()
                && let Some(catalog) = load_catalog(&self.game_file_loader)
            {
                *self.client_state.follow_mut(client_state().stylist().catalog()) = catalog;
            }
            *self.client_state.follow_mut(client_state().stylist().favorites()) = load_favorites();
            *self.client_state.follow_mut(client_state().stylist().selected()) = [0; 7];
            *self.client_state.follow_mut(client_state().stylist().tab()) = 0;
            *self.client_state.follow_mut(client_state().stylist().page()) = 0;
            *self.client_state.follow_mut(client_state().stylist().direction()) = 0;
            let (title, on_hand) = (self.msg_text(0xAFD), self.msg_text(0xAD5));
            self.interface.open_window(super::windows::StylistWindow { title, on_hand });
        }
    }

    /// Handles one `InputEvent::Stylist`.
    pub(crate) fn handle_stylist_input(&mut self, event: StylistInput) {
        match event {
            StylistInput::Buy { values } => {
                let _ = self.networking_system.stylist_buy(values);
            }
            StylistInput::BuySelected => {
                // 0xAE2C3B: the fields come from the chosen cards (nothing chosen = nothing to buy).
                let values = *self.client_state.follow(client_state().stylist().selected());
                if values.iter().any(|value| *value != 0) {
                    let _ = self.networking_system.stylist_buy(values);
                }
            }
            StylistInput::Select { slot, id } => {
                let selected = self.client_state.follow_mut(client_state().stylist().selected());
                if let Some(field) = selected.get_mut(slot) {
                    *field = if *field == id { 0 } else { id };
                }
            }
            StylistInput::Clear(slot) => {
                if let Some(field) = self.client_state.follow_mut(client_state().stylist().selected()).get_mut(slot) {
                    *field = 0;
                }
            }
            StylistInput::Step { slot, delta } => {
                let doram = self.stylist_is_doram();
                let ids: Vec<i16> = self
                    .client_state
                    .follow(client_state().stylist().catalog())
                    .iter()
                    .filter(|option| usize::from(option.slot) == slot && visible(option, doram))
                    .map(|option| option.id)
                    .collect();
                if let Some(field) = self.client_state.follow_mut(client_state().stylist().selected()).get_mut(slot)
                    && !ids.is_empty()
                {
                    // The unchanged look (0) sits before the first option.
                    let at = ids.iter().position(|id| id == field).map_or(-1, |position| position as i32);
                    let count = ids.len() as i32;
                    *field = ids[(at + delta).rem_euclid(count) as usize];
                }
            }
            StylistInput::Rotate(delta) => {
                let direction = self.client_state.follow_mut(client_state().stylist().direction());
                *direction = (i16::from(*direction) + i16::from(delta)).rem_euclid(8) as u8;
            }
            StylistInput::Refresh => {
                *self.client_state.follow_mut(client_state().stylist().selected()) = [0; 7];
                *self.client_state.follow_mut(client_state().stylist().direction()) = 0;
            }
            StylistInput::Favorite => {
                let selected = *self.client_state.follow(client_state().stylist().selected());
                let favorites = self.client_state.follow_mut(client_state().stylist().favorites());
                if selected.iter().any(|value| *value != 0) && !favorites.contains(&selected) {
                    favorites.push(selected);
                    save_favorites(favorites);
                }
            }
            StylistInput::LoadFavorite(index) => {
                if let Some(row) = self.client_state.follow(client_state().stylist().favorites()).get(index).copied() {
                    *self.client_state.follow_mut(client_state().stylist().selected()) = row;
                }
            }
            StylistInput::DeleteFavorite(index) => {
                let favorites = self.client_state.follow_mut(client_state().stylist().favorites());
                if index < favorites.len() {
                    favorites.remove(index);
                    save_favorites(favorites);
                }
            }
            StylistInput::Tab(tab) => {
                *self.client_state.follow_mut(client_state().stylist().tab()) = tab;
                *self.client_state.follow_mut(client_state().stylist().page()) = 0;
            }
            StylistInput::Page(step) => {
                let page = self.client_state.follow_mut(client_state().stylist().page());
                *page = page.saturating_add_signed(step);
            }
            StylistInput::Close => {
                *self.client_state.follow_mut(client_state().stylist().open()) = false;
                let _ = self.networking_system.stylist_close();
                self.interface.close_window_with_class(WindowClass::Stylist);
            }
            StylistInput::DressRoom => {
                let _ = self.networking_system.change_dress();
            }
        }
    }
}
