//! Granny "Bink" texture encoding (encoding 3). Written from the static
//! disassembly of granny2.dll 2.1.0.5 (`0x10009E50` and its callees): per
//! plane a DPCM base band and twelve run-length coded wavelet bands, a
//! four-level inverse CDF 9/7 transform in 16.16 fixed point and a YCoCg-like
//! colour transform.

use super::GrannyError;
use super::oodle::{Decoder, Model};

fn error(message: &'static str) -> GrannyError {
    GrannyError::new(message)
}

/// Run lengths for the long symbols of the 64 symbol model (`0x10030D68`).
fn long_run(symbol: u32) -> u32 {
    match symbol {
        0x3C => 128,
        0x3D => 256,
        0x3E => 512,
        0x3F => 1024,
        _ => symbol,
    }
}

/// Zero runs for the long symbols of the 256 symbol model (`0x10030A78`).
fn long_zero_run(symbol: u32) -> u32 {
    match symbol {
        0xFC => 512 + 2,
        0xFD => 1024 + 2,
        0xFE => 2048 + 2,
        0xFF => 3072 + 2,
        0 => 0,
        _ => symbol + 2,
    }
}

/// Bit length capped at 15 (`0x1002A430` table plus thresholds).
fn context_index(value: u32) -> usize {
    (32 - value.leading_zeros()).min(15) as usize
}

fn absolute(value: i32) -> u32 {
    value.unsigned_abs()
}

/// Raw least significant bit first reader (second stream of `0x10006650`).
struct Bits<'a> {
    data: &'a [u8],
    position: usize,
    buffer: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    fn read(&mut self, bits: u32) -> u32 {
        let mask = (1u64 << bits) - 1;
        if self.count >= bits {
            let value = self.buffer & mask;
            self.buffer >>= bits;
            self.count -= bits;
            value as u32
        } else {
            let mut bytes = [0; 4];
            for (index, byte) in bytes.iter_mut().enumerate() {
                *byte = self.data.get(self.position + index).copied().unwrap_or(0);
            }
            self.position += 4;
            let word = u32::from_le_bytes(bytes) as u64;
            let value = ((word << self.count) | self.buffer) & mask;
            self.buffer = word >> (bits - self.count);
            self.count += 32 - bits;
            value as u32
        }
    }
}

struct Plane {
    values: Vec<i16>,
}

impl Plane {
    fn get(&self, index: usize) -> Result<i32, GrannyError> {
        self.values
            .get(index)
            .map(|value| *value as i32)
            .ok_or(error("bink plane index out of range"))
    }

    fn set(&mut self, index: usize, value: i64) -> Result<(), GrannyError> {
        *self.values.get_mut(index).ok_or(error("bink plane index out of range"))? = value as i16;
        Ok(())
    }

    fn fill(&mut self, offset: usize, stride: usize, width: usize, height: usize, value: i64) -> Result<(), GrannyError> {
        for y in 0..height {
            for x in 0..width {
                self.set(offset + y * stride + x, value)?;
            }
        }
        Ok(())
    }
}

/// `0x10006A30`: DPCM coded base band.
fn decode_base(
    decoder: &mut Decoder,
    bits: &mut Bits,
    plane: &mut Plane,
    stride: usize,
    width: usize,
    height: usize,
) -> Result<(), GrannyError> {
    if bits.read(1) != 0 {
        let value = bits.read(16) as i64;
        return plane.fill(0, stride, width, height, value);
    }

    let range = bits.read(16);
    let mut model = Model::new(range + 1)?;
    let mut delta = |decoder: &mut Decoder, bits: &mut Bits| -> Result<i64, GrannyError> {
        let value = model.decode(decoder, 0xFFFF, |decoder| decoder.raw(range + 1))? as i64;
        Ok(match value != 0 && bits.read(1) != 0 {
            true => -value,
            false => value,
        })
    };

    let mut position = 0;
    let mut accumulator = bits.read(16) as i32;
    plane.set(position, accumulator as i64)?;
    position += 1;
    for _ in 1..width {
        accumulator = (accumulator as i64 + delta(decoder, bits)?) as i32;
        plane.set(position, accumulator as i64)?;
        position += 1;
    }

    for _ in 1..height {
        position += stride - width;
        let mut above = position - stride;
        let mut left = (plane.get(above)? as i64 + delta(decoder, bits)?) as i32;
        plane.set(position, left as i64)?;
        position += 1;
        above += 1;
        for _ in 1..width {
            left = ((plane.get(above)? as i64 + left as i64) / 2 + delta(decoder, bits)?) as i32;
            plane.set(position, left as i64)?;
            position += 1;
            above += 1;
        }
    }

    Ok(())
}

