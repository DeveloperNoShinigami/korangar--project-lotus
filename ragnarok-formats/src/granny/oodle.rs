//! Arithmetic decoder, adaptive models and the "Oodle0" section decompressor
//! of Granny 2.1 files. Written from the static disassembly of granny2.dll
//! 2.1.0.5 (`0x1001D060` and its callees); the Bink texture decoder shares
//! the decoder and the models.

use super::GrannyError;

/// 4-bit bit reversal table at `0x1002A4B4`.
const REVERSE_NIBBLE: [u32; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];

/// Upper bound for the slot count of one model. Valid files stay far below.
const MAXIMUM_MODEL_SLOTS: u32 = 1 << 22;

fn error(message: &'static str) -> GrannyError {
    GrannyError::new(message)
}

/// Arithmetic decoder state (local struct of `0x1001D060`). Reads past the
/// end of the input see zero padding.
pub(super) struct Decoder<'a> {
    data: &'a [u8],
    position: usize,
    bit_buffer: u32,
    bit_count: u32,
    pub(super) high: u32,
    pub(super) low: u32,
    pub(super) code: u32,
}

impl<'a> Decoder<'a> {
    pub(super) fn new(data: &'a [u8], position: usize) -> Result<Self, GrannyError> {
        let first = data
            .get(position..position.saturating_add(4))
            .ok_or(error("arithmetic stream out of bounds"))?;
        let first = u32::from_le_bytes([first[0], first[1], first[2], first[3]]);
        let value = first & 0x7FFF_FFFF;
        let code = (0..31).fold(0, |code, bit| (code << 1) | ((value >> bit) & 1));

        Ok(Self {
            data,
            position: position + 4,
            bit_buffer: first >> 31,
            bit_count: 1,
            high: 0x7FFF_FFFF,
            low: 0,
            code,
        })
    }

    fn word(&mut self) -> u32 {
        let mut bytes = [0; 4];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = self.data.get(self.position + index).copied().unwrap_or(0);
        }
        self.position += 4;
        u32::from_le_bytes(bytes)
    }

    /// Takes `count` (1, 4 or 8) bits, least significant first.
    fn take(&mut self, count: u32) -> u32 {
        let mask = (1 << count) - 1;
        if self.bit_count >= count {
            let value = self.bit_buffer & mask;
            self.bit_buffer >>= count;
            self.bit_count -= count;
            value
        } else {
            let word = self.word();
            let value = ((word << self.bit_count) | self.bit_buffer) & mask;
            self.bit_buffer = word >> (count - self.bit_count);
            self.bit_count += 32 - count;
            value
        }
    }

    pub(super) fn range(&self) -> u64 {
        (self.high.wrapping_sub(self.low).wrapping_add(1)) as u64
    }

    pub(super) fn value(&self) -> u64 {
        (self.code.wrapping_sub(self.low).wrapping_add(1)) as u64
    }

    /// Target of the next symbol in `0..total` (shared by `0x1000E020`,
    /// `0x1000E6F0` and `0x100069A0`).
    pub(super) fn target(&self, total: u32) -> Result<u32, GrannyError> {
        let range = self.range();
        let scaled = self.value() * total as u64;
        if range == 0 || scaled == 0 {
            return Err(error("arithmetic decoder out of range"));
        }
        let target = (scaled - 1) / range;
        match target < total as u64 {
            true => Ok(target as u32),
            false => Err(error("arithmetic decoder out of range")),
        }
    }

    /// `0x1000DDC0`.
    pub(super) fn update(&mut self, cumulative: u32, frequency: u32, total: u32) -> Result<(), GrannyError> {
        if total == 0 {
            return Err(error("arithmetic decoder total is zero"));
        }

        let range = self.range();
        let mut high = (self.low as u64 + range * (cumulative as u64 + frequency as u64) / total as u64).wrapping_sub(1) as u32;
        let mut low = (self.low as u64 + range * cumulative as u64 / total as u64) as u32;
        let mut code = self.code;

        if (low ^ high) & 0x4000_0000 == 0 {
            while (low ^ high) & 0x7F80_0000 == 0 {
                high = (high << 8) | 0xFF;
                low <<= 8;
                let byte = self.take(8);
                code = (code << 8) | (REVERSE_NIBBLE[(byte & 15) as usize] << 4) | REVERSE_NIBBLE[(byte >> 4) as usize];
            }
            if (low ^ high) & 0x7800_0000 == 0 {
                high = (high << 4) | 0xF;
                low <<= 4;
                let nibble = self.take(4);
                code = (code << 4) | REVERSE_NIBBLE[nibble as usize];
            }
            while (low ^ high) & 0x4000_0000 == 0 {
                high = (high << 1) | 1;
                low <<= 1;
                code = (code << 1) | self.take(1);
            }
        }

        while low & 0x2000_0000 != 0 && high & 0x2000_0000 == 0 {
            low &= 0x1FFF_FFFF;
            high = (high << 1) | 0x4000_0001;
            code ^= 0x2000_0000;
            low <<= 1;
            code = (code << 1) | self.take(1);
        }

        self.low = low & 0x7FFF_FFFF;
        self.high = high & 0x7FFF_FFFF;
        self.code = code & 0x7FFF_FFFF;
        Ok(())
    }

    /// Uniform value in `0..count` (`0x1000E020`).
    pub(super) fn raw(&mut self, count: u32) -> Result<u32, GrannyError> {
        let target = self.target(count)?;
        self.update(target, 1, count)?;
        Ok(target)
    }
}

