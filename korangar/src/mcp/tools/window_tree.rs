//! `kg_window_tree`: what the interface actually drew, per window.
//!
//! The "original look" oracle of the Phase 2 verifier. For every open window it
//! lists the render instructions that fell inside the window's area, in draw
//! order: solid rectangles, sprites/textures (with the texture name), SDF icons
//! and text (with the string). Rectangles are in window pixels (the same frame
//! as `kg_screenshot` and `kg_click_screen`), so a verifier can compare a
//! window with `ui-reference.md` / the extracted BMP: texture names, rects, texts.
//!
//! How it works: the interface renderer already keeps the rectangle/sprite/glyph
//! instructions of the last frame (`InterfaceRenderer::get_instructions`). Glyph
//! instructions have no string, so the renderer has a small text probe
//! (`InterfaceRenderer::probe_*`, only recording while a request is pending) that
//! remembers each string and the glyph range it produced. A request enables the
//! probe, is answered after the next rendered frame (like `kg_screenshot`), and
//! the instructions are attributed to windows by draw order: a window is drawn
//! completely before the next one (windows are listed back to front by
//! `Interface::windows_info`) and starts with an element that covers exactly its
//! area (the background), which marks where its instructions begin. Windows
//! often overlap (every new window opens at the same default position), so
//! containment alone cannot tell them apart. Elements that lie outside the
//! reported area of their window carry `outside_rect: true` (the reported area is
//! the layout size of the last frame and can be smaller than what is drawn);
//! elements drawn before the first window starts (world overlays, HUD
//! renderers) are listed under `unattributed`.
//!
//! Limits: instructions carry no element ids (the interface crate has none at
//! render time), so elements are identified by kind, order and rect. Text is the
//! string as laid out (already translated, already truncated by the layout).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::mpsc::Sender;

use serde_json::{Value, json};

use super::super::server::{Args, ServerContext, ToolResult, ToolSpec, call_json};
use crate::Client;
use crate::graphics::InterfaceRectangleInstruction;
use crate::mcp::{MainReply, Op};

/// Maximum elements listed per window when the caller gives no limit.
const DEFAULT_MAX_ELEMENTS: usize = 200;
/// Frames to wait for an interface frame that contains instructions.
const MAX_ATTEMPTS: u32 = 8;

/// What `kg_window_tree` asks the main thread for.
#[derive(Debug)]
pub struct WindowTreeOp {
    /// Only windows whose class equals (case-insensitive) or whose title contains this text.
    pub window: Option<String>,
    /// Only these element kinds: `rect`, `sprite`, `sdf`, `text`.
    pub kinds: Vec<String>,
    /// Elements listed per window (the counts always cover everything).
    pub max_elements: usize,
}

pub(in crate::mcp) const TOOLS: &[ToolSpec] = &[ToolSpec {
    name: "kg_window_tree",
    title: "Window render tree",
    description: "What the interface drew in the last frame, per open window (back to front): the window class, title, pixel rect and \
                  the elements inside it in draw order - rect (solid rectangles), sprite (textures, with the texture name), sdf \
                  (icons) and text (with the string) - each with pixel x/y/w/h and color. Pixels are those of kg_screenshot and \
                  kg_click_screen. texts and textures list the strings and unique texture names of the window. Elements drawn after a \
                  window and before the next one belong to it (outside_rect marks those outside the reported area, for \
                  example tooltips after the last window); elements before the first window are unattributed. Use it to check a window against the original \
                  client's layout: texture names, rects and texts. Elements have no ids; they are identified by kind, order and rect.",
    read_only: true,
    schema: || {
        json!({ "type": "object", "properties": {
            "window": { "type": "string", "description": "Only windows whose class equals this (case-insensitive, for example Inventory) or whose title contains it." },
            "kinds": { "type": "array", "items": { "type": "string", "enum": ["rect", "sprite", "sdf", "text"] }, "description": "Only list these element kinds (counts still cover all kinds)." },
            "max_elements": { "type": "integer", "description": "Elements listed per window (default 200, max 5000); counts, texts and textures are never truncated." }
        }})
    },
}];

