//! The Lua host of kro_c1.exe for the homunculus and mercenary AI (`AI\AI.lua`, `AI\AI_M.lua`), without any client types.
//!
//! One state per companion (`CAI::Load` 0x825F10: `lua_open`, `luaL_openlibs` 0x4B8A50 = base, package, table, io, os, string,
//! math, debug (table 0xD11E50, nothing else), registration 0x826210 / 0x826290, `luaL_loadfile`, `lua_pcall(0, 0, 0)`;
//! a failure shows the message box "AI.lua error" 0xD35508). The tick (`CAI::Process` 0x826010) calls the global `AI` with the
//! actor id (`lua_pcall(1, 0, 0)`, 0x826184..0x826192) at most every 140 ms; a script error closes the state.
//!
//! Extension points for the enhanced branch (main registers exactly the exe set): [`API`] (the registration list, exe order),
//! [`V_TABLE`] (the `GetV` ids), [`MSG_TABLE`] (the `GetMsg` / `GetResMsg` command types) and [`TICK_BUDGET`].

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::{HookTriggers, Lua, LuaOptions, MultiValue, StdLib, Value, VmState};

/// `cmp ecx, 8Ch` at 0x826143: the AI object runs the script when 140 ms passed since its last run.
pub const TICK_INTERVAL_MS: u64 = 140;
/// Wall time one `AI(myid)` call may take. The exe has no limit; this is the host's own runaway guard (an endless loop would
/// freeze the main thread), far above any real script. An over-budget tick is dropped, the state is kept.
pub const TICK_BUDGET: Duration = Duration::from_millis(500);
/// The same guard for loading a script (including its `require` file reads).
pub const LOAD_BUDGET: Duration = Duration::from_secs(5);
/// Instructions between two budget checks.
const BUDGET_CHECK_INSTRUCTIONS: u32 = 2000;
/// `cmp ecx, 18h` at 0x8277AC: `Move` ignores a destination farther than 24 cells (Manhattan) from the companion.
pub const MOVE_MAX_DISTANCE: i32 = 24;
/// Error text of a tick that used up [`TICK_BUDGET`].
pub const BUDGET_MESSAGE: &str = "AI tick budget exceeded";

/// The AI object type ([esi+0x10] of 0x825BA0): 0 homunculus, 1 mercenary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Homunculus,
    Mercenary,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Homunculus, Kind::Mercenary];

    pub fn index(self) -> usize {
        match self {
            Kind::Homunculus => 0,
            Kind::Mercenary => 1,
        }
    }

    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub fn name(self) -> &'static str {
        match self {
            Kind::Homunculus => "homunculus",
            Kind::Mercenary => "mercenary",
        }
    }

    /// The script (0xD35D64 / 0xD35D88) and its user copy (0xD35D50 / 0xD35D70), relative to the AI root.
    pub fn script(self, custom: bool) -> &'static str {
        match (self, custom) {
            (Kind::Homunculus, false) => "AI\\AI.lua",
            (Kind::Homunculus, true) => "AI\\USER_AI\\AI.lua",
            (Kind::Mercenary, false) => "AI\\AI_M.lua",
            (Kind::Mercenary, true) => "AI\\USER_AI\\AI_M.lua",
        }
    }
}

/// One actor as the script sees it (what `GetV` reads from the exe's actor object).
#[derive(Clone, Debug, Default)]
pub struct Actor {
    pub id: u32,
    /// [actor+0x110 job] through 0x74AEA0.
    pub job: i32,
    /// Cell (0x770750 turns the world position into it).
    pub x: i32,
    pub y: i32,
    /// [actor+0x70] (the state of `SetState` 0x7603xx): stand 0, move 1, attack 2, dead 3, pickup 5, sit 6, skill 7.
    pub motion: i32,
    /// [actor+0x250]: the id of the last target (set by the 0x08C8 handler 0x7654A0, 0 until then).
    pub target: i32,
    /// Option bits 0x02 (hide), 0x04 (cloak), 0x40 (invisible): 0x867A80 / 0x8677C0 / 0x867930.
    pub hidden: bool,
    /// `IsMonster` 0x827510.
    pub monster: bool,
    /// 0x883F00: the actor is a companion (homunculus, mercenary, elemental, [0xFC4]) that the position pull leaves alone.
    pub companion: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Vitals {
    pub hp: i32,
    pub sp: i32,
    pub max_hp: i32,
    pub max_sp: i32,
}

/// A learned skill of the companion (0x0235 / 0x029D rows).
#[derive(Clone, Copy, Debug)]
pub struct SkillInfo {
    pub id: i32,
    pub range: i32,
}

/// Everything `AI(myid)` can see in one tick.
pub struct Snapshot {
    /// GetTickCount.
    pub now_ms: u32,
    /// [0x113520C]: the owner's id.
    pub own_id: u32,
    pub homunculus_id: Option<u32>,
    pub mercenary_id: Option<u32>,
    /// All actors including the owner.
    pub actors: Vec<Actor>,
    pub owner: Vitals,
    /// Indexed by [`Kind::index`].
    pub companion: [Vitals; 2],
    /// [0x1138E98] / [0x1138F04].
    pub attack_range: [i32; 2],
    /// [0x1138E2C] / [0x1138EDC]: the minimum time between two 0x0233 of the companion.
    pub attack_delay_ms: [u32; 2],
    pub skills: [Vec<SkillInfo>; 2],
    /// `/traceai` ([0x1138E88]).
    pub trace: bool,
    /// The owner's cell (0x7705A0 of the player position).
    pub player: (i32, i32),
    /// The cell is inside the map and its type is walkable (type not 1 / 5, as in 0x772650 and 0x76ECD0).
    pub cell_ok: Rc<dyn Fn(i32, i32) -> bool>,
    /// 0x76C1B0: a path from the first cell to the second exists.
    pub path_ok: Rc<dyn Fn((i32, i32), (i32, i32)) -> bool>,
}

/// The 9 cell offsets 0x76ECD0 tries around a point of the line, in the order of the tables at 0xD33280.. .
const SNAP_OFFSETS: [(i32, i32); 9] = [(0, 0), (1, 0), (1, 1), (1, -1), (-1, 0), (-1, 1), (-1, -1), (0, 1), (0, -1)];

impl Snapshot {
    /// 0x772650: the cell can be walked on (not the owner's own cell) and the owner can get there.
    // ponytail: 0x772550 (the list at map+0x19C of cells blocked by objects) has no counterpart here; it never blocks.
    pub fn walkable(&self, x: i32, y: i32) -> bool {
        (self.cell_ok)(x, y) && (x, y) != self.player && (self.path_ok)(self.player, (x, y))
    }

