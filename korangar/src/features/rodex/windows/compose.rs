//! UIRodexComposeWnd (window 0x108, 300x400; ctor 0xAC9770, OnCreate 0xACA280, OnDraw 0xACABE0, SendMsg 0xACB7F0).
//! The edits are text boxes without colours (input only); OnDraw and the edits are drawn here with the bitmap font.

use korangar_interface::MouseMode;
use korangar_interface::components::text_box::DefaultHandler;
use korangar_interface::event::{DropHandler, EventQueue};
use korangar_interface::layout::WindowLayout;
use korangar_interface::window::{CustomWindow, Window};
use ragnarok_packets::JobId;
use rust_state::{Path, State};

use super::{BodyView, READ_FRAME, RightClicks, Slot, SlotDrag, Texts, ZENY_COLOR, body_lines, button, ev, label_button, right_aligned, slots, styled, text};
use crate::features::chat::character_code;
use crate::features::party::windows::widgets::Clicks;
use crate::features::party::windows::{Body, Draw, FONT, Origin, SMALL, TITLE, fill, party_window, text_width};
use crate::features::rodex::RodexInput;
use crate::features::rodex::input::{BODY_LIMIT, compose_tax, cp949_len, expand_links, zeny_value};
use crate::features::rodex::state::{RodexLink, RodexState, RodexStatePathExt};
use crate::graphics::Color;
use crate::input::{InputEvent, MouseInputMode};
use crate::interface::resource::ItemSource;
use crate::interface::skin::components::{ORIGIN, draw};
use crate::interface::skin::selectors;
use crate::interface::skin::selectors::Design;
use crate::interface::skin::strings::job_name;
use crate::interface::windows::WindowClass;
use crate::state::theme::InterfaceThemeType;
use crate::state::{ClientState, ClientStatePathExt, client_state, this_player};

const DESIGN: Design = (300.0, 400.0);
/// Edit text 0x313131, border 0xA6A6A6, the read-only field 0xF2F2F2 with 0x95330F text.
const EDIT_TEXT: Color = Color::rgb_u8(49, 49, 49);
const BORDER: Color = Color::rgb_u8(166, 166, 166);
const READ_ONLY: Color = Color::rgb_u8(242, 242, 242);
const NAME: Color = Color::rgb_u8(15, 51, 149);
/// Balloon rows (0x537E20(0xC6, 0x28, 0x28)).
const BALLOON: Color = Color::rgb_u8(198, 40, 40);
/// The body counter 0xD66E44.
const COUNTER: Color = Color::rgb_u8(68, 110, 214);
/// Its size 0xA (0xACACA2 / 0xACAD04): the height-7 bitmap face.
const COUNTER_FONT: u8 = 7;
/// The fee over the own zeny 0x4E71CF; the zeny edit over it 0x0000FF.
const FEE_OVER: Color = Color::rgb_u8(207, 113, 78);
const ZENY_OVER: Color = Color::rgb_u8(255, 0, 0);
/// The tag buttons' text: COLORREF 0xD630A9 (0x569AA0).
const TAG: Color = Color::rgb_u8(169, 48, 214);
/// The body edit (15, 81) 267x192 (Create(0x10B, 0xC0), Move(0xF, 0x51)); its scroll bar takes the right 5 px.
const BODY: (f32, f32, f32, f32) = (15.0, 81.0, 267.0, 192.0);

pub(crate) const TEXT_IDS: &[u32] = &[3035, 3388, 3544, 3545];

/// The balloon of a confirmed recipient (0xAC9C40): "Lv%d", the job (MSI 0xD3C for 4046 / 4225), the C-CODE.
pub(crate) fn balloon_rows(level: u16, class: u16, character_id: u32, taekwon: &str) -> [String; 3] {
    let job = match class {
        4046 | 4225 => taekwon.to_owned(),
        _ => job_name(JobId(class)),
    };
    [format!("Lv{level}"), job, character_code(character_id)]
}

/// Whether the compose body edit (id 0x1E3) had the focus at the last layout: the item link of 0xACA0A0 needs it to be
/// the focused edit [0xEE87C8+0x198] (0x62F3F0).
// ponytail: a static, read only while the compose window is up; one compose window exists at a time.
pub(crate) static BODY_FOCUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether any edit had the focus (0x62F3F0 non-null) at the last tick: the tag buttons' prefix of 0x563390.
pub(crate) static EDIT_FOCUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The focus id of the body edit.
pub(crate) struct BodyField;