pub(in crate::mcp) fn call(name: &str, args: &Args, context: &ServerContext) -> Option<Result<ToolResult, String>> {
    match name {
        "kg_window_tree" => Some(run(args, context)),
        _ => None,
    }
}

fn run(args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    let kinds = match args.0.get("kinds") {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_lowercase).collect::<Vec<_>>(),
        Some(Value::String(text)) if !text.is_empty() => vec![text.to_lowercase()],
        _ => Vec::new(),
    };
    if let Some(unknown) = kinds.iter().find(|kind| !["rect", "sprite", "sdf", "text"].contains(&kind.as_str())) {
        return Err(format!("Unknown kind '{unknown}'. Use rect, sprite, sdf or text."));
    }
    let max_elements = args.int("max_elements")?.unwrap_or(DEFAULT_MAX_ELEMENTS as i64).clamp(0, 5_000) as usize;
    let op = WindowTreeOp {
        window: args.string("window").filter(|text| !text.is_empty()),
        kinds,
        max_elements,
    };
    Ok(ToolResult::json(call_json(context, Op::WindowTree(op))?))
}

type Reply = Sender<Result<MainReply, String>>;

/// Requests waiting for a rendered frame: (what to answer, where, attempts so far).
static PENDING: Mutex<Vec<(WindowTreeOp, Reply, u32)>> = Mutex::new(Vec::new());

/// One drawn element in window pixels.
struct Element {
    kind: &'static str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: [f32; 4],
    texture: Option<String>,
    text: Option<String>,
}

impl Element {
    fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    fn to_json(&self, outside: bool) -> Value {
        let round = |value: f32| (value * 10.0).round() / 10.0;
        let mut value = json!({
            "kind": self.kind,
            "x": round(self.x),
            "y": round(self.y),
            "w": round(self.width),
            "h": round(self.height),
            "color": hex_color(self.color),
        });
        if let Some(texture) = &self.texture {
            value["texture"] = json!(texture);
        }
        if let Some(text) = &self.text {
            value["text"] = json!(text);
        }
        if outside {
            value["outside_rect"] = json!(true);
        }
        value
    }
}

fn hex_color(color: [f32; 4]) -> String {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}{:02X}", byte(color[0]), byte(color[1]), byte(color[2]), byte(color[3]))
}

/// `Texture("name")` (the Debug form of a texture) to `name`.
fn texture_name(texture: &impl std::fmt::Debug) -> String {
    let text = format!("{texture:?}");
    text.strip_prefix("Texture(\"")
        .and_then(|rest| rest.strip_suffix("\")"))
        .unwrap_or(&text)
        .to_owned()
}

/// A window rectangle in pixels.
struct WindowArea {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl WindowArea {
    fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.left - 2.0 && x <= self.right + 2.0 && y >= self.top - 2.0 && y <= self.bottom + 2.0
    }

    /// The element covers exactly this window: it is the window's background (or frame texture).
    fn is_covered_by(&self, element: &Element) -> bool {
        const TOLERANCE: f32 = 3.0;
        (element.x - self.left).abs() <= TOLERANCE
            && (element.y - self.top).abs() <= TOLERANCE
            && (element.x + element.width - self.right).abs() <= TOLERANCE
            && (element.y + element.height - self.bottom).abs() <= TOLERANCE
    }
}

#[derive(Default)]
struct Bucket {
    counts: BTreeMap<&'static str, usize>,
    texts: Vec<String>,
    textures: Vec<String>,
    elements: Vec<Value>,
    truncated: bool,
}

impl Bucket {
    fn add(&mut self, element: &Element, outside: bool, op: &WindowTreeOp) {
        *self.counts.entry(element.kind).or_default() += 1;
        if let Some(text) = &element.text {
            self.texts.push(text.clone());
        }
        if let Some(texture) = &element.texture
            && !self.textures.contains(texture)
        {
            self.textures.push(texture.clone());
        }
        if op.kinds.is_empty() || op.kinds.iter().any(|kind| kind == element.kind) {
            if self.elements.len() < op.max_elements {
                self.elements.push(element.to_json(outside));
            } else {
                self.truncated = true;
            }
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "counts": self.counts,
            "texts": self.texts,
            "textures": self.textures,
            "elements": self.elements,
            "elements_truncated": self.truncated,
        })
    }
}

