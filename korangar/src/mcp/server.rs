//! Minimal, dependency-light MCP server: Streamable HTTP transport (JSON
//! responses only, no SSE) on the loopback interface. Modelled on the GRF
//! Editor reference implementation (`GRFEditor/Mcp/McpServer.cs`).
//!
//! - `POST /mcp` with a JSON-RPC message or batch. Requests get `200` with a
//!   JSON body; notifications and responses get `202`.
//! - `GET` (or any other method) on `/mcp` gets `405` (no server-initiated
//!   stream is offered).
//! - `Host` must be a loopback name and `Origin`, if present, a loopback
//!   origin; otherwise `403` (DNS rebinding protection).
//!
//! Tool handlers run on the connection thread. Anything that touches the game
//! is sent to the main thread as an [`Op`] and awaited with a timeout.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};

use super::features::emotion_by_name;
use super::tools;
use super::{
    CameraAction, InteractKind, ItemSelector, MainCall, MainReply, McpShared, Op, SERVER_NAME, ScreenButton, SkillTarget, WindowAction,
};

const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
/// How long a tool waits for the main loop to pick up a call.
const MAIN_THREAD_TIMEOUT: Duration = Duration::from_secs(10);

const INSTRUCTIONS: &str = "Korangar dev client (Ragnarok Online). Tools drive the running game like a player: \
kg_get_state first, then kg_login -> kg_select_character (or kg_create_character) -> in-game tools. \
GM @commands are sent with kg_chat and only work on GM accounts. kg_screenshot returns the rendered frame. \
Character tools: kg_equip/kg_unequip, kg_skill_list/kg_skill_level_up/kg_cast_skill, kg_stat_up, kg_emote, \
kg_shop_* (NPC shops) and kg_friend_* (friend list). Interface tools: kg_toggle_window, kg_close_top_window, \
kg_toggle_interface, kg_camera, kg_click_screen (mouse hit testing), kg_get_state.ui (windows and their contents). \
World tools: kg_use_warp, kg_click_entity, kg_target_player. Characters: kg_delete_character, kg_switch_slot. \
Events: kg_events and kg_wait_for (damage, deaths, level-ups, items, map changes, server messages). Test tools: kg_get_state with compact=true (small polling state), kg_wait_state (wait until phase/map/window/inventory/HP predicates hold), kg_window_tree (what each window drew: rects, textures, texts), kg_key and kg_mouse (raw keyboard and mouse input: shortcuts, drag and drop, wheel).";

pub(in crate::mcp) struct ServerContext {
    shared: Arc<McpShared>,
    main: Mutex<Sender<MainCall>>,
}

/// Binds the first free loopback port in `[preferred, preferred + attempts)`
/// and starts the accept thread.
pub fn start(preferred: u16, attempts: u16, shared: Arc<McpShared>, main: Sender<MainCall>) -> Result<u16, String> {
    let mut last_error = String::from("no port tried");
    let mut bound = None;

    for port in preferred..preferred.saturating_add(attempts) {
        match TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))) {
            Ok(listener) => {
                bound = Some((listener, port));
                break;
            }
            Err(error) => last_error = format!("port {port}: {error}"),
        }
    }

    let (listener, port) = bound.ok_or(last_error)?;
    let context = Arc::new(ServerContext {
        shared,
        main: Mutex::new(main),
    });

    std::thread::Builder::new()
        .name("mcp accept".to_owned())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let context = context.clone();
                let _ = std::thread::Builder::new()
                    .name("mcp connection".to_owned())
                    .spawn(move || handle_connection(stream, context));
            }
        })
        .map_err(|error| error.to_string())?;

    Ok(port)
}

// ------------------------------------------------------------------ HTTP

struct HttpRequest {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn handle_connection(stream: TcpStream, context: Arc<ServerContext>) {
    context.shared.open_connections.fetch_add(1, Ordering::Relaxed);
    let _ = stream.set_nodelay(true);

    let mut writer = match stream.try_clone() {
        Ok(writer) => writer,
        Err(_) => {
            context.shared.open_connections.fetch_sub(1, Ordering::Relaxed);
            return;
        }
    };
    let mut reader = BufReader::new(stream);

    loop {
        let request = match read_request(&mut reader) {
            Ok(Some(request)) => request,
            Ok(None) => break,
            Err(error) => {
                let _ = write_response(&mut writer, 400, "Bad Request", Some("text/plain"), error.as_bytes(), false, &[]);
                break;
            }
        };

        let keep_alive = !request.header("connection").is_some_and(|value| value.eq_ignore_ascii_case("close"));

        if handle_request(&request, &mut writer, keep_alive, &context).is_err() || !keep_alive {
            break;
        }
    }

    context.shared.open_connections.fetch_sub(1, Ordering::Relaxed);
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Result<Option<HttpRequest>, String> {
    let mut header_bytes = 0usize;
    let mut request_line = String::new();

    // Skip empty lines between pipelined requests.
    loop {
        request_line.clear();
        let read = reader.read_line(&mut request_line).map_err(|error| error.to_string())?;
        if read == 0 {
            return Ok(None);
        }
        header_bytes += read;
        if !request_line.trim().is_empty() {
            break;
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or("malformed request line")?.to_ascii_uppercase();
    let path = parts.next().ok_or("malformed request line")?.to_owned();

    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).map_err(|error| error.to_string())?;
        if read == 0 {
            return Err("connection closed in headers".to_owned());
        }
        header_bytes += read;
        if header_bytes > MAX_HEADER_BYTES {
            return Err("HTTP header too large".to_owned());
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            headers.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }

    let mut request = HttpRequest {
        method,
        path,
        headers,
        body: Vec::new(),
    };

    if request
        .header("transfer-encoding")
        .is_some_and(|value| value.eq_ignore_ascii_case("chunked"))
    {
        loop {
            let mut size_line = String::new();
            reader.read_line(&mut size_line).map_err(|error| error.to_string())?;
            let size_text = size_line.trim().split(';').next().unwrap_or("0");
            let size = usize::from_str_radix(size_text, 16).map_err(|_| "bad chunk size")?;
            if size == 0 {
                // Trailers until an empty line.
                loop {
                    let mut trailer = String::new();
                    let read = reader.read_line(&mut trailer).map_err(|error| error.to_string())?;
                    if read == 0 || trailer.trim().is_empty() {
                        break;
                    }
                }
                break;
            }
            if request.body.len() + size > MAX_BODY_BYTES {
                return Err("request body too large".to_owned());
            }
            let start = request.body.len();
            request.body.resize(start + size, 0);
            reader.read_exact(&mut request.body[start..]).map_err(|error| error.to_string())?;
            let mut crlf = String::new();
            reader.read_line(&mut crlf).map_err(|error| error.to_string())?;
        }
    } else if let Some(length) = request.header("content-length") {
        let length: usize = length.parse().map_err(|_| "bad content-length")?;
        if length > MAX_BODY_BYTES {
            return Err("request body too large".to_owned());
        }
        request.body.resize(length, 0);
        reader.read_exact(&mut request.body).map_err(|error| error.to_string())?;
    }

    Ok(Some(request))
}

fn write_response(
    writer: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: Option<&str>,
    body: &[u8],
    keep_alive: bool,
    extra_headers: &[(&str, &str)],
) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {status} {reason}\r\n");
    if let Some(content_type) = content_type {
        head.push_str(&format!("Content-Type: {content_type}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    head.push_str("Cache-Control: no-store\r\n");
    head.push_str(if keep_alive { "Connection: keep-alive\r\n" } else { "Connection: close\r\n" });
    for (key, value) in extra_headers {
        head.push_str(&format!("{key}: {value}\r\n"));
    }
    head.push_str("\r\n");
    writer.write_all(head.as_bytes())?;
    writer.write_all(body)?;
    writer.flush()
}

fn is_loopback_host(host: Option<&str>) -> bool {
    let Some(host) = host else { return false };
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host.rsplit_once(':').map(|(name, _)| name).unwrap_or(host)
    };
    name == "127.0.0.1" || name == "::1" || name.eq_ignore_ascii_case("localhost")
}

fn is_loopback_origin(origin: &str) -> bool {
    let Some((scheme, rest)) = origin.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split('/').next().unwrap_or("");
    is_loopback_host(Some(authority))
}

fn handle_request(request: &HttpRequest, writer: &mut TcpStream, keep_alive: bool, context: &ServerContext) -> std::io::Result<()> {
    if !is_loopback_host(request.header("host")) {
        return write_response(writer, 403, "Forbidden", Some("text/plain"), b"Invalid Host header.", keep_alive, &[]);
    }

    if let Some(origin) = request.header("origin")
        && !origin.is_empty()
        && !is_loopback_origin(origin)
    {
        return write_response(writer, 403, "Forbidden", Some("text/plain"), b"Invalid Origin header.", keep_alive, &[]);
    }

    let path = request.path.split('?').next().unwrap_or("").trim_end_matches('/');
    if !path.eq_ignore_ascii_case("/mcp") {
        return write_response(
            writer,
            404,
            "Not Found",
            Some("text/plain"),
            b"Not found. The MCP endpoint is /mcp.",
            keep_alive,
            &[],
        );
    }

    if request.method != "POST" {
        return write_response(
            writer,
            405,
            "Method Not Allowed",
            Some("text/plain"),
            b"Only POST is supported.",
            keep_alive,
            &[("Allow", "POST")],
        );
    }

    context.shared.touch();

    match process_json_rpc(&request.body, context) {
        Some(response) => write_response(
            writer,
            200,
            "OK",
            Some("application/json; charset=utf-8"),
            response.as_bytes(),
            keep_alive,
            &[],
        ),
        None => write_response(writer, 202, "Accepted", None, b"", keep_alive, &[]),
    }
}

// ------------------------------------------------------------------ JSON-RPC

fn rpc_result(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn process_json_rpc(body: &[u8], context: &ServerContext) -> Option<String> {
    let parsed: Value = match serde_json::from_slice(body) {
        Ok(value) => value,
        Err(error) => return Some(rpc_error(&Value::Null, -32700, &format!("Parse error: {error}")).to_string()),
    };

    match parsed {
        Value::Array(messages) => {
            let responses: Vec<Value> = messages.iter().filter_map(|message| process_message(message, context)).collect();
            (!responses.is_empty()).then(|| Value::Array(responses).to_string())
        }
        message => process_message(&message, context).map(|response| response.to_string()),
    }
}

fn process_message(message: &Value, context: &ServerContext) -> Option<Value> {
    let Some(object) = message.as_object() else {
        return Some(rpc_error(&Value::Null, -32600, "Invalid request."));
    };

    // Responses and notifications never produce a reply.
    let id = object.get("id")?;
    let method = object.get("method")?.as_str().unwrap_or("");
    let params = object.get("params").cloned().unwrap_or(Value::Object(Default::default()));

    Some(match method {
        "initialize" => {
            let requested = params.get("protocolVersion").and_then(Value::as_str).unwrap_or("");
            let version = SUPPORTED_PROTOCOL_VERSIONS
                .iter()
                .find(|supported| **supported == requested)
                .unwrap_or(&SUPPORTED_PROTOCOL_VERSIONS[0]);

            if let Some(name) = params.pointer("/clientInfo/name").and_then(Value::as_str) {
                *context.shared.client_name.lock().unwrap() = Some(name.to_owned());
            }

            rpc_result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                    "instructions": INSTRUCTIONS,
                }),
            )
        }
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, json!({ "tools": tool_descriptions() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params.get("arguments").cloned().unwrap_or(Value::Object(Default::default()));

            if !all_tools().any(|tool| tool.name == name) {
                return Some(rpc_error(id, -32602, &format!("Unknown tool: {name}")));
            }

            let result = match call_tool(name, &Args(&arguments), context) {
                Ok(result) => result,
                Err(message) => ToolResult::error(message),
            };
            rpc_result(id, result.into_value())
        }
        other => rpc_error(id, -32601, &format!("Method not found: {other}")),
    })
}

// ------------------------------------------------------------------ tool plumbing

pub(in crate::mcp) struct ToolResult {
    content: Vec<Value>,
    structured: Option<Value>,
    is_error: bool,
}

impl ToolResult {
    pub(in crate::mcp) fn json(value: Value) -> Self {
        Self {
            content: vec![json!({ "type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_default() })],
            structured: value.is_object().then_some(value),
            is_error: false,
        }
    }

    pub(in crate::mcp) fn error(message: String) -> Self {
        Self {
            content: vec![json!({ "type": "text", "text": message })],
            structured: None,
            is_error: true,
        }
    }

    fn into_value(self) -> Value {
        let mut value = json!({ "content": self.content, "isError": self.is_error });
        if let Some(structured) = self.structured {
            value["structuredContent"] = structured;
        }
        value
    }
}

pub(in crate::mcp) struct Args<'a>(pub(in crate::mcp) &'a Value);

impl Args<'_> {
    pub(in crate::mcp) fn string(&self, name: &str) -> Option<String> {
        match self.0.get(name)? {
            Value::String(text) => Some(text.clone()),
            Value::Null => None,
            other => Some(other.to_string()),
        }
    }

    pub(in crate::mcp) fn required_string(&self, name: &str) -> Result<String, String> {
        self.string(name)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| format!("Missing required argument '{name}'."))
    }

    pub(in crate::mcp) fn int(&self, name: &str) -> Result<Option<i64>, String> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(number)) => number
                .as_i64()
                .or_else(|| number.as_f64().map(|float| float as i64))
                .map(Some)
                .ok_or_else(|| format!("Argument '{name}' must be an integer.")),
            Some(Value::String(text)) => text
                .trim()
                .parse()
                .map(Some)
                .map_err(|_| format!("Argument '{name}' must be an integer.")),
            Some(_) => Err(format!("Argument '{name}' must be an integer.")),
        }
    }

