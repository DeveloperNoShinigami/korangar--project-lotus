//! The trade windows in the original look: `UIExchangeWnd` (window 0x1F, 560x377, vtable 0xD1D330) and
//! `UIExchangeAcceptWnd` (window 0x20, 280x120, vtable 0xD1E964). The amount box of a dropped stack is the shared `interface::windows::AmountBox`.
//! Coordinates are the exe's window coordinates (both windows draw their own title strip, so the frame is plain).

use korangar_components::{skin_button, skin_checkbox, skin_image, skin_text};
use korangar_interface::MouseMode;
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::element::store::{ElementStore, ElementStoreMut};
use korangar_interface::element::{BaseLayoutInfo, Element};
use korangar_interface::event::{DropHandler, EventQueue};
use korangar_interface::layout::area::Area;
use korangar_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use korangar_interface::prelude::{HorizontalAlignment, current_fixed_scale};
use korangar_interface::window::{CustomWindow, Window};
use rust_state::State;

use super::input::TradeInput;
use super::state::{TradeItem, TradeRequest, TradeStatePathExt};
use super::TradeState;
use crate::features::chat::character_code;
use crate::features::item_name::{ItemNameStatePathExt, NameSources, card_table, row_pieces};
use crate::graphics::{Color, CornerDiameter, ShadowPadding};
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::ItemSource;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors::Design;
use crate::interface::skin::{recipe, selectors, skin_text_box};
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::renderer::LayoutExt;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state};

/// MakeWindow 0x1F (0x637365): 560x377.
const TRADE_DESIGN: Design = (560.0, 377.0);
/// MakeWindow 0x20 (0x6372D4): 280x120.
const ACCEPT_DESIGN: Design = (280.0, 120.0);
/// Row height of the trade lists (ctor 0x571CA0, `+0xF2` = 30).
const ROW: f32 = 30.0;
/// `colorchip.bmp` pixel (10, 6) (0x51D7E0 with 0xA, 6): the lock overlay of a side.
const LOCK_COLOR: Color = Color::rgb_u8(210, 210, 210);
/// Font index 0 at exe height 12 (title 0xA95920, row name 0x579D00, label): GDI -9, bitmap 9 (social-46 0 mismatches).
const TEXT_FONT: u8 = 9;
/// Font index 0 at exe height 11 (the icon amount in 0xA4B750): GDI -8, bitmap 8.
pub(crate) const AMOUNT_FONT: u8 = 8;
/// The white copies 0xA96890 draws before an outlined text (the "Screenshot Trade" label).
const LABEL_OUTLINE: [(f32, f32); 4] = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];

/// 0xA4B750: the amount starts 14 px right of the icon below 1000 (signed cmovl), at the icon x from 1000 on.
pub(crate) fn amount_offset(amount: i32) -> f32 {
    if amount < 1000 { 14.0 } else { 0.0 }
}

/// 0xA4B7C6..0xA4B7D4: the count is drawn unless it is -1 or 0.
pub(crate) fn shows_amount(amount: i32) -> bool {
    amount != -1 && amount != 0
}

/// Width of a text in font index 0 at exe height 12 (0xA92350 with height 0xC): the GDI -9 advances.
fn text_width(text: &str) -> f32 {
    text.chars()
        .filter_map(|character| crate::interface::skin::bitmap_font::glyph(character, TEXT_FONT, false))
        .map(|glyph| f32::from(glyph.advance))
        .sum()
}

/// The "PN" line of the request box (0x590270): the decimal digits of `id` from the hundred millions down (leading
/// zeros dropped), each as a letter of `ROHUTNASEW`.
pub(crate) fn pn_code(id: u32) -> String {
    const LETTERS: [char; 10] = ['R', 'O', 'H', 'U', 'T', 'N', 'A', 'S', 'E', 'W'];
    let mut code = String::new();
    let mut divisor = 100_000_000u32;
    while divisor != 0 {
        let digit = (id / divisor) % 10;
        if digit != 0 || !code.is_empty() {
            code.push(LETTERS[digit as usize]);
        }
        divisor /= 10;
    }
    code
}