/// Adaptive frequency model (`0x1000E0C0`).
pub(super) struct Model {
    maximum: usize,
    counts: Vec<u16>,
    symbols: Vec<u32>,
    cumulative: [u16; 16],
    count: usize,
    shift: u32,
    limit: usize,
}

impl Model {
    pub(super) fn new(slots: u32) -> Result<Self, GrannyError> {
        if slots > MAXIMUM_MODEL_SLOTS {
            return Err(error("model slot count too large"));
        }

        let mut model = Self {
            maximum: (slots & 0xFFFF) as usize,
            counts: vec![0; slots as usize + 1],
            symbols: vec![0; slots as usize + 1],
            cumulative: [0; 16],
            count: 0,
            shift: 15,
            limit: 0,
        };
        model.set_shift(slots as usize + 1);
        model.add(0, 3);
        Ok(model)
    }

    /// `0x1000E130`.
    fn set_shift(&mut self, count: usize) {
        if count < 6 {
            self.shift = 15;
            self.limit = 0;
            return;
        }

        let mut best = usize::MAX;
        let mut best_shift = 0;
        for shift in 0..16 {
            let size = 1usize << shift;
            let buckets = count.div_ceil(size).min(16);
            let last = (count - (buckets - 1) * size).max(size);
            if last < best {
                best = last;
                best_shift = shift;
            }
            if size > count {
                break;
            }
        }

        self.shift = best_shift;
        self.limit = ((1usize << best_shift) * 15) & 0xFFFF;
    }

    fn bucket(&self, index: usize) -> usize {
        match index < self.limit {
            true => index >> self.shift,
            false => 15,
        }
    }

    /// `0x1000E1C0`.
    fn add(&mut self, index: usize, increment: i32) {
        for bucket in self.bucket(index)..16 {
            self.cumulative[bucket] = self.cumulative[bucket].wrapping_add(increment as u16);
        }
        self.counts[index] = self.counts[index].wrapping_add(increment as u16);
    }

    /// `0x1000E690`.
    fn rebuild(&mut self, mut sums: [u32; 16]) {
        if self.count != self.maximum && self.counts[0] == 0 {
            self.counts[0] = 2;
            sums[self.bucket(0)] += 2;
        }

        let mut accumulator = 0u32;
        for (cumulative, sum) in self.cumulative.iter_mut().zip(sums) {
            accumulator = accumulator.wrapping_add(sum) & 0xFFFF;
            *cumulative = accumulator as u16;
        }
    }

    /// `0x1000EC30`, run when the total reaches 0x4000.
    fn rescale(&mut self) {
        self.set_shift(self.count + 1);
        let mut sums = [0u32; 16];
        self.counts[0] >>= 1;
        sums[self.bucket(0)] = self.counts[0] as u32;

        let mut maximum_count = 0;
        let mut maximum_index = 0;
        let mut index = 1;

        if self.count >= 1 {
            'outer: loop {
                while self.counts[index] <= 1 {
                    if index >= self.count {
                        self.counts[index] = 0;
                        self.count -= 1;
                        break 'outer;
                    }
                    self.counts[index] = self.counts[self.count];
                    self.counts[self.count] = 0;
                    self.symbols[index] = self.symbols[self.count];
                    self.count -= 1;
                }

                self.counts[index] >>= 1;
                let count = self.counts[index];
                if count > maximum_count {
                    maximum_count = count;
                    maximum_index = index;
                }
                sums[self.bucket(index)] += count as u32;
                index += 1;
                if index > self.count {
                    break;
                }
            }
        }

        if maximum_count != 0 {
            let position = match self.count < self.limit {
                true => (self.count >> self.shift) << self.shift,
                false => self.limit,
            }
            .max(1);

            if maximum_index != position {
                let maximum = self.counts[maximum_index] as u32;
                let other = self.counts[position] as u32;
                self.counts[position] = maximum as u16;
                let bucket = self.bucket(position);
                sums[bucket] = sums[bucket].wrapping_add(maximum.wrapping_sub(other));
                let bucket = self.bucket(maximum_index);
                sums[bucket] = sums[bucket].wrapping_add(other.wrapping_sub(maximum));
                self.counts[maximum_index] = other as u16;
                self.symbols.swap(maximum_index, position);
            }
        }