#[derive(Clone, Copy)]
enum BandState {
    Pair,
    Loop,
    NewRow,
    Zero,
}

/// `0x10006E50`: one run-length and context coded wavelet band.
fn decode_band(
    decoder: &mut Decoder,
    bits: &mut Bits,
    plane: &mut Plane,
    offset: usize,
    stride: usize,
    width: usize,
    height: usize,
) -> Result<(), GrannyError> {
    let quantizer = bits.read(16) as i64;
    if bits.read(1) != 0 {
        let value = bits.read(16) as i64 * quantizer;
        return plane.fill(offset, stride, width, height, value);
    }
    if width == 0 || height == 0 {
        return Err(error("bink band is empty"));
    }

    let range = bits.read(16);
    let context_count = context_index((range as u64 * quantizer as u64) as u32);
    let mut models = (0..=context_count).map(|_| Model::new(range + 1)).collect::<Result<Vec<_>, _>>()?;
    let mut run_model = Model::new(0x40)?;
    let mut zero_model = Model::new(0x100)?;

    let mut value = |decoder: &mut Decoder, bits: &mut Bits, context: u32| -> Result<i32, GrannyError> {
        let model = models.get_mut(context_index(context)).ok_or(error("bink context out of range"))?;
        let value = model.decode(decoder, 0xFFFF, |decoder| decoder.raw(range + 1))? as i64;
        Ok(match value {
            0 => 0,
            value => match bits.read(1) != 0 {
                true => (-value * quantizer) as i32,
                false => (value * quantizer) as i32,
            },
        })
    };

    let mut first = decoder.raw(range + 1)? as i64;
    if first != 0 {
        first = match bits.read(1) != 0 {
            true => (-first * quantizer) as i32 as i64,
            false => (first * quantizer) as i32 as i64,
        };
    }

    let mut current = offset;
    plane.set(current, first)?;
    let mut above = current;
    current += 1;
    let first = first as i32;
    let (mut previous1, mut previous0, mut upper) = (first, first, first);
    let mut rows = height;
    let mut run = 0u32;
    let mut zeros = 0u32;
    let skip = stride - width;
    let mut remaining = width - 1;
    let mut state = match width == 1 {
        true => BandState::NewRow,
        false => BandState::Pair,
    };

    let mut steps = 0usize;
    let maximum_steps = 4 * (width * height + height) + 64;

    loop {
        steps += 1;
        if steps > maximum_steps {
            return Err(error("bink band does not terminate"));
        }

        match state {
            BandState::Pair => {
                let symbol = run_model.decode(decoder, 0xFFFF, |_| Ok(bits.read(6)))?;
                run = long_run(symbol);
                let symbol = zero_model.decode(decoder, 0xFFFF, |_| Ok(bits.read(8)))?;
                zeros = long_zero_run(symbol);
                state = BandState::Loop;
            }
            BandState::Loop => {
                if run == 0 {
                    state = BandState::Zero;
                } else if remaining > 1 {
                    let up = plane.get(above)?;
                    let context = (absolute(up)
                        .wrapping_add(absolute(previous1))
                        .wrapping_add(absolute(upper))
                        .wrapping_add(absolute(previous0)))
                        >> 2;
                    let decoded = value(decoder, bits, context)?;
                    plane.set(current, decoded as i64)?;
                    previous0 = decoded;
                    current += 1;
                    above += 1;
                    remaining -= 1;
                    run -= 1;
                    previous1 = upper;
                    upper = up;
                } else if remaining == 0 {
                    state = BandState::NewRow;
                } else {
                    let context = (absolute(previous0.wrapping_mul(2))
                        .wrapping_add(absolute(previous1))
                        .wrapping_add(absolute(upper)))
                        >> 2;
                    let decoded = value(decoder, bits, context)?;
                    plane.set(current, decoded as i64)?;
                    current += 1;
                    run -= 1;
                    state = BandState::NewRow;
                }
            }
            BandState::NewRow => {
                rows -= 1;
                if rows == 0 {
                    return Ok(());
                }
                current += skip;
                above = current - stride;
                upper = plane.get(above)?;
                remaining = width;
                above += 1;
                previous1 = upper;
                previous0 = upper;
                state = BandState::Loop;
            }
            BandState::Zero => {
                if zeros == 0 {
                    state = BandState::Pair;
                    continue;
                }
                loop {
                    if zeros as usize >= remaining {
                        zeros -= remaining as u32;
                        for index in 0..remaining {
                            plane.set(current + index, 0)?;
                        }
                        current += remaining;
                        rows -= 1;
                        if rows == 0 {
                            return Ok(());
                        }
                        current += skip;
                        above = current - stride;
                        upper = plane.get(above)?;
                        remaining = width;
                        above += 1;
                        previous1 = upper;
                        previous0 = upper;
                        if zeros != 0 {
                            continue;
                        }
                        break;
                    } else {
                        remaining -= zeros as usize;
                        above += zeros as usize;
                        for index in 0..zeros as usize {
                            plane.set(current + index, 0)?;
                        }
                        current += zeros as usize;
                        previous1 = plane.get(above.checked_sub(2).ok_or(error("bink plane index out of range"))?)?;
                        upper = plane.get(above - 1)?;
                        zeros = 0;
                        previous0 = 0;
                        break;
                    }
                }
                state = BandState::Pair;
            }
        }
    }
}

