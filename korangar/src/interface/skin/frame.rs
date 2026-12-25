//! Window frame recipes (`WindowFrame::Custom(recipe)`): geometry for the hit areas and the drawing.
//!
//! The skin scale of a frame is derived from the window area (`area.width / design_width`, or the width of the baked
//! art), so a window that was clamped to fit the screen (see `selectors::fit`) draws its frame at the same scale as
//! its elements.

use korangar_interface::layout::WindowLayout;
use korangar_interface::layout::area::Area;
use korangar_interface::prelude::HorizontalAlignment;
use korangar_interface::window::{CustomFrameDraw, CustomFrameGeometry};
use rust_state::State;

use super::assets::{DefaultPosition, FrameRecipe, SkinAssets};
use super::selectors;
use crate::graphics::{Color, CornerDiameter, ScreenSize, ShadowPadding};
use crate::interface::windows::WindowClass;
use crate::renderer::{LayoutExt, TextureRegion};
use crate::state::ClientState;

const SYSTEM_BUTTON: f32 = 11.0;
const SYSTEM_BUTTON_MARGIN: f32 = 3.0;
const ORIGIN: TextureRegion = TextureRegion::Pixels {
    source_x: 0.0,
    source_y: 0.0,
};

fn recipe_of(recipe: u32) -> Option<(&'static SkinAssets, &'static FrameRecipe)> {
    let assets = super::assets()?;
    Some((assets, assets.descriptor.frames.get(&recipe)?))
}

/// Pixel size of one design pixel in a window of `area`.
fn scale_of(assets: &SkinAssets, recipe: &FrameRecipe, area: Area) -> f32 {
    match recipe {
        FrameRecipe::ItemWin { design_width, .. }
        | FrameRecipe::NineSlice { design_width, .. }
        | FrameRecipe::SkillList { design_width, .. } => area.width / design_width,
        FrameRecipe::Baked { texture } => assets.texture(texture).map_or(1.0, |art| area.width / art.width),
        FrameRecipe::Plain => 1.0,
        FrameRecipe::Strip { design_width, .. } => area.width / design_width,
    }
}

/// The scale of frames whose width is not a multiple of their design width: the storage filter windows resize to
/// 140..320 wide at the skin scale of their 140 x 145 design.
fn fixed_scale(state: &State<ClientState>, recipe: u32) -> Option<f32> {
    let design = match recipe {
        super::recipe::STORAGE_FILTER => crate::features::storage::windows::FILTER_DESIGN,
        super::recipe::CART => crate::features::cart::windows::DESIGN,
        _ => return None,
    };
    Some(selectors::fit(state.get(&crate::state::client_state()), design))
}

/// Where a window of `class` opens the first time: the left edge (`None` centers it) and the top edge, from the
/// descriptor (`positions`).
pub fn default_top(state: &State<ClientState>, class: WindowClass, screen: ScreenSize, window: ScreenSize) -> Option<(Option<f32>, f32)> {
    if !selectors::original_in(state) {
        return None;
    }
    let position = super::assets()?.descriptor.positions.get(&format!("{class:?}"))?;
    Some(match *position {
        DefaultPosition::Center => (None, (screen.height - window.height) / 2.0),
        // `Left` and `AtScaled`: the left edge comes from `default_left`.
        DefaultPosition::Top(fraction) | DefaultPosition::Left(fraction) => (None, screen.height * fraction),
        DefaultPosition::Bottom | DefaultPosition::BottomLeft => (None, screen.height - window.height),
        DefaultPosition::At(left, top, design_width) => {
            let scale = window.width / design_width;
            (Some(left * scale), top * scale)
        }
        DefaultPosition::AtScaled(_, y) => (None, y * skin_factor(state)),
        // The exe divides with integer truncation.
        DefaultPosition::Exe640(x, y, dy) => (Some(((screen.width - 640.0) / 2.0).trunc() + x), (screen.height * y / 480.0).trunc() + dy),
        DefaultPosition::Wnd1024(x, y) => (Some((screen.width * x / 1024.0).trunc()), (screen.height * y / 768.0).trunc()),
        DefaultPosition::CenterOffset(x, y) => (Some((screen.width / 2.0 + x).trunc()), (screen.height / 2.0 + y).trunc()),
    })
}