/// The partner tag of the title (0x590F20): `%s  Lv%d (%s)` with the whisper code of the id, or the plain name.
pub(crate) fn partner_tag(name: &str, id: u32, level: u16) -> String {
    match id {
        0 => name.to_owned(),
        _ => format!("{name}  Lv{level} ({})", character_code(id)),
    }
}

/// Text colour of a zeny amount (0xA8FD70), from the COLORREF table of the exe.
pub(crate) fn zeny_color(value: u32) -> Color {
    let colorref: u32 = match value {
        1_000_000_000.. => 0x7F00FF,
        100_000_000.. => 0x64C8C8,
        10_000_000.. => 0x0000FF,
        1_000_000.. => 0x00FF00,
        100_000.. => 0xFF0000,
        10_000.. => 0xFF1EFF,
        1_000.. => 0x00FFFF,
        100.. => 0xFFFF00,
        10.. => 0xC800C8,
        _ => 0xFFFF00,
    };
    Color::rgb_u8(colorref as u8, (colorref >> 8) as u8, (colorref >> 16) as u8)
}

/// Lays out `element` only while `show` holds (the exe hides buttons and moves the zeny box off screen).
struct When<E, F> {
    element: E,
    show: F,
}

impl<E, F> Element<ClientState> for When<E, F>
where
    E: Element<ClientState>,
    F: Fn(&TradeState) -> bool,
{
    type LayoutInfo = E::LayoutInfo;

    fn create_layout_info(&mut self, state: &State<ClientState>, store: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        self.element.create_layout_info(state, store, resolvers)
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, store: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().trade();
        if (self.show)(state.get(&path)) {
            self.element.lay_out(state, store, layout_info, layout);
        }
    }
}

/// An inventory item released over the own list goes into the deal.
struct TradeDrop;

impl DropHandler<ClientState> for TradeDrop {
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        if let MouseMode::Custom {
            mode: MouseInputMode::MoveItem {
                source: ItemSource::Inventory,
                item,
            },
        } = mouse_mode
        {
            queue.queue(InputEvent::Trade(TradeInput::Drop { index: item.index }));
        }
    }
}

/// Everything `UIExchangeWnd::OnDraw` (0x590F20) draws besides its buttons, the zeny box and the check box.
struct TradeView {
    drop: TradeDrop,
    /// MSI 206 through "%s : ".
    title: String,
    /// MSI 1831.
    label: String,
}

impl TradeView {
    fn rows<'a>(layout: &mut WindowLayout<'a, ClientState>, origin: Area, left: f32, items: &[TradeItem], sources: &NameSources) {
        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: origin.left + x * scale,
            top: origin.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        for (row, item) in items.iter().enumerate() {
            let top = ROW * row as f32;
            // Icon 0xA4B750 at (16, 21 + 30 r), name 0x579D00 at (48, 29 + 30 r) in height 12.
            if let Some(texture) = &item.texture {
                layout.add_texture(at(left + 4.0, 21.0 + top, 24.0, 24.0), texture.clone(), Color::WHITE, false);
            }
            let left_aligned = HorizontalAlignment::Left { offset: 0.0, border: 0.0 };
            // 0xA4B750 "%d" (count != 0, -1) at (icon x + offset, icon y + 15) in height 11: white copies at x + 1,
            // x - 1, y + 1 and y - 1, then black (capture social-46: "3" at (30, 36)).
            if shows_amount(item.amount) {
                let amount = item.amount.to_string();
                let (x, y) = (left + 4.0 + amount_offset(item.amount), 36.0 + top);
                for (dx, dy, color) in [(1.0, 0.0, Color::WHITE), (-1.0, 0.0, Color::WHITE), (0.0, 1.0, Color::WHITE), (0.0, -1.0, Color::WHITE), (0.0, 0.0, Color::BLACK)] {
                    // Area height 12 = the glyph cell, so the cell top lands on y (the renderer centres a 12 px cell).
                    layout.add_bitmap_text(at(x + dx, y + dy, 40.0, 12.0), &amount, color, left_aligned, AMOUNT_FONT, false, scale);
                }
            }
            // 0x591509 -> 0x579D00(0x30, row y + 0x1D, item, colour 0, .., height 0xC, slot flag 1): each composed
            // segment through 0xA975E0, its shadow at (x + 1, y + 1) first (0xA97663), then its colour (0xA9767C).
            let pieces = row_pieces(&item.item, card_table(), sources, Color::BLACK, text_width);
            for piece in &pieces {
                for (d, color) in [(1.0, piece.shadow), (0.0, piece.color)] {
                    let x = left + 36.0 + piece.x + d;
                    layout.add_bitmap_text(at(x, 29.0 + top + d, 300.0, 12.0), &piece.text, color, left_aligned, TEXT_FONT, false, scale);
                }
            }
        }
    }
}