/// Laid out after the body edit, whose focus id is registered by then: records [`BODY_FOCUSED`].
struct BodyFocus;

impl Draw for BodyFocus {
    fn draw<'a>(&'a self, _: &'a Clicks, _: &'a State<ClientState>, _: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        use korangar_interface::element::id::FocusIdExt;

        let focused = layout
            .try_resolve_focus_id(BodyField.focus_id())
            .is_some_and(|id| layout.is_element_focused(id));
        BODY_FOCUSED.store(focused, std::sync::atomic::Ordering::Relaxed);
    }
}

/// An inventory item released anywhere over the window (0xAC9DD0).
struct ComposeDrop;

impl DropHandler<ClientState> for ComposeDrop {
    fn handle_drop(&self, _: &State<ClientState>, queue: &mut EventQueue<ClientState>, mouse_mode: &MouseMode<ClientState>) {
        if let MouseMode::Custom {
            mode: MouseInputMode::MoveItem {
                source: ItemSource::Inventory,
                item,
            },
        } = mouse_mode
        {
            queue.queue(InputEvent::MoveItem {
                source: ItemSource::Inventory,
                destination: ItemSource::Rodex,
                item: item.clone(),
            });
        }
    }
}

/// The UIItemTagButton of a link (vtable 0xD1BA94, ctor 0x53FD80) on the body at `BODY`, placed by 0x553BD0 at
/// (2 + w, 14 * row) from the prefix (hidden off the shown lines): "<" + the fitted name + ">" at (1, 1), size 12, COLORREF
/// 0xD630A9 over a transparent clear (OnDraw 0x559820), so it covers the body's own copy of the tag. Its size is
/// strlen * 12 / 2 + 12 by 14 (0x54C6A0); a click (0x55DFF0) opens the item window.
fn tag_button<'a>(
    layout: &mut WindowLayout<'a, ClientState>,
    origin: Origin,
    clicks: &'a Clicks,
    view: &BodyView,
    prefix: &str,
    link: &RodexLink,
) {
    let Some((x, y)) = view.place(prefix, FONT) else { return };
    let (x, y) = (BODY.0 + x, BODY.1 + y);
    let shown = link.shown();
    text(layout, origin, x + 1.0, y + 1.0, &shown, TAG, FONT);
    let width = (cp949_len(&shown) * 12 / 2 + 12) as f32;
    clicks.area(layout, origin.at(x, y, width, 14.0), ev(RodexInput::TagInfo {
        item_id: link.item_id,
        identified: link.identified,
    }));
}

/// An edit box: white (or read-only grey) with the 1 px border.
fn field(layout: &mut WindowLayout<'_, ClientState>, origin: Origin, (x, y, width, height): (f32, f32, f32, f32), background: Color) {
    fill(layout, origin.at(x, y, width, height), BORDER);
    fill(layout, origin.at(x + 1.0, y + 1.0, width - 2.0, height - 2.0), background);
}

/// `path` lives as long as the window: the slot tooltips borrow the attachment names for the frame.
struct ComposeBody<P> {
    path: P,
    texts: Texts,
    right: RightClicks,
    drag: SlotDrag,
    drop: ComposeDrop,
}

impl<P: Path<ClientState, RodexState>> Draw for ComposeBody<P> {
    fn draw<'a>(&'a self, clicks: &'a Clicks, state: &'a State<ClientState>, origin: Origin, layout: &mut WindowLayout<'a, ClientState>) {
        let rodex = state.get(&self.path);
        let player_path = this_player();
        let own = state.try_get(&player_path).map_or(0, |player| i64::from(player.zeny));
        let t = |id: u32| self.texts.get(id);

        let background = origin.at(0.0, 0.0, DESIGN.0, DESIGN.1);
        super::beside_hole(layout, origin, DESIGN, (295.0, 11.0), |layout| draw(layout, "rodex_bg_rodex_read", background, ORIGIN));
        button(layout, origin, clicks, "rodex_sys_close", (286.0, 3.0, 11.0, 11.0), Some(ev(RodexInput::CloseCompose)));

        let moving = matches!(layout.get_mouse_mode(), MouseMode::Custom {
            mode: MouseInputMode::MoveItem { .. }
        });
        if moving && origin.at(0.0, 0.0, DESIGN.0, DESIGN.1).check().any_mouse_mode().run(layout) {
            // Not in the default mouse mode, so the window has to be marked as hovered by hand.
            layout.set_hovered();
            layout.register_drop_handler(&self.drop);
        }