fn skin_factor(state: &State<ClientState>) -> f32 {
    use crate::settings::InterfaceSettingsPathExt;
    use crate::state::{ClientStatePathExt, client_state};
    state.get(&client_state().interface_settings().skin_scale()).factor()
}

/// Where a window of `class` opens the first time: the left edge (`Left` and `AtScaled` entries in `positions`),
/// centred otherwise.
pub fn default_left(state: &State<ClientState>, class: WindowClass, screen: ScreenSize, window: ScreenSize) -> Option<f32> {
    if !selectors::original_in(state) {
        return None;
    }
    match super::assets()?.descriptor.positions.get(&format!("{class:?}"))? {
        DefaultPosition::Left(_) => Some(0.0),
        DefaultPosition::AtScaled(x, _) if *x < 0.0 => Some(screen.width + x * skin_factor(state) - window.width),
        DefaultPosition::AtScaled(x, _) => Some(x * skin_factor(state)),
        _ => None,
    }
}

/// The left edge of a window of `class` pinned to the bottom of the screen (`BottomLeft` in `positions`).
pub fn pinned_left(state: &State<ClientState>, class: WindowClass) -> Option<f32> {
    if !selectors::original_in(state) {
        return None;
    }
    match super::assets()?.descriptor.positions.get(&format!("{class:?}"))? {
        DefaultPosition::BottomLeft => Some(0.0),
        _ => None,
    }
}

/// The size step of a window of `class`: the whisper window snaps to 280 + 32 n by 120 + 32 n (kro_c1.exe
/// 0x5A9E56, message 0xE of button 7), the sub chat window to 280 + 32 n by 74 + 32 n (0x5DCF84).
/// The storage window snaps to 458 + 32 n (0x61A9AD), its filter windows to 140 + 32 n by 145 + 32 n (0x61A04F), the cart
/// window to 280 + 32 n by 120 + 32 n (0x61D390 button 7), the mirror and own shop windows likewise (0x61D750, 0x61BD00).
pub fn size_step(state: &State<ClientState>, class: WindowClass) -> Option<f32> {
    let design = match class {
        WindowClass::SubChat => crate::interface::windows::SUB_CHAT_SIZE,
        WindowClass::Storage => crate::features::storage::windows::DESIGN,
        class if crate::features::storage::FILTER_CLASSES.contains(&class) => crate::features::storage::windows::FILTER_DESIGN,
        WindowClass::Cart => crate::features::cart::windows::DESIGN,
        WindowClass::FriendList => crate::features::friends::windows::DESIGN,
        _ => (280.0, 120.0),
    };
    // The messenger resizes in rows of 23 (0x9EA62E: h -= (h - 0x3A) mod 23), the others in 32.
    let step = if class == WindowClass::FriendList { 23.0 } else { 32.0 };
    (snaps(class) && selectors::original_in(state)).then(|| step * selectors::fit(state.get(&crate::state::client_state()), design))
}

/// `true` for the classes of [`size_step`].
pub fn snaps(class: WindowClass) -> bool {
    matches!(
        class,
        WindowClass::Whisper
            | WindowClass::SubChat
            | WindowClass::Storage
            | WindowClass::Cart
            | WindowClass::VendMirror
            | WindowClass::VendMyShop
            | WindowClass::ChatRoom
            | WindowClass::FriendList
    )
        || crate::features::storage::FILTER_CLASSES.contains(&class)
}