    /// 0x76ECD0: walks the line from the target cell toward the owner and takes the first cell near the line (9 offsets) that
    /// is walkable terrain; true when the owner can reach it (the cell replaces `x`, `y`).
    pub fn snap(&self, x: &mut i32, y: &mut i32) -> bool {
        let (player_x, player_y) = self.player;
        let (dx, dy) = (player_x - *x, player_y - *y);
        let along_x = dx.abs() >= dy.abs();
        let (span, other, start, end) = if along_x { (dx, dy, *x, player_x) } else { (dy, dx, *y, player_y) };
        if span == 0 {
            return false;
        }
        let step = if span > 0 { 1 } else { -1 };
        let mut current = start;
        while current != end {
            let line = (current - start).wrapping_mul(other) / span + if along_x { *y } else { *x };
            for (offset_x, offset_y) in SNAP_OFFSETS {
                let (cell_x, cell_y) = if along_x { (current + offset_x, line + offset_y) } else { (line + offset_x, current + offset_y) };
                if (self.cell_ok)(cell_x, cell_y) {
                    // The first usable cell decides (0x76EE51): no path to it ends the search.
                    if !(self.path_ok)((player_x, player_y), (cell_x, cell_y)) {
                        return false;
                    }
                    *x = cell_x;
                    *y = cell_y;
                    return true;
                }
            }
            current += step;
        }
        false
    }

    fn actor(&self, id: u32) -> Option<&Actor> {
        self.actors.iter().find(|actor| actor.id == id)
    }

    fn companion_id(&self, kind: Kind) -> Option<u32> {
        match kind {
            Kind::Homunculus => self.homunculus_id,
            Kind::Mercenary => self.mercenary_id,
        }
    }

    /// 0x883EC0 (homunculus id) then 0x883EE0 (mercenary id).
    fn queue_of(&self, id: u32) -> Option<Kind> {
        if self.homunculus_id == Some(id) {
            Some(Kind::Homunculus)
        } else if self.mercenary_id == Some(id) {
            Some(Kind::Mercenary)
        } else {
            None
        }
    }
}

/// What a script call asks the client to send or show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// 0x0232.
    Move { id: u32, x: i32, y: i32 },
    /// 0x0233.
    Attack { id: u32, target: u32 },
    /// 0x0234.
    MoveToOwner { id: u32 },
    SkillObject { id: u32, level: i32, skill: i32, target: u32 },
    SkillGround { id: u32, level: i32, skill: i32, x: i32, y: i32 },
    /// `TraceValue` 0x828080: a chat line (colour 0xFFFF, type 4).
    Chat(String),
    /// `TraceAI` 0x827C00 with `/traceai` on: a line of TraceAI.txt.
    TraceAi(String),
}

/// A command as the exe stores it (24 bytes at actor+0x31C / 0x34C, reserved queue +0x334 / 0x364): type and five values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Command {
    pub kind: i32,
    pub x: i32,
    pub y: i32,
    pub level: i32,
    pub skill: i32,
    pub target: i32,
}

/// Which field of [`Command`] fills a slot of the table `GetMsg` returns.
#[derive(Clone, Copy, Debug)]
pub enum Field {
    X,
    Y,
    Level,
    Skill,
    Target,
}

#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub struct MsgEntry {
    pub id: i32,
    pub name: &'static str,
    /// Slots 2.. of the table (slot 1 is the type).
    pub fields: &'static [Field],
}

/// The command types of Const.lua and their table layout (jump table 0x8269FC / 0x826BBC; FOLLOW_CMD has no values).
pub const MSG_TABLE: &[MsgEntry] = &[
    MsgEntry { id: 1, name: "MOVE_CMD", fields: &[Field::X, Field::Y] },
    MsgEntry { id: 2, name: "STOP_CMD", fields: &[] },
    MsgEntry { id: 3, name: "ATTACK_OBJECT_CMD", fields: &[Field::Target] },
    MsgEntry { id: 4, name: "ATTACK_AREA_CMD", fields: &[Field::X, Field::Y] },
    MsgEntry { id: 5, name: "PATROL_CMD", fields: &[Field::X, Field::Y] },
    MsgEntry { id: 6, name: "HOLD_CMD", fields: &[] },
    MsgEntry { id: 7, name: "SKILL_OBJECT_CMD", fields: &[Field::Level, Field::Skill, Field::Target] },
    MsgEntry { id: 8, name: "SKILL_AREA_CMD", fields: &[Field::Level, Field::Skill, Field::X, Field::Y] },
    MsgEntry { id: 9, name: "FOLLOW_CMD", fields: &[] },
];

