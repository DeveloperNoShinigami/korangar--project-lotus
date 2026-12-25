//! Events of the minimap, markers, memo / warp list and boss info (`NetworkEvent::Minimap`).

#[derive(Debug)]
pub enum MinimapEvent {
    /// 0x0144 ZC_COMPASS: `kind` 2 erases `id`; `color` is the wire u32 (0x00RRGGBB).
    Compass { npc_id: u32, kind: u32, x: u32, y: u32, id: u8, color: u32 },
    /// 0x09C1 ZC_C_MARKERINFO.
    MarkerInfo { account_id: u32, x: i16, y: i16 },
    /// 0x0293 ZC_BOSS_INFO.
    BossInfo { kind: u8, x: u32, y: u32, hours: u16, minutes: u16, name: String },
    /// 0x011E ZC_ACK_REMEMBER_WARPPOINT.
    RememberResult { result: u8 },
    /// 0x0ABE ZC_WARPLIST: the non-empty 16-byte names.
    WarpList { skill_id: u16, names: Vec<String> },
    /// 0x08E2 ZC_NAVIGATION_ACTIVE.
    Navigation {
        kind: u8,
        flags: u8,
        hide_window: u8,
        map_name: String,
        x: u16,
        y: u16,
        monster_id: u16,
    },
}
