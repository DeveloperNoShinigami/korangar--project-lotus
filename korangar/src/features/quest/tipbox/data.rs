//! `CTipBoxMgr` ([0xEE8304]): the tips of `System/tipbox_EN.lub` (0x51BC30),
//! kept as CP949 bytes like the exe, the random pick 0x51B5D0 and the search
//! 0x51BF50.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(feature = "debug")]
use korangar_debug::logging::{Colorize, print_debug};
use korangar_loaders::FileLoader;
use mlua::{Lua, MultiValue, Value};

use crate::loaders::GameFileLoader;

pub const TIPBOX_FILE: &str = "data\\system\\tipbox_en.lub";

/// One 28-byte AddPageEx record (map[id] +0x48).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PageEffect {
    pub number: i32,
    pub twinkle: i32,
    pub start: (i32, i32),
    pub dist: (i32, i32),
    pub move_time: f32,
}

/// One tip (map[id]: +0 title, +0x18 search, +0x1C image, +0x34 pages, +0x40
/// Position, +0x44 Size, +0x48 effects).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tip {
    pub title: Vec<u8>,
    pub search: bool,
    pub image: Vec<u8>,
    pub pages: Vec<Vec<u8>>,
    pub position: i32,
    pub size: i32,
    pub effects: Vec<PageEffect>,
}

static TIPS: OnceLock<BTreeMap<u32, Tip>> = OnceLock::new();

/// The tips (loaded once; a missing or broken file gives none, where the exe
/// stops with "TipBox file Init").
pub fn tips(loader: &GameFileLoader) -> &'static BTreeMap<u32, Tip> {
    TIPS.get_or_init(|| {
        match loader
            .get(TIPBOX_FILE)
            .map_err(|error| format!("{error:?}"))
            .and_then(|data| parse_shipped(&data))
        {
            Ok(tips) => tips,
            Err(_error) => {
                #[cfg(feature = "debug")]
                print_debug!(
                    "[{}] tipbox file {} not loaded: {}",
                    "error".red(),
                    TIPBOX_FILE.magenta(),
                    _error
                );
                BTreeMap::new()
            }
        }
    })
}

/// The bytes of a Lua string (`lua_isstring` / `lua_tolstring`: numbers
/// convert). Strings of patched (cached) Lua files come back as the Latin-1
/// chars of the CP949 bytes in UTF-8; they are narrowed back (as `quest::data`
/// does).
fn bytes(lua: &Lua, value: &Value) -> Option<Vec<u8>> {
    let value = lua.coerce_string(value.clone()).ok().flatten()?;
    let raw = value.as_bytes().to_vec();
    let narrowed = std::str::from_utf8(&raw)
        .ok()
        .filter(|text| text.chars().any(|char| char as u32 >= 0x80) && text.chars().all(|char| (char as u32) < 0x100))
        .map(|text| text.chars().map(|char| char as u8).collect());
    Some(narrowed.unwrap_or(raw))
}

/// `lua_isnumber` / `lua_tonumber` (numeric strings convert).
fn number(lua: &Lua, value: &Value) -> Option<f64> {
    lua.coerce_number(value.clone()).ok().flatten()
}

/// The C functions read their arguments from the top of the stack: the last
/// `count` arguments, `None` where the stack is shorter.
fn top<'a>(arguments: &'a [Value], count: usize) -> Vec<Option<&'a Value>> {
    (0..count)
        .map(|index| (arguments.len() + index).checked_sub(count).map(|at| &arguments[at]))
        .collect()
}