impl Command {
    fn field(&self, field: Field) -> i32 {
        match field {
            Field::X => self.x,
            Field::Y => self.y,
            Field::Level => self.level,
            Field::Skill => self.skill,
            Field::Target => self.target,
        }
    }
}

/// The two command slots of one companion (`msg` for GetMsg, `res` for GetResMsg).
#[derive(Clone, Copy, Debug, Default)]
pub struct Queues {
    pub msg: Command,
    pub res: Command,
}

pub struct Ctx {
    pub kind: Kind,
    snapshot: RefCell<Rc<Snapshot>>,
    out: RefCell<Vec<Action>>,
    /// Both companions' queues ([`Kind::index`]); `GetMsg(id)` reads the queue of the companion `id`, whichever host runs.
    pub queues: Rc<RefCell<[Queues; 2]>>,
    /// [0x1131ED4] / [0x1131ED8]: tick of the last 0x0233.
    last_attack: Cell<Option<u32>>,
    /// [0x1131EB8]: the last TraceAI line.
    last_trace: RefCell<String>,
}

type ApiResult = mlua::Result<MultiValue>;

pub struct ApiFn {
    pub name: &'static str,
    pub func: fn(&Ctx, &Lua, MultiValue) -> ApiResult,
}

/// The registration list in the order of 0x826210 / 0x826290.
pub const API: &[ApiFn] = &[
    ApiFn { name: "GetActors", func: api_get_actors },
    ApiFn { name: "Trace", func: api_trace },
    ApiFn { name: "GetTick", func: api_get_tick },
    ApiFn { name: "SkillGround", func: api_skill_ground },
    ApiFn { name: "IsMonster", func: api_is_monster },
    ApiFn { name: "TraceAI", func: api_trace_ai },
    ApiFn { name: "MoveToOwner", func: api_move_to_owner },
    ApiFn { name: "Move", func: api_move },
    ApiFn { name: "GetMsg", func: api_get_msg },
    ApiFn { name: "GetResMsg", func: api_get_res_msg },
    ApiFn { name: "SkillObject", func: api_skill_object },
    ApiFn { name: "GetV", func: api_get_v },
    ApiFn { name: "Attack", func: api_attack },
    ApiFn { name: "TraceValue", func: api_trace_value },
];

/// Arguments of a `GetV` call: the id, the target id and the optional third / fourth values (skill, level).
pub struct VArgs {
    pub id: u32,
    pub a3: i32,
    pub a4: i32,
}

#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub struct VEntry {
    pub id: i32,
    pub name: &'static str,
    /// The numbers pushed to Lua; empty = the call returns nothing.
    pub get: fn(&Ctx, &Snapshot, &VArgs) -> Vec<f64>,
}

/// The `GetV` ids of Const.lua (jump tables 0x827040 / 0x8274CC).
pub const V_TABLE: &[VEntry] = &[
    VEntry { id: 0, name: "V_OWNER", get: v_owner },
    VEntry { id: 1, name: "V_POSITION", get: v_position },
    VEntry { id: 2, name: "V_TYPE", get: v_type },
    VEntry { id: 3, name: "V_MOTION", get: v_motion },
    VEntry { id: 4, name: "V_ATTACKRANGE", get: v_attack_range },
    VEntry { id: 5, name: "V_TARGET", get: v_target },
    VEntry { id: 6, name: "V_SKILLATTACKRANGE", get: v_skill_attack_range },
    VEntry { id: 7, name: "V_HOMUNTYPE", get: v_homun_type },
    VEntry { id: 8, name: "V_HP", get: v_hp },
    VEntry { id: 9, name: "V_SP", get: v_sp },
    VEntry { id: 10, name: "V_MAXHP", get: v_max_hp },
    VEntry { id: 11, name: "V_MAXSP", get: v_max_sp },
    VEntry { id: 12, name: "V_MERTYPE", get: v_mer_type },
    VEntry { id: 13, name: "V_POSITION_APPLY_SKILLATTACKRANGE", get: v_position_apply },
    VEntry { id: 14, name: "V_SKILLATTACKRANGE_LEVEL", get: v_skill_attack_range },
];

// ---- argument helpers (lua_tonumber 0x4AF990 + ftol 0x00B46841) ----

fn arg_number(args: &MultiValue, index: usize) -> f64 {
    match args.get(index) {
        Some(Value::Number(number)) => *number,
        Some(Value::Integer(integer)) => *integer as f64,
        Some(Value::String(text)) => text.to_str().ok().and_then(|text| text.trim().parse::<f64>().ok()).unwrap_or(0.0),
        _ => 0.0,
    }
}

fn arg_int(args: &MultiValue, index: usize) -> i32 {
    let number = arg_number(args, index);
    if number.is_nan() { 0 } else { number as i32 }
}

fn one(number: f64) -> ApiResult {
    Ok(MultiValue::from_iter([Value::Number(number)]))
}

fn none() -> ApiResult {
    Ok(MultiValue::new())
}

fn push(ctx: &Ctx, action: Action) {
    ctx.out.borrow_mut().push(action);
}

// ---- API ----

