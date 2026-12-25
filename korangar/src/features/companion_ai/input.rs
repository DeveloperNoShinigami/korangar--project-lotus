//! Input events of the companion AI: the Alt + click that fills the command queue (`GetMsg`), sent from the world click handler.

use crate::Client;

/// An event triggered by the world click handler (`InputEvent::CompanionAi`).
#[derive(Clone, Debug)]
pub enum CompanionAiInput {
    /// Alt + right click on an entity or a tile (mouse handler 0x77A640..0x77D87D).
    AltClick { entity: Option<u32>, tile: Option<(u16, u16)> },
}

impl Client {
    pub(crate) fn handle_companion_ai_input(&mut self, event: CompanionAiInput) {
        match event {
            CompanionAiInput::AltClick { entity, tile } => {
                self.companion_ai_alt_click(entity, tile);
            }
        }
    }
}