impl Element<ClientState> for TradeView {
    type LayoutInfo = BaseLayoutInfo;

    fn create_layout_info(&mut self, _: &State<ClientState>, _: ElementStoreMut, resolvers: &mut dyn Resolvers<ClientState>) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            BaseLayoutInfo {
                area: resolver.with_height(available.height.unwrap_or(0.0)),
            }
        })
    }

    fn lay_out<'a>(&'a self, state: &'a State<ClientState>, _: ElementStore<'a>, layout_info: &'a Self::LayoutInfo, layout: &mut WindowLayout<'a, ClientState>) {
        let path = client_state().trade();
        let trade = state.get(&path);
        let origin = layout_info.area;
        let scale = current_fixed_scale();
        let at = |x: f32, y: f32, width: f32, height: f32| Area {
            left: origin.left + x * scale,
            top: origin.top + y * scale,
            width: width * scale,
            height: height * scale,
        };
        let text = |layout: &mut WindowLayout<'a, ClientState>, area: Area, text: &str, color: Color, right: bool| {
            let alignment = match right {
                true => HorizontalAlignment::Right { offset: 0.0, border: 0.0 },
                false => HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
            };
            layout.add_bitmap_text(area, text, color, alignment, TEXT_FONT, false, scale);
        };

        draw(layout, "titlebar_fix2", at(0.0, 0.0, 560.0, 17.0), ORIGIN);
        draw(layout, "exchange_bg2", at(0.0, 17.0, 560.0, 360.0), ORIGIN);

        // Title: MSI 206 through "%s : " at (12, 3) black and (13, 4) white; the partner tag at (62, 3) black over a
        // 0xB4B4B4 copy at (63, 4).
        // 0x591016 white first, 0x591034 black over it.
        text(layout, at(13.0, 4.0, 60.0, 12.0), &self.title, Color::WHITE, false);
        text(layout, at(12.0, 3.0, 60.0, 12.0), &self.title, Color::BLACK, false);
        let tag = partner_tag(&trade.partner_name, trade.partner_id, trade.partner_level);
        text(layout, at(63.0, 4.0, 480.0, 12.0), &tag, Color::rgb_u8(0xB4, 0xB4, 0xB4), false);
        text(layout, at(62.0, 3.0, 480.0, 12.0), &tag, Color::BLACK, false);

        // "Screenshot Trade" (MSI 1831) at (123, h - 20) in red, GDI -9 bold (capture social-46: 0 mismatches), through
        // 0xA96890 (0x590FD6, outline white): white at (x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1), then red.
        let label = |layout: &mut WindowLayout<'a, ClientState>, dx: f32, dy: f32, color: Color| {
            layout.add_bitmap_text(at(123.0 + dx, 357.0 + dy, 130.0, 12.0), &self.label, color, HorizontalAlignment::Left { offset: 0.0, border: 0.0 }, TEXT_FONT, true, scale);
        };
        for (dx, dy) in LABEL_OUTLINE {
            label(layout, dx, dy, Color::WHITE);
        }
        label(layout, 0.0, 0.0, Color::rgb_u8(255, 0, 0));

        // Ten `itemwin_mid` slots per side (0xA4B710 at x 12 and 291, y 20 + 30 i).
        for row in 0..super::MAX_ITEMS {
            let top = 20.0 + ROW * row as f32;
            draw(layout, "itemwin_mid", at(12.0, top, 32.0, 32.0), ORIGIN);
            draw(layout, "itemwin_mid", at(291.0, top, 32.0, 32.0), ORIGIN);
        }

        // Lock overlays (0xA8DE00) before the rows.
        let fill = |layout: &mut WindowLayout<'a, ClientState>, area: Area| {
            layout.add_rectangle(area, CornerDiameter::uniform(0.0), LOCK_COLOR, Color::rgba_u8(0, 0, 0, 0), ShadowPadding::uniform(0.0));
        };
        // On a layer of their own: rectangles of one layer are drawn under its textures (the backgrounds).
        layout.with_layer(|layout| {
            if trade.my_locked {
                fill(layout, at(4.0, 21.0, 272.0, 310.0));
            }
            if trade.other_locked {
                fill(layout, at(283.0, 21.0, 272.0, 310.0));
            }

            let sources_path = client_state().item_name().sources();
            let sources = state.get(&sources_path);
            Self::rows(layout, origin, 12.0, &trade.my_items, sources);
            Self::rows(layout, origin, 291.0, &trade.other_items, sources);
        });

        // Zeny (0xA97510): right aligned at 219 / 220 (own) and 499 / 500 (partner), y 331, the third copy at
        // (x + 1, 332) in 0x323232, in Arial lfHeight 0x10 (bitmap height 16; a 12 high area puts the cell top at y).
        let zeny = |layout: &mut WindowLayout<'a, ClientState>, area: Area, text: &str, color: Color| {
            layout.add_bitmap_text(area, text, color, HorizontalAlignment::Right { offset: 0.0, border: 0.0 }, 16, false, scale);
        };
        for (right, value) in [(219.0, trade.my_zeny), (499.0, trade.other_zeny)] {
            let amount = crate::features::items::windows::thousands(u64::from(value));
            let color = zeny_color(value);
            zeny(layout, at(right - 120.0, 331.0, 120.0, 12.0), &amount, color);
            zeny(layout, at(right - 119.0, 331.0, 120.0, 12.0), &amount, color);
            zeny(layout, at(right - 119.0, 332.0, 120.0, 12.0), &amount, Color::rgb_u8(0x32, 0x32, 0x32));
        }

        // Items dragged from the inventory are dropped on the own list.
        let moving_item = matches!(
            layout.get_mouse_mode(),
            MouseMode::Custom {
                mode: MouseInputMode::MoveItem { .. }
            }
        );
        if moving_item && !trade.my_locked && at(4.0, 21.0, 272.0, 310.0).check().any_mouse_mode().run(layout) {
            layout.set_hovered();
            layout.register_drop_handler(&self.drop);
        }
    }
}