/// 0x826780: a table of the ids of all actors, the owner's id last.
fn api_get_actors(ctx: &Ctx, lua: &Lua, _args: MultiValue) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    let table = lua.create_table()?;
    let mut index = 1;
    for actor in snapshot.actors.iter().filter(|actor| actor.id != snapshot.own_id) {
        table.set(index, f64::from(actor.id))?;
        index += 1;
    }
    table.set(index, f64::from(snapshot.own_id))?;
    Ok(MultiValue::from_iter([Value::Table(table)]))
}

/// 0x827BE0 reads its argument with `lua_tolstring` and does nothing with it.
fn api_trace(_ctx: &Ctx, _lua: &Lua, _args: MultiValue) -> ApiResult {
    none()
}

/// 0x826BE0.
fn api_get_tick(ctx: &Ctx, _lua: &Lua, _args: MultiValue) -> ApiResult {
    one(f64::from(ctx.snapshot.borrow().now_ms))
}

fn skill_target_allowed(kind: Kind, skill: i32) -> bool {
    match kind {
        // 0x883D70
        Kind::Homunculus => (8000..=8060).contains(&skill),
        // 0x883DF0
        Kind::Mercenary => (8200..=8241).contains(&skill) || (8400..=8457).contains(&skill),
    }
}

fn companion_can_act(ctx: &Ctx, snapshot: &Snapshot, id: u32) -> Option<Actor> {
    snapshot.queue_of(id)?;
    let _ = ctx;
    snapshot.actor(id).cloned()
}

/// 0x8278B0: `SkillGround(id, level, skill, x, y)`.
fn api_skill_ground(ctx: &Ctx, _lua: &Lua, args: MultiValue) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    let (id, level, skill, x, y) = (arg_int(&args, 0) as u32, arg_int(&args, 1), arg_int(&args, 2), arg_int(&args, 3), arg_int(&args, 4));
    if let Some(actor) = companion_can_act(ctx, &snapshot, id)
        && (skill_target_allowed(Kind::Homunculus, skill) || skill_target_allowed(Kind::Mercenary, skill))
        && matches!(actor.motion, 0 | 1 | 4)
    {
        push(ctx, Action::SkillGround { id, level, skill, x, y });
    }
    none()
}

/// 0x827510. Not a monster: no actor, a hidden actor, or a job outside the monster ranges (0x827565..0x82757F).
fn api_is_monster(ctx: &Ctx, _lua: &Lua, args: MultiValue) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    let id = arg_int(&args, 0) as u32;
    let monster = snapshot.actor(id).is_some_and(|actor| actor.monster && !actor.hidden);
    one(if monster { 1.0 } else { 0.0 })
}

/// 0x827C00: with `/traceai` on, a line of TraceAI.txt unless it equals the previous one.
fn api_trace_ai(ctx: &Ctx, _lua: &Lua, args: MultiValue) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    if !snapshot.trace {
        return none();
    }
    let text = match args.get(0) {
        Some(Value::String(text)) => text.to_string_lossy().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Integer(integer)) => integer.to_string(),
        _ => return none(),
    };
    if *ctx.last_trace.borrow() == text {
        return none();
    }
    ctx.last_trace.borrow_mut().clone_from(&text);
    push(ctx, Action::TraceAi(text));
    none()
}

/// 0x827820: 0x0234 for the homunculus or mercenary id.
fn api_move_to_owner(ctx: &Ctx, _lua: &Lua, args: MultiValue) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    let id = arg_int(&args, 0) as u32;
    if companion_can_act(ctx, &snapshot, id).is_some() {
        push(ctx, Action::MoveToOwner { id });
    }
    none()
}

/// 0x827690: 0x0232 when the destination is walkable and at most 24 cells (Manhattan) away.
fn api_move(ctx: &Ctx, _lua: &Lua, args: MultiValue) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    let (id, mut x, mut y) = (arg_int(&args, 0) as u32, arg_int(&args, 1), arg_int(&args, 2));
    if let Some(actor) = companion_can_act(ctx, &snapshot, id)
        && (snapshot.walkable(x, y) || snapshot.snap(&mut x, &mut y))
        && (x - actor.x).abs() + (y - actor.y).abs() <= MOVE_MAX_DISTANCE
    {
        push(ctx, Action::Move { id, x, y });
    }
    none()
}

fn message_table(ctx: &Ctx, lua: &Lua, args: &MultiValue, reserved: bool) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    let id = arg_int(args, 0) as u32;
    let Some(kind) = snapshot.queue_of(id) else { return none() };
    if snapshot.actor(id).is_none() {
        return none();
    }
    let command = {
        let mut queues = ctx.queues.borrow_mut();
        let queue = &mut queues[kind.index()];
        let slot = if reserved { &mut queue.res } else { &mut queue.msg };
        let command = *slot;
        // The exe copies the structure back with the type zeroed (0x8269D1 / 0x826B91).
        slot.kind = 0;
        command
    };
    let table = lua.create_table()?;
    table.set(1, f64::from(command.kind))?;
    if let Some(entry) = MSG_TABLE.iter().find(|entry| entry.id == command.kind) {
        for (slot, field) in entry.fields.iter().enumerate() {
            table.set(slot + 2, f64::from(command.field(*field)))?;
        }
    }
    Ok(MultiValue::from_iter([Value::Table(table)]))
}

/// 0x826860.
fn api_get_msg(ctx: &Ctx, lua: &Lua, args: MultiValue) -> ApiResult {
    message_table(ctx, lua, &args, false)
}

