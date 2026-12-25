use korangar_interface::element::StateElement;
use korangar_networking::MessageColor;
use ragnarok_packets::EntityId;
use rust_state::RustState;

/// How long an overhead speech bubble stays (ms).
pub const BUBBLE_MS: u32 = 5000;

/// Monotonic milliseconds since the first call: the clock of [`ChatBubble::expires_ms`]. The server-synced client
/// tick can jump on a resync, so bubbles use their own clock.
pub fn bubble_now_ms() -> u32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u32
}

/// Channel of a chat line (`kg_get_state.chat[].channel`).
// Party/Guild/Clan/Battle lines are produced by the receivers of the W3 packages (0x0109 0x017F 0x098E 0x02DC).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, RustState, StateElement)]
pub enum ChatChannel {
    Normal,
    Whisper,
    Party,
    Guild,
    Clan,
    Battle,
    /// Battle messages of the own fights (msgstringtable 1605 / 1607).
    Combat,
    /// Item pickup lines (msgstringtable 153 "You got %s (%d).").
    Item,
    Broadcast,
    System,
}

impl ChatChannel {
    #[cfg(feature = "mcp")]
    pub fn name(&self) -> &'static str {
        match self {
            ChatChannel::Normal => "normal",
            ChatChannel::Whisper => "whisper",
            ChatChannel::Party => "party",
            ChatChannel::Guild => "guild",
            ChatChannel::Clan => "clan",
            ChatChannel::Battle => "battle",
            ChatChannel::Combat => "combat",
            ChatChannel::Item => "item",
            ChatChannel::Broadcast => "broadcast",
            ChatChannel::System => "system",
        }
    }

    /// Message category of the original (UIBattleMsgOptionWnd rows, kro_c1.exe ctor 0x5B3A60): 0 public, 1 public
    /// chat, 2 whisper, 3 party, 4 guild, 5 item get/drop, 15 battle message, 19 battlefield, 20 clan. The category is
    /// the fourth argument of the line message (window manager message 1, 0x642FB0; the chat window files it at
    /// 0x5D818F): ZC_MSG lines (0x7C560A), manner (0x7DACD4) and ignore results (0x7D290F) pass 0, whisper results 2
    /// (0x79FBB7), the item pickup line 5 (0x7C40F6), own battle messages 15 (0x74F732).
    pub fn category(&self) -> u8 {
        match self {
            ChatChannel::Normal => 1,
            ChatChannel::Whisper => 2,
            ChatChannel::Party => 3,
            ChatChannel::Guild => 4,
            ChatChannel::Item => 5,
            ChatChannel::Combat => 15,
            ChatChannel::Battle => 19,
            ChatChannel::Clan => 20,
            ChatChannel::Broadcast | ChatChannel::System => 0,
        }
    }

    /// Channel of the older chat lines that only carry a colour.
    pub fn from_color(color: &MessageColor) -> Self {
        match color {
            MessageColor::Broadcast => ChatChannel::Broadcast,
            MessageColor::Rgb { .. } => ChatChannel::Normal,
            _ => ChatChannel::System,
        }
    }
}

/// Overhead speech bubble of an entity (0x008D / 0x02C1 / own 0x008E), drawn by the UI while `expires_ms > bubble_now_ms()`.
#[derive(Debug, Clone, RustState, StateElement)]
pub struct ChatBubble {
    pub entity_id: EntityId,
    pub text: String,
    pub expires_ms: u32,
}

/// Chat font of an entity (0x02EF).
#[derive(Debug, Clone, RustState, StateElement)]
pub struct EntityFont {
    pub account_id: u32,
    pub font: u16,
}

/// An own whisper waiting for its 0x09DF result.
#[derive(Debug, Clone, RustState, StateElement)]
pub struct PendingWhisper {
    pub name: String,
    pub text: String,
}

/// One line of a whisper window: `Name : text`, light blue when received, yellow when sent.
#[derive(Debug, Clone, RustState, StateElement)]
pub struct WhisperLine {
    pub text: String,
    pub own: bool,
}

/// The 1:1 conversation with one character, shown by a whisper window (`UIWhisperWnd`). Never removed, so the path
/// of an open window stays valid.
#[derive(Debug, Clone, RustState, StateElement)]
pub struct WhisperConversation {
    pub id: u32,
    pub name: String,
    pub lines: Vec<WhisperLine>,
    /// Text of the window's input field.
    pub input: String,
    /// A window shows this conversation.
    pub open: bool,
    /// Rows the list box is scrolled back from the newest page (0: the newest lines).
    pub scroll: usize,
}

impl rust_state::VecItem for WhisperConversation {
    type Id = u32;

    fn get_id(&self) -> Self::Id {
        self.id
    }
}

/// Everything the client knows about chat beyond the chat lines (`ClientState::chat`).
#[derive(Default, RustState, StateElement)]
pub struct TalkState {
    /// Names whose whispers are blocked (0x00D4 list, kept up to date by 0x00D1).
    pub ignore_list: Vec<String>,
    /// Whispers of everybody blocked (0x00D2).
    pub ignore_all: bool,
    /// Name of the last 0x00CF request (0x00D1 carries no name).
    pub last_ignore_name: String,
    /// Speech bubbles above entities.
    pub bubbles: Vec<ChatBubble>,
    /// Chat fonts (0x02EF).
    pub fonts: Vec<EntityFont>,
    /// Own whispers in send order, answered one by one by 0x09DF.
    pub pending_whispers: Vec<PendingWhisper>,
    /// Sender of the last received whisper (reply target).
    pub last_whisper_from: String,
    /// Whisper windows (the original opens one per character: `AutoOpen1to1Window` in `SaveData\OptionInfo.lua`).
    pub whispers: Vec<WhisperConversation>,
}
