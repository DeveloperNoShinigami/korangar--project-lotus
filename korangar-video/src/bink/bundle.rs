//! Bit reader, Huffman trees and value bundles of a Bink 1 (`BIKi`) plane, as
//! binkw32.dll 1.100r reads them (addresses are binkw32.dll virtual addresses).

use super::BinkTables;

/// LSB-first reader over 32-bit little-endian words (the DLL keeps a 32-bit
/// cache and loads the next word only when bits of it are consumed).
pub(super) struct BitReader<'a> {
    data: &'a [u8],
    start: usize,
    pos: usize,
    /// Byte offset (from `start`) at which the DLL stops decoding blocks: the
    /// packet end plus one word (0x100118D0 adds 4 to the end pointer).
    limit: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8], start: usize) -> Self {
        let limit = (data.len() + 4).saturating_sub(start);
        Self { data, start, pos: 0, limit }
    }

    fn bit(&self, index: usize) -> u32 {
        let byte = self.start.checked_add(index >> 3).and_then(|i| self.data.get(i)).copied().unwrap_or(0);
        u32::from((byte >> (index & 7)) & 1)
    }

    pub fn peek(&self, count: u32) -> u32 {
        (0..count as usize).fold(0, |value, i| value | (self.bit(self.pos + i) << i))
    }

    pub fn skip(&mut self, count: u32) {
        self.pos += count as usize;
    }

    pub fn read(&mut self, count: u32) -> u32 {
        let value = self.peek(count);
        self.skip(count);
        value
    }

    pub fn read_bit(&mut self) -> bool {
        self.read(1) != 0
    }

    /// Byte offset of the next word the DLL would load (its plane end pointer).
    pub fn next_word_offset(&self) -> usize {
        self.pos.div_ceil(32) * 4
    }

    /// The DLL's check before a block (0x1000FB5C): no block is decoded once
    /// the next word pointer reaches the end of the data.
    pub fn at_end(&self) -> bool {
        self.next_word_offset() >= self.limit
    }

    /// The bundle readers refuse to load a word at or past the data end
    /// (e.g. 0x1000E386); `needed` bits must fit in the cached word otherwise.
    pub fn can_refill(&self, needed: u32) -> bool {
        let cached = self.next_word_offset() * 8 - self.pos;
        cached >= needed as usize || self.next_word_offset() < self.limit
    }
}

/// One of the 16 static Huffman trees with a symbol order read from the
/// stream (0x1000DBB0).
#[derive(Clone, Copy)]
pub(super) struct Tree {
    table: usize,
    symbols: [u8; 16],
}

/// Table 0 with identity order (what a tree index of 0 reads).
impl Default for Tree {
    fn default() -> Self {
        Self {
            table: 0,
            symbols: std::array::from_fn(|i| i as u8),
        }
    }
}

impl Tree {
    pub fn read(reader: &mut BitReader) -> Self {
        let table = reader.read(4) as usize;
        let mut symbols = [0u8; 16];

        if table == 0 {
            symbols.iter_mut().enumerate().for_each(|(i, s)| *s = i as u8);
        } else if reader.read_bit() {
            // Explicit list: 3-bit count - 1, then 4-bit symbols, then every
            // unused symbol in ascending order.
            let count = reader.read(3) as usize + 1;
            let mut used = [false; 16];
            for symbol in symbols.iter_mut().take(count) {
                *symbol = reader.read(4) as u8;
                used[*symbol as usize] = true;
            }
            let mut next = count;
            for (value, _) in used.iter().enumerate().filter(|(_, used)| !**used) {
                if next >= 16 {
                    break;
                }
                symbols[next] = value as u8;
                next += 1;
            }
        } else {
            // Shuffle: swap bits per pair, then `depth` merge passes (0x1000DB30:
            // a set bit takes the next symbol from the second list).
            let depth = reader.read(2);
            let mut list = [0u8; 16];
            for i in (0..16).step_by(2) {
                let swap = reader.read_bit();
                list[i] = i as u8 + u8::from(swap);
                list[i + 1] = i as u8 + u8::from(!swap);
            }
            let mut size = 2;
            for _ in 0..depth {
                let mut merged = [0u8; 16];
                for start in (0..16).step_by(size * 2) {
                    let (mut a, mut b) = (start, start + size);
                    let (a_end, b_end) = (start + size, start + size * 2);
                    let mut out = start;
                    while a < a_end && b < b_end {
                        if reader.read_bit() {
                            merged[out] = list[b];
                            b += 1;
                        } else {
                            merged[out] = list[a];
                            a += 1;
                        }
                        out += 1;
                    }
                    for value in list[a..a_end].iter().chain(&list[b..b_end]) {
                        merged[out] = *value;
                        out += 1;
                    }
                }
                list = merged;
                size *= 2;
            }
            symbols = list;
        }

        Self { table, symbols }
    }

