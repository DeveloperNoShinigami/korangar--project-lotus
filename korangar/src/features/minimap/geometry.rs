//! Pure minimap arithmetic of kro_c1.exe (CGameMode minimap draw 0x76D120, marker draw 0x76E220, zoom window
//! SendMsg 0x5A1A10, Ctrl+Tab 0x63EAB6). The party colours 0x84E1B9 are in `exe_table.rs`.

/// Minimap rectangle (0x76D120): (W-144, 16)-(W-16, 144), 128x128 ([0xD33258] = 16, [0xD33268] = 144).
pub const SIZE: f32 = 128.0;
pub const RIGHT: f32 = 144.0;
pub const TOP: f32 = 16.0;

/// M_MINIMAPARGB [0xEE8820]: opaque, or 0xAAFFFFFF (registry load 0x6302F0 keeps only these two).
pub const OPAQUE: u32 = 0xFFFF_FFFF;
pub const HALF: u32 = 0xAAFF_FFFF;

/// Zoom float [0xEE8814], 1.0 ..= 4.0.
pub const ZOOM_MIN: f32 = 1.0;
pub const ZOOM_MAX: f32 = 4.0;

/// The left edge of the minimap on a `width` wide screen.
pub fn left(width: f32) -> f32 {
    width - RIGHT
}

/// Zoom window plus (id 0xD0): z += (z/3 + z) * 0.25, at most 4 ([0xD15B3C] = 3, [0xD13DB4] = 4).
pub fn zoom_in(zoom: f32) -> f32 {
    (zoom + (zoom / 3.0 + zoom) * 0.25).min(ZOOM_MAX)
}

/// Zoom window minus (id 0xD1): z -= z * 0.25, at least 1 ([0xD1D2F0] = 0.25).
pub fn zoom_out(zoom: f32) -> f32 {
    (zoom - zoom * 0.25).max(ZOOM_MIN)
}

/// 0x623680: the 516 x 559 window 0x111 at (left, top) lies inside the screen (0 <= left <= W - 516, 0 <= top <= H - 559).
pub fn big_place_fits(left: f32, top: f32, width: f32, height: f32) -> bool {
    (0.0..=width - 516.0).contains(&left) && (0.0..=height - 559.0).contains(&top)
}

/// World yaw of an actor (render object +0x4C) in degrees: south 0, east 90, north 180, west 270 (the chat turn
/// 0x77F4FD writes (8 - dir) * 45 + 45 - view rotation, so the yaw is world, not screen). `direction` is Korangar's
/// clockwise index (north 0, north east 1, ..).
pub fn roty(direction: u8) -> f32 {
    (180 - 45 * i32::from(direction & 7)).rem_euclid(360) as f32
}

/// Own arrow angle 0x76E7FD: (int)(180.0 - roty) ([0xD13F1C] = 180.0), clockwise on screen (0x6613A0).
pub fn arrow_angle(roty: f32) -> i32 {
    (180.0 - roty) as i32
}

/// One texture axis of the UV window (0x76D120): half = 1 / (zoom * 2) ([0xD13F30] = 2.0) around `centre`, shifted back
/// into [0, 1].
pub fn uv_axis(centre: f32, zoom: f32) -> (f32, f32) {
    let half = 1.0 / (zoom * 2.0);
    let (mut low, mut high) = (centre - half, centre + half);
    if low < 0.0 {
        high -= low;
        low = 0.0;
    }
    if high > 1.0 {
        low -= high - 1.0;
        high = 1.0;
    }
    (low.max(0.0), high)
}

/// UV window of the player at cell (`x`, `y`) on a `width` x `height` map: u = x / w, v = (h - y) / h.
pub fn uv_window(x: f32, y: f32, width: f32, height: f32, zoom: f32) -> ((f32, f32), (f32, f32)) {
    (uv_axis(x / width, zoom), uv_axis((height - y) / height, zoom))
}

/// Screen centre of a marker at cell (`x`, `y`) (0x76E220): m = max(w, h), sx = w * 128 / m, offx = (128 - sx) / 2;
/// left + ((sx * x / w + offx) - 128 * u0) / (u1 - u0), top + ((sy * (1 - y / h) + offy) - 128 * v0) / (v1 - v0).
pub fn marker_centre(x: f32, y: f32, width: f32, height: f32, uv: ((f32, f32), (f32, f32)), left: f32) -> (f32, f32) {
    let largest = width.max(height);
    let (scaled_x, scaled_y) = (width * SIZE / largest, height * SIZE / largest);
    let (offset_x, offset_y) = ((SIZE - scaled_x) * 0.5, (SIZE - scaled_y) * 0.5);
    let ((u0, u1), (v0, v1)) = uv;
    (
        left + ((scaled_x * x / width + offset_x) - SIZE * u0) / (u1 - u0),
        TOP + ((scaled_y * (1.0 - y / height) + offset_y) - SIZE * v0) / (v1 - v0),
    )
}

