---
name: korangar-mcp
description: Play and test Ragnarok Online through the Korangar dev client's built-in MCP server - log in, create/select characters, walk, chat, run GM @commands, talk to NPCs, use NPC shops, equip items, raise stats, learn and cast skills, manage friends, attack, pick up items and take screenshots of the rendered game. Use when a task needs to verify game mechanics, server content (rAthena NPCs, maps, items) or client behaviour as a player or GM would see it.
---

# Korangar dev client MCP

The Korangar **dev build** (Cargo feature `mcp`) has an MCP server built in. It starts with the game and drives the real client: actions go through the same input events as a player's clicks, so everything you do is visible in the game window. The normal player build has no MCP code.

- Endpoint: `http://127.0.0.1:17424/mcp` (Streamable HTTP, loopback only). If the port was taken, the actual URL is in `%LOCALAPPDATA%\Korangar\mcp.json` while the game runs.
- Title bar: `Korangar (<backend>) [MCP: not connected]` / `[MCP: connected - <client>]`.
- Server name: `korangar-dev`. All tools are prefixed `kg_`.

## Build and run the dev client

Windows, from the repository root, inside a Visual Studio `vcvars64` environment with NASM on `PATH` (see the README):

```
cargo build --release --features mcp
```

Run it with `korangar\` as the working directory (the game data `data.grf`/`rdata.grf` lives there):

```
cd korangar
..\target\release\korangar.exe
```

`KORANGAR_MCP=0` disables the server, `KORANGAR_MCP_PORT=<n>` changes the port. On Windows the client tries Direct3D 12 first (Vulkan runs out of memory on Intel HD 530); set `WGPU_BACKEND=vulkan` to force Vulkan. A plain `cargo build --release` is the **player** build: no MCP, no port.

## Before you start

1. Call `kg_get_state`. If the tools are unavailable, the dev client is not running: ask the user to start it (or start the executable recorded in `%LOCALAPPDATA%\Korangar\agent-install.json`, with `working_dir` as working directory).
2. Read `phase`: `login`, `server_select`, `character_select`, `character_creation`, `loading_map`, `in_game` or `transition`.
3. Use test accounts only. Never type a user's real account password unless they gave it to you for this purpose.

## Tools

| Tool | Use |
|---|---|
| `kg_get_state` | `ui` = everything the interface shows (screen size/scaling, every open window with class, title, pixel rect and contents, mouse target, camera, hotbar, target; `windows=false` skips contents). Phase, account, services, character slots, map, player (position, HP/SP, levels, `moving`), entities (id, type, name, position, distance, HP), ground items, inventory (type, equippable/equipped slots, refine), `equipment` by slot, `stats` (STR..LUK base/bonus/cost, stat/skill points, weight, zeny, base/job EXP and next-level EXP, ATK/DEF/MDEF/MATK/HIT/FLEE/CRIT/ASPD), `status_effects` (icon id, name, time left), `friends` (+ pending requests), `shop`, recent `emotes`, chat tail, open windows, NPC dialog, last error. |
| `kg_login` | Fills the login window and presses Log in; by default also picks the first character server. Waits for character selection or reports the server's error. |
| `kg_select_server` | Picks a character server by index (only if `auto_select_server=false`). |
| `kg_create_character` | Creates a character in an empty slot. |
| `kg_select_character` | Enters the game with a slot; waits until the map is loaded. |
| `kg_logout` | Back to the character selection (`to=character_select`, default) or to the login window (`to=login`). |
| `kg_chat` | Sends chat text or a GM `@command`; returns the chat lines that arrived after it. |
| `kg_move_to` | Walks to a tile and waits for arrival (`arrived`, final `position`). |
| `kg_npc_talk` | Clicks an NPC; returns the dialog. |
| `kg_npc_respond` | `next`, `close`, `choose` (1-based `option`) or `cancel`. |
| `kg_attack` | Clicks a monster (walks into range, then attacks). |
| `kg_pick_up` | Picks up a ground item. |
| `kg_respawn` | Presses Respawn after death. |
| `kg_equip` | Equips an inventory item by `index`, `item_id` or `name` (optional `position` slot override); waits for the server's confirmation. |
| `kg_unequip` | Takes off an equipped item by `slot` (`right_hand`, `armor`, `head_top` ...), `index`, `item_id` or `name`. |
| `kg_skill_list` | Skill tree: id, name, display name, level, type (`passive`/`attack`/`ground`/`self`/`support`/`trap`), SP cost, range, `can_level_up`, plus free skill points. |
| `kg_skill_level_up` | Spends skill points on a skill (`skill_id`, `points`); waits for the new level. |
| `kg_cast_skill` | Casts a learned skill: `entity_id` (target), `x`+`y` (ground), nothing for self/support skills on yourself, `channel=start/stop` for channeled skills. Returns new chat, HP/SP, status effects and `refused` (the server's reason, for example `wrong weapon type` or `not enough SP`, or `null`). |
| `kg_stat_up` | Spends stat points on `str`/`agi`/`vit`/`int`/`dex`/`luk` (`amount`); waits for the server's new value. |
| `kg_emote` | Shows an emotion by `emotion` id or `name`; confirms the server echoed it. |
| `kg_shop_list` | The open NPC shop: `mode` (`prompt`, `buy`, `sell`), buy list (item id, name, price, weight, stock), sell list (inventory index, amount, price), zeny, last transaction result. |
| `kg_shop_select` | Answers the buy/sell prompt (`choice=buy/sell`). |
| `kg_shop_buy` / `kg_shop_sell` | Buys `items=[{item_id, amount}]` / sells `items=[{index, amount}]`; waits for the result and reports zeny before and after. |
| `kg_shop_close` | Closes the shop windows. |
| `kg_friend_list` | Friends and pending friend requests. |
| `kg_friend_add` / `kg_friend_remove` | Sends a friend request to an online character / removes a friend, by name. |
| `kg_friend_accept` / `kg_friend_reject` | Answers a pending friend request (oldest, or by `name`). |
| `kg_storage` | Kafra storage (open it with a Kafra NPC or GM `@storage`): `state` (default; count, items, rows of the current tab/search), `put` / `get` (`item_id` or `index`, `amount`: sends 0x0364 / 0x0365 directly; a real drag with `kg_mouse` goes through the amount box), `tab` (0..7), `search` (`text`), `close` (sends 0x0193, the window closes on 0x00F8). |
| `kg_screenshot` | PNG of the next rendered frame (image content); `save_to` also writes a `.png` (only inside `mcp_write_roots` of `kg_get_state`: the Korangar screenshots folder, the temp folder, `KORANGAR_MCP_WRITE_ROOTS`); `hide_interface=true` captures only the world. |
| `kg_toggle_window` | Opens/closes/toggles a window by name (`inventory`, `equipment`, `skill_tree`, `stats`, `friend_list`, `menu`, `game_settings`, `interface_settings`, `graphics_settings`, `audio_settings`, debug windows); returns its entry with contents. |
| `kg_close_top_window` | Closes the most recently opened closable window. |
| `kg_toggle_interface` | Shows/hides the whole interface (`visible` true/false, omit to toggle). |
| `kg_camera` | `get`, `zoom` (`amount` = distance change, negative zooms in; 150..500), `rotate` (`amount` degrees), `reset`, `set` (`distance`, `angle`), `follow` (`entity_id`: centers the view on another entity, for example a bot) / `unfollow`. |
| `kg_goto_player` | Brings this character to a named player: `method=walk` (in sight) or `goto` (GM `@goto <name>`). Combine with `kg_camera follow` to watch a bot. |
| `kg_click_screen` | Mouse move + click at window pixel `x`,`y` (`button` left/right/none, `double`) through the client's own hit testing; returns what is under the cursor (tile, monster, npc, warp, ground item, nothing) and whether a window was hovered. |
| `kg_click_entity` | Clicks any entity or ground item id like the left mouse button (talk, attack, walk into warp, pick up). |
| `kg_use_warp` | Walks into a warp (`entity_id` or the nearest) and waits for the map change. |
| `kg_target_player` | Chooses a player (name or id) as target; `ui.target` in the state; `kg_cast_skill(at_target=true)` uses it. No arguments clears it. |
| `kg_delete_character` | Deletes the character in `slot` (permanent; `confirm_name` must equal its name). |
| `kg_switch_slot` | Exchanges/moves characters between two slots (`from`, `to`). |
| `kg_events` | Event log: `damage`, `heal`, `death`, `player_died`, `level_up`, `exp_gain`, `stat_change` (zeny), `item_gained`, `item_added`, `item_removed`, `map_change`, `server_message`, `npc_dialog`, `skill_failed`, `status_change`, `entity_appeared`, ... Filters `types`, `where` (dotted fields), `contains`, `since` (seq). |
| `kg_wait_for` | Blocks until matching events arrive (same filters, `count`, `timeout_seconds`); counts only events after the call unless `since` is given. |

## Workflows

**Log in and enter the game:** `kg_login(username, password)` -> if `character_slots` has no character, `kg_create_character(slot, name)` -> `kg_select_character(slot)` -> `kg_get_state`.
New accounts: on a server with `new_account` enabled, a username ending in `_m` or `_f` creates the account (then log in without the suffix). Use the lowercase suffix: the client strips only `_m`/`_f` from its saved username after the first login.
Switch accounts with `kg_logout(to="login")`, then `kg_login` again.

**Test a mechanic as GM:** the account must be a GM on the server (group set by the server admin). `kg_chat("@warp prontera 150 150")`, `kg_chat("@item 501 10")`, `kg_chat("@monster poring")`, then check `kg_get_state` (map, position, inventory, entities) and `kg_screenshot`. Unknown or forbidden commands answer in `new_chat`.

**NPC dialog:** walk close with `kg_move_to` (the client walks automatically only for warps), `kg_npc_talk(entity_id)`, then `kg_npc_respond` until `dialog` is `null`. Choice menus list `choices`; answer with `choose` and a 1-based `option`.

**Fight:** find a `monster` in `entities`, `kg_attack(entity_id)`, poll `kg_get_state` (monster HP, player HP, `chat`). Continuous attack is on by default; `/nc` in `kg_chat` toggles it (off = one hit per `kg_attack`). A level-1 character loses to a Poring - use `@heal`, `@baselvl` or a leveled character for fights. Loot with `kg_pick_up` on `ground_items`.

**Look at the game:** `kg_screenshot` (optionally `save_to`). The frame includes the interface unless `hide_interface=true` (useful because new windows open in the centre over the character).

**Equipment and stats (GM):** `kg_chat("@item 1201 1")` gives a Knife, `kg_equip(item_id=1201)` wears it (check `equipment.right_hand`), `kg_unequip(slot="right_hand")` takes it off. `kg_chat("@stpoint 50")` grants stat points, then `kg_stat_up(stat="str", amount=5)`; the costs per point are in `stats.<stat>.cost`.

**Skills:** `kg_chat("@job 1")` (Swordman; `@job` fails when the job is already set) and `kg_chat("@skpoint 20")` (or `@allskill`), then `kg_skill_list`, `kg_skill_level_up(skill_id=5)` (Bash), `kg_cast_skill(skill_id=5, entity_id=<monster>)`. Ground skills take `x`,`y`; self/support skills need no target.

**NPC shop:** walk next to a shop NPC, `kg_npc_talk(entity_id)` (returns `shop` when the buy/sell prompt opens), `kg_shop_select(choice="buy")`, `kg_shop_list` to read prices, `kg_shop_buy(items=[{item_id: 501, amount: 5}])`, and for selling `kg_shop_select(choice="sell")` then `kg_shop_sell(items=[{index: 2, amount: 1}])`. Zeny is in `stats.zeny`.

**Watch a bot (single viewing client):** the dev client stays open as the viewer. `kg_get_state.entities` lists nearby players with `name` and `job_id`; `kg_goto_player(name=..., method="goto")` (GM) or `walk` brings the viewer character next to the bot, `kg_camera(action="follow", entity_id=<bot id>)` centers the view on it and `kg_screenshot` shows it.

**React to events instead of polling:** `kg_wait_for(types=["level_up"], timeout_seconds=120)`, `kg_wait_for(types=["damage"], where={"on_player": true})`, `kg_wait_for(types=["map_change"])` after a warp, `kg_wait_for(types=["server_message"], contains="Welcome")`. `kg_events(since=<latest_seq>)` replays what happened. Call `kg_events(limit=1)` first to get `latest_seq` and pass it as `since` when the action may answer immediately.

**UI checks without screenshots:** `kg_get_state.ui.windows` has class, title, pixel `rect` and contents of every open window (`errors` holds recent error-window messages); `kg_toggle_window(window="inventory", action="open")` returns the window entry; `kg_click_screen(x, y, button="none")` reports what the pointer hits, and with a button clicks it through the client's own hit testing.

**Friends:** both characters must be online. `kg_friend_add(name="Other")` on one client; on the other client `kg_friend_list` shows `pending_requests`, answer with `kg_friend_accept` / `kg_friend_reject`. Two dev clients can run side by side with `KORANGAR_MCP_PORT` set to different ports.

## Notes and limits

- Item and skill display names come from the client's own data (kRO 2022 is Korean, for example `나이프`), so select items by `index` or `item_id`; `name` only matches what `kg_get_state` prints. Item `type` is `weapon`, `armor`, `healing`, `usable`, `etc`, `card` ...
- `kg_emote` needs Basic Skill level 2 (server rule); a plain level 1 Novice gets `echoed_by_server=false` and a hint. The server also drops emotions sent less than a second apart.
- Packets the client does not know make it drop the rest of that network read (see `packet_problems`); the ones seen on this server (skill acknowledgement `0x0B1A`, guild info `0x0B7B`, party member info `0x0ABD`, `0x080E`, `0x0111`) are handled now, so report any new entry.
- Skills learned from NPC scripts (for example Play Dead from Instructor Argos) appear in `kg_skill_list` when the server sends them; `kg_cast_skill` refuses a skill that is not in the tree.
- `kg_move_to` uses the client's click-to-move pathing, which gives up on long routes around obstacles (`arrived=false`, `stopped before the target`). Walk in legs of roughly 10 tiles (waypoints) for long trips.
- New characters start inside the Novice Academy tutorial (`iz_int01`): the Wounded Swordsman quest, Captain Carocc and the Sailor on `int_land01` give job EXP, so a level 1 Novice gets skill points there without GM commands.

- `kg_delete_character` and `kg_switch_slot` send the real requests; the local rAthena refuses them today (`You are not allowed to delete this character`, slot switch refused because new characters have no free moves, `char_moves_unlimited: no`). The refusal comes back as a tool error. Changing that needs a server config or DB change that the user has to approve.
- Positions are map tiles (`x`, `y`), like the server's `@warp`/`@where`.
- Entity names come from the server; right after a monster appears `name` can be `null` until the answer arrives - call `kg_get_state` again.
- Screenshots need the window to render: a minimized window makes tools time out.
- `stats` values other than the primary stats (weight, zeny, EXP, ATK ...) are known only after the server sent them; right after entering the game some may be missing for a moment.
- `kg_cast_skill` sends the same request as a hotbar cast but does not need a hotbar slot or mouse position; the server decides about SP, range, cooldown and cast time (see `new_chat` and `kg_get_state`).
- Errors (wrong password, name taken, not in game) come back as tool errors with the client's message; `last_error` in `kg_get_state` keeps the most recent one.
- `packet_problems` lists incoming packets the client could not parse. After one, the client drops the rest of that network read, so state can be stale (missing entity, inventory or death updates). Known today: `0x00AF` (item dropped, e.g. by `@dropall`; picking the item up again can crash the client). Report new entries; they are client protocol gaps, not agent errors.
- Only one `kg_select_character` may be in flight; a duplicate is refused (the local rAthena char-server crashes on duplicate character-select packets).
- `kg_npc_talk` does not walk to the NPC; if nothing opens, `kg_move_to` next to it first.
