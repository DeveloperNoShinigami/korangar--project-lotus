//! YCbCr 4:2:0 to 8-bit RGB as BinkCopyToBuffer type 5 does it in
//! binkw32.dll 1.100r (setup 0x10011CB0, row driver 0x10013E70, SSE2 kernel
//! 0x10012020).

/// Integer coefficients the DLL derives from the f32 matrix (0x10011CB0):
/// gains `trunc(f * 4096 +- 0.5)`, offsets `trunc(f * 2048 +- 0.5)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorCoefficients {
    pub y: i32,
    pub cr_r: i32,
    pub cr_g: i32,
    pub cb_g: i32,
    pub cb_b: i32,
    pub offset_r: i32,
    pub offset_g: i32,
    pub offset_b: i32,
}

impl ColorCoefficients {
    /// `matrix` is the 4x4 f32 matrix as raw bits, rows Cr, Cb, offset, Y.
    pub fn from_matrix(matrix: &[u32; 16]) -> Self {
        let round = |bits: u32, scale: f32| {
            let value = f32::from_bits(bits) * scale;
            (if value < 0.0 { value - 0.5 } else { value + 0.5 }) as i32
        };
        Self {
            y: round(matrix[12], 4096.0),
            cr_r: round(matrix[0], 4096.0),
            cr_g: round(matrix[1], 4096.0),
            cb_g: round(matrix[5], 4096.0),
            cb_b: round(matrix[6], 4096.0),
            offset_r: round(matrix[8], 2048.0),
            offset_g: round(matrix[9], 2048.0),
            offset_b: round(matrix[10], 2048.0),
        }
    }
}

/// Ordered dither added before the final `>> 3`.
const DITHER: [[i32; 2]; 2] = [[0, 4], [6, 2]];

/// Writes `width * height` RGBA pixels (alpha 255). `cr` and `cb` are the
/// second and third decoded planes with `chroma_stride` bytes per row.
#[allow(clippy::too_many_arguments)]
pub fn write_rgba(
    coefficients: &ColorCoefficients,
    width: usize,
    height: usize,
    luma: &[u8],
    luma_stride: usize,
    cr: &[u8],
    cb: &[u8],
    chroma_stride: usize,
    out: &mut [u8],
) {
    let chroma_width = width.div_ceil(2);
    let chroma_height = height.div_ceil(2);
    if width == 0 || height == 0 || out.len() < width * height * 4 {
        return;
    }
    let c = coefficients;
    // pmulhw: high 16 bits of the signed 16x16 product.
    let mulhi = |a: i32, k: i32| (a * k) >> 16;
    let sample = |plane: &[u8], x: usize, y: usize| i32::from(plane.get(y * chroma_stride + x).copied().unwrap_or(0));

    let mut vertical_cr = vec![0i32; chroma_width];
    let mut vertical_cb = vec![0i32; chroma_width];

    for y in 0..height {
        // Vertical: 3 * nearest chroma row + the row above (even y) or below (odd y), clamped.
        let near = y >> 1;
        let far = match y & 1 {
            0 => near.saturating_sub(1),
            _ => (near + 1).min(chroma_height - 1),
        };
        for x in 0..chroma_width {
            vertical_cr[x] = 3 * sample(cr, x, near) + sample(cr, x, far);
            vertical_cb[x] = 3 * sample(cb, x, near) + sample(cb, x, far);
        }

        for x in 0..width {
            // Horizontal: 3 * nearest + left (even x) or right (odd x) neighbour, edge clamped -> 16x scale.
            let i = x >> 1;
            let j = match x & 1 {
                0 => i.saturating_sub(1),
                _ => (i + 1).min(chroma_width - 1),
            };
            let cr16 = 3 * vertical_cr[i] + vertical_cr[j];
            let cb16 = 3 * vertical_cb[i] + vertical_cb[j];

            let luma_value = i32::from(luma.get(y * luma_stride + x).copied().unwrap_or(0));
            let ys = mulhi(luma_value << 7, c.y);
            let d = DITHER[y & 1][x & 1];
            let channel = |value: i32| (value >> 3).clamp(0, 255) as u8;

            let r = channel(ys + mulhi(cr16 << 3, c.cr_r) + c.offset_r + d);
            let g = channel(ys + mulhi(cb16 << 3, c.cb_g) + mulhi(cr16 << 3, c.cr_g) + c.offset_g + d);
            let b = channel(ys + mulhi(cb16 << 3, c.cb_b) + c.offset_b + d);

            let o = (y * width + x) * 4;
            out[o..o + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
}