impl Client {
    /// Starts a `kg_window_tree`: the text probe records during the frame that
    /// is rendered next, the answer follows in [`Self::mcp_window_tree_finish`].
    pub(crate) fn mcp_window_tree_start(&mut self, op: WindowTreeOp, reply: Reply) {
        self.interface_renderer.probe_set(true);
        PENDING.lock().unwrap().push((op, reply, 0));
    }

    /// Answers the pending `kg_window_tree` requests from the frame that was
    /// just rendered. Called from `mcp_after_frame`.
    pub(crate) fn mcp_window_tree_finish(&mut self) {
        let mut pending = std::mem::take(&mut *PENDING.lock().unwrap());
        if pending.is_empty() {
            return;
        }

        let drawn = self.interface_renderer.get_instructions().len();
        let any_window = self.show_interface && !self.interface.windows_info().is_empty();
        if drawn == 0 && any_window {
            // No interface frame was rendered yet (the first frames, a lost surface): try again.
            for (_, _, attempts) in pending.iter_mut() {
                *attempts += 1;
            }
            let (retry, dropped): (Vec<_>, Vec<_>) = pending.into_iter().partition(|(_, _, attempts)| *attempts < MAX_ATTEMPTS);
            for (_, reply, _) in dropped {
                let _ = reply.send(Err("No interface frame was rendered (kg_window_tree gave up).".to_owned()));
            }
            let mut queue = PENDING.lock().unwrap();
            queue.extend(retry);
            if queue.is_empty() {
                self.interface_renderer.probe_set(false);
            }
            return;
        }

        let elements = self.mcp_window_tree_elements();
        self.interface_renderer.probe_set(false);
        for (op, reply, _) in pending {
            let answer = self.mcp_window_tree_json(&elements, &op);
            let _ = reply.send(Ok(MainReply::Json(answer)));
        }
    }

    /// The drawn elements of the last frame in draw order, in window pixels (the text probe must still hold its entries).
    fn mcp_window_tree_elements(&self) -> Vec<Element> {
        let Some(size) = self.window.as_ref().map(|window| window.inner_size()) else {
            return Vec::new();
        };
        let (screen_width, screen_height) = (size.width as f32, size.height as f32);
        let instructions = self.interface_renderer.get_instructions();
        let probes = self.interface_renderer.probe_entries();
        let mut text_at: BTreeMap<usize, usize> = BTreeMap::new();
        for (index, probe) in probes.iter().enumerate() {
            if probe.last > probe.first && probe.last <= instructions.len() {
                text_at.insert(probe.first, index);
            }
        }

        let mut elements = Vec::with_capacity(instructions.len());
        let mut skip_until = 0;
        for (index, instruction) in instructions.iter().enumerate() {
            if let Some(&probe_index) = text_at.get(&index) {
                let probe = &probes[probe_index];
                skip_until = skip_until.max(probe.last);
                // Bounding box of the glyphs that were actually drawn.
                let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for glyph in &instructions[probe.first..probe.last] {
                    if let InterfaceRectangleInstruction::Text {
                        screen_position,
                        screen_size,
                        ..
                    }
                    | InterfaceRectangleInstruction::Solid {
                        screen_position,
                        screen_size,
                        ..
                    } = glyph
                    {
                        // The glyph sizes can be negative in y (the font loader's min/max are swapped), so use both corners.
                        let (x0, x1) = (screen_position.left, screen_position.left + screen_size.width);
                        let (y0, y1) = (screen_position.top, screen_position.top + screen_size.height);
                        left = left.min(x0.min(x1));
                        right = right.max(x0.max(x1));
                        top = top.min(y0.min(y1));
                        bottom = bottom.max(y0.max(y1));
                    }
                }
                if left <= right {
                    elements.push(Element {
                        kind: "text",
                        x: left * screen_width,
                        y: top * screen_height,
                        width: (right - left) * screen_width,
                        height: (bottom - top) * screen_height,
                        color: [probe.color.red, probe.color.green, probe.color.blue, probe.color.alpha],
                        texture: None,
                        text: Some(probe.text.clone()),
                    });
                }
            }
            if index < skip_until {
                continue;
            }

            let element = match instruction {
                InterfaceRectangleInstruction::Solid {
                    screen_position,
                    screen_size,
                    color,
                    ..
                } => Some(("rect", screen_position, screen_size, color, None)),
                InterfaceRectangleInstruction::Sprite {
                    screen_position,
                    screen_size,
                    color,
                    texture,
                    ..
                } => Some((
                    "sprite",
                    screen_position,
                    screen_size,
                    color,
                    Some(texture_name(texture.as_ref())),
                )),
                InterfaceRectangleInstruction::Sdf {
                    screen_position,
                    screen_size,
                    color,
                    texture,
                    ..
                } => Some(("sdf", screen_position, screen_size, color, Some(texture_name(texture.as_ref())))),
                // Glyphs without a probe entry (probe was off while they were drawn).
                InterfaceRectangleInstruction::Text { .. } => None,
            };
            if let Some((kind, position, size, color, texture)) = element {
                elements.push(Element {
                    kind,
                    x: position.left * screen_width,
                    y: position.top * screen_height,
                    width: size.width * screen_width,
                    height: size.height * screen_height,
                    color: [color.red, color.green, color.blue, color.alpha],
                    texture,
                    text: None,
                });
            }
        }
        elements
    }