fn number_argument(lua: &Lua, value: Option<&Value>, message: &'static str) -> Result<f64, &'static str> {
    value.and_then(|value| number(lua, value)).ok_or(message)
}

fn string_argument(lua: &Lua, value: Option<&Value>, message: &'static str) -> Result<Vec<u8>, &'static str> {
    value.and_then(|value| bytes(lua, value)).ok_or(message)
}

type Body = fn(&Lua, &mut BTreeMap<u32, Tip>, &[Option<&Value>]) -> Result<(), &'static str>;

/// Runs the chunk with the four C functions of 0x51BC30 and calls `main()`.
pub fn parse(source: &[u8]) -> Result<BTreeMap<u32, Tip>, String> {
    let tips: Arc<Mutex<BTreeMap<u32, Tip>>> = Arc::default();
    let lua = Lua::new();
    let globals = lua.globals();
    let register = |name: &str, count: usize, body: Body| {
        let tips = tips.clone();
        let function = lua
            .create_function(move |lua, arguments: MultiValue| {
                let arguments: Vec<Value> = arguments.into_iter().collect();
                // Every C function returns 2 values: (false, the message) when an argument check
                // fails (0x4AE870 boolean 0, 0x4AEA30 string), else (true, "good") [0xD16348].
                Ok(match body(lua, &mut tips.lock().unwrap(), &top(&arguments, count)) {
                    Ok(()) => (true, "good"),
                    Err(message) => (false, message),
                })
            })
            .map_err(|error| error.to_string())?;
        globals.set(name, function).map_err(|error| error.to_string())
    };
    // 0x51CF00: checks from the top, 4th (-1) string, 3rd number, 2nd string, 1st
    // a non-zero number (ucomipd against [0xD11160] 0); the messages are the
    // exe's [0xD162D8 / 0xD162F4 / 0xD16310 / 0xD1632C].
    register("AddTip", 4, |lua, tips, arguments| {
        let image = string_argument(lua, arguments[3], "4th argment is must string")?;
        let search = number_argument(lua, arguments[2], "3nd argment is must number")?;
        let title = string_argument(lua, arguments[1], "2st argment is must string")?;
        let id = number_argument(lua, arguments[0], "1st argment is must number")?;
        if id == 0.0 {
            return Err("1st argment is must number");
        }
        let tip = tips.entry(id as i32 as u32).or_default();
        tip.title = title;
        tip.search = search as i64 == 1;
        tip.image = image;
        Ok(())
    })?;
    // 0x51CBB0: 3rd, 2nd, 1st numbers [0xD162F4 / 0xD16350 / 0xD1632C]; +0x40
    // Position, +0x44 Size.
    register("AddImgcoord", 3, |lua, tips, arguments| {
        let size = number_argument(lua, arguments[2], "3nd argment is must number")?;
        let position = number_argument(lua, arguments[1], "2nd argment is must number")?;
        let id = number_argument(lua, arguments[0], "1st argment is must number")?;
        let tip = tips.entry(id as i32 as u32).or_default();
        tip.position = position as i32;
        tip.size = size as i32;
        Ok(())
    })?;
    // 0x51C920: 8th..1st numbers [0xD1636C .. 0xD1632C]; EffectNum == -1 or id
    // <= 0 adds nothing (0x51CB01 / 0x51CB0A) and still answers "good".
    register("AddPageEx", 8, |lua, tips, arguments| {
        const MESSAGES: [&str; 8] = [
            "1st argment is must number",
            "2st argment is must number",
            "3st argment is must number",
            "4st argment is must number",
            "5st argment is must number",
            "6st argment is must number",
            "7nd argment is must number",
            "8nd argment is must number",
        ];
        let mut values = [0.0; 8];
        for index in (0..8).rev() {
            values[index] = number_argument(lua, arguments[index], MESSAGES[index])?;
        }
        let id = values[0] as i32;
        if values[1] as i32 == -1 || id <= 0 {
            return Ok(());
        }
        tips.entry(id as u32).or_default().effects.push(PageEffect {
            number: values[1] as i32,
            twinkle: values[2] as i32,
            start: (values[3] as i32, values[4] as i32),
            dist: (values[5] as i32, values[6] as i32),
            move_time: values[7] as f32,
        });
        Ok(())
    })?;
    // 0x51CCD0: -2 number [0xD16414], -1 string [0xD16430]; every literal
    // backslash-n becomes LF.
    register("AddPage", 2, |lua, tips, arguments| {
        let id = number_argument(lua, arguments[0], "2st argment is must number")?;
        let page = string_argument(lua, arguments[1], "1th argment is must string")?;
        tips.entry(id as i32 as u32).or_default().pages.push(replace(&page, b"\\n", b"\n"));
        Ok(())
    })?;
    lua.load(source).exec().map_err(|error| error.to_string())?;
    let main: mlua::Function = globals.get("main").map_err(|error| error.to_string())?;
    let (ok, message): (bool, Option<String>) = main.call(()).map_err(|error| error.to_string())?;
    if !ok {
        return Err(format!("error found :{}", message.unwrap_or_default()));
    }
    drop(globals);
    let tips = std::mem::take(&mut *tips.lock().unwrap());
    Ok(tips)
}

/// The shipped file with the corrected pages of `fixes.lua` over it (user
/// ruling 2026-10-13, D32: the shipped data has tips whose tags are left open,
/// which crash the exe; the data is fixed, the tag parser stays exe-faithful).
pub fn parse_shipped(source: &[u8]) -> Result<BTreeMap<u32, Tip>, String> {
    let mut tips = parse(source)?;
    apply_fixes(&mut tips, include_str!("fixes.lua"))?;
    Ok(tips)
}

/// Runs `FixPage(id, page number, length, position, insert)` calls: `insert` goes before byte `position` of the loaded
/// page, only when that page is `length` bytes long. Any other page (the official file changed) is left as loaded, and
/// so is a fix whose tip or page is missing.
fn apply_fixes(tips: &mut BTreeMap<u32, Tip>, source: &str) -> Result<(), String> {
    type Fix = (u32, usize, usize, usize, Vec<u8>);
    let fixes: Arc<Mutex<Vec<Fix>>> = Arc::default();
    let lua = Lua::new();
    let collect = fixes.clone();
    let function = lua
        .create_function(move |_, (id, number, length, at, insert): (u32, usize, usize, usize, mlua::String)| {
            collect.lock().unwrap().push((id, number, length, at, insert.as_bytes().to_vec()));
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    lua.globals().set("FixPage", function).map_err(|error| error.to_string())?;
    lua.load(source).exec().map_err(|error| error.to_string())?;
    for (id, number, length, at, insert) in std::mem::take(&mut *fixes.lock().unwrap()) {
        let page = number.checked_sub(1).and_then(|index| tips.get_mut(&id)?.pages.get_mut(index));
        if let Some(page) = page
            && page.len() == length
            && at <= length
        {
            page.splice(at..at, insert);
        }
    }
    Ok(())
}

/// Every `from` in `text` replaced by `to`.
pub fn replace(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        if text[at..].starts_with(from) {
            result.extend_from_slice(to);
            at += from.len();
        } else {
            result.push(text[at]);
            at += 1;
        }
    }
    result
}

/// The MSVC `rand()` state; `srand(time)` at client init (0x850981).
static RAND: AtomicU32 = AtomicU32::new(0);

fn rand() -> u32 {
    let _ = RAND.compare_exchange(
        0,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |time| time.as_secs() as u32),
        Ordering::Relaxed,
        Ordering::Relaxed,
    );
    let state = RAND.load(Ordering::Relaxed).wrapping_mul(214013).wrapping_add(2531011);
    RAND.store(state, Ordering::Relaxed);
    (state >> 16) & 0x7FFF
}

/// 0x51B5D0: the pool (ids < 1000 with Search 1, into mgr+0xC) and one of it,
/// `rand() % count`.
pub fn random_pick(tips: &BTreeMap<u32, Tip>) -> (Vec<u32>, Option<u32>) {
    let pool: Vec<u32> = tips
        .iter()
        .filter(|(id, tip)| **id < 1000 && tip.search)
        .map(|(id, _)| *id)
        .collect();
    let pick = (!pool.is_empty()).then(|| pool[rand() as usize % pool.len()]);
    (pool, pick)
}

/// `_mbsstr`: the first match of `needle` starting on a character boundary of
/// `text` (CP949, a lead byte moves 2).
pub fn mbs_find(text: &[u8], needle: &[u8]) -> Option<usize> {
    let mut at = 0;
    while at < text.len() {
        if text[at..].starts_with(needle) {
            return Some(at);
        }
        at = super::text::char_next(text, at);
    }
    needle.is_empty().then_some(0)
}

/// 0x51BF50: ascending ids of the tips with Search 1 whose whole title (also
/// after "#") holds `query`.
pub fn search(tips: &BTreeMap<u32, Tip>, query: &[u8]) -> Vec<u32> {
    tips.iter()
        .filter(|(_, tip)| tip.search && mbs_find(&tip.title, query).is_some())
        .map(|(id, _)| *id)
        .collect()
}

/// The bytes of the client's `System\tipbox_EN.lub` (tests); None without a client folder.
#[cfg(test)]
fn test_data() -> Option<Vec<u8>> {
    use crate::loaders::Archive;
    crate::loaders::test_archive()?.get_file_by_path("data\\system\\tipbox_en.lub")
}

/// The tips as the game sees them: the client file with the fixes over it.
#[cfg(test)]
pub fn test_tips() -> Option<BTreeMap<u32, Tip>> {
    Some(parse_shipped(&test_data()?).unwrap())
}

/// The tips exactly as shipped, without the fixes.
#[cfg(test)]
pub fn test_tips_shipped() -> Option<BTreeMap<u32, Tip>> {
    Some(parse(&test_data()?).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tipbox_reads_the_client_file() {
        let Some(tips) = test_tips() else {
            return;
        };
        assert_eq!(tips.len(), 1262);
        let one = &tips[&1];
        assert_eq!(one.title, b"Tip Box");
        assert!(one.search);
        assert_eq!((one.position, one.size), (5, 100));
        assert_eq!(one.pages.len(), 1);
        // AddPage turned the literal "\n" into LF; the INFO stays in the page text.
        assert!(
            one.pages[0].ends_with(b"\n\n\xA4 <TIPBOX>View Tip List<INFO>1000</INFO></TIPBOX>"),
            "{:?}",
            String::from_utf8_lossy(&one.pages[0])
        );
        assert!(one.effects.is_empty());
        assert_eq!(tips[&29].title, b"Party System");
        assert_eq!(tips[&29].pages.len(), 2);
        let diary = &tips[&8048];
        assert!(!diary.search);
        assert_eq!(diary.size, 200);
        assert_eq!(diary.pages.len(), 22);
        assert!(diary.pages[0].starts_with(b"^339999Month"));
        assert_eq!(tips[&3].effects[0], PageEffect {
            number: 3,
            twinkle: 1,
            start: (100, 60),
            dist: (0, 0),
            move_time: 0.0
        });
        let (pool, pick) = random_pick(&tips);
        assert_eq!(pool.len(), 106);
        assert!(pool.contains(&pick.unwrap()));
    }

    #[test]
    fn tipbox_the_four_corrected_pages_keep_their_bytes() {
        let Some(tips) = test_tips() else {
            return;
        };
        // SHA-256 of the pages as they were when fixes.lua held them in full.
        let pages = [4331, 7084, 7136, 9077].map(|id| crate::loaders::sha256(&tips[&id].pages[0]));
        assert_eq!(pages, [
            "b8a1d1b9b0072f9ab0ac2b71b22305cdf55747643efbeacf56181cfb4e3b63b4",
            "66a75569d1f9ee6173f28116768ce547ae6ebb2bf60ef821c1daca32f33958ba",
            "c06441ef5644cc53f02a77407c313ab281510154c4e02b72900e20863fb392d0",
            "1f137d82144a757fd37c5a459ad52c17c57e2faadf72c0e019eb157b4846ab3c",
        ]);
    }

    #[test]
    fn tipbox_fix_inserts_only_into_a_page_of_the_listed_length() {
        let tips = |page: &[u8]| BTreeMap::from([(7, Tip { pages: vec![page.to_vec()], ..Tip::default() })]);
        let fix = r#"FixPage(7, 1, 5, 2, "XY")"#;
        let mut listed = tips(b"abcde");
        apply_fixes(&mut listed, fix).unwrap();
        assert_eq!(listed[&7].pages[0], b"abXYcde");
        // A shorter or longer page (also the already fixed one), a missing page or tip and a position behind the end
        // leave the page as it is.
        for page in [&b"abcd"[..], b"abcdef", b"abXYcde"] {
            let mut other = tips(page);
            apply_fixes(&mut other, fix).unwrap();
            assert_eq!(other[&7].pages[0], page);
        }
        for fix in [fix.replace("7, 1", "7, 2"), fix.replace("7, 1", "8, 1"), fix.replace("5, 2", "5, 6")] {
            let mut other = tips(b"abcde");
            apply_fixes(&mut other, &fix).unwrap();
            assert_eq!(other[&7].pages[0], b"abcde");
        }
    }

    #[test]
    fn tipbox_lua_failure_returns_0x51cf00() {
        let run = |body: &str| parse(format!("function main() {body} end").as_bytes());
        // A failed check returns (false, message); main passes it on.
        assert_eq!(
            run("return AddTip(1, 'a', 1, {})").unwrap_err(),
            "error found :4th argment is must string"
        );
        assert_eq!(run("return AddTip(0, 'a', 1, 'b')").unwrap_err(), "error found :1st argment is must number");
        assert_eq!(run("return AddImgcoord(1, 'x', 3)").unwrap_err(), "error found :2nd argment is must number");
        assert_eq!(
            run("return AddPageEx(1, 2, 3, 4, 5, 6, 7, {})").unwrap_err(),
            "error found :8nd argment is must number"
        );
        assert_eq!(run("return AddPage(1, {})").unwrap_err(), "error found :1th argment is must string");
        // Fewer arguments: the missing bottom slot fails; numbers pass as strings and
        // numeric strings as numbers; the result is (true, "good").
        assert_eq!(run("return AddPage('x')").unwrap_err(), "error found :2st argment is must number");
        let tips = run("local a, b = AddTip('7', 5, 1, 'img') assert(a == true and b == 'good') return AddPage(7, 'p\\\\nq')").unwrap();
        assert_eq!(tips[&7].title, b"5");
        assert_eq!(tips[&7].pages, vec![b"p\nq".to_vec()]);
    }

    #[test]
    fn tipbox_search_0x51bf50() {
        let Some(tips) = test_tips() else {
            return;
        };
        let found = search(&tips, b"Party");
        assert!(found.contains(&29));
        assert!(found.windows(2).all(|pair| pair[0] < pair[1]));
        // Search 0 tips are never found, case matters.
        assert!(!search(&tips, b"Diary").contains(&8048));
        assert!(
            search(&tips, b"party")
                .iter()
                .all(|id| mbs_find(&tips[id].title, b"party").is_some())
        );
        assert!(search(&tips, b"Tip Box").contains(&1));
    }
}
