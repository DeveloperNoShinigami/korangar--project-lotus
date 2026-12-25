use korangar_loaders::FileLoader;
use mlua::Lua;

use crate::loaders::GameFileLoader;

/// One entry of the Emoji List (Alt+L): the emotion sent with 0x00BF and its action in `이팩트\emotion.act`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmotionEntry {
    pub emotion: u8,
    pub action: usize,
}

/// `EMOTION_ORDERLIST` and `EmotionList[type].actionNum` of `lua files\emotion\emotionlist.lub` (the order the exe
/// window UIEmotionListWnd 0xA451A0 asks through GetEmotionOrderListSize / GetEmotionActionByWndIdx).
/// A missing or broken file gives an empty list.
pub fn load(game_file_loader: &GameFileLoader) -> Vec<EmotionEntry> {
    try_load(game_file_loader).unwrap_or_default()
}

fn try_load(game_file_loader: &GameFileLoader) -> mlua::Result<Vec<EmotionEntry>> {
    let state = Lua::new();
    // The list asks the message string table for the names; the window shows no names.
    state.load("function c_GetMsgString(id) return '' end").exec()?;
    for file in [
        "data\\luafiles514\\lua files\\emotion\\emotionlist_f.lub",
        "data\\luafiles514\\lua files\\emotion\\emotionlist.lub",
    ] {
        let data = game_file_loader.get(file).map_err(|_| mlua::Error::runtime(format!("missing {file}")))?;
        state.load(&super::lua_source(data)).exec()?;
    }

    let globals = state.globals();
    let order = globals.get::<mlua::Table>("EMOTION_ORDERLIST")?;
    let list = globals.get::<mlua::Table>("EmotionList")?;
    let mut result = Vec::new();
    for emotion in order.sequence_values::<i64>() {
        let emotion = emotion?;
        let action = list
            .get::<mlua::Table>(emotion)
            .and_then(|entry| entry.get::<i64>("actionNum"))
            .unwrap_or(emotion);
        if let (Ok(emotion), Ok(action)) = (u8::try_from(emotion), usize::try_from(action)) {
            result.push(EmotionEntry { emotion, action });
        }
    }
    Ok(result)
}