    pub(in crate::mcp) fn required_int(&self, name: &str) -> Result<i64, String> {
        self.int(name)?.ok_or_else(|| format!("Missing required argument '{name}'."))
    }

    pub(in crate::mcp) fn float(&self, name: &str) -> Result<Option<f64>, String> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(number)) => number.as_f64().map(Some).ok_or_else(|| format!("Argument '{name}' must be a number.")),
            Some(Value::String(text)) => text
                .trim()
                .parse()
                .map(Some)
                .map_err(|_| format!("Argument '{name}' must be a number.")),
            Some(_) => Err(format!("Argument '{name}' must be a number.")),
        }
    }

    pub(in crate::mcp) fn bool(&self, name: &str, default: bool) -> bool {
        match self.0.get(name) {
            Some(Value::Bool(value)) => *value,
            Some(Value::String(text)) => text.eq_ignore_ascii_case("true"),
            _ => default,
        }
    }
}

pub(in crate::mcp) fn call_main(context: &ServerContext, op: Op) -> Result<MainReply, String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    context
        .main
        .lock()
        .unwrap()
        .send(MainCall { op, reply: sender })
        .map_err(|_| "The game loop is not running.".to_owned())?;

    match receiver.recv_timeout(MAIN_THREAD_TIMEOUT) {
        Ok(result) => result,
        Err(_) => Err("The game loop did not respond in time (is the window minimized or still loading?).".to_owned()),
    }
}

pub(in crate::mcp) fn call_json(context: &ServerContext, op: Op) -> Result<Value, String> {
    match call_main(context, op)? {
        MainReply::Json(value) => Ok(value),
        MainReply::Image(_) => Err("unexpected image reply".to_owned()),
    }
}

/// State snapshot without the contents of the open windows (cheap, for polling).
pub(in crate::mcp) fn state(context: &ServerContext, chat_lines: usize) -> Result<Value, String> {
    state_full(context, chat_lines, false)
}

pub(in crate::mcp) fn state_full(context: &ServerContext, chat_lines: usize, windows: bool) -> Result<Value, String> {
    call_json(context, Op::State { chat_lines, windows, head_probe: None })
}

/// An event type list argument given as an array or a single string; unknown
/// types are refused (they would never match).
fn string_list(args: &Args, name: &str) -> Result<Vec<String>, String> {
    let list: Vec<String> = match args.0.get(name) {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        Some(Value::String(text)) if !text.is_empty() => vec![text.clone()],
        _ => Vec::new(),
    };
    if let Some(unknown) = list.iter().find(|kind| !super::events::EVENT_TYPES.contains(&kind.as_str())) {
        return Err(format!("Unknown event type '{unknown}'. Known types: {}", super::events::EVENT_TYPES.join(", ")));
    }
    Ok(list)
}

/// The `where` argument of `kg_events` / `kg_wait_for` as (field, value) pairs.
fn event_filters(args: &Args) -> Result<Vec<(String, Value)>, String> {
    match args.0.get("where") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Object(fields)) => Ok(fields.iter().map(|(field, value)| (field.clone(), value.clone())).collect()),
        Some(_) => Err("Argument 'where' must be an object.".to_owned()),
    }
}

fn phase_of(state: &Value) -> String {
    state.get("phase").and_then(Value::as_str).unwrap_or("").to_owned()
}

fn error_sequence(state: &Value) -> u64 {
    state.pointer("/last_error/sequence").and_then(Value::as_u64).unwrap_or(0)
}