        self.rebuild(sums);
    }

    /// `0x1000E7F0`: symbol index and its cumulative base for `target`.
    fn find(&mut self, target: u32) -> Result<(usize, u32), GrannyError> {
        let mut bucket = 0;
        while bucket < 15 && target >= self.cumulative[bucket] as u32 {
            bucket += 1;
        }

        let mut base = match bucket {
            0 => 0,
            _ => self.cumulative[bucket - 1] as u32,
        };
        for cumulative in &mut self.cumulative[bucket..] {
            *cumulative = cumulative.wrapping_add(1);
        }

        let mut index = match bucket < 15 {
            true => bucket << self.shift,
            false => self.limit,
        };
        loop {
            let next = *self.counts.get(index).ok_or(error("model symbol out of range"))? as u32 + base;
            if target < next {
                return Ok((index, base));
            }
            base = next;
            index += 1;
        }
    }

    /// `0x1000E6F0` plus the escape handling of its callers: a new symbol is
    /// read with `escape` and stored with `mask`.
    pub(super) fn decode(
        &mut self,
        decoder: &mut Decoder,
        mask: u32,
        escape: impl FnOnce(&mut Decoder) -> Result<u32, GrannyError>,
    ) -> Result<u32, GrannyError> {
        if self.cumulative[15] >= 0x4000 {
            self.rescale();
        }

        let total = self.cumulative[15] as u32;
        let target = decoder.target(total)?;
        let (index, base) = self.find(target)?;
        decoder.update(base, self.counts[index] as u32, total)?;
        self.counts[index] = self.counts[index].wrapping_add(1);

        if index != 0 {
            return Ok(self.symbols[index]);
        }

        if self.count + 1 >= self.counts.len() {
            return Err(error("model overflow"));
        }
        self.count += 1;
        self.add(self.count, 2);
        if self.count == self.maximum {
            let escape_count = self.counts[0] as i32;
            self.add(0, -escape_count);
        }

        let value = escape(decoder)?;
        self.symbols[self.count] = value & mask;
        Ok(value)
    }
}

/// Match lengths for the long length symbols (`0x10033C04`).
fn long_length(symbol: u32) -> Option<usize> {
    match symbol {
        0x3D => Some(128),
        0x3E => Some(192),
        0x3F => Some(256),
        0x40 => Some(512),
        _ => None,
    }
}

/// `0x1001D060`: decompresses one Oodle0 section. `stops` are the two segment
/// ends followed by the expanded size.
pub(super) fn decompress(data: &[u8], stops: [u32; 3]) -> Result<Vec<u8>, GrannyError> {
    if data.len() < 0x28 {
        return Err(error("compressed section too short"));
    }
    if stops[0] > stops[1] || stops[1] > stops[2] {
        return Err(error("compressed section stops out of order"));
    }

    let word = |index: usize| u32::from_le_bytes([data[index * 4], data[index * 4 + 1], data[index * 4 + 2], data[index * 4 + 3]]);
    let mut output = Vec::with_capacity(stops[2] as usize);
    let mut decoder = Decoder::new(data, 0x24)?;

    for (segment, stop) in stops.iter().enumerate() {
        let (header0, header1, header2) = (word(segment * 3), word(segment * 3 + 1), word(segment * 3 + 2));
        let literal_range = header0 & 0x1FF;
        let window = header0 >> 9;
        let low_maximum = window.min(4);

        let mut literals = Model::new(header1 & 0x1FF)?;
        let mut lengths = Vec::with_capacity(65);
        for group in 0..4 {
            let slots = (header2 >> (24 - 8 * group)) & 0xFF;
            for _ in 0..16 {
                lengths.push(Model::new(slots)?);
            }
        }
        lengths.push(Model::new(header2 & 0xFF)?);
        let mut offsets_low = Model::new(low_maximum)?;
        let mut offsets_high = Model::new(header1 >> 9)?;

        let mut position = 0u32;
        let mut previous = 0usize;

        while output.len() < *stop as usize {
            let length_symbol = lengths[previous].decode(&mut decoder, u32::MAX, |decoder| decoder.raw(0x41))?;
            previous = length_symbol as usize;
            if previous >= lengths.len() {
                return Err(error("match length symbol out of range"));
            }

            if length_symbol == 0 {
                let literal = literals.decode(&mut decoder, u32::MAX, |decoder| decoder.raw(literal_range))?;
                output.push(literal as u8);
                position = position.wrapping_add(1);
                continue;
            }

            let length = match length_symbol < 0x3D {
                true => length_symbol as usize + 1,
                false => long_length(length_symbol).ok_or(error("match length symbol out of range"))?,
            };
            let low = offsets_low.decode(&mut decoder, u32::MAX, |decoder| decoder.raw(low_maximum))? as usize + 1;
            let high_range = (window.min(position) >> 2) + 1;
            let high = offsets_high.decode(&mut decoder, u32::MAX, |decoder| decoder.raw(high_range))? as usize;
            position = position.wrapping_add(length as u32);

            let source = output
                .len()
                .checked_sub(high * 4 + low)
                .ok_or(error("match offset before the start of the section"))?;
            for index in 0..length {
                let byte = output[source + index];
                output.push(byte);
            }
        }
    }

    match output.len() >= stops[2] as usize {
        true => {
            output.truncate(stops[2] as usize);
            Ok(output)
        }
        false => Err(error("compressed section ended early")),
    }
}