/// 0x826A20.
fn api_get_res_msg(ctx: &Ctx, lua: &Lua, args: MultiValue) -> ApiResult {
    message_table(ctx, lua, &args, true)
}

/// 0xA11700(skill) for the skills of the two companion ranges: the switch (jump tables 0xA119D8.. ) answers true for exactly
/// these ids; every other id falls to 0xA13870, whose class map (built empty by 0x760F80 / 0x760E80 / 0x760F00) has no entry.
fn skill_returns_one(skill: i32) -> bool {
    matches!(skill, 8021 | 8226..=8231 | 8238..=8240)
}

/// 0x8279D0: `SkillObject(id, level, skill, target)`. With a companion id, a skill of either companion range and a target
/// that is not hidden the exe sends game message 0x45 (the cast) when the target exists and the companion stands, moves or
/// is hurt (motion 0 / 1 / 4), always sends game message 0x1A (the cursor reset, no packet), and returns 1 when 0xA11700
/// holds for the skill, whether the cast was sent or not.
fn api_skill_object(ctx: &Ctx, _lua: &Lua, args: MultiValue) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    let (id, level, skill, target) = (arg_int(&args, 0) as u32, arg_int(&args, 1), arg_int(&args, 2), arg_int(&args, 3) as u32);
    let Some(actor) = companion_can_act(ctx, &snapshot, id) else { return none() };
    if !(skill_target_allowed(Kind::Homunculus, skill) || skill_target_allowed(Kind::Mercenary, skill)) {
        return none();
    }
    let target_actor = snapshot.actor(target);
    // 0x827B02..0x827B3C: a target other than the owner that is hidden, cloaked or invisible ends the call.
    if target != snapshot.own_id && target_actor.is_some_and(|target| target.hidden) {
        return none();
    }
    if target_actor.is_some() && matches!(actor.motion, 0 | 1 | 4) {
        push(ctx, Action::SkillObject { id, level, skill, target });
    }
    if skill_returns_one(skill) { one(1.0) } else { none() }
}

/// 0x826C20 (homunculus) / 0x827080 (mercenary): the `GetV` dispatcher, `V_TABLE` indexed by the first argument.
fn api_get_v(ctx: &Ctx, _lua: &Lua, args: MultiValue) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    let v = arg_number(&args, 0) as i32;
    let id = arg_int(&args, 1) as u32;
    let v_args = VArgs { id, a3: arg_int(&args, 2), a4: arg_int(&args, 3) };
    let Some(entry) = V_TABLE.iter().find(|entry| entry.id == v) else { return none() };
    Ok(MultiValue::from_iter((entry.get)(ctx, &snapshot, &v_args).into_iter().map(Value::Number)))
}

/// 0x826470 (homunculus) / 0x826620 (mercenary): 0x0233, at most once per attack delay of the companion.
fn api_attack(ctx: &Ctx, _lua: &Lua, args: MultiValue) -> ApiResult {
    let snapshot = ctx.snapshot.borrow().clone();
    let (id, target) = (arg_int(&args, 0) as u32, arg_int(&args, 1) as u32);
    let kind = ctx.kind;
    if snapshot.companion_id(kind) != Some(id) {
        return none();
    }
    // The own other companion is not a target (0x82651E / 0x826680).
    let other = match kind {
        Kind::Homunculus => snapshot.mercenary_id,
        Kind::Mercenary => snapshot.homunculus_id,
    };
    if other == Some(target) {
        return none();
    }
    let (Some(_), Some(target_actor)) = (snapshot.actor(id), snapshot.actor(target)) else { return none() };
    if target_actor.hidden {
        return none();
    }
    let delay = snapshot.attack_delay_ms[kind.index()];
    if let Some(last) = ctx.last_attack.get()
        && last.wrapping_add(delay) >= snapshot.now_ms
    {
        return none();
    }
    ctx.last_attack.set(Some(snapshot.now_ms));
    push(ctx, Action::Attack { id, target });
    none()
}

/// 0x828080: the string goes to the chat window.
fn api_trace_value(ctx: &Ctx, _lua: &Lua, args: MultiValue) -> ApiResult {
    let text = match args.get(0) {
        Some(Value::String(text)) => text.to_string_lossy().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Integer(integer)) => integer.to_string(),
        _ => String::new(),
    };
    push(ctx, Action::Chat(text));
    one(1.0)
}

// ---- GetV values ----

const MISSING: f64 = -1.0;

fn own_or_missing<T>(id: u32, snapshot: &Snapshot, value: impl FnOnce() -> T) -> Option<T> {
    (id == snapshot.own_id).then(value)
}

fn v_owner(_ctx: &Ctx, snapshot: &Snapshot, _args: &VArgs) -> Vec<f64> {
    vec![f64::from(snapshot.own_id)]
}

fn v_position_raw(snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    match snapshot.actor(args.id) {
        Some(actor) if args.id == snapshot.own_id || !actor.hidden => vec![f64::from(actor.x), f64::from(actor.y)],
        _ => vec![MISSING, MISSING],
    }
}

/// V_POSITION: the exe calls 0x825D20 with skill 0 and level 0, which leaves the cell as it is (see [`v_position_pull`]).
fn v_position(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    v_position_pull(ctx, snapshot, args, 0, 0)
}