/// Polls the game state until `done` returns true, a new error is recorded,
/// or the timeout elapses. Returns (state, finished, new_error).
pub(in crate::mcp) fn wait_for(
    context: &ServerContext,
    timeout: Duration,
    error_before: u64,
    done: impl Fn(&Value) -> bool,
) -> Result<(Value, bool, Option<String>), String> {
    let start = Instant::now();
    loop {
        let current = state(context, 10)?;
        if done(&current) {
            return Ok((current, true, None));
        }
        if error_sequence(&current) > error_before {
            let message = current
                .pointer("/last_error/message")
                .and_then(Value::as_str)
                .unwrap_or("unknown error")
                .to_owned();
            return Ok((current, false, Some(message)));
        }
        if start.elapsed() >= timeout {
            return Ok((current, false, None));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

pub(in crate::mcp) fn wait_seconds(args: &Args, default: u64) -> Result<Duration, String> {
    let seconds = args.int("wait_seconds")?.unwrap_or(default as i64).clamp(0, 120);
    Ok(Duration::from_secs(seconds as u64))
}

// ------------------------------------------------------------------ tools

pub(in crate::mcp) struct ToolSpec {
    pub(in crate::mcp) name: &'static str,
    pub(in crate::mcp) title: &'static str,
    pub(in crate::mcp) description: &'static str,
    pub(in crate::mcp) read_only: bool,
    pub(in crate::mcp) schema: fn() -> Value,
}

const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "kg_get_state",
        title: "Get game state",
        description: "Snapshot of the running client: phase (login, server_select, character_select, character_creation, loading_map, \
                      in_game, transition), account/character, map, position, HP/SP, levels, nearby entities (players, NPCs, \
                      monsters, warps with ids, names, tile positions), ground items, inventory, chat log tail, open windows, current \
                      NPC dialog (text, buttons, choices), character slots, the last error, packet_problems (incoming \
                      packets of unknown length that the client could not parse; after one, the rest of that network read is \
                      lost) and packet_skips (packets without a handler that were stepped over by length: header, count). The ui object \
                      describes everything the interface shows: screen size and scaling, every open window with its class, title, \
                      pixel rectangle and contents (inventory, equipment, skills, stats, friends, shop, dialog, chat, hotbar, \
                      character slots, settings), the mouse target, the camera, the hotbar and the chosen target player.",
        read_only: true,
        schema: || {
            json!({ "type": "object", "properties": {
                "head_probe": { "type": "integer", "description": "Dev-only: GPU draw the live world head texture at 1:1 in an albedo swatch at (16,16); entity ID, or 0 to clear." },
                "chat_lines": { "type": "integer", "description": "Number of chat lines to return (default 20, max 200)." },
                "windows": { "type": "boolean", "description": "Include the contents of the open windows in ui.windows (default true)." },
                "compact": { "type": "boolean", "description": "Small projection for polling (phase, map, player, open windows, nearest entities, inventory rows, chat tail, dialog, packet_problems; about 1 KB). Ignores windows." }
            }})
        },
    },
    ToolSpec {
        name: "kg_login",
        title: "Log in",
        description: "Fills the login window (service, username, password) and presses Log in, then (by default) selects the first \
                      character server. Waits until the character selection (or an error) appears. rAthena creates a new account \
                      when the username ends in _M or _F (if new_account is enabled on the server).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "username": { "type": "string", "description": "Account name." },
                "password": { "type": "string", "description": "Account password." },
                "service": { "type": "string", "description": "Service from sclientinfo.xml by display name or address:port (default: the service selected in the login window)." },
                "auto_select_server": { "type": "boolean", "description": "Select the first character server automatically (default true)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the result (default 20, 0 = return immediately)." }
            }, "required": ["username", "password"] })
        },
    },
    ToolSpec {
        name: "kg_select_server",
        title: "Select character server",
        description: "Selects a character server in the server selection window (index from kg_get_state.character_servers).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "index": { "type": "integer", "description": "Server index (default 0)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the character list (default 15)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_create_character",
        title: "Create character",
        description: "Creates a character in an empty slot of the character selection (like the Create Character window).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "slot": { "type": "integer", "description": "Empty slot index (see kg_get_state.character_slots)." },
                "name": { "type": "string", "description": "Character name (max 23 characters)." },
                "sex": { "type": "string", "description": "male (default) or female." },
                "race": { "type": "string", "description": "human (default) or doram." },
                "hair_style": { "type": "integer", "description": "Hair style, 1 to 23 (human) or 1 to 6 (doram); default 1." },
                "hair_color": { "type": "integer", "description": "Hair colour 0 to 8 (default 0)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the result (default 10)." }
            }, "required": ["slot", "name"] })
        },
    },
    ToolSpec {
        name: "kg_select_character",
        title: "Select character",
        description: "Starts playing the character in a slot and waits until the map is loaded (phase in_game).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "slot": { "type": "integer", "description": "Slot index of the character." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the map (default 30)." }
            }, "required": ["slot"] })
        },
    },
    ToolSpec {
        name: "kg_chat",
        title: "Send chat",
        description: "Sends a line through the chat like typing it in the chat window. GM @commands (e.g. '@warp prontera 150 150', \
                      '@item 501 10') work on GM accounts. Returns the chat lines that arrived shortly after.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "text": { "type": "string", "description": "Chat text or @command." },
                "channel": { "type": "string", "enum": ["public", "party", "guild", "clan", "battle", "broadcast", "local_broadcast"],
                             "description": "Default public. party 0x0108, guild 0x017E, clan 0x098D, battle 0x02DB, GM broadcast 0x0099 / 0x019C." },
                "wait_ms": { "type": "integer", "description": "How long to collect replies (default 1000, max 10000)." }
            }, "required": ["text"] })
        },
    },
    ToolSpec {
        name: "kg_move_to",
        title: "Move to tile",
        description: "Walks the player to a map tile (like clicking the ground). Waits until the player arrives, stops or times out.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "x": { "type": "integer" },
                "y": { "type": "integer" },
                "wait_seconds": { "type": "integer", "description": "How long to wait for arrival (default 15, 0 = return immediately)." }
            }, "required": ["x", "y"] })
        },
    },
    ToolSpec {
        name: "kg_npc_talk",
        title: "Talk to NPC",
        description: "Clicks an NPC to start its dialog. Returns the dialog (text, next/close buttons, choices) once it appears.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "entity_id": { "type": "integer", "description": "NPC id from kg_get_state.entities." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the dialog (default 5)." }
            }, "required": ["entity_id"] })
        },
    },
    ToolSpec {
        name: "kg_npc_respond",
        title: "Answer NPC dialog",
        description: "Answers the open NPC dialog: action 'next', 'close', 'choose' (with 1-based 'option') or 'cancel' (cancel a \
                      choice menu). Returns the updated dialog.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["next", "close", "choose", "cancel"] },
                "option": { "type": "integer", "description": "1-based choice for action=choose." },
                "wait_ms": { "type": "integer", "description": "How long to wait for the NPC's answer (default 1000)." }
            }, "required": ["action"] })
        },
    },
    ToolSpec {
        name: "kg_attack",
        title: "Attack monster",
        description: "Clicks a monster to attack it (walks into range first, like the normal client). Continuous attack follows the \
                      client's auto-attack setting ('/nc' in chat toggles it).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "entity_id": { "type": "integer", "description": "Monster id from kg_get_state.entities." }
            }, "required": ["entity_id"] })
        },
    },
    ToolSpec {
        name: "kg_pick_up",
        title: "Pick up item",
        description: "Picks up a ground item (walks next to it first).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "entity_id": { "type": "integer", "description": "Ground item id from kg_get_state.ground_items." }
            }, "required": ["entity_id"] })
        },
    },
    ToolSpec {
        name: "kg_respawn",
        title: "Respawn",
        description: "Presses Respawn after the character died (returns to the save point).",
        read_only: false,
        schema: || json!({ "type": "object", "properties": {} }),
    },
    ToolSpec {
        name: "kg_logout",
        title: "Log out",
        description: "Logs out like the menu buttons: from the game back to the character selection, and with to='login' further \
                      back to the login window (also works when already in the character selection).",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "to": { "type": "string", "enum": ["character_select", "login"], "description": "Where to go (default character_select)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait (default 15)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_screenshot",
        title: "Screenshot",
        description: "PNG of the next rendered frame (world and interface), returned as image content. Optionally saved to disk.",
        read_only: true,
        schema: || {
            json!({ "type": "object", "properties": {
                "save_to": { "type": "string", "description": "Absolute path of a .png file to also write. Only inside the folders listed in kg_get_state.mcp_write_roots (the Korangar screenshots folder, the temp folder, KORANGAR_MCP_WRITE_ROOTS)." },
                "hide_interface": { "type": "boolean", "description": "Capture the world without the interface windows (default false)." },
                "include_image": { "type": "boolean", "description": "Return the image content (default true)." },
                "annotate": { "type": "boolean", "description": "Burn a name plate under every player in view into the image (upper-case ASCII; default false)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_equip",
        title: "Equip item",
        description: "Equips an inventory item like dragging it into the equipment window. Select the item by inventory index, \
                      item_id or name (kg_get_state.inventory lists equippable_slots). Waits until the server confirms and \
                      returns the item and the worn equipment.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "index": { "type": "integer", "description": "Inventory index." },
                "item_id": { "type": "integer", "description": "Item id (first unequipped match)." },
                "name": { "type": "string", "description": "Item name (exact, then substring, case-insensitive)." },
                "position": { "type": "string", "description": "Slot override, for example right_hand, left_accessory, head_top (default: the item's own slot)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the server (default 4)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_unequip",
        title: "Unequip item",
        description: "Takes off an equipped item like dragging it out of the equipment window. Select by slot name (for example \
                      right_hand, armor, head_top), inventory index, item_id or name.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "slot": { "type": "string", "description": "Equipment slot name." },
                "index": { "type": "integer", "description": "Inventory index of the equipped item." },
                "item_id": { "type": "integer", "description": "Item id of an equipped item." },
                "name": { "type": "string", "description": "Name of an equipped item." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the server (default 4)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_skill_list",
        title: "List skills",
        description: "The skill tree of the character: id, name, display name, level, type (passive, attack, ground, self, support, \
                      trap), SP cost, range and whether a skill point can be spent on it. Also the free skill points.",
        read_only: true,
        schema: || json!({ "type": "object", "properties": {} }),
    },
    ToolSpec {
        name: "kg_skill_level_up",
        title: "Level up skill",
        description: "Spends skill points on a skill (the \"+\" buttons of the skill tree). Waits for the new level.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "skill_id": { "type": "integer", "description": "Skill id from kg_skill_list." },
                "points": { "type": "integer", "description": "Number of points to spend (default 1)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the server (default 4)." }
            }, "required": ["skill_id"] })
        },
    },
    ToolSpec {
        name: "kg_cast_skill",
        title: "Cast skill",
        description: "Casts a learned skill. Target: entity_id (monster, player or NPC in sight), x+y (ground skills), or nothing for \
                      self/support skills on yourself. channel=start/stop controls channeled skills (for example Rolling Cutter). \
                      Returns the chat lines and HP/SP shortly after the cast.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "skill_id": { "type": "integer", "description": "Skill id from kg_skill_list." },
                "level": { "type": "integer", "description": "Skill level to use (default: the learned level)." },
                "entity_id": { "type": "integer", "description": "Target entity id." },
                "at_target": { "type": "boolean", "description": "Cast on the player chosen with kg_target_player." },
                "x": { "type": "integer", "description": "Ground target tile x." },
                "y": { "type": "integer", "description": "Ground target tile y." },
                "self": { "type": "boolean", "description": "Cast on yourself (the default for self and support skills)." },
                "channel": { "type": "string", "enum": ["start", "stop"], "description": "Start or stop a channeled skill." },
                "wait_ms": { "type": "integer", "description": "How long to collect the result (default 1500, max 10000)." }
            }, "required": ["skill_id"] })
        },
    },
    ToolSpec {
        name: "kg_hotbar_set",
        title: "Set hotbar slot",
        description: "Binds a learned skill to a shortcut bar slot, like dragging it from the skill tree (the server stores it, \
                      0x02BA). slot 1-36: row = (slot-1)/9, F1-F9 = column; F1-F9 trigger the active row (F12 cycles rows). \
                      skill is the skill id or name (Bash, NV_BASIC); clear=true empties the slot. Waits until the slot shows it. \
                      Test hook: local_active_row (0-3, no slot needed) moves only the client's active row and sends nothing \
                      to the server, so a later login shows whether the server's 0x0B20 rotate restores the saved row.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "slot": { "type": "integer", "description": "1-36 (1 = F1 of row 0)." },
                "skill": { "type": "string", "description": "Skill id or name from kg_skill_list." },
                "skill_id": { "type": "integer", "description": "Skill id (alternative to skill)." },
                "clear": { "type": "boolean", "description": "Empty the slot instead." },
                "local_active_row": { "type": "integer", "description": "Test hook: set the client's active row (0-3) without telling the server." }
            } })
        },
    },
    ToolSpec {
        name: "kg_stat_up",
        title: "Raise stat",
        description: "Spends stat points on str, agi, vit, int, dex or luk, or trait points on pow, sta, wis, spl, con or crt (the \"+\" buttons of the stats window). Waits until the \
                      server reports the new value.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "stat": { "type": "string", "enum": ["str", "agi", "vit", "int", "dex", "luk", "pow", "sta", "wis", "spl", "con", "crt"] },
                "amount": { "type": "integer", "description": "Points to raise (default 1, max 100)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the server (default 4)." }
            }, "required": ["stat"] })
        },
    },
    ToolSpec {
        name: "kg_emote",
        title: "Show emotion",
        description: "Shows an emotion above the character (the /! /? /heh ... commands). Give emotion as id (0 = /!, 1 = /?, \
                      2 = /ho, 18 = /smile ...) or name. Confirms that the server echoed it.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "emotion": { "type": "integer", "description": "Emotion id (0-255)." },
                "name": { "type": "string", "description": "Emotion name such as surprise, question, delight, smile, cry, ok, cool." },
                "wait_ms": { "type": "integer", "description": "How long to wait for the echo (default 1000)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_shop_list",
        title: "Show shop",
        description: "Describes the open NPC shop: mode (prompt = buy/sell choice, buy, sell), the buy list with item ids, names, \
                      prices, weights and stock, the sell list with inventory indexes, amounts and prices, current zeny and the \
                      result of the last transaction. Talk to a shop NPC with kg_npc_talk first.",
        read_only: true,
        schema: || json!({ "type": "object", "properties": {} }),
    },
    ToolSpec {
        name: "kg_shop_select",
        title: "Choose buy or sell",
        description: "Answers the buy/sell prompt of a shop NPC and waits until the price list is open.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "choice": { "type": "string", "enum": ["buy", "sell"] },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the list (default 5)." }
            }, "required": ["choice"] })
        },
    },
    ToolSpec {
        name: "kg_shop_buy",
        title: "Buy from shop",
        description: "Buys items from the open buy list (the cart's Buy button). Waits for the server's answer and returns the \
                      result, the zeny before and after and the inventory.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "items": { "type": "array", "description": "Items to buy.", "items": { "type": "object", "properties": {
                    "item_id": { "type": "integer" }, "amount": { "type": "integer" } }, "required": ["item_id", "amount"] } },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the server (default 6)." }
            }, "required": ["items"] })
        },
    },
    ToolSpec {
        name: "kg_shop_sell",
        title: "Sell to shop",
        description: "Sells items from the open sell list (the cart's Sell button). Items are given by inventory index as listed by \
                      kg_shop_list. Waits for the server's answer and returns the result and the zeny before and after.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "items": { "type": "array", "description": "Items to sell.", "items": { "type": "object", "properties": {
                    "index": { "type": "integer" }, "amount": { "type": "integer" } }, "required": ["index", "amount"] } },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the server (default 6)." }
            }, "required": ["items"] })
        },
    },
    ToolSpec {
        name: "kg_shop_close",
        title: "Close shop",
        description: "Closes the open shop windows (Cancel).",
        read_only: false,
        schema: || json!({ "type": "object", "properties": {} }),
    },
    ToolSpec {
        name: "kg_show_message",
        title: "Render message for UI regression",
        description: "Opens the real ErrorWindow with supplied text, for message wrapping and pixel regression captures. Dev client only.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
            "message": { "type": "string" }
        }, "required": ["message"] })
        },
    },
    ToolSpec {
        name: "kg_toggle_window",
        title: "Open/close window",
        description: "Opens, closes or toggles an interface window by name, with the events of the menu buttons and shortcuts. Names: menu, \
                      inventory, equipment, skill_tree, stats, friend_list, game_settings, interface_settings, graphics_settings, \
                      audio_settings and the debug windows render_options, client_state, maps, commands, theme_inspector, profiler, \
                      packet_inspector, cache_statistics. Returns the open windows; kg_get_state.ui.windows holds their contents.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "window": { "type": "string", "description": "Window name, for example inventory or skill_tree." },
                "action": { "type": "string", "enum": ["open", "close", "toggle"], "description": "Default toggle." },
                "wait_ms": { "type": "integer", "description": "How long to wait before reading the windows (default 400)." }
            }, "required": ["window"] })
        },
    },
    ToolSpec {
        name: "kg_close_top_window",
        title: "Close top window",
        description: "Closes the most recently opened or clicked closable window (the Ctrl+Q shortcut). Returns the open windows before and after.",
        read_only: false,
        schema: || json!({ "type": "object", "properties": {} }),
    },
    ToolSpec {
        name: "kg_toggle_interface",
        title: "Show/hide interface",
        description: "Shows or hides the whole user interface (the Ctrl+H shortcut). Without visible it toggles.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "visible": { "type": "boolean", "description": "true shows, false hides; omit to toggle." }
            }})
        },
    },
    ToolSpec {
        name: "kg_camera",
        title: "Camera",
        description: "Reads or moves the player camera (in game). action: get (default), zoom (amount = change of the camera distance in \
                      world units, negative zooms in; distance is 150 to 500, default 400), rotate (amount = degrees), reset (default \
                      angle), set (distance and/or angle in degrees), follow (centers the view on another entity so a screenshot shows a bot; \
                      unfollow returns to the player). The camera moves smoothly: the answer has current and desired \
                      values. The wheel and right mouse button do the same in the game window.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "action": { "type": "string", "enum": ["get", "zoom", "rotate", "reset", "set", "follow", "unfollow"] },
                "entity_id": { "type": "integer", "description": "For follow: entity (player, monster, NPC) the camera centers on." },
                "amount": { "type": "number", "description": "Zoom distance change or rotation degrees." },
                "distance": { "type": "number", "description": "For set: camera distance." },
                "angle": { "type": "number", "description": "For set: view angle in degrees (180 is the default)." },
                "wait_ms": { "type": "integer", "description": "How long to let the camera move before answering (default 1200)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_use_warp",
        title: "Use warp",
        description: "Walks into a warp portal (the entity of type warp in kg_get_state.entities; the nearest one when entity_id is \
                      omitted) and waits for the map change.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "entity_id": { "type": "integer", "description": "Warp entity id (default: the nearest warp in sight)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the new map (default 25)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_goto_player",
        title: "Go to player",
        description: "Brings this character to a named player in sight: walks onto their tile (method walk, default) or sends the GM \
                      command @goto <name> (method goto, GM accounts; works across maps for online characters). Use it with kg_camera \
                      follow to watch a bot.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "Character name." },
                "method": { "type": "string", "enum": ["walk", "goto"], "description": "Default walk (the player must be in sight)." },
                "wait_seconds": { "type": "integer", "description": "How long to wait (default 20)." }
            }, "required": ["name"] })
        },
    },
    ToolSpec {
        name: "kg_click_entity",
        title: "Click entity",
        description: "Clicks any entity like the left mouse button: talks to an NPC, attacks a monster, walks into a warp, picks up a ground \
                      item. Players have no click action in this client. Use kg_npc_talk / kg_attack when you need their wait logic.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "entity_id": { "type": "integer", "description": "Entity or ground item id from kg_get_state." }
            }, "required": ["entity_id"] })
        },
    },
    ToolSpec {
        name: "kg_target_player",
        title: "Target player",
        description: "Chooses a player in sight as the current target (by name or entity id); kg_get_state.ui.target shows it, and \
                      kg_cast_skill with at_target casts on it. Without arguments the target is cleared.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "name": { "type": "string", "description": "Character name (exact, then partial match)." },
                "entity_id": { "type": "integer", "description": "Player entity id." }
            }})
        },
    },
    ToolSpec {
        name: "kg_click_screen",
        title: "Click screen pixel",
        description: "Moves the mouse to a window pixel and clicks (or only hovers with button none), through the client's own hit \
                      testing: window buttons, the entity picker and the ground. Returns what was under the cursor (tile, entity, ground \
                      item, nothing) and whether a window was hovered. Coordinates are pixels of the window, as in kg_screenshot; window \
                      rectangles are in kg_get_state.ui.windows. A double click needs a responsive frame rate.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "x": { "type": "number", "description": "Pixel x from the left." },
                "y": { "type": "number", "description": "Pixel y from the top." },
                "button": { "type": "string", "enum": ["left", "right", "none"], "description": "Default left; none only hovers." },
                "double": { "type": "boolean", "description": "Double click." },
                "wait_ms": { "type": "integer", "description": "Extra time before reading the state afterwards (default 300)." }
            }, "required": ["x", "y"] })
        },
    },
    ToolSpec {
        name: "kg_delete_character",
        title: "Delete character",
        description: "Deletes the character in a slot of the character selection (permanent on the server). Only with confirm_name equal \
                      to the character's name, to avoid mistakes.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "slot": { "type": "integer", "description": "Slot number." },
                "confirm_name": { "type": "string", "description": "The character's exact name." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the server (default 8)." }
            }, "required": ["slot", "confirm_name"] })
        },
    },
    ToolSpec {
        name: "kg_switch_slot",
        title: "Switch character slots",
        description: "Exchanges (or moves into an empty slot) the characters of two slots in the character selection, like the move button.",
        read_only: false,
        schema: || {
            json!({ "type": "object", "properties": {
                "from": { "type": "integer", "description": "Slot of the character to move." },
                "to": { "type": "integer", "description": "Destination slot." },
                "wait_seconds": { "type": "integer", "description": "How long to wait for the server (default 6)." }
            }, "required": ["from", "to"] })
        },
    },
    ToolSpec {
        name: "kg_events",
        title: "Read events",
        description: "Reads the event log of the client: damage, heal, death, player_died, respawned, level_up, exp_gain, stat_change \
                      (zeny, points), item_gained, item_added, item_removed, ground_item, map_change, server_message, npc_dialog, \
                      shop_result, skill_failed, status_change, entity_appeared, entity_left, emote, friend_*, job_change, error, \
                      disconnected, character_* and more. Every event has seq, t_ms and type. Pass since (a seq from latest_seq) to \
                      read only newer events. The log keeps the last 2000 events.",
        read_only: true,
        schema: || {
            json!({ "type": "object", "properties": {
                "since": { "type": "integer", "description": "Only events with a larger seq. Without it, the last events are returned." },
                "types": { "type": "array", "items": { "type": "string" }, "description": "Only these event types." },
                "where": { "type": "object", "description": "Field filters, for example {\"on_player\": true} or {\"target.name\": \"Poring\"}." },
                "contains": { "type": "string", "description": "Case-insensitive text that must appear in the event." },
                "limit": { "type": "integer", "description": "Maximum number of events (default 50, max 500)." }
            }})
        },
    },
    ToolSpec {
        name: "kg_wait_for",
        title: "Wait for event",
        description: "Waits until an event that matches arrives (types / where / contains as in kg_events), counting only events after the \
                      call unless since is given. Returns the matching events, or matched=false after the timeout. Use it instead of \
                      polling kg_get_state, for example to wait for a level_up, a death, a map_change or a server_message.",
        read_only: true,
        schema: || {
            json!({ "type": "object", "properties": {
                "types": { "type": "array", "items": { "type": "string" }, "description": "Event types to wait for." },
                "where": { "type": "object", "description": "Field filters, for example {\"by_player\": true}." },
                "contains": { "type": "string", "description": "Case-insensitive text that must appear in the event." },
                "since": { "type": "integer", "description": "Start after this seq (default: now)." },
                "count": { "type": "integer", "description": "Number of matching events to wait for (default 1)." },
                "timeout_seconds": { "type": "integer", "description": "Default 30, max 300." }
            }})
        },
    },
];