    fn mcp_window_tree_json(&mut self, elements: &[Element], op: &WindowTreeOp) -> Value {
        let ui = self.mcp_ui_json(false);
        let windows = ui["windows"].as_array().cloned().unwrap_or_default();
        let areas: Vec<WindowArea> = windows
            .iter()
            .map(|window| {
                let rect = &window["rect"];
                let number = |key: &str| rect[key].as_f64().unwrap_or(0.0) as f32;
                WindowArea {
                    left: number("x"),
                    top: number("y"),
                    right: number("x") + number("width"),
                    bottom: number("y") + number("height"),
                }
            })
            .collect();

        let mut buckets: Vec<Bucket> = areas.iter().map(|_| Bucket::default()).collect();
        let mut started = vec![false; areas.len()];
        let mut unattributed = Bucket::default();
        let mut current: Option<usize> = None;
        let mut next = 0;
        for element in elements {
            // An element that covers exactly one of the next windows starts that window.
            if let Some(index) = (next..areas.len()).find(|&index| areas[index].is_covered_by(element)) {
                started[index] = true;
                current = Some(index);
                next = index + 1;
                buckets[index].add(element, false, op);
                continue;
            }
            // Everything drawn after a window's start and before the next window's start belongs to that window,
            // also where it lies outside the area the interface reported (flagged outside_rect).
            match current {
                Some(index) => buckets[index].add(element, !areas[index].contains(element.center()), op),
                None => unattributed.add(element, false, op),
            }
        }

        let wanted = op.window.as_ref().map(|text| text.to_lowercase());
        let listed: Vec<Value> = windows
            .iter()
            .zip(buckets.iter().zip(started.iter()))
            .filter(|(window, _)| match &wanted {
                None => true,
                Some(wanted) => {
                    window["class"].as_str().is_some_and(|class| class.to_lowercase() == *wanted)
                        || window["title"].as_str().is_some_and(|title| title.to_lowercase().contains(wanted))
                }
            })
            .map(|(window, (bucket, started))| {
                let mut entry = bucket.to_json();
                entry["background_found"] = json!(started);
                for key in ["class", "id", "title", "top", "rect"] {
                    entry[key] = window[key].clone();
                }
                entry
            })
            .collect();

        json!({
            "screen": ui["screen"],
            "frame_elements": elements.len(),
            "windows": listed,
            "unattributed": unattributed.to_json(),
        })
    }
}