/// 0x825D20 (V_POSITION with skill 0 / level 0, V_POSITION_APPLY_SKILLATTACKRANGE with the skill and level of the call).
/// The range is `0x825CB0(homunculus, r)` with `r` = 0x770820(skill, level) for a skill, else 0: its second term is the vfunc
/// +0xB4 (0x5084F0) of the actor in [homunculus+0x330], a debug stub that returns 0 in every actor class (the 14 vtables with
/// the queue getter 0x74B600 share it), so the range is `r` itself and V_POSITION (r = 0) is the plain cell. For a range
/// above 0 the point moves that far from the target toward the companion `[id]` of the host (0x826DE3 / 0x827243).
fn v_position_pull(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs, skill: i32, level: i32) -> Vec<f64> {
    let position = v_position_raw(snapshot, args);
    let Some(actor) = snapshot.actor(args.id) else { return position };
    if actor.id == snapshot.own_id || actor.companion || actor.hidden {
        return position;
    }
    let Some(companion) = snapshot.companion_id(ctx.kind).and_then(|id| snapshot.actor(id)) else { return position };
    let range = if skill != 0 { skill_range(snapshot, skill, level) } else { 0 };
    if range <= 0 {
        return position;
    }
    let (dx, dy) = ((companion.x - actor.x) as f32, (actor.y - companion.y) as f32);
    let distance = (dx * dx + dy * dy).sqrt();
    let angle = (dx / distance).asin();
    // A NaN angle (companion on the target) gives cell INT_MIN in the exe, which no cell test accepts.
    let (mut x, mut y) = if angle.is_nan() {
        (i32::MIN, i32::MIN)
    } else {
        ((actor.x as f32 + range as f32 * angle.sin()) as i32, (actor.y as f32 - range as f32 * angle.cos()) as i32)
    };
    if !snapshot.walkable(x, y) && !snapshot.snap(&mut x, &mut y) {
        // 0x825ED5: the companion's own cell.
        (x, y) = (companion.x, companion.y);
    }
    vec![f64::from(x), f64::from(y)]
}

fn v_position_apply(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    v_position_pull(ctx, snapshot, args, args.a3, args.a4)
}

/// Nothing is pushed: the call returns its own second argument (0x826CDA).
fn v_type(_ctx: &Ctx, _snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    vec![f64::from(args.id)]
}

fn v_motion(_ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    vec![snapshot.actor(args.id).map_or(MISSING, |actor| f64::from(actor.motion))]
}

fn v_attack_range(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    let range = snapshot.attack_range[ctx.kind.index()];
    vec![if snapshot.actor(args.id).is_some() && range != 0 { f64::from(range) } else { MISSING }]
}

fn v_target(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    let value = match snapshot.actor(args.id) {
        None => MISSING,
        // 0x8272C0: the mercenary's getter hides the target of a dead actor.
        Some(actor) if ctx.kind == Kind::Mercenary && actor.motion == 3 => MISSING,
        Some(actor) => f64::from(actor.target),
    };
    vec![value]
}

/// 0x770820(skill, level): the range of the skill; 1 for a skill the client has no record of. The record per level is not
/// modelled: the range of the learned level (0x0235 / 0x029D rows) stands in for it.
fn skill_range(snapshot: &Snapshot, skill: i32, _level: i32) -> i32 {
    snapshot.skills.iter().flatten().find(|row| row.id == skill).map_or(1, |row| row.range)
}

/// 0x826E74 / 0x8272D7: the range of the skill in the companion's list, at least the attack range; 1 when it has no such skill.
fn v_skill_attack_range(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    match snapshot.skills[ctx.kind.index()].iter().find(|row| row.id == args.a3) {
        Some(row) => vec![f64::from(row.range.max(snapshot.attack_range[ctx.kind.index()]))],
        None => vec![1.0],
    }
}

/// Homunculus only (the mercenary's table returns nothing): the job modulo 6000 (0x826F22).
fn v_homun_type(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    if ctx.kind != Kind::Homunculus {
        return Vec::new();
    }
    vec![snapshot.actor(args.id).map_or(MISSING, |actor| f64::from(actor.job % 6000))]
}

/// Mercenary only: jobs 6018..=6052 give `job % 6017 + 1`, a mercenary of another job 1 (0x827385).
fn v_mer_type(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    if ctx.kind != Kind::Mercenary {
        return Vec::new();
    }
    let value = |actor: &Actor| if (6018..=6052).contains(&actor.job) { f64::from(actor.job % 6017 + 1) } else { 1.0 };
    vec![snapshot.actor(args.id).map_or(MISSING, value)]
}

fn vital(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs, pick: fn(&Vitals) -> i32) -> Vec<f64> {
    if let Some(owner) = own_or_missing(args.id, snapshot, || pick(&snapshot.owner)) {
        return vec![f64::from(owner)];
    }
    let mine = snapshot.companion_id(ctx.kind) == Some(args.id);
    vec![if mine { f64::from(pick(&snapshot.companion[ctx.kind.index()])) } else { MISSING }]
}

fn v_hp(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    vital(ctx, snapshot, args, |vitals| vitals.hp)
}

fn v_sp(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    vital(ctx, snapshot, args, |vitals| vitals.sp)
}

fn v_max_hp(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    vital(ctx, snapshot, args, |vitals| vitals.max_hp)
}

fn v_max_sp(ctx: &Ctx, snapshot: &Snapshot, args: &VArgs) -> Vec<f64> {
    vital(ctx, snapshot, args, |vitals| vitals.max_sp)
}

// ---- the state ----