/// `0x100069A0`: per-row flags of the last level (0 = high band is zero).
fn row_flags(decoder: &mut Decoder, height: u32) -> Result<Vec<bool>, GrannyError> {
    let edge = decoder.raw(height + 1)?;
    let mut flags = Vec::with_capacity(height as usize);
    for _ in 0..height {
        let target = decoder.target(height)?;
        match target >= edge {
            true => {
                flags.push(true);
                decoder.update(edge, height - edge, height)?;
            }
            false => {
                flags.push(false);
                decoder.update(0, edge, height)?;
            }
        }
    }
    Ok(flags)
}

/// `0x10006650`: decodes one plane, returns the bytes used and the row flags.
fn decode_plane(data: &[u8], position: usize, plane: &mut Plane, width: usize, height: usize) -> Result<(usize, Vec<bool>), GrannyError> {
    let header = data
        .get(position..position.saturating_add(8))
        .ok_or(error("bink plane header out of bounds"))?;
    let size0 = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let size1 = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    let mut decoder = Decoder::new(data, position + 8)?;
    let mut bits = Bits {
        data,
        position: (position + 8).saturating_add(size0),
        buffer: 0,
        count: 0,
    };

    decode_base(&mut decoder, &mut bits, plane, width * 16, width >> 4, height >> 4)?;
    for (level, scale) in [(4, 16), (3, 8), (2, 4), (1, 2)] {
        let (band_width, band_height, stride) = (width >> level, height >> level, width * scale);
        let half = stride / 2;
        decode_band(&mut decoder, &mut bits, plane, band_width, stride, band_width, band_height)?;
        decode_band(&mut decoder, &mut bits, plane, half, stride, band_width, band_height)?;
        decode_band(&mut decoder, &mut bits, plane, half + band_width, stride, band_width, band_height)?;
    }
    let flags = row_flags(&mut decoder, height as u32)?;

    Ok((size0.saturating_add(size1).saturating_add(8), flags))
}

/// `(x + (x < 0 ? -0x8000 : 0x7FFF)) / 65536` on the wrapped 32-bit sum.
fn round16(value: i64) -> i32 {
    let value = value as i32;
    let biased = value.wrapping_add(if value >= 0 { 0x7FFF } else { -0x8000 });
    biased / 65536
}

fn small_round(value: i32) -> i32 {
    (value + if value >= 0 { 1 } else { -2 }) / 2
}

/// CDF 9/7 synthesis of one line with symmetric extension
/// (`0x10007D70` horizontal, `0x10008950` vertical).
fn synthesize(low: impl Fn(usize) -> i64, high: impl Fn(usize) -> i64, count: usize, mut output: impl FnMut(usize, i16)) {
    let count = count as isize;
    let low_at = |index: isize| {
        let index = match index {
            index if index < 0 => -index,
            index if index >= count => 2 * count - 1 - index,
            index => index,
        };
        low(index.clamp(0, count - 1) as usize)
    };
    let high_at = |index: isize| {
        let index = match index {
            index if index < 0 => -1 - index,
            index if index >= count => 2 * count - 2 - index,
            index => index,
        };
        high(index.clamp(0, count - 1) as usize)
    };

    for k in 0..count {
        let even = 51674 * low_at(k) - 2667 * (low_at(k - 1) + low_at(k + 1)) + 24733 * (high_at(k - 1) + high_at(k))
            - 1563 * (high_at(k - 2) + high_at(k + 1));
        let odd = 27400 * (low_at(k) + low_at(k + 1)) - 4230 * (low_at(k - 1) + low_at(k + 2)) - 55882 * high_at(k)
            + 7250 * (high_at(k - 1) + high_at(k + 1))
            - 2479 * (high_at(k - 2) + high_at(k + 2));
        output(2 * k as usize, round16(even) as i16);
        output(2 * k as usize + 1, round16(odd) as i16);
    }
}