pub struct TradeWindow {
    /// MSI 206 through "%s : ".
    pub title: String,
    /// MSI 1831.
    pub label: String,
}

impl CustomWindow<ClientState> for TradeWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Exchange)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct ZenyField;

        let zeny_path = client_state().trade().zeny_text();
        let screenshot_path = client_state().trade().screenshot();
        // RETURN in the zeny box sends nothing (original client, social.md 6: the typed zeny still went with OK, so the
        // SendMsg Enter case 0x59E033 is not reached from the edit box).
        let enter = |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {};
        let lock = InputEvent::Trade(TradeInput::Lock);
        let commit = InputEvent::Trade(TradeInput::Commit);
        let cancel = InputEvent::Trade(TradeInput::Cancel);
        // Buttons at x 3 / 260 / 510, y = h - 23 (0x585B40); the `_dis` art is always drawn under OK and Trade.
        let skin = fixed_layout! {
            width: TRADE_DESIGN.0,
            height: TRADE_DESIGN.1,
            scale: selectors::scale_selector(TRADE_DESIGN),
            children: (
                at(0.0, 0.0, 560.0, 377.0, TradeView { drop: TradeDrop, title: self.title, label: self.label }),
                at(3.0, 354.0, 42.0, 20.0, skin_image! { texture: "btn_ok_dis".to_owned() }),
                at(260.0, 354.0, 42.0, 20.0, skin_image! { texture: "btn_exchange_dis".to_owned() }),
                at(3.0, 354.0, 42.0, 20.0, When {
                    element: skin_button! { recipe: "ok", event: lock.clone() },
                    show: |trade: &TradeState| !trade.my_locked,
                }),
                at(260.0, 354.0, 42.0, 20.0, When {
                    element: skin_button! { recipe: "exchange", event: commit.clone() },
                    show: |trade: &TradeState| trade.my_locked && trade.other_locked && !trade.committed,
                }),
                at(510.0, 354.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: cancel.clone() }),
                // Zeny box 88x16 at (145, 330), moved off screen once the own side is locked.
                at(145.0, 330.0, 88.0, 16.0, When {
                    element: skin_text_box!(zeny_path, DefaultHandler::<_, _, 10>::new(zeny_path, enter), ZenyField, false, ""),
                    show: |trade: &TradeState| !trade.my_locked,
                }),
                // "Screenshot Trade" (MSI 1831): check box (id 0xCD) at (105, h - 19), label at (123, h - 20) in red
                // (capture social-44: 255, 0, 0).
                at(105.0, 358.0, 10.0, 10.0, skin_checkbox! { checked: screenshot_path, recipe: "skill_info" }),
            ),
        };


        window! {
            title: "Trade",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame(recipe::LOADING),
            title_height: selectors::sized(theme().window().title_height(), 0.0, TRADE_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, TRADE_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, TRADE_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, TRADE_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), TRADE_DESIGN.0, TRADE_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), TRADE_DESIGN.0, TRADE_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, TRADE_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: (
            // ponytail: the flat themes only show the partner; the lists are in the original skin and kg_trade.
            text! { text: client_state().trade().partner_name() },
            text_box! {
                ghost_text: "Zeny",
                state: zeny_path,
                input_handler: DefaultHandler::<_, _, 10>::new(zeny_path, enter),
                focus_id: ZenyField,
                overflow_behavior: OverflowBehavior::Shrink,
            },
            split! {
                gaps: theme().window().gaps(),
                children: (
                    button! { text: "OK", event: lock },
                    button! { text: "Trade", event: commit },
                    button! { text: "Cancel", event: cancel },
                ),
            },
        ),
            },
        }
    }
}