    fn lookup_bits(&self, tables: &BinkTables) -> u32 {
        u32::from(tables.huffman_lookup_bits[self.table])
    }

    pub fn decode(&self, reader: &mut BitReader, tables: &BinkTables) -> u8 {
        let bits = self.lookup_bits(tables);
        let entry = tables.huffman_lookup[self.table].get(reader.peek(bits) as usize).copied().unwrap_or(0);
        reader.skip(u32::from(entry >> 4));
        self.symbols[usize::from(entry & 15)]
    }

    /// Decode with the refill check of the bundle readers.
    pub fn decode_checked(&self, reader: &mut BitReader, tables: &BinkTables) -> Option<u8> {
        reader.can_refill(self.lookup_bits(tables)).then(|| self.decode(reader, tables))
    }
}

/// Number of bits of a bundle's count field: `bsr(x + 0x1FF) + 1` (0x1000F600..).
pub(super) fn count_bits(x: usize) -> u32 {
    usize::BITS - (x + 0x1FF).leading_zeros()
}

/// A byte bundle. `read == end` means "exhausted, read a new chunk on the next
/// row"; the DLL marks a broken bundle with `read = 4, end = 0` (never re-read
/// in this plane, consumers fall back to index 4).
#[derive(Default)]
pub(super) struct Bundle {
    pub tree: Tree,
    pub buffer: Vec<u8>,
    pub read: usize,
    pub end: usize,
    count_bits: u32,
    max: usize,
}

impl Bundle {
    /// Limits for the current plane; the buffer persists across planes and frames like the DLL's.
    pub fn set_limits(&mut self, max: usize, count_x: usize) {
        self.max = max;
        self.count_bits = count_bits(count_x);
        // Slack for consumers that read up to 64 values without a bounds check (raw blocks).
        if self.buffer.len() < max + 128 {
            self.buffer.resize(max + 128, 0);
        }
    }

    pub fn reset(&mut self) {
        self.read = 0;
        self.end = 0;
    }

    fn kill(&mut self) {
        self.read = 4;
        self.end = 0;
    }

    pub fn get(&self, index: usize) -> u8 {
        self.buffer.get(index).copied().unwrap_or(0)
    }

    /// Next value; consumers that do not check the end read stale data, like the DLL.
    pub fn next(&mut self) -> u8 {
        let value = self.get(self.read);
        self.read += 1;
        value
    }

    /// The "reset when exhausted" check most block types do once (e.g. 0x10011219).
    pub fn rewind_if_exhausted(&mut self) {
        if self.read >= self.end {
            self.read = 4;
        }
    }

    /// Reads the count field; `None` (and a dead bundle) for 0 or too large.
    fn begin(&mut self, reader: &mut BitReader) -> Option<usize> {
        let count = reader.read(self.count_bits) as usize;
        if count == 0 || count > self.max {
            self.kill();
            return None;
        }
        self.read = 0;
        self.end = count;
        Some(count)
    }

    fn fill(&mut self, from: usize, count: usize, value: u8) {
        let end = (from + count).min(self.buffer.len());
        self.buffer[from.min(end)..end].fill(value);
    }

    fn store(&mut self, index: usize, value: u8) {
        if let Some(slot) = self.buffer.get_mut(index) {
            *slot = value;
        }
    }

    /// Block and sub-block types with run-length symbols 12..15 (0x1000E270).
    pub fn read_block_types(&mut self, reader: &mut BitReader, tables: &BinkTables) {
        if self.read != self.end {
            return;
        }
        let Some(count) = self.begin(reader) else { return };
        if reader.read_bit() {
            let value = reader.read(4) as u8;
            self.fill(0, count, value);
            return;
        }
        let (mut out, mut last) = (0, 0u8);
        while out < count {
            let Some(symbol) = self.tree.decode_checked(reader, tables) else {
                self.kill();
                return;
            };
            if symbol < 12 {
                self.store(out, symbol);
                last = symbol;
                out += 1;
            } else {
                let run = usize::from(tables.rle_lengths[usize::from(symbol - 12)]);
                if run > count - out {
                    return;
                }
                self.fill(out, run, last);
                out += run;
            }
        }
    }

    /// Plain 4-bit symbols, e.g. run lengths (0x1000EA10).
    pub fn read_symbols(&mut self, reader: &mut BitReader, tables: &BinkTables) {
        if self.read != self.end {
            return;
        }
        let Some(count) = self.begin(reader) else { return };
        if reader.read_bit() {
            let value = reader.read(4) as u8;
            self.fill(0, count, value);
            return;
        }
        for out in 0..count {
            let Some(symbol) = self.tree.decode_checked(reader, tables) else {
                self.kill();
                return;
            };
            self.store(out, symbol);
        }
    }

