//! The setup window's frame work: OnProcess 0x6145A0 (the buying store's limit, the typed price check), the price
//! check 0x5FF830 when a price edit loses the focus or OK is pressed, and the location mode 0x620050 / 0x77A380 of a
//! reopened stall.

use korangar_networking::MessageColor;

use super::input::{BILLION, large_price_text, price_value};
use super::network::vending_event;
use super::state::{VendQuestion, VendingStatePathExt};
use super::windows;
use crate::Client;
use crate::features::chat::ChatChannel;
use crate::features::items::windows::thousands;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};

/// 0xA8FD70: the COLORREF pair a price is drawn in (the second one -1 = drawn once, else drawn again one pixel left by
/// 0xA97A70). Negative values take the last pair.
pub(crate) fn price_colors(value: i64) -> (u32, Option<u32>) {
    match value {
        1_000_000_000.. => (0x7F00FF, Some(0xFF)),
        100_000_000.. => (0x64C8C8, Some(0)),
        10_000_000.. => (0xFF, None),
        1_000_000.. => (0xFF00, Some(0)),
        100_000.. => (0xFF0000, None),
        10_000.. => (0xFF1EFF, None),
        1_000.. => (0xFFFF, Some(0xFF)),
        100.. => (0xFFFF00, Some(0xFF0000)),
        10.. => (0xC800C8, Some(0xFF0000)),
        _ => (0xFFFF00, Some(0)),
    }
}

/// The black text of an edit (0x537DE0(0, 0, 0, -1)).
pub(crate) const BLACK_TEXT: (u32, Option<u32>) = (0, None);

impl Client {
    /// Focuses the price edit of `slot` (0x6438F0 on edit [+0xC0 + 4 slot]) when its row is shown.
    pub(crate) fn vending_focus_price(&mut self, slot: usize) {
        windows::focus_price(&mut self.interface, slot);
    }

    /// 0x5FF830(`new`): the price edit [+0xB8] that had the focus is checked when the safe check [0x113947D] is on;
    /// `ok` resumes the setup OK (0x61E706) once every question was answered. Returns false when it aborted or asked.
    pub(crate) fn vending_check_price(&mut self, new: Option<usize>, ok: bool) -> bool {
        let vending = self.client_state.follow(client_state().vending());
        let (Some(slot), true) = (vending.make_focus, vending.price_check) else {
            // 0x5FFD0E.
            self.client_state.follow_mut(client_state().vending()).make_focus = new;
            return true;
        };
        let text = vending.make_prices.get(slot).cloned().unwrap_or_default();
        let Some(value) = price_value(&text) else {
            // 0x5FF8A0: box MSI 602, SetText("0") (0xD1CC78), focus, 0x52B3E0.
            self.vending_message(602);
            self.vending_set_price(slot, "0".to_owned());
            self.vending_focus_price(slot);
            return false;
        };
        if value >= 0x7FFF_FFFF || value > BILLION {
            // 0x5FF99C: yes / no MSI 2467.
            self.vending_question(VendQuestion::EditBillion { slot, then: new, ok }, self.msg_text(2467));
            return false;
        }
        self.vending_check_large(slot, value, new, ok)
    }

    /// 0x5FF830 from the large check on: at atoi(MSI 2476) or more the yes / no of MSI 2473 .. 2478 with the item name
    /// of the row (0x854290 / 0x92D5C0), then 0x5FFC50 formats the edit.
    pub(crate) fn vending_check_large(&mut self, slot: usize, value: u64, new: Option<usize>, ok: bool) -> bool {
        let threshold = self.msg_text(2476).trim().parse::<u64>().unwrap_or(10_000_000);
        if value >= threshold {
            let name = self
                .client_state
                .follow(client_state().vending().make_rows())
                .get(slot)
                .map(|row| row.item.metadata.name.clone())
                .unwrap_or_default();
            let text = large_price_text(&name, value, |id| self.msg_text(id));
            self.vending_question(VendQuestion::EditLarge { slot, value, then: new, ok }, text);
            return false;
        }
        self.vending_finish_price(slot, value, new);
        true
    }

    /// 0x5FFC50..0x5FFD0E: the edit gets the colour of 0xA8FD70, the text with commas (0x505E70); [+0xB8] = `new`, whose
    /// edit turns black and gets the focus (none: 0x6438F0(0)).
    pub(crate) fn vending_finish_price(&mut self, slot: usize, value: u64, new: Option<usize>) {
        let text = thousands(value);
        self.vending_set_price(slot, text);
        let vending = self.client_state.follow_mut(client_state().vending());
        if let Some(color) = vending.make_colors.get_mut(slot) {
            *color = price_colors(value as i64);
        }
        vending.make_focus = new;
        match new {
            Some(next) => {
                if let Some(color) = vending.make_colors.get_mut(next) {
                    *color = BLACK_TEXT;
                }
                self.vending_focus_price(next);
            }
            None => self.interface.unfocus(),
        }
    }

