//! Input events of the roulette window.

use crate::Client;
use crate::interface::windows::WindowClass;

/// An event of the roulette window (`InputEvent::Roulette`).
#[derive(Clone, Debug)]
pub enum RouletteInput {
    /// CZ_REQ_OPEN_ROULETTE 0x0A19.
    Open,
    /// CZ_REQ_GENERATE_ROULETTE 0x0A1F.
    Spin,
    /// CZ_RECV_ROULETTE_ITEM 0x0A21.
    Claim,
    /// CZ_REQ_CLOSE_ROULETTE 0x0A1D.
    Close,
}

impl Client {
    /// Handles one `InputEvent::Roulette`.
    pub(crate) fn handle_roulette_input(&mut self, event: RouletteInput) {
        match event {
            RouletteInput::Open => {
                let _ = self.networking_system.roulette_open();
            }
            RouletteInput::Spin => {
                let _ = self.networking_system.roulette_spin();
            }
            RouletteInput::Claim => {
                let _ = self.networking_system.roulette_claim();
            }
            RouletteInput::Close => {
                let _ = self.networking_system.roulette_close();
                self.interface.close_window_with_class(WindowClass::Roulette);
            }
        }
    }
}