    /// Colours: high nibble from one of 16 trees chosen by the previous high
    /// nibble, low nibble from the bundle tree (0x1000E770, used for `BIKi`).
    pub fn read_colors(&mut self, reader: &mut BitReader, tables: &BinkTables, high_trees: &[Tree; 16], last_high: &mut u8) {
        if self.read != self.end {
            return;
        }
        let Some(count) = self.begin(reader) else { return };
        let repeat = reader.read_bit();
        let values = if repeat { 1 } else { count };
        for out in 0..values {
            let Some(high) = high_trees[usize::from(*last_high & 15)].decode_checked(reader, tables) else {
                self.kill();
                return;
            };
            *last_high = high;
            let low = self.tree.decode(reader, tables);
            self.store(out, (high << 4) | low);
        }
        if repeat {
            let value = self.get(0);
            self.fill(0, count, value);
        }
    }

    /// Pattern bytes: low nibble then high nibble (0x1000EC30, no fill flag).
    pub fn read_patterns(&mut self, reader: &mut BitReader, tables: &BinkTables) {
        if self.read != self.end {
            return;
        }
        let Some(count) = self.begin(reader) else { return };
        for out in 0..count {
            let Some(low) = self.tree.decode_checked(reader, tables) else {
                self.kill();
                return;
            };
            let high = self.tree.decode(reader, tables);
            self.store(out, (high << 4) | low);
        }
    }

    /// Signed motion offsets: magnitude symbol, then a sign bit when non-zero (0x1000EE20).
    pub fn read_motion(&mut self, reader: &mut BitReader, tables: &BinkTables) {
        if self.read != self.end {
            return;
        }
        let Some(count) = self.begin(reader) else { return };
        let signed = |reader: &mut BitReader, value: u8| match value != 0 && reader.read_bit() {
            true => value.wrapping_neg(),
            false => value,
        };
        if reader.read_bit() {
            let value = reader.read(4) as u8;
            let value = signed(reader, value);
            self.fill(0, count, value);
            return;
        }
        for out in 0..count {
            let Some(symbol) = self.tree.decode_checked(reader, tables) else {
                self.kill();
                return;
            };
            let value = signed(reader, symbol);
            self.store(out, value);
        }
    }
}

/// 16-bit DC bundle (0x1000F080): first value with `start_bits`, then groups
/// of up to 8 deltas with a 4-bit width.
pub(super) struct DcBundle {
    pub buffer: Vec<u16>,
    pub read: usize,
    pub end: usize,
    count_bits: u32,
    max: usize,
    signed: bool,
}

impl DcBundle {
    pub fn new(signed: bool) -> Self {
        Self {
            buffer: Vec::new(),
            read: 0,
            end: 0,
            count_bits: 0,
            max: 0,
            signed,
        }
    }

    pub fn set_limits(&mut self, max_bytes: usize, count_x: usize) {
        self.max = max_bytes / 2;
        self.count_bits = count_bits(count_x);
        if self.buffer.len() < self.max + 8 {
            self.buffer.resize(self.max + 8, 0);
        }
    }

    pub fn reset(&mut self) {
        self.read = 0;
        self.end = 0;
    }

    fn kill(&mut self) {
        // 0x1000F391: read = start + 4 bytes = element 2.
        self.read = 2;
        self.end = 0;
    }

    /// Next DC with the consumers' "start + 4 bytes when exhausted" fallback (e.g. 0x10011162).
    pub fn next(&mut self) -> i16 {
        if self.read >= self.end {
            self.read = 2;
        }
        let value = self.buffer.get(self.read).copied().unwrap_or(0) as i16;
        self.read += 1;
        value
    }

    fn store(&mut self, index: usize, value: u32) {
        if let Some(slot) = self.buffer.get_mut(index) {
            *slot = value as u16;
        }
    }

    pub fn read_values(&mut self, reader: &mut BitReader) {
        if self.read != self.end {
            return;
        }
        let count = reader.read(self.count_bits) as usize;
        if count == 0 || count > self.max {
            self.kill();
            return;
        }
        let mut value = if self.signed {
            let magnitude = reader.read(10);
            match magnitude != 0 && reader.read_bit() {
                true => magnitude.wrapping_neg(),
                false => magnitude,
            }
        } else {
            reader.read(11)
        };
        self.store(0, value);
        self.read = 0;
        self.end = count;

        let mut out = 1;
        while out < count {
            let group = (count - out).min(8);
            if !reader.can_refill(4) {
                self.kill();
                return;
            }
            let width = reader.read(4);
            for _ in 0..group {
                if width != 0 {
                    let delta = reader.read(width);
                    let delta = match delta != 0 && reader.read_bit() {
                        true => delta.wrapping_neg(),
                        false => delta,
                    };
                    value = value.wrapping_add(delta);
                }
                self.store(out, value);
                out += 1;
            }
        }
    }
}
