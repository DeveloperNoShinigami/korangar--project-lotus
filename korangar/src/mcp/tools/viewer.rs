//! Tools for the single viewing client (w5-km12-viewer): `kg_follow_entity`, `kg_goto_bot`, `kg_watch`, plus
//! `kg_get_state.nearby_players` and the name plates of `kg_screenshot annotate`. Dev/MCP tooling only: the camera
//! follows an MCP target, with no call active the game looks and plays as before. Camera state lives in
//! [`CameraAction`] / `Mcp::{follow, follow_name, watch}`; the per-frame lookup is `Client::mcp_camera_focus` (ui.rs).

use std::time::{Duration, Instant};

use image::{Rgba, RgbaImage};
use serde_json::{Value, json};

use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json, state, wait_for, wait_seconds};
use super::super::{CameraAction, Op};
use crate::Client;
use crate::state::{ClientStatePathExt, client_state};
use crate::world::{Camera, Entity, EntityType};

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_follow_entity",
        title: "Follow entity",
        description: "Camera follow for the viewing client: centers the view on an entity by id, or on a player by name (kept across \
                      map changes: the camera finds the player again when it is in sight on the new map). unfollow: true returns to \
                      the own player. Read the result's camera for current/desired values.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "id": { "type": "integer", "description": "Entity id (must be in sight)." },
                "name": { "type": "string", "description": "Player name (case-insensitive; may be out of sight for now)." },
                "unfollow": { "type": "boolean", "description": "Stop following." },
                "wait_ms": { "type": "integer", "description": "How long to let the camera move before answering (default 800)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_goto_bot",
        title: "Go to bot",
        description: "Brings this client's character to a named player (a bot): tries the GM command @warpto first (GM accounts; works \
                      across maps), else walks with the client pathfinder when the bot is in sight. method: auto (default), warp, walk. \
                      follow (default true) also points the camera at the bot.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "Character name." },
                "method": { "type": "string", "enum": ["auto", "warp", "walk"] },
                "follow": { "type": "boolean", "description": "Point the camera at the bot (default true)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait (default 15)." }
            }, "required": ["name"] })
        },
    },
    ToolSpec {
        name: "kg_watch",
        title: "Watch bots",
        description: "Keeps the camera framing all the named players in sight (centre of the group, zoomed to fit). An empty or missing \
                      names list clears it.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "names": { "type": "array", "items": { "type": "string" }, "description": "Player names; empty clears." },
                "wait_ms": { "type": "integer", "description": "How long to let the camera move before answering (default 1500)." }
            }})
        },
    },
];

pub fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    Some(match name {
        "kg_follow_entity" => follow_entity(args, context),
        "kg_goto_bot" => goto_bot(args, context),
        "kg_watch" => watch(args, context),
        _ => return None,
    })
}

fn camera_wait(args: &Args, context: &ServerContext, action: CameraAction, default_ms: i64) -> Result<Value, String> {
    let wait = Duration::from_millis(args.int("wait_ms")?.unwrap_or(default_ms).clamp(0, 10_000) as u64);
    let first = call_json(context, Op::Camera(action))?;
    if wait.is_zero() {
        return Ok(first);
    }
    std::thread::sleep(wait);
    call_json(context, Op::Camera(CameraAction::Get))
}

fn follow_entity(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let action = if args.bool("unfollow", false) {
        CameraAction::Follow(None)
    } else if let Some(id) = args.int("id")? {
        CameraAction::Follow(Some(u32::try_from(id).map_err(|_| "id out of range.".to_owned())?))
    } else {
        CameraAction::FollowName(Some(args.required_string("name").map_err(|_| "Give id, name or unfollow.".to_owned())?))
    };
    let camera = camera_wait(args, context, action, 800)?;
    Ok(ToolResult::json(json!({ "camera": camera })))
}

fn watch(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let names: Vec<String> = match args.0.get("names") {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_lowercase).collect(),
        _ => Vec::new(),
    };
    let camera = camera_wait(args, context, CameraAction::Watch(names), 1500)?;
    Ok(ToolResult::json(json!({ "camera": camera })))
}

