//! Input events of the attendance window and the private airship.

use crate::Client;
use crate::interface::windows::WindowClass;
use crate::state::{ClientStatePathExt, client_state};
use super::state::AttendanceStatePathExt;

/// An event of the attendance window (`InputEvent::Attendance`).
#[derive(Clone, Debug)]
pub enum AttendanceInput {
    /// CZ_REQ_CHECK_ATTENDANCE 0x0AEF.
    Claim,
    /// CZ_PRIVATE_AIRSHIP_REQUEST 0x0A49.
    Airship { map_name: String, item_id: u32 },
    Close,
}

/// `Config` and `Reward` of the client's `System\CheckAttendance.lub` (read by the exe's InsertCheckAttendanceConfig /
/// InsertCheckAttendanceReward, 0x9278B0..0x927B27): `Reward[i] = {day, item id, count}`.
#[allow(clippy::type_complexity)]
fn load_attendance_table(loader: &crate::loaders::GameFileLoader) -> Option<(Vec<(u32, u32, u32)>, (u32, u32))> {
    use korangar_loaders::FileLoader;

    let data = loader.get("System\\CheckAttendance.lub").ok()?;
    let data = lunify::unify(&data, &lunify::Format::default(), &lunify::Settings::default()).ok()?;
    let state = mlua::Lua::new();
    state.load(&data).exec().ok()?;
    let config: mlua::Table = state.globals().get("Config").ok()?;
    let period = (config.get::<u32>("StartDate").ok()?, config.get::<u32>("EndDate").ok()?);
    let table: mlua::Table = state.globals().get("Reward").ok()?;
    let mut rewards: Vec<(u32, u32, u32)> = table
        .pairs::<mlua::Value, mlua::Table>()
        .flatten()
        .filter_map(|(_, entry)| Some((entry.get::<u32>(1).ok()?, entry.get::<u32>(2).ok()?, entry.get::<u32>(3).ok()?)))
        .collect();
    rewards.sort_unstable();
    Some((rewards, period))
}

impl Client {
    /// The attendance data of 0x0AE2 (type 7) and 0x0AF0 = 10 * claimed days + claimed today (rathena pc_attendance_counter): the
    /// exe (0xAAB9B8..0xAAB9E7) shows day = data / 10 and lets the player claim only when data == day * 10 and the day is below the
    /// number of reward days (0xAABA19 sends 0x0AEF only then).
    pub(crate) fn apply_attendance_data(&mut self, data: u32) {
        let day = data / 10;
        let claimable = data == day * 10 && (day as usize) < super::windows::DAYS;
        let attendance = self.client_state.follow_mut(client_state().attendance());
        attendance.counter = day;
        attendance.claimed = !claimable;
    }

    /// Opens the attendance window (the NPC UI open of type 7, `data` as of `apply_attendance_data`).
    pub(crate) fn attendance_open_window(&mut self, data: u32) {
        self.apply_attendance_data(data);
        if !self.interface.is_window_with_class_open(WindowClass::Attendance) {
            if self.client_state.follow(client_state().attendance().rewards()).is_empty()
                && let Some((rewards, period)) = load_attendance_table(&self.game_file_loader)
            {
                for (_, item_id, _) in &rewards {
                    self.request_item_icon(*item_id);
                }
                let attendance = self.client_state.follow_mut(client_state().attendance());
                attendance.rewards = rewards;
                attendance.period = Some(period);
            }
            let server = self.saved_character_server.as_ref().map(|server| server.server_name.clone()).unwrap_or_default();
            let title = self.msg_text(0xD89).replacen("%s", &server, 1);
            let (day, claim, claimed) = (self.msg_text(0xD8B), self.msg_text(0xD8C), self.msg_text(0xD8D));
            self.interface.open_window(super::windows::AttendanceWindow { title, day, claim, claimed });
        }
    }

    /// Handles one `InputEvent::Attendance`.
    pub(crate) fn handle_attendance_input(&mut self, event: AttendanceInput) {
        match event {
            AttendanceInput::Claim => {
                // 0xAABA19: only while the claim is open.
                if !*self.client_state.follow(client_state().attendance().claimed()) {
                    let _ = self.networking_system.attendance_claim();
                }
            }
            AttendanceInput::Airship { map_name, item_id } => {
                let _ = self.networking_system.private_airship_request(map_name, item_id);
            }
            AttendanceInput::Close => self.interface.close_window_with_class(WindowClass::Attendance),
        }
    }
}