    fn vending_set_price(&mut self, slot: usize, text: String) {
        let vending = self.client_state.follow_mut(client_state().vending());
        if let Some(price) = vending.make_prices.get_mut(slot) {
            *price = text.clone();
        }
        vending.make_seen = text;
    }

    /// The type 0 box "Message" 280 x 120 (0x62E260).
    pub(crate) fn vending_message(&mut self, id: u32) {
        let text = self.msg_text(id);
        self.guild_message(text, "Message", (280.0, 120.0));
    }

    /// The type 2 yes / no box "Message" 280 x 120 (0x62E260); the answer resumes in `VendingInput::Question`.
    pub(crate) fn vending_question(&mut self, question: VendQuestion, text: String) {
        self.client_state.follow_mut(client_state().vending()).question = Some(question);
        self.interface.close_window_with_class(WindowClass::VendQuestion);
        self.interface.open_window(windows::QuestionWindow { text });
    }

    /// The answers of the edit questions (0x5FF99C, 0x5FFBE0, 0x6148F1).
    pub(crate) fn vending_edit_answer(&mut self, question: VendQuestion, accept: bool) {
        match question {
            VendQuestion::EditBillion { slot, then, ok } => match accept {
                // 0x5FF9C0: "1000000000", vfunc +0x8C, v = 1e9, then the large check.
                true => {
                    self.vending_set_price(slot, BILLION.to_string());
                    if self.vending_check_large(slot, BILLION, then, ok) && ok {
                        self.vending_make_ok_checked();
                    }
                }
                false => {
                    self.vending_set_price(slot, "0".to_owned());
                    self.vending_focus_price(slot);
                }
            },
            VendQuestion::EditLarge { slot, value, then, ok } => match accept {
                true => {
                    self.vending_finish_price(slot, value, then);
                    if ok {
                        self.vending_make_ok_checked();
                    }
                }
                false => {
                    self.vending_set_price(slot, "0".to_owned());
                    self.vending_focus_price(slot);
                }
            },
            // 0x614909: yes sets "1000000000" (v = 1e9); no restores [+0x150] and refocuses, but the typed value stays
            // and is formatted over it (0x6149B1).
            VendQuestion::TypedBillion { slot, value } => {
                let value = if accept { BILLION } else { value };
                self.vending_typed_format(slot, value);
            }
            _ => {}
        }
    }

    /// 0x6149B1..0x614AA1: colour 0xA8FD70, commas, SetText, [+0x150] = the text, the caret to the end.
    fn vending_typed_format(&mut self, slot: usize, value: u64) {
        let text = thousands(value);
        self.vending_set_price(slot, text.clone());
        let vending = self.client_state.follow_mut(client_state().vending());
        if let Some(color) = vending.make_colors.get_mut(slot) {
            *color = price_colors(value as i64);
        }
        vending.make_saved = text;
    }

    /// OnProcess 0x6145A0 of the setup window, every frame.
    pub(crate) fn vending_frame(&mut self) {
        self.vending_store_poll();
        if !self.interface.is_window_with_class_open(WindowClass::VendShopMake) {
            return;
        }
        let vending = self.client_state.follow(client_state().vending());
        if vending.make_buying {
            // 0x6145F6..0x614764: the limit edit [+0x10C] = "%lld" of the rows' taxed totals (rows < [+0x12C]).
            let rows: Vec<(u64, u64)> = (0..vending.make_rows.len())
                .map(|slot| {
                    let value = |edits: &Vec<String>| edits.get(slot).and_then(|text| price_value(text)).unwrap_or(0);
                    (value(&vending.make_prices), value(&vending.make_amounts))
                })
                .collect();
            let limit = super::input::buying_limit(&rows).to_string();
            if vending.make_limit != limit {
                self.client_state.follow_mut(client_state().vending()).make_limit = limit;
            }
            return;
        }
        // [0xEE8964]: a modal box (0x62E260 keeps it in UIWindowMgr +0x19C) stops the check.
        if vending.question.is_some() || vending.make_location {
            return;
        }
        let focused = windows::make_focus().filter(|slot| *slot < vending.make_slots);
        if focused != vending.make_focus {
            // 0x6147B7 -> 0x614A74: the text of the new edit goes to [+0x150], then 0x5FF830(i).
            if let Some(slot) = focused {
                let text = vending.make_prices.get(slot).cloned().unwrap_or_default();
                let vending = self.client_state.follow_mut(client_state().vending());
                vending.make_saved = text.clone();
                vending.make_seen = text;
            }
            self.vending_check_price(focused, false);
            return;
        }
        let Some(slot) = focused else { return };
        let text = vending.make_prices.get(slot).cloned().unwrap_or_default();
        // 0x6147D2: the caret moved ([+0x14C]) and is not 0 (an empty edit).
        if text == vending.make_seen || text.is_empty() {
            return;
        }
        self.client_state.follow_mut(client_state().vending()).make_seen = text.clone();
        let Some(value) = price_value(&text) else {
            // 0x61481E: box MSI 602, the text of [+0x150] back, focus.
            self.vending_message(602);
            let saved = self.client_state.follow(client_state().vending().make_saved()).clone();
            self.vending_set_price(slot, saved);
            self.vending_focus_price(slot);
            return;
        };
        if value > BILLION {
            self.vending_question(VendQuestion::TypedBillion { slot, value }, self.msg_text(2467));
            return;
        }
        self.vending_typed_format(slot, value);
    }