/// The name line of the entity details (the details can carry more lines after the name).
pub(crate) fn plate_name(entity: &Entity) -> Option<&str> {
    entity.get_details().and_then(|details| details.lines().next()).map(str::trim).filter(|name| !name.is_empty())
}

pub(crate) fn lower_name(entity: &Entity) -> Option<String> {
    plate_name(entity).map(str::to_lowercase)
}

fn entity_is_player(entity: &Entity) -> bool {
    entity.get_common().entity_type == EntityType::Player
}

fn player_in(state: &Value, name: &str) -> Option<Value> {
    state
        .get("nearby_players")?
        .as_array()?
        .iter()
        .find(|player| player["name"].as_str().is_some_and(|other| other.eq_ignore_ascii_case(name)))
        .cloned()
}

fn goto_bot(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let name = args.required_string("name")?;
    let method = args.string("method").unwrap_or_else(|| "auto".to_owned());
    if !["auto", "warp", "walk"].contains(&method.as_str()) {
        return Err(format!("Unknown method '{method}'. Use auto, warp or walk."));
    }
    let wait = wait_seconds(args, 15)?;
    if args.bool("follow", true) {
        call_json(context, Op::Camera(CameraAction::FollowName(Some(name.clone()))))?;
    }
    let near = |state: &Value| player_in(state, &name).is_some_and(|player| player["distance"].as_u64().is_some_and(|distance| distance <= 5));

    let before = state(context, 0)?;
    let mut used = match near(&before) {
        true => Some("already_near"),
        false => None,
    };
    if used.is_none() && method != "walk" {
        call_json(context, Op::Chat { text: format!("@warpto {name}") })?;
        let (_, arrived, _) = wait_for(context, wait.min(Duration::from_secs(4)), u64::MAX, |state| near(state))?;
        if arrived {
            used = Some("warp");
        }
    }
    if used.is_none() && method != "warp" {
        let current = state(context, 0)?;
        let target = player_in(&current, &name).ok_or_else(|| format!("'{name}' is not in sight and the GM warp did not work."))?;
        let x = target["position"]["x"].as_u64().unwrap_or(0).min(u16::MAX as u64) as u16;
        let y = target["position"]["y"].as_u64().unwrap_or(0).min(u16::MAX as u64) as u16;
        call_json(context, Op::MoveTo { x, y })?;
        std::thread::sleep(Duration::from_millis(400));
        let start = Instant::now();
        loop {
            let now = state(context, 0)?;
            let moving = now.pointer("/player/moving").and_then(Value::as_bool).unwrap_or(false);
            if !moving || start.elapsed() >= wait {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        used = Some("walk");
    }
    let after = state(context, 0)?;
    Ok(ToolResult::json(json!({
        "method": used,
        "arrived": near(&after),
        "map": after.get("map"),
        "position": after.pointer("/player/position"),
        "target": player_in(&after, &name),
    })))
}

impl Client {
    /// `kg_get_state.nearby_players`: the other players in sight with name, job, guild, party, position and distance.
    pub(crate) fn mcp_nearby_players_json(&self) -> Vec<Value> {
        let player_position = self.client_state.try_follow(crate::state::this_entity()).map(Entity::get_tile_position);
        let guild = self.client_state.follow(client_state().guild());
        let party = self.client_state.follow(client_state().party());
        self.client_state
            .follow(client_state().entities())
            .iter()
            .skip(1)
            .filter(|entity| entity_is_player(entity))
            .map(|entity| {
                let id = entity.get_entity_id().0;
                let position = entity.get_tile_position();
                json!({
                    "id": id,
                    "name": plate_name(entity),
                    "job_id": entity.get_job_id().0,
                    "guild": guild.hover_line(id),
                    "party": party.members.iter().any(|member| member.account_id == id).then(|| party.name.clone()),
                    "position": { "x": position.x, "y": position.y },
                    "distance": player_position.map(|player| player.x.abs_diff(position.x).max(player.y.abs_diff(position.y))),
                })
            })
            .collect()
    }

    /// Screen position (UV 0..1) and name of every named player in view, for the plates of `kg_screenshot annotate`.
    pub(crate) fn mcp_plates(&self) -> Vec<(String, f32, f32)> {
        let view_projection = self.player_camera.view_projection_matrix();
        self.client_state
            .follow(client_state().entities())
            .iter()
            .filter(|entity| entity_is_player(entity))
            .filter_map(|entity| {
                let name = plate_name(entity)?.to_owned();
                let clip = view_projection * entity.get_position().to_homogeneous();
                if clip.w <= 0.0 {
                    return None;
                }
                let screen = self.player_camera.clip_to_screen_space(clip);
                Some((name, screen.x, screen.y))
            })
            .collect()
    }
}

// ponytail: 5x7 upper-case ASCII only (lower case is upper-cased, anything else is a box); swap for a real font if plates need more.
fn glyph(character: char) -> [u8; 7] {
    match character.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x11, 0x0A, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '_' => [0, 0, 0, 0, 0, 0, 0x1F],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        ' ' => [0; 7],
        _ => [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F],
    }
}

/// Burns a plate (white text on black, 3x scale) centred 8 px under each player's feet into the screenshot.
pub(crate) fn burn_plates(image: &mut RgbaImage, plates: &[(String, f32, f32)]) {
    const SCALE: i64 = 3;
    const PAD: i64 = 3;
    let (width, height) = (i64::from(image.width()), i64::from(image.height()));
    let mut fill = |x0: i64, y0: i64, x1: i64, y1: i64, color: Rgba<u8>| {
        for y in y0.max(0)..y1.min(height) {
            for x in x0.max(0)..x1.min(width) {
                image.put_pixel(x as u32, y as u32, color);
            }
        }
    };
    for (name, u, v) in plates {
        if !(0.0..=1.0).contains(u) || !(0.0..=1.0).contains(v) {
            continue;
        }
        let characters: Vec<char> = name.chars().collect();
        let text_width = characters.len() as i64 * 6 * SCALE - SCALE;
        let left = (*u * width as f32) as i64 - text_width / 2;
        let top = (*v * height as f32) as i64 + 8;
        fill(left - PAD, top - PAD, left + text_width + PAD, top + 7 * SCALE + PAD, Rgba([255, 255, 255, 255]));
        fill(left - PAD + 1, top - PAD + 1, left + text_width + PAD - 1, top + 7 * SCALE + PAD - 1, Rgba([0, 0, 0, 255]));
        for (index, character) in characters.iter().enumerate() {
            for (row, bits) in glyph(*character).iter().enumerate() {
                for column in 0..5 {
                    if bits >> (4 - column) & 1 == 1 {
                        let x = left + (index as i64 * 6 + column) * SCALE;
                        let y = top + row as i64 * SCALE;
                        fill(x, y, x + SCALE, y + SCALE, Rgba([255, 255, 255, 255]));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plate_is_burned_under_the_feet_and_clipped() {
        let mut image = RgbaImage::from_pixel(200, 100, Rgba([10, 20, 30, 255]));
        burn_plates(&mut image, &[("Bot1".to_owned(), 0.5, 0.5), ("Off".to_owned(), 1.5, 0.5)]);
        // plate box (white border) is below the centre point, the rest of the image is untouched
        assert_eq!(image.get_pixel(100, 50), &Rgba([10, 20, 30, 255]));
        assert!((58..90).any(|y| image.get_pixel(100, y) != &Rgba([10, 20, 30, 255])));
        assert_eq!(image.get_pixel(5, 5), &Rgba([10, 20, 30, 255]));
        // the glyph table has no empty letters
        assert!(('A'..='Z').chain('0'..='9').all(|c| glyph(c) != [0; 7]));
    }
}