/// What the marker draw does with a centre (0x76E3F8 .. 0x76E48B): with clamping, a marker whose square of half size
/// `size` leaves the rectangle is pushed back to the edge and gets edge direction 1 (left), 2 (right), 3 (top) or 4
/// (bottom, x checks first); the integer square is (cx - size, cy - size)-(cx + size, cy + size) (cvttsd2si).
pub fn marker_square(centre: (f32, f32), size: f32, left: f32, clamp: bool) -> Option<((i32, i32, i32, i32), u8)> {
    let (mut x, mut y) = centre;
    let right = left + SIZE;
    let bottom = TOP + SIZE;
    let mut horizontal = 0;
    let mut vertical = 0;
    if x - size < left {
        horizontal = 1;
        x = left + size;
    } else if x + size > right {
        horizontal = 2;
        x = right - size;
    }
    if y - size < TOP {
        vertical = 3;
        y = TOP + size;
    } else if y + size > bottom {
        vertical = 4;
        y = bottom - size;
    }
    let direction = if horizontal != 0 { horizontal } else { vertical };
    if !clamp && direction != 0 {
        return None;
    }
    let (cx, cy) = match clamp {
        true => (x, y),
        false => centre,
    };
    Some((((cx - size) as i32, (cy - size) as i32, (cx + size) as i32, (cy + size) as i32), direction))
}

/// Ctrl+Tab (0x63EAB6): opaque -> half -> off (zoom window closed) -> opaque. Returns (argb, window open).
pub fn opacity_step(argb: u32, open: bool) -> (u32, bool) {
    match (argb == OPAQUE, open) {
        (true, true) => (HALF, true),
        (false, true) => (argb, false),
        (_, false) => (OPAQUE, true),
    }
}

/// Guild member dot colour (0x7A5414, game msg 0xAA).
pub const GUILD_COLOR: u32 = 0xFFFFA6D2;
/// 0x09C1 marker colour (0x76D120).
pub const MARKER_COLOR: u32 = 0xFFFF0000;
/// 0x09C1 countdown (0x7B8380): 0x78 draws.
pub const MARKER_COUNTDOWN: u32 = 0x78;
/// 0x0144 type 0 lifetime (0x76D120): 15000 ms; blink while (now - start) % 1000 < 500.
pub const COMPASS_LIFETIME_MS: u32 = 15_000;

/// The compass entry blinks: drawn while (now - start) % 1000 < 500.
pub fn compass_visible(now_ms: u32, start_ms: u32) -> bool {
    now_ms.wrapping_sub(start_ms) % 1000 < 500
}

/// Vertices of the type 1 marker (0x76D720): an upward triangle around (x, y): (x, y - 2r), (x - sqrt(3) r, y + r),
/// (x + sqrt(3) r, y + r).
pub fn triangle(x: f32, y: f32, radius: f32) -> [(f32, f32); 3] {
    let side = 3f32.sqrt() * radius;
    [(x, y - 2.0 * radius), (x - side, y + radius), (x + side, y + radius)]
}

/// Pixel spans (row, left, right exclusive) covered by a triangle, sampled at pixel centres (D3D fill rule
/// approximation).
pub fn triangle_spans(vertices: [(f32, f32); 3]) -> Vec<(i32, i32, i32)> {
    let top = vertices.iter().map(|v| v.1).fold(f32::MAX, f32::min).floor() as i32;
    let bottom = vertices.iter().map(|v| v.1).fold(f32::MIN, f32::max).ceil() as i32;
    let mut spans = Vec::new();
    for row in top..bottom {
        let y = row as f32 + 0.5;
        let mut xs = Vec::new();
        for index in 0..3 {
            let (a, b) = (vertices[index], vertices[(index + 1) % 3]);
            if (a.1 <= y && b.1 > y) || (b.1 <= y && a.1 > y) {
                xs.push(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0));
            }
        }
        if xs.len() == 2 {
            let (low, high) = (xs[0].min(xs[1]), xs[0].max(xs[1]));
            let (first, last) = ((low - 0.5).ceil() as i32, (high - 0.5).ceil() as i32);
            if last > first {
                spans.push((row, first, last));
            }
        }
    }
    spans
}

