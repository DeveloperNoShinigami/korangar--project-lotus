use std::sync::Arc;

use korangar_interface::element::StateElement;
use rust_state::RustState;

use crate::graphics::Texture;

/// The clan record of CClanInfoMgr (singleton [0x115C4D8]), filled by 0x098A / 0x0988 and reset by 0x0989.
#[derive(Default, RustState, StateElement)]
pub struct ClanState {
    /// mgr+0x5C: set by 0x098A, cleared by 0x0989.
    pub joined: bool,
    /// mgr+0x58.
    pub id: u32,
    /// mgr+4.
    pub name: String,
    /// mgr+0x1C.
    pub master: String,
    /// mgr+0x34 "Clan Level": only the clan window's OnCreate sets it (1 while in a clan, 0xA43E94); the resets clear it.
    pub level: u32,
    /// mgr+0x40 (the exe expects "name.gat").
    pub map: String,
    /// mgr+0x60 kind 0.
    #[hidden_element]
    pub allies: Vec<String>,
    /// mgr+0x60 kind 1.
    #[hidden_element]
    pub hostiles: Vec<String>,
    /// mgr+0x38 (0x0988 word +2).
    pub online: u16,
    /// mgr+0x3C (0x0988 word +4).
    pub total: u16,
    /// The illustration the window draws at (8, 145) ((50, 145) for clan id 0): the file of the clan id, the fallback when it
    /// is missing (0xA44270); see Client::clan_load_images.
    #[hidden_element]
    pub illustration: Option<Arc<Texture>>,
    /// The emblem at (280, 65) while joined with a clan id (0xA44940): the file of the id, the fallback when it is missing.
    #[hidden_element]
    pub emblem: Option<Arc<Texture>>,
}