/// `0x10009700`: one inverse level, horizontal into `scratch`, vertical back.
fn inverse(plane: &mut [i16], scratch: &mut [i16], width: usize, height: usize, stride: usize, flags: Option<&[bool]>) {
    let half_width = width / 2;
    for row in 0..height {
        let base = row * stride;
        let high_is_zero = flags.is_some_and(|flags| !flags.get(row).copied().unwrap_or(true));
        if width >= 12 {
            let source = &*plane;
            synthesize(
                |index| source[base + index] as i64,
                |index| match high_is_zero {
                    true => 0,
                    false => source[base + half_width + index] as i64,
                },
                half_width,
                |index, value| scratch[base + index] = value,
            );
        } else {
            for index in 0..half_width {
                let low = plane[base + index] as i32;
                if high_is_zero {
                    scratch[base + 2 * index] = low as i16;
                    scratch[base + 2 * index + 1] = low as i16;
                } else {
                    let high = plane[base + half_width + index] as i32;
                    scratch[base + 2 * index] = small_round(2 * low + high) as i16;
                    scratch[base + 2 * index + 1] = small_round(2 * low - high) as i16;
                }
            }
        }
    }

    let half_height = height / 2;
    for column in 0..width {
        if height >= 10 {
            let source = &*scratch;
            synthesize(
                |index| source[2 * index * stride + column] as i64,
                |index| source[(2 * index + 1) * stride + column] as i64,
                half_height,
                |index, value| plane[index * stride + column] = value,
            );
        } else {
            for index in 0..half_height {
                let low = scratch[2 * index * stride + column] as i32;
                let high = scratch[(2 * index + 1) * stride + column] as i32;
                plane[2 * index * stride + column] = small_round(2 * low + high) as i16;
                plane[(2 * index + 1) * stride + column] = small_round(2 * low - high) as i16;
            }
        }
    }
}

/// `0x10009E50`: decodes a Bink texture into RGBA8888 (`width * height * 4`
/// bytes). Textures of at most 256 pixels are stored as raw RGBA8888 or
/// RGB888 pixels.
pub(super) fn decode(data: &[u8], width: u32, height: u32, has_alpha: bool) -> Result<Vec<u8>, GrannyError> {
    let (width, height) = (width as usize, height as usize);
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(error("bink texture size out of range"));
    }

    if width * height <= 256 {
        let bytes_per_pixel = if has_alpha { 4 } else { 3 };
        let pixels = data
            .get(..width * height * bytes_per_pixel)
            .ok_or(error("raw texture pixels out of bounds"))?;
        return Ok(pixels
            .chunks_exact(bytes_per_pixel)
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], if has_alpha { pixel[3] } else { 0xFF }])
            .collect());
    }

    let aligned_width = (width + 15) & !15;
    let aligned_height = (height + 15) & !15;
    let plane_count = if has_alpha { 4 } else { 3 };
    let mut position = 4;
    let mut scratch = vec![0i16; aligned_width * aligned_height];
    let mut planes = Vec::with_capacity(plane_count);

    for _ in 0..plane_count {
        let mut plane = Plane {
            values: vec![0; aligned_width * aligned_height],
        };
        let (used, flags) = decode_plane(data, position, &mut plane, aligned_width, aligned_height)?;
        position = position.saturating_add(used);

        let values = &mut plane.values;
        inverse(values, &mut scratch, aligned_width >> 3, aligned_height >> 3, aligned_width * 8, None);
        inverse(values, &mut scratch, aligned_width >> 2, aligned_height >> 2, aligned_width * 4, None);
        inverse(values, &mut scratch, aligned_width >> 1, aligned_height >> 1, aligned_width * 2, None);
        inverse(values, &mut scratch, aligned_width, aligned_height, aligned_width, Some(&flags));
        planes.push(plane.values);
    }

    // 0x10009A30
    let clamp = |value: i32| value.clamp(0, 255) as u8;
    let mut output = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let index = y * aligned_width + x;
            let (luma, chroma1, chroma2) = (planes[0][index] as i32, planes[1][index] as i32, planes[2][index] as i32);
            let green = luma - (chroma1 + chroma2) / 4;
            let alpha = match has_alpha {
                true => clamp(planes[3][index] as i32),
                false => 0xFF,
            };
            output.extend_from_slice(&[clamp(chroma1 + green), clamp(green), clamp(chroma2 + green), alpha]);
        }
    }

    Ok(output)
}