/// Every tool: the ones in [`TOOLS`] and the tables of the feature slices.
fn all_tools() -> impl Iterator<Item = &'static ToolSpec> {
    TOOLS.iter().chain(tools::TABLES.iter().flat_map(|table| table.iter()))
}

fn tool_descriptions() -> Vec<Value> {
    all_tools()
        .map(|tool| {
            json!({
                "name": tool.name,
                "title": tool.title,
                "description": tool.description,
                "inputSchema": (tool.schema)(),
                "annotations": {
                    "readOnlyHint": tool.read_only,
                    "destructiveHint": false,
                    "openWorldHint": false,
                },
            })
        })
        .collect()
}

fn to_u16(value: i64, name: &str) -> Result<u16, String> {
    u16::try_from(value).map_err(|_| format!("Argument '{name}' is out of range."))
}

fn to_usize(value: i64, name: &str) -> Result<usize, String> {
    usize::try_from(value).map_err(|_| format!("Argument '{name}' must not be negative."))
}

fn to_u32(value: i64, name: &str) -> Result<u32, String> {
    u32::try_from(value).map_err(|_| format!("Argument '{name}' is out of range."))
}

fn call_tool(name: &str, args: &Args, context: &ServerContext) -> Result<ToolResult, String> {
    match name {
        "kg_get_state" => {
            let chat_lines = args.int("chat_lines")?.unwrap_or(20).clamp(0, 200) as usize;
            if args.bool("compact", false) {
                let full = state_full(context, chat_lines.max(20), false)?;
                return Ok(ToolResult::json(tools::events::compact_state(&full)));
            }
            let head_probe = args.int("head_probe")?.map(|id| to_u32(id, "head_probe")).transpose()?;
            Ok(ToolResult::json(call_json(context, Op::State { chat_lines, windows: args.bool("windows", true), head_probe })?))
        }
        "kg_login" => {
            let username = args.required_string("username")?;
            let password = args.required_string("password")?;
            let auto_select_server = args.bool("auto_select_server", true);
            let wait = wait_seconds(args, 20)?;
            let before = error_sequence(&state(context, 0)?);

            call_json(context, Op::Login {
                username,
                password,
                service: args.string("service"),
                auto_select_server,
            })?;

            let targets: &[&str] = if auto_select_server {
                &["character_select", "character_creation", "in_game"]
            } else {
                &["server_select", "character_select", "character_creation", "in_game"]
            };
            finish_wait(context, wait, before, |state| targets.contains(&phase_of(state).as_str()), "login")
        }
        "kg_select_server" => {
            let index = to_usize(args.int("index")?.unwrap_or(0), "index")?;
            let wait = wait_seconds(args, 15)?;
            let before = error_sequence(&state(context, 0)?);
            call_json(context, Op::SelectServer { index })?;
            finish_wait(context, wait, before, |state| phase_of(state) == "character_select", "server selection")
        }
        "kg_create_character" => {
            let slot = to_usize(args.required_int("slot")?, "slot")?;
            let name = args.required_string("name")?;
            let female = match args.string("sex").as_deref().unwrap_or("male") {
                "male" => false,
                "female" => true,
                other => return Err(format!("sex must be male or female, not {other}.")),
            };
            let doram = match args.string("race").as_deref().unwrap_or("human") {
                "human" => false,
                "doram" => true,
                other => return Err(format!("race must be human or doram, not {other}.")),
            };
            let hair_style = u16::try_from(args.int("hair_style")?.unwrap_or(1)).map_err(|_| "hair_style is out of range.".to_owned())?;
            let hair_color = u16::try_from(args.int("hair_color")?.unwrap_or(0)).map_err(|_| "hair_color is out of range.".to_owned())?;
            let wait = wait_seconds(args, 10)?;
            let before = error_sequence(&state(context, 0)?);
            call_json(context, Op::CreateCharacter { slot, name, female, doram, hair_style, hair_color })?;
            finish_wait(
                context,
                wait,
                before,
                move |state| {
                    state
                        .get("character_slots")
                        .and_then(Value::as_array)
                        .and_then(|slots| slots.get(slot))
                        .and_then(|entry| entry.get("character"))
                        .is_some_and(|character| !character.is_null())
                },
                "character creation",
            )
        }
        "kg_select_character" => {
            let slot = to_usize(args.required_int("slot")?, "slot")?;
            let wait = wait_seconds(args, 30)?;
            let before = error_sequence(&state(context, 0)?);
            call_json(context, Op::SelectCharacter { slot })?;
            finish_wait(context, wait, before, |state| phase_of(state) == "in_game", "character selection")
        }
        "kg_chat" => {
            let text = args.required_string("text")?;
            let wait = Duration::from_millis(args.int("wait_ms")?.unwrap_or(1000).clamp(0, 10_000) as u64);
            let before = state(context, 0)?;
            let total_before = before.get("chat_total").and_then(Value::as_u64).unwrap_or(0);

            match args.string("channel").filter(|channel| channel != "public") {
                Some(channel) => call_json(context, super::tools::chat::channel_op(&channel, text.clone())?)?,
                None => call_json(context, Op::Chat { text: text.clone() })?,
            };
            std::thread::sleep(wait);

            let after = state(context, 200)?;
            let total_after = after.get("chat_total").and_then(Value::as_u64).unwrap_or(0);
            let new_count = total_after.saturating_sub(total_before) as usize;
            let chat = after.get("chat").and_then(Value::as_array).cloned().unwrap_or_default();
            let new_lines: Vec<Value> = chat.iter().skip(chat.len().saturating_sub(new_count)).cloned().collect();

            Ok(ToolResult::json(json!({ "sent": text, "new_chat": new_lines })))
        }
        "kg_move_to" => {
            let x = to_u16(args.required_int("x")?, "x")?;
            let y = to_u16(args.required_int("y")?, "y")?;
            let wait = wait_seconds(args, 15)?;
            call_json(context, Op::MoveTo { x, y })?;

            if wait.is_zero() {
                return Ok(ToolResult::json(json!({ "requested": { "x": x, "y": y } })));
            }

            // Give the server time to answer with the path before checking for a stop.
            std::thread::sleep(Duration::from_millis(400));
            let start = Instant::now();
            let mut last_position = None;
            let mut still_frames = 0;
            loop {
                let current = state(context, 0)?;
                let position = current.pointer("/player/position").cloned();
                let at_target = position.as_ref().is_some_and(|position| position["x"] == x && position["y"] == y);
                let moving = current.pointer("/player/moving").and_then(Value::as_bool).unwrap_or(false);

                if position == last_position && !moving {
                    still_frames += 1;
                } else {
                    still_frames = 0;
                }
                last_position = position.clone();

                if at_target || still_frames >= 3 || start.elapsed() >= wait {
                    return Ok(ToolResult::json(json!({
                        "requested": { "x": x, "y": y },
                        "arrived": at_target,
                        "position": position,
                        "map": current.get("map"),
                        "note": if at_target { "arrived" } else if still_frames >= 3 { "stopped before the target (unwalkable or unreachable?)" } else { "timed out while walking" },
                    })));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        "kg_npc_talk" => {
            let entity_id = to_u32(args.required_int("entity_id")?, "entity_id")?;
            let wait = wait_seconds(args, 5)?;
            call_json(context, Op::Interact {
                entity_id,
                expect: InteractKind::Npc,
            })?;
            let (current, finished, error) = wait_for(context, wait, u64::MAX, |state| {
                state.get("dialog").is_some_and(|dialog| !dialog.is_null())
                    || state.pointer("/shop/open").and_then(Value::as_bool) == Some(true)
            })?;
            let _ = error;
            let shop_open = current.pointer("/shop/open").and_then(Value::as_bool) == Some(true);
            Ok(ToolResult::json(json!({
                "dialog_open": finished && !shop_open,
                "dialog": current.get("dialog"),
                "shop": if shop_open { current.get("shop").cloned() } else { None },
                "note": if shop_open { "shop open (kg_shop_select / kg_shop_list)" } else if finished { "dialog open" } else { "no dialog yet (out of range? the client walks only for warps, not NPCs)" },
            })))
        }
        "kg_npc_respond" => {
            let action = args.required_string("action")?;
            let op = match action.as_str() {
                "next" => Op::DialogNext,
                "close" => Op::DialogClose,
                "cancel" => Op::DialogChoose { option: -1 },
                "choose" => {
                    let option = args.required_int("option")?;
                    if !(1..=127).contains(&option) {
                        return Err("Argument 'option' must be between 1 and 127.".to_owned());
                    }
                    Op::DialogChoose { option: option as i8 }
                }
                other => return Err(format!("Unknown action '{other}'. Use next, close, choose or cancel.")),
            };
            let wait = Duration::from_millis(args.int("wait_ms")?.unwrap_or(1000).clamp(0, 10_000) as u64);
            call_json(context, op)?;
            std::thread::sleep(wait);
            let current = state(context, 5)?;
            Ok(ToolResult::json(json!({ "dialog": current.get("dialog"), "chat": current.get("chat") })))
        }
        "kg_attack" => {
            let entity_id = to_u32(args.required_int("entity_id")?, "entity_id")?;
            Ok(ToolResult::json(call_json(context, Op::Interact {
                entity_id,
                expect: InteractKind::Monster,
            })?))
        }
        "kg_pick_up" => {
            let entity_id = to_u32(args.required_int("entity_id")?, "entity_id")?;
            Ok(ToolResult::json(call_json(context, Op::PickUp { entity_id })?))
        }
        "kg_respawn" => Ok(ToolResult::json(call_json(context, Op::Respawn)?)),
        "kg_logout" => {
            let to_login = match args.string("to").as_deref() {
                None | Some("character_select") => false,
                Some("login") => true,
                Some(other) => return Err(format!("Unknown target '{other}'. Use character_select or login.")),
            };
            let wait = wait_seconds(args, 15)?.max(Duration::from_secs(1));
            let current = state(context, 0)?;
            let before = error_sequence(&current);

            if phase_of(&current) == "in_game" {
                call_json(context, Op::LogOut)?;
                let (current, finished, error) = wait_for(context, wait, before, |state| phase_of(state) == "character_select")?;
                if let Some(error) = error {
                    return Err(format!("log out: {error}"));
                }
                if !finished {
                    return Ok(ToolResult::json(json!({ "done": false, "note": "still logging out; poll kg_get_state", "phase": phase_of(&current) })));
                }
            }

            if !to_login {
                return finish_wait(context, wait, before, |state| phase_of(state) == "character_select", "log out");
            }

            call_json(context, Op::LogOutCharacter)?;
            finish_wait(context, wait, before, |state| phase_of(state) == "login", "log out")
        }
        "kg_screenshot" => {
            let hide_interface = args.bool("hide_interface", false);
            let annotate = args.bool("annotate", false);
            let image = match call_main(context, Op::Screenshot { hide_interface, annotate })? {
                MainReply::Image(image) => image,
                MainReply::Json(_) => return Err("unexpected reply".to_owned()),
            };

            let mut png = Vec::new();
            image
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .map_err(|error| format!("PNG encoding failed: {error}"))?;

            let mut info = json!({ "width": image.width(), "height": image.height(), "bytes": png.len() });

            if let Some(path) = args.string("save_to").filter(|path| !path.is_empty()) {
                let path = std::path::PathBuf::from(path);
                super::check_write_path(&path)?;
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
                }
                std::fs::write(&path, &png).map_err(|error| format!("cannot write {}: {error}", path.display()))?;
                info["saved_to"] = json!(path.display().to_string());
            }

            let mut result = ToolResult::json(info);
            if args.bool("include_image", true) {
                result.content.push(json!({
                    "type": "image",
                    "data": base64::engine::general_purpose::STANDARD.encode(&png),
                    "mimeType": "image/png",
                }));
            }
            Ok(result)
        }
        "kg_equip" | "kg_unequip" => {
            let equip = name == "kg_equip";
            let selector = ItemSelector {
                index: args.int("index")?.map(|value| to_u16(value, "index")).transpose()?,
                item_id: args.int("item_id")?.map(|value| to_u32(value, "item_id")).transpose()?,
                name: args.string("name"),
                slot: args.string("slot"),
            };
            let wait = wait_seconds(args, 4)?;
            let op = match equip {
                true => Op::Equip { item: selector, position: args.string("position") },
                false => Op::Unequip { item: selector },
            };
            let before = state(context, 0)?;
            let error_before = error_sequence(&before);
            let queued = call_json(context, op)?;
            let index = queued.pointer("/item/index").and_then(Value::as_u64).unwrap_or(u64::MAX);

            let (current, finished, error) = wait_for(context, wait, error_before, |state| {
                state
                    .get("inventory")
                    .and_then(Value::as_array)
                    .and_then(|items| items.iter().find(|item| item["index"].as_u64() == Some(index)))
                    .is_some_and(|item| item["equipped"].as_bool() == Some(equip))
            })?;
            if let Some(error) = error {
                return Err(format!("{}: {error}", if equip { "equip" } else { "unequip" }));
            }
            let item = current
                .get("inventory")
                .and_then(Value::as_array)
                .and_then(|items| items.iter().find(|item| item["index"].as_u64() == Some(index)))
                .cloned();
            Ok(ToolResult::json(json!({
                "done": finished,
                "note": if finished { "confirmed by the server" } else { "no confirmation yet (wrong slot, level or class restriction? see chat)" },
                "item": item,
                "equipment": current.get("equipment"),
                "chat": current.get("chat"),
            })))
        }
        "kg_skill_list" => Ok(ToolResult::json(call_json(context, Op::SkillList)?)),
        "kg_skill_level_up" => {
            let skill_id = to_u16(args.required_int("skill_id")?, "skill_id")?;
            let points = to_u16(args.int("points")?.unwrap_or(1).clamp(1, 100), "points")?;
            let wait = wait_seconds(args, 4)?;
            let before = call_json(context, Op::SkillList)?;
            let level_before = skill_level(&before, skill_id);
            let points_before = before.get("skill_points").and_then(Value::as_u64);
            call_json(context, Op::SkillLevelUp { skill_id, points })?;

            let deadline = Instant::now() + wait;
            loop {
                let current = call_json(context, Op::SkillList)?;
                let level = skill_level(&current, skill_id);
                if level > level_before || Instant::now() >= deadline {
                    return Ok(ToolResult::json(json!({
                        "done": level > level_before,
                        "level_before": level_before,
                        "level": level,
                        "skill_points_before": points_before,
                        "skill_points": current.get("skill_points"),
                        "skill": current["skills"].as_array().and_then(|skills| skills.iter().find(|skill| skill["skill_id"].as_u64() == Some(u64::from(skill_id)))),
                    })));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        "kg_cast_skill" => {
            let skill_id = to_u16(args.required_int("skill_id")?, "skill_id")?;
            let level = args.int("level")?.map(|value| to_u16(value, "level")).transpose()?;
            let mut entity_id = args.int("entity_id")?.map(|value| to_u32(value, "entity_id")).transpose()?;
            if entity_id.is_none() && args.bool("at_target", false) {
                let current = state(context, 0)?;
                entity_id = Some(
                    current
                        .pointer("/ui/target/id")
                        .and_then(Value::as_u64)
                        .ok_or("at_target: no target chosen (kg_target_player) or it is out of sight.")? as u32,
                );
            }
            let x = args.int("x")?;
            let y = args.int("y")?;
            let target = match (args.string("channel").as_deref(), x, y, entity_id) {
                (Some("start"), _, _, entity_id) => SkillTarget::ChannelStart(entity_id),
                (Some("stop"), _, _, _) => SkillTarget::ChannelStop,
                (Some(other), _, _, _) => return Err(format!("Unknown channel action '{other}'. Use start or stop.")),
                (None, Some(x), Some(y), _) => SkillTarget::Ground { x: to_u16(x, "x")?, y: to_u16(y, "y")? },
                (None, Some(_), None, _) | (None, None, Some(_), _) => return Err("Give both x and y for a ground target.".to_owned()),
                (None, None, None, Some(entity_id)) => SkillTarget::Entity(entity_id),
                (None, None, None, None) => SkillTarget::Auto,
            };
            let wait = Duration::from_millis(args.int("wait_ms")?.unwrap_or(1500).clamp(0, 10_000) as u64);
            let before = state(context, 0)?;
            let total_before = before.get("chat_total").and_then(Value::as_u64).unwrap_or(0);
            let sp_before = before.pointer("/player/sp").cloned();
            let error_before = error_sequence(&before);

            let queued = call_json(context, Op::CastSkill { skill_id, level, target })?;
            std::thread::sleep(wait);

            let after = state(context, 200)?;
            let refused = if error_sequence(&after) > error_before {
                after.pointer("/last_error/message").cloned()
            } else {
                None
            };
            Ok(ToolResult::json(json!({
                "refused": refused,
                "cast": queued,
                "new_chat": new_chat_lines(&after, total_before),
                "sp_before": sp_before,
                "player": after.get("player"),
                "status_effects": after.get("status_effects"),
            })))
        }
        "kg_hotbar_set" => {
            if let Some(row) = args.int("local_active_row")? {
                if !(0..crate::state::hotbar::HOTBAR_ROWS as i64).contains(&row) {
                    return Err(format!("local_active_row must be 0-{}.", crate::state::hotbar::HOTBAR_ROWS - 1));
                }
                return Ok(ToolResult::json(call_json(context, Op::HotbarLocalRow { row: row as usize })?));
            }
            let slot = args.required_int("slot")?;
            if !(1..=crate::state::hotbar::HOTBAR_SLOTS as i64).contains(&slot) {
                return Err(format!("slot must be 1-{}.", crate::state::hotbar::HOTBAR_SLOTS));
            }
            let skill = match (args.bool("clear", false), args.string("skill"), args.int("skill_id")?) {
                (true, ..) => None,
                (false, Some(skill), _) => Some(skill),
                (false, None, Some(skill_id)) => Some(skill_id.to_string()),
                (false, None, None) => return Err("Give skill, skill_id or clear=true.".to_owned()),
            };
            let expect_empty = skill.is_none();
            let queued = call_json(context, Op::HotbarSet { slot: (slot - 1) as u16, skill })?;
            let expected_id = queued.get("skill_id").cloned();
            let index = (slot - 1) as usize;
            let (current, finished, _) = wait_for(context, Duration::from_secs(3), u64::MAX, |state| {
                let entry = state.pointer(&format!("/ui/hotbar/{index}/skill"));
                match expect_empty {
                    true => entry.is_none_or(Value::is_null),
                    false => entry.and_then(|entry| entry.get("skill_id")) == expected_id.as_ref(),
                }
            })?;
            Ok(ToolResult::json(json!({
                "done": finished,
                "queued": queued,
                "slot_state": current.pointer(&format!("/ui/hotbar/{index}")),
                "hotbar_rows": current.pointer("/ui/hotbar_rows"),
            })))
        }
        "kg_stat_up" => {
            let stat = args.required_string("stat")?;
            let amount = args.int("amount")?.unwrap_or(1).clamp(1, 100) as u8;
            let wait = wait_seconds(args, 4)?;
            let before = state(context, 0)?;
            let error_before = error_sequence(&before);
            let queued = call_json(context, Op::StatUp { stat, amount })?;
            let key = queued.get("stat").and_then(Value::as_str).unwrap_or("str").to_owned();
            let base_before = before.pointer(&format!("/stats/{key}/base")).and_then(Value::as_i64).unwrap_or(0);
            let expected = base_before + i64::from(amount);

            let (current, finished, error) = wait_for(context, wait, error_before, |state| {
                state.pointer(&format!("/stats/{key}/base")).and_then(Value::as_i64).unwrap_or(0) >= expected
            })?;
            if let Some(error) = error {
                return Err(format!("stat up: {error}"));
            }
            // A trait raise spends trait points, report those next to the status points.
            let points = if queued.get("points_kind").and_then(Value::as_str) == Some("trait") { "trait_points" } else { "stat_points" };
            Ok(ToolResult::json(json!({
                "done": finished,
                "stat": key,
                "base_before": base_before,
                "base": current.pointer(&format!("/stats/{key}/base")),
                "points_kind": queued.get("points_kind"),
                "points_before": before.pointer(&format!("/stats/{points}")),
                "points": current.pointer(&format!("/stats/{points}")),
                "stat_points_before": before.pointer("/stats/stat_points"),
                "stat_points": current.pointer("/stats/stat_points"),
                "trait_points_before": before.pointer("/stats/trait_points"),
                "trait_points": current.pointer("/stats/trait_points"),
                "stats": current.get("stats"),
            })))
        }
        "kg_emote" => {
            let emotion = match (args.int("emotion")?, args.string("name")) {
                (Some(value), _) => u8::try_from(value).map_err(|_| "Argument 'emotion' must be 0-255.".to_owned())?,
                (None, Some(name)) => emotion_by_name(&name).ok_or_else(|| format!("Unknown emotion name '{name}'."))?,
                (None, None) => return Err("Give emotion (id) or name.".to_owned()),
            };
            let wait = args.int("wait_ms")?.unwrap_or(1000).clamp(0, 10_000) as u64;
            let before = state(context, 0)?;
            let sequence_before = last_emote_sequence(&before);
            let own_id = before.pointer("/player/entity_id").and_then(Value::as_u64);

            let queued = call_json(context, Op::Emote { emotion })?;
            let deadline = Instant::now() + Duration::from_millis(wait);
            loop {
                let current = state(context, 0)?;
                let seen: Vec<Value> = current
                    .get("emotes")
                    .and_then(Value::as_array)
                    .map(|emotes| {
                        emotes
                            .iter()
                            .filter(|emote| emote["sequence"].as_u64().unwrap_or(0) > sequence_before)
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                let own_seen = seen.iter().any(|emote| emote["entity_id"].as_u64() == own_id && emote["emotion"].as_u64() == Some(u64::from(emotion)));
                if own_seen || Instant::now() >= deadline {
                    return Ok(ToolResult::json(json!({
                        "emote": queued,
                        "echoed_by_server": own_seen,
                        "emotes_seen": seen,
                        "hint": if own_seen { Value::Null } else { json!("Not echoed. The server only allows emotions from Basic Skill level 2 (kg_skill_list / kg_skill_level_up) and at most one per second.") },
                    })));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        "kg_shop_list" => Ok(ToolResult::json(call_json(context, Op::ShopList)?)),
        "kg_shop_select" => {
            let buy = match args.required_string("choice")?.to_ascii_lowercase().as_str() {
                "buy" => true,
                "sell" => false,
                other => return Err(format!("Unknown choice '{other}'. Use buy or sell.")),
            };
            let wait = wait_seconds(args, 5)?;
            let queued = call_json(context, Op::ShopSelect { buy })?;
            let wanted = if buy { "buy" } else { "sell" };
            let (current, finished, _) = wait_for(context, wait, u64::MAX, |state| state.pointer("/shop/mode").and_then(Value::as_str) == Some(wanted))?;
            Ok(ToolResult::json(json!({ "done": finished, "queued": queued, "shop": current.get("shop") })))
        }
        "kg_shop_buy" | "kg_shop_sell" => {
            let buy = name == "kg_shop_buy";
            let key = if buy { "item_id" } else { "index" };
            let entries = args
                .0
                .get("items")
                .and_then(Value::as_array)
                .ok_or_else(|| "Missing required argument 'items'.".to_owned())?;
            let mut pairs: Vec<(i64, i64)> = Vec::new();
            for entry in entries {
                let id = entry.get(key).and_then(Value::as_i64).ok_or_else(|| format!("Each item needs an integer '{key}'."))?;
                let amount = entry.get("amount").and_then(Value::as_i64).unwrap_or(1);
                pairs.push((id, amount));
            }
            let wait = wait_seconds(args, 6)?;
            let before = state(context, 0)?;
            let error_before = error_sequence(&before);
            let result_before = before.pointer("/shop/last_result/sequence").and_then(Value::as_u64).unwrap_or(0);
            let zeny_before = before.pointer("/stats/zeny").cloned();

            let op = match buy {
                true => Op::ShopBuy {
                    items: pairs
                        .iter()
                        .map(|(id, amount)| Ok((to_u32(*id, "item_id")?, to_u32(*amount, "amount")?)))
                        .collect::<Result<_, String>>()?,
                },
                false => Op::ShopSell {
                    items: pairs
                        .iter()
                        .map(|(id, amount)| Ok((to_u16(*id, "index")?, to_u16(*amount, "amount")?)))
                        .collect::<Result<_, String>>()?,
                },
            };
            let queued = call_json(context, op)?;

            let (current, finished, error) = wait_for(context, wait, error_before, |state| {
                state.pointer("/shop/last_result/sequence").and_then(Value::as_u64).unwrap_or(0) > result_before
            })?;
            if let Some(error) = error {
                return Err(format!("shop: {error}"));
            }
            Ok(ToolResult::json(json!({
                "done": finished,
                "queued": queued,
                "result": current.pointer("/shop/last_result/result"),
                "zeny_before": zeny_before,
                "zeny": current.pointer("/stats/zeny"),
                "weight": current.pointer("/stats/weight"),
                "inventory": current.get("inventory"),
                "chat": current.get("chat"),
            })))
        }
        "kg_shop_close" => Ok(ToolResult::json(call_json(context, Op::ShopClose)?)),
        "kg_show_message" => Ok(ToolResult::json(call_json(
            context,
            Op::ShowMessage {
                message: args.required_string("message")?,
            },
        )?)),
        "kg_toggle_window" => {
            let window = args.required_string("window")?;
            let action = match args.string("action").as_deref() {
                None | Some("toggle") => WindowAction::Toggle,
                Some("open") => WindowAction::Open,
                Some("close") => WindowAction::Close,
                Some(other) => return Err(format!("Unknown action '{other}'. Use open, close or toggle.")),
            };
            let wait = Duration::from_millis(args.int("wait_ms")?.unwrap_or(400).clamp(0, 5_000) as u64);
            let queued = call_json(context, Op::Window { window, action })?;
            std::thread::sleep(wait);

            let current = state_full(context, 0, true)?;
            let class = queued.get("class").and_then(Value::as_str).unwrap_or("").to_owned();
            let entry = current
                .pointer("/ui/windows")
                .and_then(Value::as_array)
                .and_then(|windows| windows.iter().find(|window| window["class"].as_str() == Some(class.as_str())))
                .cloned();
            Ok(ToolResult::json(json!({
                "window": queued.get("window"),
                "was_open": queued.get("was_open"),
                "queued": queued.get("queued"),
                "open_now": entry.is_some(),
                "entry": entry,
                "open_windows": current.get("open_windows"),
            })))
        }
        "kg_close_top_window" => {
            let queued = call_json(context, Op::CloseTopWindow)?;
            std::thread::sleep(Duration::from_millis(400));
            let current = state(context, 0)?;
            Ok(ToolResult::json(json!({
                "open_before": queued.get("open_before"),
                "open_windows": current.get("open_windows"),
            })))
        }
        "kg_toggle_interface" => {
            let visible = match args.0.get("visible") {
                Some(Value::Bool(value)) => Some(*value),
                Some(Value::String(text)) if text.eq_ignore_ascii_case("true") => Some(true),
                Some(Value::String(text)) if text.eq_ignore_ascii_case("false") => Some(false),
                _ => None,
            };
            Ok(ToolResult::json(call_json(context, Op::Interface { visible })?))
        }
        "kg_camera" => {
            let action = match args.string("action").as_deref() {
                None | Some("get") => CameraAction::Get,
                Some("zoom") => CameraAction::Zoom(args.float("amount")?.ok_or("zoom needs amount.")? as f32),
                Some("rotate") => CameraAction::Rotate(args.float("amount")?.ok_or("rotate needs amount.")? as f32),
                Some("reset") => CameraAction::Reset,
                Some("follow") => CameraAction::Follow(Some(to_u32(args.required_int("entity_id")?, "entity_id")?)),
                Some("unfollow") => CameraAction::Follow(None),
                Some("set") => {
                    let distance = args.float("distance")?.map(|value| value as f32);
                    let angle = args.float("angle")?.map(|value| value as f32);
                    if distance.is_none() && angle.is_none() {
                        return Err("set needs distance and/or angle.".to_owned());
                    }
                    CameraAction::Set { distance, angle }
                }
                Some(other) => return Err(format!("Unknown action '{other}'. Use get, zoom, rotate, reset, set, follow or unfollow.")),
            };
            let moves = action != CameraAction::Get;
            let wait = Duration::from_millis(args.int("wait_ms")?.unwrap_or(1200).clamp(0, 10_000) as u64);
            let first = call_json(context, Op::Camera(action))?;
            if !moves {
                return Ok(ToolResult::json(first));
            }
            std::thread::sleep(wait);
            Ok(ToolResult::json(call_json(context, Op::Camera(CameraAction::Get))?))
        }
        "kg_use_warp" => {
            let entity_id = args.int("entity_id")?.map(|value| to_u32(value, "entity_id")).transpose()?;
            let wait = wait_seconds(args, 25)?;
            let before = state(context, 0)?;
            let map_before = before.get("map").cloned().unwrap_or(Value::Null);
            let position_before = before.pointer("/player/position").cloned();
            let queued = call_json(context, Op::UseWarp { entity_id })?;
            if wait.is_zero() {
                return Ok(ToolResult::json(json!({ "queued": queued })));
            }

            let moved_far = |state: &Value| match (state.pointer("/player/position"), &position_before) {
                (Some(now), Some(then)) => {
                    let delta = |axis: &str| (now[axis].as_i64().unwrap_or(0) - then[axis].as_i64().unwrap_or(0)).abs();
                    delta("x").max(delta("y")) > 4
                }
                _ => false,
            };
            let (current, finished, error) = wait_for(context, wait, u64::MAX, |state| {
                phase_of(state) == "in_game"
                    && state.get("player").is_some_and(|player| !player.is_null())
                    && (state.get("map") != Some(&map_before) || moved_far(state))
            })?;
            let _ = error;
            Ok(ToolResult::json(json!({
                "warped": finished,
                "warp": queued.get("warp"),
                "map_before": map_before,
                "map": current.get("map"),
                "position": current.pointer("/player/position"),
                "note": if finished { "map changed" } else { "no map change yet (still walking, or the warp needs more steps)" },
            })))
        }
        "kg_goto_player" => {
            let wanted = args.required_string("name")?;
            let wait = wait_seconds(args, 20)?;
            let before = state(context, 0)?;
            match args.string("method").as_deref() {
                None | Some("walk") => {
                    let lower = wanted.to_lowercase();
                    let found = before
                        .get("entities")
                        .and_then(Value::as_array)
                        .and_then(|entities| {
                            entities.iter().find(|entity| {
                                entity["type"] == "player" && entity["name"].as_str().is_some_and(|name| name.to_lowercase() == lower)
                            })
                        })
                        .cloned()
                        .ok_or_else(|| format!("No player named '{wanted}' in sight (try method=goto as GM)."))?;
                    let x = to_u16(found["position"]["x"].as_i64().unwrap_or(0), "x")?;
                    let y = to_u16(found["position"]["y"].as_i64().unwrap_or(0), "y")?;
                    call_json(context, Op::MoveTo { x, y })?;
                    std::thread::sleep(Duration::from_millis(400));
                    let start = Instant::now();
                    loop {
                        let current = state(context, 0)?;
                        let moving = current.pointer("/player/moving").and_then(Value::as_bool).unwrap_or(false);
                        if !moving || start.elapsed() >= wait {
                            return Ok(ToolResult::json(json!({
                                "target": found,
                                "position": current.pointer("/player/position"),
                                "map": current.get("map"),
                                "arrived": !moving,
                            })));
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
                Some("goto") => {
                    let map_before = before.get("map").cloned();
                    let total_before = before.get("chat_total").and_then(Value::as_u64).unwrap_or(0);
                    call_json(context, Op::Chat { text: format!("@goto {wanted}") })?;
                    let (current, finished, _) = wait_for(context, wait, u64::MAX, |state| {
                        state.get("chat_total").and_then(Value::as_u64).unwrap_or(0) > total_before
                    })?;
                    std::thread::sleep(Duration::from_millis(1500));
                    let after = state(context, 200)?;
                    let _ = (current, finished);
                    Ok(ToolResult::json(json!({
                        "map_before": map_before,
                        "map": after.get("map"),
                        "position": after.pointer("/player/position"),
                        "new_chat": new_chat_lines(&after, total_before),
                    })))
                }
                Some(other) => Err(format!("Unknown method '{other}'. Use walk or goto.")),
            }
        }
        "kg_click_entity" => {
            let entity_id = to_u32(args.required_int("entity_id")?, "entity_id")?;
            Ok(ToolResult::json(call_json(context, Op::ClickEntity { entity_id })?))
        }
        "kg_target_player" => {
            let entity_id = args.int("entity_id")?.map(|value| to_u32(value, "entity_id")).transpose()?;
            Ok(ToolResult::json(call_json(context, Op::TargetPlayer { entity_id, name: args.string("name") })?))
        }
        "kg_click_screen" => {
            let x = args.float("x")?.ok_or("Missing required argument 'x'.")? as f32;
            let y = args.float("y")?.ok_or("Missing required argument 'y'.")? as f32;
            let button = match args.string("button").as_deref() {
                None | Some("left") => ScreenButton::Left,
                Some("right") => ScreenButton::Right,
                Some("none") => ScreenButton::None,
                Some(other) => return Err(format!("Unknown button '{other}'. Use left, right or none.")),
            };
            let double = args.bool("double", false);
            let wait = Duration::from_millis(args.int("wait_ms")?.unwrap_or(300).clamp(0, 5_000) as u64);
            let mut result = call_json(context, Op::ClickScreen { x, y, button, double })?;
            std::thread::sleep(wait);
            let current = state(context, 0)?;
            result["open_windows"] = current.get("open_windows").cloned().unwrap_or(Value::Null);
            result["phase"] = json!(phase_of(&current));
            Ok(ToolResult::json(result))
        }
        "kg_delete_character" => {
            let slot = to_usize(args.required_int("slot")?, "slot")?;
            let confirm = args.required_string("confirm_name")?;
            let wait = wait_seconds(args, 8)?;
            let before = state(context, 0)?;
            let name = before
                .pointer(&format!("/character_slots/{slot}/character/name"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("There is no character in slot {slot}."))?;
            if name != confirm {
                return Err(format!("confirm_name does not match the character in slot {slot} (it is '{name}'). Nothing was deleted."));
            }
            let error_before = error_sequence(&before);
            let queued = call_json(context, Op::DeleteCharacter { slot })?;
            let (current, finished, error) = wait_for(context, wait.max(Duration::from_secs(1)), error_before, |state| {
                state
                    .pointer(&format!("/character_slots/{slot}/character"))
                    .is_some_and(Value::is_null)
            })?;
            if let Some(error) = error {
                return Err(format!("delete character: {error}"));
            }
            Ok(ToolResult::json(json!({
                "deleted": finished,
                "queued": queued,
                "character_slots": current.get("character_slots"),
                "note": if finished { "deleted" } else { "no answer yet; poll kg_get_state.character_slots" },
            })))
        }
        "kg_switch_slot" => {
            let from = to_usize(args.required_int("from")?, "from")?;
            let to = to_usize(args.required_int("to")?, "to")?;
            let wait = wait_seconds(args, 6)?;
            let before = state(context, 0)?;
            let error_before = error_sequence(&before);
            let slots_before = before.get("character_slots").cloned();
            let queued = call_json(context, Op::SwitchSlot { from, to })?;
            let (current, finished, error) = wait_for(context, wait.max(Duration::from_secs(1)), error_before, |state| {
                state.get("character_slots") != slots_before.as_ref()
            })?;
            if let Some(error) = error {
                return Err(format!("switch slot: {error}"));
            }
            Ok(ToolResult::json(json!({
                "switched": finished,
                "queued": queued,
                "character_slots": current.get("character_slots"),
                "note": if finished { "slots exchanged" } else { "no change yet; poll kg_get_state.character_slots" },
            })))
        }
        "kg_events" => {
            let types = string_list(args, "types")?;
            let filters = event_filters(args)?;
            let contains = args.string("contains");
            let limit = args.int("limit")?.unwrap_or(50).clamp(1, 500) as usize;
            let log = context.shared.events.lock().unwrap();
            let latest = log.latest_sequence();
            let (events, since) = match args.int("since")? {
                Some(since) => (log.query(since.max(0) as u64, &types, &filters, contains.as_deref(), limit), since.max(0) as u64),
                None => {
                    // The last `limit` matching events.
                    let all = log.query(0, &types, &filters, contains.as_deref(), usize::MAX);
                    let skip = all.len().saturating_sub(limit);
                    (all.into_iter().skip(skip).collect(), 0)
                }
            };
            Ok(ToolResult::json(json!({
                "latest_seq": latest,
                "oldest_seq": log.oldest_sequence(),
                "events_missed": since + 1 < log.oldest_sequence() && since > 0,
                "count": events.len(),
                "events": events,
            })))
        }
        "kg_wait_for" => {
            let types = string_list(args, "types")?;
            let filters = event_filters(args)?;
            let contains = args.string("contains");
            let count = args.int("count")?.unwrap_or(1).clamp(1, 100) as usize;
            let timeout = Duration::from_secs(args.int("timeout_seconds")?.unwrap_or(30).clamp(1, 300) as u64);
            let since = match args.int("since")? {
                Some(since) => since.max(0) as u64,
                None => context.shared.events.lock().unwrap().latest_sequence(),
            };

            let start = Instant::now();
            loop {
                let (matching, latest) = {
                    let log = context.shared.events.lock().unwrap();
                    (log.query(since, &types, &filters, contains.as_deref(), count), log.latest_sequence())
                };
                if matching.len() >= count || start.elapsed() >= timeout {
                    return Ok(ToolResult::json(json!({
                        "matched": matching.len() >= count,
                        "waited_ms": start.elapsed().as_millis() as u64,
                        "latest_seq": latest,
                        "events": matching,
                    })));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        other => tools::dispatch(other, args, context).unwrap_or_else(|| Err(format!("Unknown tool: {other}"))),
    }
}

/// Chat lines that arrived after `total_before` lines existed.
pub(in crate::mcp) fn new_chat_lines(after: &Value, total_before: u64) -> Vec<Value> {
    let total_after = after.get("chat_total").and_then(Value::as_u64).unwrap_or(0);
    let chat = after.get("chat").and_then(Value::as_array).cloned().unwrap_or_default();
    let new_count = total_after.saturating_sub(total_before) as usize;
    chat.iter().skip(chat.len().saturating_sub(new_count)).cloned().collect()
}

/// Level of a skill in a `Op::SkillList` answer (0 when unknown).
fn skill_level(list: &Value, skill_id: u16) -> u64 {
    list.get("skills")
        .and_then(Value::as_array)
        .and_then(|skills| skills.iter().find(|skill| skill["skill_id"].as_u64() == Some(u64::from(skill_id))))
        .and_then(|skill| skill["level"].as_u64())
        .unwrap_or(0)
}

/// Highest emotion sequence number in a state snapshot.
fn last_emote_sequence(state: &Value) -> u64 {
    state
        .get("emotes")
        .and_then(Value::as_array)
        .and_then(|emotes| emotes.iter().filter_map(|emote| emote["sequence"].as_u64()).max())
        .unwrap_or(0)
}

/// Waits for `done`, then returns the state with a status note. An error
/// recorded by the client while waiting (e.g. "login failed: ...") turns the
/// result into a tool error.
fn finish_wait(
    context: &ServerContext,
    wait: Duration,
    error_before: u64,
    done: impl Fn(&Value) -> bool,
    what: &str,
) -> Result<ToolResult, String> {
    if wait.is_zero() {
        return Ok(ToolResult::json(json!({ "queued": true })));
    }

    let (current, finished, error) = wait_for(context, wait, error_before, done)?;

    if let Some(error) = error {
        return Err(format!("{what}: {error} (phase: {})", phase_of(&current)));
    }

    Ok(ToolResult::json(json!({
        "done": finished,
        "note": if finished { format!("{what} finished") } else { format!("{what} still pending after {} s; poll kg_get_state", wait.as_secs()) },
        "state": current,
    })))
}