/// The size a new window of `class` opens with: the whisper window 280 x 120 (UIWhisperWnd 0x118 x 0x78), the sub chat
/// window 300 x 95 (MakeWindow 0x6346A0), the storage window 280 x 458 (MakeWindow 0x21) and its filter windows
/// 140 x 145 (0x635B15), off their size steps until they are resized.
pub fn default_size(state: &State<ClientState>, class: WindowClass) -> Option<(f32, f32)> {
    use crate::features::friends::FriendsStatePathExt;
    use crate::state::ClientStatePathExt;
    let (width, height) = match class {
        WindowClass::SubChat => crate::interface::windows::SUB_CHAT_SIZE,
        WindowClass::Whisper => (280.0, 120.0),
        // w3-r15-chatroom: UIChatRoomWnd Create(280, 120), snapped to 280 + 32 n x 120 + 32 n (msg 0xE of button 7).
        WindowClass::ChatRoom => (280.0, 120.0),
        WindowClass::Storage => crate::features::storage::windows::DESIGN,
        WindowClass::FriendList => crate::features::friends::windows::default_design(state.get(&crate::state::client_state().friends().compact())),
        class if crate::features::storage::FILTER_CLASSES.contains(&class) => crate::features::storage::windows::FILTER_DESIGN,
        WindowClass::Cart | WindowClass::VendMirror => crate::features::cart::windows::DESIGN,
        // A timed own shop is 280 x 152 (0x620310 grows it by 0x39 - 0x15 and snaps it).
        WindowClass::VendMyShop => match state.get(&crate::state::client_state()).vending.my_timed {
            true => (280.0, 152.0),
            false => crate::features::cart::windows::DESIGN,
        },
        _ => return None,
    };
    if !selectors::original_in(state) {
        return None;
    }
    let scale = selectors::fit(state.get(&crate::state::client_state()), (width, height));
    Some((width * scale, height * scale))
}

/// Hit areas of the frame.
pub fn geometry(_state: &State<ClientState>, recipe: u32, area: Area, closable: bool) -> Option<CustomFrameGeometry> {
    // R04: the message box has no close button (OK closes it), although it stays closable (Escape, OK).
    let closable = closable && recipe != super::recipe::MESSAGE;
    let (assets, frame) = recipe_of(recipe)?;
    let scale = fixed_scale(_state, recipe).unwrap_or_else(|| scale_of(assets, frame, area));

    Some(match frame {
        FrameRecipe::ItemWin {
            title_height,
            grip,
            grip_inset,
            ..
        } => {
            let button = SYSTEM_BUTTON * scale;
            // The grip art moved in from the corner (storage: btn_resize at (w - 15, h - 15)) is also the hit area.
            let resize_area = (*grip_inset > 0.0).then(|| {
                let (width, height) = assets.texture(grip).map_or((13.0, 13.0), |texture| (texture.width, texture.height));
                Area {
                    left: area.left + area.width - (width + grip_inset) * scale,
                    top: area.top + area.height - (height + grip_inset) * scale,
                    width: width * scale,
                    height: height * scale,
                }
            });
            CustomFrameGeometry {
                // The chat block list (0x67) has no title test in its drag (LBtnDown 0xA57F40): the whole window drags.
                drag_area: Area {
                    left: area.left,
                    top: area.top,
                    width: area.width,
                    height: if recipe == super::recipe::PROHIBIT_LIST { area.height } else { title_height * scale },
                },
                close_area: closable.then_some(Area {
                    left: area.left + area.width - (SYSTEM_BUTTON_MARGIN * scale + button),
                    top: area.top + SYSTEM_BUTTON_MARGIN * scale,
                    width: button,
                    height: button,
                }),
                resize_area,
            }
        }
        FrameRecipe::SkillList { tab_width, .. } => CustomFrameGeometry {
            drag_area: Area {
                left: area.left + tab_width * scale,
                top: area.top,
                width: area.width - tab_width * scale,
                height: 20.0 * scale,
            },
            close_area: closable.then_some(Area {
                left: area.left + area.width - 16.0 * scale,
                top: area.top + 5.0 * scale,
                width: SYSTEM_BUTTON * scale,
                height: SYSTEM_BUTTON * scale,
            }),
            resize_area: None,
        },
        FrameRecipe::Baked { .. } | FrameRecipe::NineSlice { .. } => CustomFrameGeometry {
            drag_area: area,
            close_area: None,
            resize_area: None,
        },
        FrameRecipe::Plain => CustomFrameGeometry {
            drag_area: Area { height: 0.0, ..area },
            close_area: None,
            resize_area: None,
        },
        FrameRecipe::Strip { title_height, .. } => CustomFrameGeometry {
            drag_area: Area {
                height: title_height * scale,
                ..area
            },
            close_area: None,
            // The whisper window's btn_resize: 16 x 16 at (w - 15, h - 15) (kro_c1.exe 0x58E3A0, id 7).
            // w3-r15-chatroom: UIChatRoomWnd's btn_resize at the same place (0xA4E900, id 7).
            resize_area: matches!(recipe, super::recipe::WHISPER | super::recipe::CHAT_ROOM).then(|| Area {
                left: area.left + area.width - 15.0 * scale,
                top: area.top + area.height - 15.0 * scale,
                width: 16.0 * scale,
                height: 16.0 * scale,
            }),
        },
    })
}