pub struct TradeAcceptWindow {
    pub request: TradeRequest,
    /// "(" name ")" + MSI 93.
    pub text: String,
}

impl CustomWindow<ClientState> for TradeAcceptWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::ExchangeAccept)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        let request = self.request;
        // Static text at (10, 22) 260x65: "(" name ")" + MSI 93; with an id and a level of 1..99 the PN line.
        let first = self.text;
        let second = match request.character_id > 0 && (1..=99).contains(&request.level) {
            true => format!("PN : {}     Lv.{}", pn_code(request.character_id), request.level),
            false => String::new(),
        };
        let accept = InputEvent::Trade(TradeInput::Answer { accept: true });
        let reject = InputEvent::Trade(TradeInput::Answer { accept: false });

        // ponytail: the line height of the static text is not traced (14 px here).
        let skin = fixed_layout! {
            width: ACCEPT_DESIGN.0,
            height: ACCEPT_DESIGN.1,
            scale: selectors::scale_selector(ACCEPT_DESIGN),
            children: (
                at(0.0, 0.0, 280.0, 120.0, skin_image! { texture: "win_msgbox".to_owned() }),
                at(10.0, 22.0, 260.0, 14.0, skin_text! { text: first.clone() }),
                at(10.0, 36.0, 260.0, 14.0, skin_text! { text: second.clone() }),
                // Constant 0xD220C0: OK (0xB0) at (189, 96), Cancel (0xB1) at (234, 96).
                at(189.0, 96.0, 42.0, 20.0, skin_button! { recipe: "ok", event: accept.clone() }),
                at(234.0, 96.0, 42.0, 20.0, skin_button! { recipe: "cancel", event: reject.clone() }),
            ),
        };

        window! {
            title: "Trade",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: false,
            frame: selectors::frame(recipe::LOADING),
            title_height: selectors::sized(theme().window().title_height(), 0.0, ACCEPT_DESIGN),
            title_gap: selectors::sized(theme().window().title_gap(), 0.0, ACCEPT_DESIGN),
            gaps: selectors::sized(theme().window().gaps(), 0.0, ACCEPT_DESIGN),
            border: selectors::sized(theme().window().border(), 0.0, ACCEPT_DESIGN),
            minimum_width: selectors::sized(theme().window().minimum_width(), ACCEPT_DESIGN.0, ACCEPT_DESIGN),
            maximum_width: selectors::sized(theme().window().maximum_width(), ACCEPT_DESIGN.0, ACCEPT_DESIGN),
            minimum_height: selectors::sized(theme().window().minimum_height(), 0.0, ACCEPT_DESIGN),
            elements: either! {
                selector: selectors::is_original(),
                on_true: skin,
                on_false: (
                    text! { text: format!("{first}\n{second}") },
                    split! {
                        gaps: theme().window().gaps(),
                        children: (
                            button! { text: "Cancel", event: reject },
                            button! { text: "OK", event: accept },
                        ),
                    },
                ),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_colors() {
        assert_eq!(pn_code(0), "");
        assert_eq!(pn_code(150001), "ONRRRO");
        assert_eq!(pn_code(2000001), "HRRRRRO");
        assert_eq!(partner_tag("Bob", 0, 1), "Bob");
        assert_eq!(partner_tag("Bob", 150000, 12), "Bob  Lv12 (813-333)");
        assert_eq!(zeny_color(0), Color::rgb_u8(0, 255, 255));
        assert_eq!(zeny_color(5_000), Color::rgb_u8(255, 255, 0));
        assert_eq!(zeny_color(1_000_000), Color::rgb_u8(0, 255, 0));
        assert_eq!(zeny_color(20_000_000), Color::rgb_u8(255, 0, 0));
    }

    #[test]
    fn texts_use_the_exe_heights() {
        // 0xA4B750 cmovl: +14 below 1000 (signed); the count is drawn unless -1 or 0, so a single item shows "1".
        assert_eq!(amount_offset(999), 14.0);
        assert_eq!(amount_offset(1000), 0.0);
        assert_eq!(amount_offset(-5), 14.0);
        assert!(shows_amount(1) && shows_amount(-2) && !shows_amount(0) && !shows_amount(-1));
        // 0xA96890: four white copies around the label.
        assert_eq!(LABEL_OUTLINE.len(), 4);
        assert!(LABEL_OUTLINE.iter().all(|(dx, dy)| (dx.abs() + dy.abs()) == 1.0));
        // social-46: "Red Potion" in GDI -9 is 42 px wide (GetTextExtentPoint32, Gulim -9).
        let width = |font| "Red Potion".chars().filter_map(|c| crate::interface::skin::bitmap_font::glyph(c, font, false)).map(|g| u32::from(g.advance)).sum::<u32>();
        assert_eq!(width(TEXT_FONT), 42);
    }
}
