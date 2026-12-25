//! Chat feature slice (R8, w2-r08-chat): whisper, ignore list, channel senders, msgstringtable messages,
//! speech bubbles, fonts and manner messages.
//!
//! - `state.rs`: [`TalkState`] (`ClientState::chat`), [`ChatChannel`] of every chat line.
//! - `network.rs`: `Client::handle_chat_event` for `NetworkEvent::Talk`, `Client::talk_line`.
//! - `input.rs`: [`TalkInput`] (`InputEvent::Talk`) and the chat-box prefixes (`Client::chat_command`).
//! - `msgtable.rs`: msgstringtable lookup.
//! - `window.rs`, `options.rs`: whisper and battle option windows; chat window skin in `interface/windows/chat.rs`.

mod input;
mod msgtable;
mod network;
mod state;
mod options;
mod window;

pub use self::input::TalkInput;
pub(crate) use self::network::character_code;
#[allow(unused_imports)]
pub use self::state::{
    BUBBLE_MS, bubble_now_ms, ChatBubble, ChatChannel, EntityFont, PendingWhisper, TalkState, TalkStatePathExt, WhisperConversation,
    WhisperLine,
};
pub use self::options::{BattleOptionsWindow, CATEGORY_MESSAGES};
#[allow(unused_imports)]
pub(crate) use self::msgtable::table as msg_table;