/// The result of one tick.
#[derive(Debug)]
pub enum TickOutcome {
    Ok(Vec<Action>),
    /// The script raised an error: the exe shows "AI.lua error" and closes the state.
    Error(String),
    /// [`TICK_BUDGET`] was used up: the tick is dropped, the state stays.
    OverBudget,
}

/// One companion's Lua state (`CMercenaryAI` 0x825BA0, [object+4] = the `lua_State`).
pub struct AiHost {
    lua: Lua,
    ctx: Rc<Ctx>,
    deadline: Rc<Cell<Option<Instant>>>,
}

impl AiHost {
    /// 0x825F10: a new state with the standard libraries of the exe, the API, `root` on `package.path`, then the script.
    /// `chunk_name` is the path as the exe gives it to `luaL_loadfile` (`.\AI\AI.lua`).
    pub fn load(
        kind: Kind,
        root: &Path,
        script: &Path,
        chunk_name: &str,
        first: &Snapshot,
        queues: Rc<RefCell<[Queues; 2]>>,
    ) -> Result<Self, String> {
        // SAFETY: the exe opens all eight Lua 5.1 libraries including debug; the script folder is the user's own.
        let lua = unsafe { Lua::unsafe_new_with(StdLib::ALL, LuaOptions::default()) };
        let ctx = Rc::new(Ctx {
            kind,
            snapshot: RefCell::new(Rc::new(empty_snapshot(first))),
            out: RefCell::new(Vec::new()),
            queues,
            last_attack: Cell::new(None),
            last_trace: RefCell::new(String::new()),
        });
        let deadline: Rc<Cell<Option<Instant>>> = Rc::new(Cell::new(None));
        let hook_deadline = deadline.clone();
        lua.set_hook(HookTriggers::new().every_nth_instruction(BUDGET_CHECK_INSTRUCTIONS), move |_lua, _debug| {
            match hook_deadline.get() {
                Some(deadline) if Instant::now() > deadline => Err(mlua::Error::runtime(BUDGET_MESSAGE)),
                _ => Ok(VmState::Continue),
            }
        })
        .map_err(|error| error.to_string())?;
        let globals = lua.globals();
        for api in API {
            let context = ctx.clone();
            let func = api.func;
            let function = lua
                .create_function(move |lua, args: MultiValue| func(&context, lua, args))
                .map_err(|error| error.to_string())?;
            globals.set(api.name, function).map_err(|error| error.to_string())?;
        }
        // `require "AI\\Const"` of the stock scripts resolves below the AI root, not the working directory.
        let package: mlua::Table = globals.get("package").map_err(|error| error.to_string())?;
        let path: String = package.get("path").map_err(|error| error.to_string())?;
        let root = root.display().to_string().replace('\\', "/");
        package.set("path", format!("{root}/?.lua;{root}/?/init.lua;{path}")).map_err(|error| error.to_string())?;
        let source = std::fs::read(script).map_err(|error| format!("cannot open {chunk_name}: {error}"))?;
        let host = Self { lua, ctx, deadline };
        *host.ctx.snapshot.borrow_mut() = Rc::new(empty_snapshot(first));
        host.deadline.set(Some(Instant::now() + LOAD_BUDGET));
        let loaded = host.lua.load(source).set_name(format!("@{chunk_name}")).exec();
        host.deadline.set(None);
        loaded.map_err(|error| error.to_string())?;
        Ok(host)
    }

    /// 0x826184: `AI(myid)` with the world of this tick.
    pub fn tick(&self, my_id: u32, snapshot: Rc<Snapshot>) -> TickOutcome {
        *self.ctx.snapshot.borrow_mut() = snapshot;
        self.ctx.out.borrow_mut().clear();
        self.deadline.set(Some(Instant::now() + TICK_BUDGET));
        let result = match self.lua.globals().get::<Value>("AI") {
            Ok(Value::Function(function)) => function.call::<()>(f64::from(my_id)),
            Ok(_) => Err(mlua::Error::runtime("attempt to call global 'AI' (a nil value)")),
            Err(error) => Err(error),
        };
        self.deadline.set(None);
        match result {
            Ok(()) => TickOutcome::Ok(self.ctx.out.borrow_mut().drain(..).collect()),
            Err(error) => {
                let text = error.to_string();
                if text.contains(BUDGET_MESSAGE) {
                    self.ctx.out.borrow_mut().clear();
                    TickOutcome::OverBudget
                } else {
                    TickOutcome::Error(text)
                }
            }
        }
    }
}