        // The edit boxes are rectangles: on a layer above the background (a layer draws its rectangles under its textures).
        layout.with_layer(|layout| {
            // The recipient: the edit [0x94] with Validate (id 0xCD), or after 0x0A51 the read-only field [0x98] and the
            // balloon rows at (172, 25 + 12 k).
            match &rodex.recipient {
                Some(recipient) => {
                    field(layout, origin, (8.0, 26.0, 150.0, 18.0), READ_ONLY);
                    styled(layout, origin, (12.0, 29.0), &recipient.name, NAME, FONT, true);
                    draw(layout, "rodex_bg_id_balloon", origin.at(161.0, 21.0, 130.0, 42.0), ORIGIN);
                    let rows = balloon_rows(recipient.base_level, recipient.class, recipient.character_id, t(3388));
                    for (row, line) in rows.iter().enumerate() {
                        styled(layout, origin, (172.0, 25.0 + 12.0 * row as f32), line, BALLOON, SMALL, false);
                    }
                }
                None => {
                    field(layout, origin, (8.0, 26.0, 150.0, 18.0), Color::WHITE);
                    styled(layout, origin, (12.0, 29.0), &rodex.receiver, EDIT_TEXT, FONT, true);
                    button(layout, origin, clicks, "rodex_btn_confirm_id_empty", (162.0, 26.0, 70.0, 18.0), Some(ev(RodexInput::CheckName)));
                    let label = t(3545);
                    text(layout, origin, 162.0 + (70.0 - text_width(label, FONT)) / 2.0, 29.0, label, EDIT_TEXT, FONT);
                }
            }

            // Title [0xB0] (6, 50) 155x14 and the body [0xB4].
            text(layout, origin, 9.0, 52.0, &rodex.title_text, Color::BLACK, FONT);
            // The body [0xB4].
            let view = BodyView::new(&rodex.body_text, FONT, false, rodex.compose_scroll());
            body_lines(layout, origin, clicks, &view, (BODY.0, BODY.1), EDIT_TEXT, false);
            // The UIItemTagButton of every link the rebuild 0x563390 found (0x553BD0 places it).
            let focused = EDIT_FOCUSED.load(std::sync::atomic::Ordering::Relaxed);
            let (_, places) = expand_links(&rodex.body_text, &rodex.links, focused);
            for (link, place) in rodex.links.iter().zip(places) {
                if let Some(prefix) = place {
                    tag_button(layout, origin, clicks, &view, &rodex.body_text[prefix], link);
                }
            }
            // "%d" right aligned at (258, 276), "/ %d" at (261, 276).
            right_aligned(layout, origin, (258.0, 276.0), &rodex.body_text.len().to_string(), COUNTER, COUNTER_FONT, false);
            text(layout, origin, 261.0, 276.0, &format!("/ {BODY_LIMIT}"), COUNTER, COUNTER_FONT);

            // Weight [0x113996C] and MSI 0xBDB "/2000".
            draw(layout, "rodex_bg_weight", origin.at(199.0, 305.0, 82.0, 32.0), ORIGIN);
            right_aligned(layout, origin, (244.0, 316.0), &rodex.attached_weight.to_string(), ZENY_COLOR, SMALL, false);
            text(layout, origin, 245.0, 316.0, t(3035), ZENY_COLOR, SMALL);

            let items = rodex
                .attachments
                .iter()
                .map(|attachment| Slot {
                    row: &attachment.row,
                    grade: attachment.grade,
                    tooltip: &attachment.name,
                    drag: Some(&attachment.item),
                })
                .collect();
            // The zeny box, the edit [0xBC] right aligned, "/" and the own zeny.
            let zeny = zeny_value(&rodex.zeny_text);
            let tax = compose_tax(zeny, rodex.attachments.len());
            // 0xACB135-0xACB162: a fee above the own zeny draws the icons in bitmap mode 1 (0xA4B460).
            slots(layout, origin, &self.right, &self.drag, items, tax > own);

            fill(layout, origin.at(35.0, 347.0, 95.0, 16.0), BORDER);
            fill(layout, origin.at(36.0, 348.0, 93.0, 14.0), Color::WHITE);
            draw(layout, "rodex_icon_zeny", origin.at(19.0, 342.0, 28.0, 25.0), ORIGIN);
            let zeny_color = if zeny > own || zeny + tax > own { ZENY_OVER } else { Color::BLACK };
            right_aligned(layout, origin, (126.0, 350.0), &rodex.zeny_text, zeny_color, FONT, false);
            text(layout, origin, 135.0, 350.0, "/", ZENY_COLOR, SMALL);
            // Bold: the 1 pushed at 0xACAEB1.
            styled(layout, origin, (144.0, 350.0), &super::zeny_text(own.max(0) as u64), ZENY_COLOR, SMALL, true);

            // The fee: bg_tax (9, 377), the number right aligned at (104, 382).
            draw(layout, "rodex_bg_tax", origin.at(9.0, 377.0, 112.0, 18.0), ORIGIN);
            let tax_color = if zeny + tax > own { FEE_OVER } else { Color::BLACK };
            let tax_text = crate::features::items::windows::thousands(tax.max(0) as u64);
            right_aligned(layout, origin, (104.0, 382.0), &tax_text, tax_color, SMALL, false);

            label_button(layout, origin, clicks, (226.0, 376.0, 70.0), t(3544), ev(RodexInput::Send));
        });
    }
}