/// Draws the frame. The window elements are in a layer above.
pub fn draw<'a>(_state: &'a State<ClientState>, recipe: u32, layout: &mut WindowLayout<'a, ClientState>, frame: &CustomFrameDraw<'a>) {
    // The Emoji List (R27) is the message box frame (RGB 206 edges, 3 px corners) with its close button.
    // The chat block list (0x67) draws the same 0x5793C0 body: 200 -> 206 edges, 3 px corners.
    let message_dialog = matches!(
        recipe,
        super::recipe::MESSAGE | super::recipe::EMOTION | super::recipe::MESSAGE_BOX | super::recipe::PROHIBIT_LIST
    );
    let bordered_dialog = matches!(
        recipe,
        super::recipe::MESSAGE
            | super::recipe::MESSAGE_BOX
            | super::recipe::EMOTION
            | super::recipe::PROHIBIT_LIST
            | super::recipe::DIALOG
            | super::recipe::GAME_OPTION
            | super::recipe::HOTKEY
            | super::recipe::MACRO
            | super::recipe::COMMAND
    );
    let dialog_at_origin = matches!(recipe, super::recipe::DIALOG | super::recipe::MESSAGE_BOX);
    let closable = frame.closable && recipe != super::recipe::MESSAGE;
    let fixed = fixed_scale(_state, recipe);
    let Some((assets, recipe)) = recipe_of(recipe) else {
        return;
    };
    let area = super::components::pixel_area(frame.area);
    let scale = fixed.unwrap_or_else(|| scale_of(assets, recipe, area));

    let draw_texture = |layout: &mut WindowLayout<'a, ClientState>, name: &str, mut target: Area, region: TextureRegion| {
        if let Some(texture) = assets.texture(name) {
            if assets.descriptor.textures.get(name).is_some_and(|path| path.starts_with("make_character_ver2\\")) {
                target.left += scale;
                target.top += scale;
            }
            layout.add_texture_region(
                super::components::pixel_area(target),
                texture.texture.clone(),
                Color::WHITE,
                region,
                scale,
            );
        }
    };
    let size_of = |name: &str| {
        assets
            .texture(name)
            .map_or((0.0, 0.0), |texture| (texture.width * scale, texture.height * scale))
    };

    match recipe {
        // Invisible, but it covers the window area exactly: kg_window_tree attributes the elements by that rect.
        FrameRecipe::Plain | FrameRecipe::Strip { .. } => layout.add_rectangle(
            area,
            CornerDiameter::uniform(0.0),
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            ShadowPadding::default(),
        ),
        FrameRecipe::SkillList { tab_width, .. } => {
            let tab_width = *tab_width;
            let rect = |left: f32, top: f32, width: f32, height: f32| Area {
                left: area.left + left * scale,
                top: area.top + top * scale,
                width: width * scale,
                height: height * scale,
            };
            let fill = |layout: &mut WindowLayout<'a, ClientState>, target: Area, color: Color| {
                layout.add_rectangle(target, CornerDiameter::uniform(0.0), color, Color::TRANSPARENT, ShadowPadding::uniform(0.0));
            };
            let design_width = area.width / scale;
            let design_height = area.height / scale;
            // Invisible over the whole window: marks where the instructions of this window start (kg_window_tree).
            fill(layout, area, Color::TRANSPARENT);
            fill(layout, rect(tab_width, 0.0, design_width - tab_width, design_height), Color::WHITE);
            // 0xC3C3C3 outlines (RGB 198 after the 16 bit upload) at (tw,0,W-tw,H) and (tw+2,2,W-tw-4,H-4).
            let edge = Color::rgb_u8(198, 198, 198);
            for inset in [0.0, 2.0] {
                let (left, top) = (tab_width + inset, inset);
                let (width, height) = (design_width - tab_width - 2.0 * inset, design_height - 2.0 * inset);
                fill(layout, rect(left, top, width, 1.0), edge);
                fill(layout, rect(left, top + height - 1.0, width, 1.0), edge);
                fill(layout, rect(left, top, 1.0, height), edge);
                fill(layout, rect(left + width - 1.0, top, 1.0, height), edge);
            }
            // Bars: both caps, then ceil((W-tw-24)/5) mid tiles from tw+12 (drawn last, over the right cap).
            for (prefix, top, height) in [("skill_upbar", 0.0, 20.0), ("skill_botbar", design_height - 32.0, 32.0)] {
                let tiles = ((design_width - tab_width - 24.0) / 5.0).ceil();
                draw_texture(layout, &format!("{prefix}_left"), rect(tab_width, top, 12.0, height), ORIGIN);
                draw_texture(layout, &format!("{prefix}_right"), rect(design_width - 12.0, top, 12.0, height), ORIGIN);
                draw_texture(
                    layout,
                    &format!("{prefix}_mid"),
                    rect(tab_width + 12.0, top, tiles * 5.0, height),
                    TextureRegion::Repeat,
                );
            }
            let button = |left: f32| rect(left, 5.0, SYSTEM_BUTTON, SYSTEM_BUTTON);
            draw_texture(layout, "sys_base", button(22.0), ORIGIN);
            draw_texture(layout, "sys_mini", button(design_width - 30.0), ORIGIN);
            if closable {
                draw_texture(
                    layout,
                    if frame.close_hovered { "sys_close_hover" } else { "sys_close" },
                    button(design_width - 16.0),
                    ORIGIN,
                );
            }
            // Title (msg 0x11B) size 12: white at (41,6), black at (40,5).
            for (offset, color) in [(1.0, Color::WHITE), (0.0, Color::BLACK)] {
                layout.add_bitmap_text(
                    rect(40.0 + offset, 5.0 + offset, 200.0, 12.0),
                    frame.title,
                    color,
                    HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                    12,
                    false,
                    scale,
                );
            }
        }
        FrameRecipe::Baked { texture } => {
            // The baked art is the window: drawn 1:1 over the whole area. When the window is taller than the art (shortcut
            // bar with 2+ rows) the clipped art no longer covers the area, so an invisible rectangle marks where the
            // instructions of this window start (see kg_window_tree).
            layout.add_rectangle(
                area,
                CornerDiameter::uniform(0.0),
                Color::TRANSPARENT,
                Color::TRANSPARENT,
                ShadowPadding::uniform(0.0),
            );
            draw_texture(layout, texture, area, ORIGIN);
        }
        FrameRecipe::NineSlice { prefix, background, .. } => {
            // Invisible; marks where the instructions of this window start (see kg_window_tree), as no slice covers the area.
            layout.add_rectangle(
                area,
                CornerDiameter::uniform(0.0),
                Color::TRANSPARENT,
                Color::TRANSPARENT,
                ShadowPadding::uniform(0.0),
            );
            let (corner_width, corner_height) = size_of(&format!("{prefix}_lu"));
            let (right_width, bottom_height) = size_of(&format!("{prefix}_rd"));
            let inner_width = (area.width - corner_width - right_width).max(0.0);
            let inner_height = (area.height - corner_height - bottom_height).max(0.0);
            let cell = |left: f32, top: f32, width: f32, height: f32| Area {
                left: area.left + left,
                top: area.top + top,
                width,
                height,
            };

            draw_texture(layout, background, cell(corner_width, corner_height, inner_width, inner_height), TextureRegion::Repeat);
            draw_texture(layout, &format!("{prefix}_mu"), cell(corner_width, 0.0, inner_width, corner_height), TextureRegion::Repeat);
            draw_texture(
                layout,
                &format!("{prefix}_md"),
                cell(corner_width, area.height - bottom_height, inner_width, bottom_height),
                TextureRegion::Repeat,
            );
            draw_texture(layout, &format!("{prefix}_lm"), cell(0.0, corner_height, corner_width, inner_height), TextureRegion::Repeat);
            draw_texture(
                layout,
                &format!("{prefix}_rm"),
                cell(area.width - right_width, corner_height, right_width, inner_height),
                TextureRegion::Repeat,
            );
            draw_texture(layout, &format!("{prefix}_lu"), cell(0.0, 0.0, corner_width, corner_height), ORIGIN);
            draw_texture(layout, &format!("{prefix}_ru"), cell(area.width - right_width, 0.0, right_width, corner_height), ORIGIN);
            draw_texture(layout, &format!("{prefix}_ld"), cell(0.0, area.height - bottom_height, corner_width, bottom_height), ORIGIN);
            draw_texture(
                layout,
                &format!("{prefix}_rd"),
                cell(area.width - right_width, area.height - bottom_height, right_width, bottom_height),
                ORIGIN,
            );
        }
        FrameRecipe::ItemWin {
            title_height,
            left,
            mid,
            right,
            base,
            mini,
            mini_gap,
            close,
            grip,
            grip_inset,
            body,
            footer,
            title,
            title_size,
            title_left,
            title_top,
            ..
        } => {
            // The body is a plain rectangle over the whole window; it also is the element that marks where the
            // instructions of this window start (see kg_window_tree).
            // Magenta (the transparent colour of the original art) leaves the body undrawn: the window art covers it.
            let body_color = match *body {
                (255, 0, 255) => Color::TRANSPARENT,
                (red, green, blue) => Color::rgb_u8(red, green, blue),
            };
            // kro_c1.exe 0x585540 / captures social-30, social-31: the DIALOG (UIMessageBox) body and its border start at
            // the window origin; the other bordered recipes keep their one pixel offset.
            let body_area = if bordered_dialog && !dialog_at_origin { Area { left: area.left + scale, ..area } } else { area };
            let corner = if message_dialog { 3 } else { 2 };
            layout.add_rectangle(area, CornerDiameter::uniform(0.0),
                if bordered_dialog { Color::TRANSPARENT } else { body_color },
                Color::TRANSPARENT, ShadowPadding::uniform(0.0));
            if bordered_dialog {
                layout.add_rectangle(Area { height: body_area.height - corner as f32 * scale, ..body_area },
                    CornerDiameter::uniform(0.0), body_color, Color::TRANSPARENT, ShadowPadding::uniform(0.0));
                for row in 0..corner {
                    let inset = (row + 1) as f32 * scale;
                    layout.add_rectangle(Area { left: body_area.left + inset,
                        top: body_area.top + body_area.height - (corner-row) as f32 * scale,
                        width: body_area.width - 2.0 * inset, height: scale },
                        CornerDiameter::uniform(0.0), body_color, Color::TRANSPARENT, ShadowPadding::uniform(0.0));
                }
            }

            let strip_height = title_height * scale;
            let cap = assets.texture(left).map_or(12.0, |texture| texture.width) * scale;
            let right_cap = assets.texture(right).map_or(12.0, |texture| texture.width) * scale;

            draw_texture(
                layout,
                left,
                Area {
                    left: area.left,
                    top: area.top,
                    width: cap,
                    height: strip_height,
                },
                ORIGIN,
            );
            draw_texture(
                layout,
                mid,
                Area {
                    left: area.left + cap,
                    top: area.top,
                    width: (area.width - cap - right_cap).max(0.0),
                    height: strip_height,
                },
                TextureRegion::Repeat,
            );
            draw_texture(
                layout,
                right,
                Area {
                    left: area.left + area.width - right_cap,
                    top: area.top,
                    width: right_cap,
                    height: strip_height,
                },
                ORIGIN,
            );

            let button = SYSTEM_BUTTON * scale;
            let button_top = area.top + SYSTEM_BUTTON_MARGIN * scale;
            let close_left = area.left + area.width - (SYSTEM_BUTTON_MARGIN * scale + button);
            let button_area = |left: f32| Area {
                left,
                top: button_top,
                width: button,
                height: button,
            };

            draw_texture(layout, base, button_area(area.left + SYSTEM_BUTTON_MARGIN * scale), ORIGIN);
            if let Some(mini) = mini {
                draw_texture(layout, mini, button_area(close_left - button - *mini_gap * scale), ORIGIN);
            }
            if closable {
                let name = match frame.close_hovered {
                    true => format!("{close}_hover"),
                    false => close.clone(),
                };
                draw_texture(layout, &name, button_area(close_left), ORIGIN);
            }

            // A strip tiled along the bottom edge (the button band of message boxes).
            if let Some(footer) = footer {
                let (_, band) = size_of(footer);
                let band_area = Area {
                        left: area.left,
                        top: area.top + area.height - band,
                        width: area.width,
                        height: band,
                    };
                if bordered_dialog {
                    // Drawn once, one pixel in from each side and without the bottom row: the edge rectangles below
                    // paint those side columns, the bottom row and the stepped corner pixels (corner 2: the row above
                    // the bottom one is inset by one pixel, the bottom row is the edge line).
                    layout.with_clip(
                        Area {
                            left: body_area.left + scale,
                            top: band_area.top,
                            width: body_area.width - 2.0 * scale,
                            height: band - (corner - 1) as f32 * scale,
                        },
                        |layout| draw_texture(layout, footer, band_area, TextureRegion::Repeat),
                    );
                } else {
                    draw_texture(layout, footer, band_area, TextureRegion::Repeat);
                }
            }

            // Opaque one-pixel edges and the original stepped bottom corners. The normal
            // dialog is RGB 198; Message uses RGB 206. Draw after the texture instructions.
            if bordered_dialog {
                layout.with_layer(|layout| {
                    let edge_color = if message_dialog { Color::rgb_u8(206,206,206) } else { Color::rgb_u8(198,198,198) };
                    let mut edges = vec![
                        Area { left: body_area.left, top: area.top + strip_height,
                            width: scale, height: area.height - strip_height - corner as f32 * scale },
                        Area { left: body_area.left + body_area.width - scale, top: area.top + strip_height,
                            width: scale, height: area.height - strip_height - corner as f32 * scale },
                        Area { left: body_area.left + corner as f32 * scale, top: area.top + area.height - scale,
                            width: area.width - 2.0 * corner as f32 * scale, height: scale },
                    ];
                    for row in 0..corner-1 {
                        let inset = (row+1) as f32 * scale;
                        for left in [body_area.left+inset, body_area.left+body_area.width-inset-scale] {
                            edges.push(Area { left, top: area.top+area.height-(corner-row) as f32*scale,
                                width: scale, height: scale });
                        }
                    }
                    for edge in edges {
                        layout.add_rectangle(edge, CornerDiameter::uniform(0.0), edge_color,
                            Color::TRANSPARENT, ShadowPadding::uniform(0.0));
                    }
                    if footer.is_some() {
                        // R04: the middle band starts with a white body row and a grey rule.
                        for (offset,color) in [(29.0,body_color),(28.0,edge_color)] {
                            layout.add_rectangle(Area { left: body_area.left+scale, top: area.top+area.height-offset*scale,
                                width: area.width-2.0*scale, height: scale }, CornerDiameter::uniform(0.0),
                                color, Color::TRANSPARENT, ShadowPadding::uniform(0.0));
                        }
                        // First edge texel of basic_interface/btnbar_left.bmp (21x21) and its right cap.
                        for left in [body_area.left,body_area.left+body_area.width-scale] {
                            layout.add_rectangle(Area { left, top: area.top+area.height-21.0*scale,
                                width: scale,height: scale }, CornerDiameter::uniform(0.0),Color::rgb_u8(189,189,189),
                                Color::TRANSPARENT,ShadowPadding::uniform(0.0));
                        }
                    }
                });
            }

            // Resizable windows get the grip art in the bottom right corner.
            if frame.resizable {
                let (grip_width, grip_height) = size_of(grip);
                draw_texture(
                    layout,
                    grip,
                    Area {
                        left: area.left + area.width - grip_width - grip_inset * scale,
                        top: area.top + area.height - grip_height - grip_inset * scale,
                        width: grip_width,
                        height: grip_height,
                    },
                    ORIGIN,
                );
            }

            // Title: dark text over a one pixel white shadow.
            if *title {
                let title_area = |offset: f32| Area {
                    left: area.left + *title_left * scale + offset,
                    top: area.top + *title_top * scale + offset,
                    width: (area.width - 70.0 * scale).max(0.0),
                    height: strip_height,
                };
                for (offset, color) in [(scale, Color::WHITE), (0.0, Color::BLACK)] {
                    layout.add_bitmap_text(
                        title_area(offset),
                        frame.title,
                        color,
                        HorizontalAlignment::Left { offset: 0.0, border: 0.0 },
                        *title_size as u8,
                        false,
                        scale,
                    );
                }
            }
        }
    }
}
