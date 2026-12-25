# Korangar dev client MCP

The **dev build** of Korangar includes a [Model Context Protocol](https://modelcontextprotocol.io) server, so AI agents (Claude Code, Codex, any MCP client) can play and test Ragnarok Online through the running client: log in, create and select characters, walk, chat, use GM `@commands`, talk to NPCs, attack, pick up items and take screenshots.

## Two builds from one codebase

| Build | Command | MCP |
|---|---|---|
| Player | `cargo build --release` (optionally `--features debug`) | **None.** The `mcp` module is not compiled and no port is opened. |
| Dev | `cargo build --release --features mcp` | Built in, starts automatically. `mcp` implies `debug`. |

The feature only exists at compile time (`korangar/Cargo.toml`: `mcp = ["debug", "dep:base64", "dep:serde_json"]`). There is no runtime switch that could turn MCP on in a player build.

On Windows the build must run in a Visual Studio `vcvars64` environment with NASM on `PATH` (see the fork section of the main README).

## Behaviour

- **Starts automatically** with the dev client at `http://127.0.0.1:17424/mcp` (Streamable HTTP, JSON responses). It listens on the loopback interface only; requests with a non-loopback `Host` or `Origin` get `403`, `GET` gets `405`, notifications get `202`.
- **Window title:** `Korangar (<backend>) [MCP: not connected]` or `[MCP: connected - <client>]` (an open connection or a request within the last 60 s).
- **Discovery file:** `%LOCALAPPDATA%\Korangar\mcp.json` (`url`, `port`, `pid`) while the client runs; removed on exit. If port 17424 is taken, the next free port up to 17433 is used.
- **Options:** `KORANGAR_MCP=0` disables the server; `KORANGAR_MCP_PORT=<n>` changes the preferred port. A start failure is logged and never stops the game.
- **Agents drive the real client.** Actions are queued as the same input events the interface emits for a player's clicks and are processed by the normal game loop.

Run the client with `korangar\` as the working directory:

```powershell
cd korangar
..\target\release\korangar.exe
```

On some Intel iGPUs the Vulkan backend runs out of memory while uploading the first buffers (K-004). On Windows the client therefore tries Direct3D 12 first unless `WGPU_BACKEND` is set (for example `WGPU_BACKEND=vulkan` to force Vulkan).

`kg_screenshot.save_to` only writes `.png` files inside `%LOCALAPPDATA%\Korangar\screenshots`, the temp folder and the folders in `KORANGAR_MCP_WRITE_ROOTS` (separated by `;`); `kg_get_state.mcp_write_roots` lists them. Release builds use cargo `trim-paths`, so the executables do not contain the build machine's paths.

## Install for agents

```powershell
powershell -ExecutionPolicy Bypass -File mcp\install.ps1
```

This installs the `korangar-mcp` skill ([skills/korangar-mcp/SKILL.md](skills/korangar-mcp/SKILL.md)) to `~/.agents/skills` and the skill folders of detected clients, and registers the server (`korangar-dev`) with detected clients. It backs up changed config files, is idempotent, and `-Uninstall` removes what it added. Claude Desktop needs a stdio bridge (`-BridgeExe`, e.g. GRF Editor's `McpStdioBridge.exe`).

Manual registration:

```bash
claude mcp add --transport http --scope user korangar-dev http://127.0.0.1:17424/mcp
```

```toml
# ~/.codex/config.toml
[mcp_servers.korangar-dev]
url = "http://127.0.0.1:17424/mcp"
```

## Tools

Session and world: `kg_get_state` (phase, player, entities, inventory, equipment, stats, status effects, friends, shop), `kg_login`, `kg_select_server`, `kg_create_character`, `kg_select_character`, `kg_logout`, `kg_chat`, `kg_move_to`, `kg_npc_talk`, `kg_npc_respond`, `kg_attack`, `kg_pick_up`, `kg_respawn`, `kg_screenshot`.

Character: `kg_equip`, `kg_unequip`, `kg_stat_up`, `kg_skill_list`, `kg_skill_level_up`, `kg_cast_skill` (target, self, ground, channel), `kg_emote`.

NPC shops: `kg_shop_list`, `kg_shop_select`, `kg_shop_buy`, `kg_shop_sell`, `kg_shop_close`.

Friends: `kg_friend_list`, `kg_friend_add`, `kg_friend_remove`, `kg_friend_accept`, `kg_friend_reject`.

Interface: `kg_toggle_window` (inventory, equipment, skill_tree, stats, friend_list, menu, settings and debug windows), `kg_close_top_window`, `kg_toggle_interface`, `kg_camera` (get, zoom, rotate, reset, set, follow/unfollow an entity), `kg_click_screen` (mouse move/click at a window pixel through the client's own hit testing). `kg_get_state.ui` lists every open window with title, pixel rectangle and contents, plus screen size, mouse target, camera, hotbar and the chosen target.

World and characters: `kg_use_warp`, `kg_goto_player` (walk or `@goto` to a named player), `kg_click_entity` (any entity or ground item), `kg_target_player`, `kg_delete_character` (needs `confirm_name`), `kg_switch_slot`.

Events: `kg_events` (read the log of damage, deaths, level-ups, items, map changes, server messages, ...) and `kg_wait_for` (block until a matching event arrives).

See the skill for usage.

## Implementation

All code is behind `#[cfg(feature = "mcp")]`.

- `korangar/src/mcp/server.rs`: HTTP/1.1 + JSON-RPC server on `std::net::TcpListener` (one thread per connection) and the tool definitions. Modelled on GRF Editor's `McpServer.cs`.
- `korangar/src/mcp/mod.rs`: runtime owned by the client (channel to the main thread, title status, discovery file, mirrors of NPC dialog / map name / last error taken from network events).
- `korangar/src/mcp/ui.rs`: windows, camera, warps, entity and pixel clicks, character delete/switch, and the `ui` part of the state.
- `korangar/src/mcp/events.rs`: the event log (2000 events) that `kg_events` / `kg_wait_for` read without involving the main thread.
- `korangar/src/mcp/game.rs`: main-thread handlers. Called once per frame (`mcp_process_commands` before `process_user_events`, `mcp_after_frame` after rendering). The server threads never touch game state and the game loop never waits for the server.
- `korangar/src/graphics/engine.rs` / `surface.rs`: screenshot readback. The surface gets `COPY_SRC` usage, and on request the finished swapchain image is copied to a buffer before it is presented.
- `korangar/src/lib.rs`: five small hooks (module, client field, network event observer, per-frame calls, base window title).
