//! Network events of the attendance and the private airship.

use korangar_networking::AttendanceEvent;
use ragnarok_packets::ClientTick;

use super::state::AttendanceStatePathExt;
use crate::Client;
use crate::state::{ClientStatePathExt, client_state};

impl Client {
    /// Handles one `NetworkEvent::Attendance`.
    pub(crate) fn handle_attendance_event(&mut self, event: AttendanceEvent, _client_tick: ClientTick) {
        #[cfg(feature = "mcp")]
        if let Some(mcp) = self.mcp.as_ref() {
            mcp.push_event("attendance_event", serde_json::json!({ "event": format!("{event:?}") }));
        }
        match event {
            // 0x0AF0 carries the number of claimed days after the claim (rathena clif_attendence_response); today's day is done.
            // Unproven against the exe: the 0x0AF0 handler was not located (only the 0x0AE2 type 7 decode at 0xAAB9B8 is).
            AttendanceEvent::Claimed { counter } => {
                let attendance = self.client_state.follow_mut(client_state().attendance());
                attendance.counter = counter;
                attendance.claimed = true;
            }
            AttendanceEvent::Airship { response } => {
                *self.client_state.follow_mut(client_state().attendance().airship_response()) = Some(response);
            }
        }
    }
}