/// Splits an ARGB value into r, g, b, a bytes.
pub fn argb_bytes(argb: u32) -> (u8, u8, u8, u8) {
    ((argb >> 16) as u8, (argb >> 8) as u8, argb as u8, (argb >> 24) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps() {
        assert_eq!(zoom_in(1.0), 1.0 + (1.0 / 3.0 + 1.0) * 0.25);
        assert_eq!(zoom_in(3.9), 4.0);
        assert_eq!(zoom_out(2.0), 1.5);
        assert_eq!(zoom_out(1.2), 1.0);
    }

    #[test]
    fn uv_shifts_back_into_the_texture() {
        assert_eq!(uv_axis(0.5, 1.0), (0.0, 1.0));
        assert_eq!(uv_axis(0.5, 2.0), (0.25, 0.75));
        assert_eq!(uv_axis(0.1, 2.0), (0.0, 0.5));
        let (low, high) = uv_axis(0.95, 2.0);
        assert!((low - 0.5).abs() < 1e-6 && high == 1.0);
    }

    #[test]
    fn marker_centre_at_zoom_one() {
        let uv = uv_window(100.0, 100.0, 200.0, 200.0, 1.0);
        // Centre of a square map at zoom 1: the middle of the 128 square.
        assert_eq!(marker_centre(100.0, 100.0, 200.0, 200.0, uv, 1008.0), (1072.0, 80.0));
        // A 200x100 map is centred vertically: offy = 32.
        let uv = uv_window(0.0, 100.0, 200.0, 100.0, 1.0);
        assert_eq!(marker_centre(0.0, 100.0, 200.0, 100.0, uv, 1008.0), (1008.0, 48.0));
    }

    #[test]
    fn big_place_check() {
        assert!(big_place_fits(744.0, 150.0, 1280.0, 720.0));
        assert!(!big_place_fits(744.0, 190.0, 1280.0, 720.0));
        assert!(!big_place_fits(-1.0, 0.0, 1280.0, 720.0));
        assert!(!big_place_fits(765.0, 0.0, 1280.0, 720.0));
        assert!(big_place_fits(764.0, 161.0, 1280.0, 720.0));
    }

    #[test]
    fn own_arrow_angle() {
        // north up (0), east right (90), south down (180), west left (-90 = 270)
        assert_eq!(arrow_angle(roty(0)), 0);
        assert_eq!(arrow_angle(roty(2)), 90);
        assert_eq!(arrow_angle(roty(4)), 180);
        assert_eq!(arrow_angle(roty(6)).rem_euclid(360), 270);
        assert_eq!(roty(4), 0.0);
        assert_eq!(arrow_angle(37.5), 142);
    }

    #[test]
    fn clamp_directions() {
        assert_eq!(marker_square((1072.0, 80.0), 2.0, 1008.0, true), Some(((1070, 78, 1074, 82), 0)));
        assert_eq!(marker_square((1000.0, 80.0), 2.0, 1008.0, true), Some(((1008, 78, 1012, 82), 1)));
        assert_eq!(marker_square((1072.0, 10.0), 3.0, 1008.0, true).map(|(_, d)| d), Some(3));
        assert_eq!(marker_square((1072.0, 200.0), 3.0, 1008.0, true).map(|(_, d)| d), Some(4));
        assert_eq!(marker_square((1200.0, 80.0), 3.0, 1008.0, true).map(|(_, d)| d), Some(2));
        assert_eq!(marker_square((1000.0, 80.0), 2.0, 1008.0, false), None);
    }

    #[test]
    fn ctrl_tab_cycle() {
        assert_eq!(opacity_step(OPAQUE, true), (HALF, true));
        assert_eq!(opacity_step(HALF, true), (HALF, false));
        assert_eq!(opacity_step(HALF, false), (OPAQUE, true));
    }

    #[test]
    fn triangle_covers_its_centre() {
        let spans = triangle_spans(triangle(10.0, 10.0, 3.0));
        assert!(spans.iter().any(|&(row, first, last)| row == 10 && first <= 10 && last > 10));
        assert!(!spans.is_empty());
        assert!(compass_visible(1200, 1000));
        assert!(!compass_visible(1600, 1000));
    }
}