fn empty_snapshot(from: &Snapshot) -> Snapshot {
    Snapshot {
        now_ms: from.now_ms,
        own_id: from.own_id,
        homunculus_id: from.homunculus_id,
        mercenary_id: from.mercenary_id,
        actors: Vec::new(),
        owner: Vitals::default(),
        companion: [Vitals::default(); 2],
        attack_range: [0; 2],
        attack_delay_ms: [0; 2],
        skills: [Vec::new(), Vec::new()],
        trace: false,
        player: from.player,
        cell_ok: from.cell_ok.clone(),
        path_ok: from.path_ok.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> Snapshot {
        let actor = |id, x, y, motion, monster| Actor { id, job: 0, x, y, motion, target: 0, hidden: false, monster, companion: id == 200 };
        Snapshot {
            now_ms: 1000,
            own_id: 100,
            homunculus_id: Some(200),
            mercenary_id: None,
            actors: vec![actor(100, 50, 50, 0, false), actor(200, 52, 50, 0, false), actor(300, 60, 50, 0, true)],
            owner: Vitals { hp: 90, sp: 10, max_hp: 100, max_sp: 20 },
            companion: [Vitals { hp: 40, sp: 5, max_hp: 50, max_sp: 8 }, Vitals::default()],
            attack_range: [1, 0],
            attack_delay_ms: [500, 0],
            skills: [Vec::new(), Vec::new()],
            trace: true,
            player: (50, 50),
            cell_ok: Rc::new(|_, _| true),
            path_ok: Rc::new(|_, _| true),
        }
    }

    fn run(code: &str) -> TickOutcome {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("companion_ai_test_{}_{n}", std::process::id()));
        std::fs::create_dir_all(dir.join("AI")).unwrap();
        let script = dir.join("AI").join("test.lua");
        std::fs::write(&script, code).unwrap();
        let first = snapshot();
        let queues = Rc::new(RefCell::new([Queues::default(); 2]));
        let host = AiHost::load(Kind::Homunculus, &dir, &script, ".\\AI\\test.lua", &first, queues.clone()).expect("load");
        queues.borrow_mut()[0].msg = Command { kind: 1, x: 7, y: 8, ..Command::default() };
        host.tick(200, Rc::new(snapshot()))
    }

    #[test]
    fn api_names_are_the_exe_set_in_order() {
        let names: Vec<&str> = API.iter().map(|api| api.name).collect();
        assert_eq!(
            names,
            [
                "GetActors",
                "Trace",
                "GetTick",
                "SkillGround",
                "IsMonster",
                "TraceAI",
                "MoveToOwner",
                "Move",
                "GetMsg",
                "GetResMsg",
                "SkillObject",
                "GetV",
                "Attack",
                "TraceValue"
            ]
        );
        assert_eq!(V_TABLE.len(), 15);
    }

    #[test]
    fn script_sees_the_world_and_acts() {
        let outcome = run(
            "function AI(myid)
                local actors = GetActors()
                local n = table.getn(actors)
                local x, y = GetV(1, myid)
                local owner = GetV(0, myid)
                local msg = GetMsg(myid)
                TraceAI('n=' .. n .. ' x=' .. x .. ' owner=' .. owner .. ' msg=' .. msg[1] .. ',' .. msg[2] .. ',' .. msg[3])
                if IsMonster(300) == 1 then Attack(myid, 300) end
                Move(myid, x + 3, y)
                MoveToOwner(myid)
                TraceValue('hp ' .. GetV(8, myid) .. '/' .. GetV(10, myid) .. ' ' .. GetV(8, owner))
            end",
        );
        let TickOutcome::Ok(actions) = outcome else { panic!("{outcome:?}") };
        assert_eq!(
            actions,
            vec![
                Action::TraceAi("n=3 x=52 owner=100 msg=1,7,8".into()),
                Action::Attack { id: 200, target: 300 },
                Action::Move { id: 200, x: 55, y: 50 },
                Action::MoveToOwner { id: 200 },
                Action::Chat("hp 40/50 90".into()),
            ]
        );
    }

    #[test]
    fn position_is_raw_and_only_the_skill_variant_pulls() {
        let outcome = run(
            "function AI(myid)
                local x, y = GetV(1, 300)
                local px, py = GetV(13, 300, 8000, 1)
                local ox, oy = GetV(13, 100, 8000, 1)
                TraceAI(x .. ',' .. y .. ' ' .. px .. ',' .. py .. ' ' .. ox .. ',' .. oy)
            end",
        );
        let TickOutcome::Ok(actions) = outcome else { panic!("{outcome:?}") };
        assert_eq!(actions, vec![Action::TraceAi("60,50 59,50 50,50".into())]);
    }

    #[test]
    fn move_snaps_toward_the_owner_when_the_cell_is_blocked() {
        let mut blocked = snapshot();
        blocked.cell_ok = Rc::new(|x, _| x != 55);
        let (mut x, mut y) = (55, 50);
        assert!(!blocked.walkable(x, y));
        assert!(blocked.snap(&mut x, &mut y));
        // The second offset of the table, (+1, 0), is the first usable one.
        assert_eq!((x, y), (56, 50));
        let mut unreachable = snapshot();
        unreachable.path_ok = Rc::new(|_, _| false);
        let (mut x, mut y) = (55, 50);
        assert!(!unreachable.snap(&mut x, &mut y));
    }

    #[test]
    fn skill_object_returns_one_for_the_listed_skills_only() {
        let outcome = run(
            "function AI(myid)
                local a = SkillObject(myid, 1, 8021, 300)
                local b = SkillObject(myid, 1, 8001, 300)
                TraceAI(tostring(a) .. ' ' .. tostring(b))
            end",
        );
        let TickOutcome::Ok(actions) = outcome else { panic!("{outcome:?}") };
        assert_eq!(
            actions,
            vec![
                Action::SkillObject { id: 200, level: 1, skill: 8021, target: 300 },
                Action::SkillObject { id: 200, level: 1, skill: 8001, target: 300 },
                Action::TraceAi("1 nil".into()),
            ]
        );
    }

    #[test]
    fn errors_and_budget_are_reported() {
        assert!(matches!(run("function AI(myid) error('boom') end"), TickOutcome::Error(text) if text.contains("boom")));
        assert!(matches!(run("function AI(myid) while true do end end"), TickOutcome::OverBudget));
        assert!(matches!(run("x = 1"), TickOutcome::Error(_)));
    }
}
