//! Events of the attendance window and the private airship (`NetworkEvent::Attendance`).

#[derive(Debug)]
pub enum AttendanceEvent {
    /// 0x0AF0: the reward of the day was claimed; `counter` is the new attendance counter.
    Claimed { counter: u32 },
    /// 0x0A4A: the answer to a private airship request.
    Airship { response: u32 },
}