/// Window 0x108.
pub struct RodexComposeWindow {
    pub texts: Texts,
}

impl CustomWindow<ClientState> for RodexComposeWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::RodexCompose)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use korangar_interface::prelude::*;

        struct ReceiverField;
        struct TitleField;
        struct ZenyField;

        /// An input-only edit: the text is drawn by `ComposeBody`.
        macro_rules! edit {
            ($path:expr, $length:literal, $enter:expr, $focus:expr, $height:expr) => {
                text_box! {
                    ghost_text: "",
                    state: $path,
                    input_handler: DefaultHandler::<_, _, $length>::new($path, $enter),
                    focus_id: $focus,
                    hidable: false,
                    foreground_color: Color::TRANSPARENT,
                    hovered_foreground_color: Color::TRANSPARENT,
                    focused_foreground_color: Color::TRANSPARENT,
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
                    horizontal_alignment: HorizontalAlignment::Left { offset: 1.0, border: 1.0 },
                    overflow_behavior: crate::loaders::OverflowBehavior::Shrink,
                }
            };
        }

        let nothing = |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {};
        let newline = |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| queue.queue(ev(RodexInput::BodyNewline));
        let receiver = client_state().rodex().receiver();
        let title = client_state().rodex().title_text();
        let body = client_state().rodex().body_text();
        let zeny = client_state().rodex().zeny_text();
        let compose = ComposeBody {
            path: client_state().rodex(),
            texts: self.texts,
            right: RightClicks::default(),
            drag: SlotDrag::default(),
            drop: ComposeDrop,
        };
        let (x, y, width, height) = BODY;
        let elements = fixed_layout! {
            width: DESIGN.0,
            height: DESIGN.1 - TITLE,
            scale: selectors::scale_selector(DESIGN),
            children: (
                at(0.0, 0.0, DESIGN.0, DESIGN.1 - TITLE, Body::new(compose)),
                // Edits of OnCreate 0xACA280: receiver (8, 26) 150x18 and title (6, 50) 155x14 take 50 bytes, the body
                // 500, the zeny (45, 348) 84x14 13 digits.
                at(8.0, 26.0 - TITLE, 150.0, 18.0, edit!(receiver, 50, nothing, ReceiverField, 18.0)),
                at(6.0, 50.0 - TITLE, 155.0, 14.0, edit!(title, 50, nothing, TitleField, 14.0)),
                at(x, y - TITLE, width - 5.0, height, edit!(body, 500, newline, BodyField, 192.0)),
                at(x, y - TITLE, 0.0, 0.0, Body::new(BodyFocus)),
                at(45.0, 348.0 - TITLE, 84.0, 14.0, edit!(zeny, 13, nothing, ZenyField, 14.0)),
            ),
        };

        party_window!(String::new(), Self::window_class(), READ_FRAME, DESIGN, false, (elements,))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balloon() {
        // Capture social-51: OkbotOne, Lv2 Novice.
        let [level, job, code] = balloon_rows(2, 0, 150_001, "Taekwon");
        assert_eq!(level, "Lv2");
        assert_eq!(job, "Novice");
        assert_eq!(code, "813-338");
        assert_eq!(balloon_rows(1, 4046, 1, "Taekwon")[1], "Taekwon");
        assert!(TEXT_IDS.contains(&3545) && TEXT_IDS.contains(&3035));
    }
}