    /// 0x620050(`on`): byte [+0x169]; on hides the setup window and its mirror and posts MSI 2930 in yellow (0xFFFF);
    /// off shows them again and forgets the cell ([+0x16A] / [+0x16C] = -1).
    pub(crate) fn vending_location_mode(&mut self, on: bool) {
        let vending = self.client_state.follow_mut(client_state().vending());
        vending.make_location = on;
        if !on {
            vending.make_cell = None;
        }
        vending_event!(self, "vending_location_mode", ({ "on": on }));
        // SetShow(0 / 1): here the windows close and open again from the state (the window cache keeps their place).
        match on {
            true => {
                self.interface.close_window_with_class(WindowClass::VendShopMake);
                self.interface.close_window_with_class(WindowClass::VendMirror);
            }
            false => self.vending_show_make(),
        }
        if on {
            let text = self.msg_text(2930);
            self.talk_line(text, super::network::colorref(0x00FFFF), ChatChannel::System, 0x0A7E);
        }
    }

    /// 0x77A380: a left press in the location mode leaves it (0x620050(0)), keeps the cell (0x620010) and asks MSI 2915.
    pub(crate) fn vending_location_pick(&mut self, x: u16, y: u16) {
        if !*self.client_state.follow(client_state().vending().make_location()) {
            return;
        }
        self.vending_location_mode(false);
        self.client_state.follow_mut(client_state().vending()).make_cell = Some((x, y));
        vending_event!(self, "vending_location_pick", ({ "x": x, "y": y }));
        self.vending_question(VendQuestion::Location, self.msg_text(2915));
    }

    /// The answer of MSI 2915: yes 0x602C50 sends 0x0A7F (mode message 0x128) / 0x0A92 (0x12A) with the cell; no goes
    /// back into the location mode (0x620050(1)).
    pub(crate) fn vending_location_answer(&mut self, accept: bool) {
        if !accept {
            self.vending_location_mode(true);
            return;
        }
        let vending = self.client_state.follow(client_state().vending());
        let Some((x, y)) = vending.make_cell else { return };
        let name = vending.saved_title.clone();
        let rows = vending.make_rows.clone();
        let result = match vending.make_buying {
            true => {
                let limit = price_value(&vending.make_limit).unwrap_or(0).min(u64::from(u32::MAX)) as u32;
                let items: Vec<_> = rows.iter().map(|row| (row.item.item_id, row.amount as u16, row.price)).collect();
                vending_event!(self, "buying_reopen", ({ "x": x, "y": y, "count": items.len(), "limit": limit }));
                self.networking_system.buying_store_reopen(limit, name, x, y, &items)
            }
            false => {
                let items: Vec<_> = rows.iter().map(|row| (row.item.index.0, row.amount as u16, row.price)).collect();
                vending_event!(self, "vending_reopen", ({ "x": x, "y": y, "count": items.len() }));
                self.networking_system.vending_reopen(name, x, y, &items)
            }
        };
        let _ = result;
    }
}

/// The yellow of MSI 2930 / 3685 / 3686.
pub(crate) const YELLOW: MessageColor = super::network::colorref(0x00FFFF);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(price_colors(1_000_000_000), (0x7F00FF, Some(0xFF)));
        assert_eq!(price_colors(99_999_999), (0xFF, None));
        assert_eq!(price_colors(1_000), (0xFFFF, Some(0xFF)));
        assert_eq!(price_colors(9), (0xFFFF00, Some(0)));
        assert_eq!(price_colors(-5), (0xFFFF00, Some(0)));
        assert_eq!(super::super::input::taxed(20_000_000, true), 21_000_000);
        assert_eq!(super::super::input::taxed(20_000_000, false), 19_000_000);
    }
}
