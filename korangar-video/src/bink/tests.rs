use super::bundle::{BitReader, Bundle, DcBundle, Tree};
use super::*;

const TABLES_RON: &str = include_str!("../../../korangar/archive/data/korangar/exe/bink_video.ron");

fn tables() -> BinkTables {
    ron::from_str(TABLES_RON).expect("bink_video.ron parses")
}

/// LSB-first bit writer for building test streams.
#[derive(Default)]
struct Stream {
    bits: Vec<u8>,
}

impl Stream {
    fn put(&mut self, value: u32, count: u32) -> &mut Self {
        for i in 0..count {
            self.bits.push(((value >> i) & 1) as u8);
        }
        self
    }

    fn bit(&mut self, value: bool) -> &mut Self {
        self.put(u32::from(value), 1)
    }

    fn len(&self) -> usize {
        self.bits.len()
    }

    /// Bytes padded to whole 32-bit words.
    fn bytes(&self) -> Vec<u8> {
        let mut data = vec![0u8; self.bits.len().div_ceil(32) * 4];
        for (i, bit) in self.bits.iter().enumerate() {
            data[i / 8] |= bit << (i % 8);
        }
        data
    }

    /// 23 identity trees (table 0, 4-bit symbols) in plane order.
    fn identity_trees(&mut self) -> &mut Self {
        for _ in 0..23 {
            self.put(0, 4);
        }
        self
    }
}

/// Row bundles of a plane of `width` pixels. `None` writes nothing (the bundle
/// still holds values or is dead, so the decoder does not read it); an empty
/// list writes a zero count (the bundle dies for the plane).
#[derive(Default, Clone)]
struct Row {
    block_types: Option<Vec<u8>>,
    sub_block_types: Option<Vec<u8>>,
    colors: Option<Vec<u8>>,
    patterns: Option<Vec<u8>>,
    x_offsets: Option<Vec<i8>>,
    y_offsets: Option<Vec<i8>>,
    intra_dc: Option<Vec<u16>>,
    inter_dc: Option<Vec<i16>>,
    runs: Option<Vec<u8>>,
}

impl Row {
    /// First row of a plane: every bundle is read, unused ones get a zero count.
    fn first(block_types: &[u8]) -> Self {
        Self {
            block_types: Some(block_types.to_vec()),
            sub_block_types: Some(Vec::new()),
            colors: Some(Vec::new()),
            patterns: Some(Vec::new()),
            x_offsets: Some(Vec::new()),
            y_offsets: Some(Vec::new()),
            intra_dc: Some(Vec::new()),
            inter_dc: Some(Vec::new()),
            runs: Some(Vec::new()),
        }
    }

    /// A later row: only the block types are re-read, every other bundle is set by the caller.
    fn next(block_types: &[u8]) -> Self {
        Self {
            block_types: Some(block_types.to_vec()),
            ..Self::default()
        }
    }
}

fn write_symbols(s: &mut Stream, bits: u32, values: &Option<Vec<u8>>) {
    let Some(values) = values else { return };
    s.put(values.len() as u32, bits);
    if !values.is_empty() {
        s.bit(false);
        for v in values {
            s.put(u32::from(*v), 4);
        }
    }
}

fn write_row(s: &mut Stream, width: usize, row: &Row) {
    let bw = width >> 3;
    write_symbols(s, bundle::count_bits(bw), &row.block_types);
    write_symbols(s, bundle::count_bits(width >> 4), &row.sub_block_types);
    if let Some(colors) = &row.colors {
        s.put(colors.len() as u32, bundle::count_bits(bw * 64));
        if !colors.is_empty() {
            s.bit(false);
            for c in colors {
                s.put(u32::from(c >> 4), 4).put(u32::from(c & 15), 4);
            }
        }
    }
    if let Some(patterns) = &row.patterns {
        s.put(patterns.len() as u32, bundle::count_bits(bw * 8));
        for p in patterns {
            s.put(u32::from(p & 15), 4).put(u32::from(p >> 4), 4);
        }
    }
    for offsets in [&row.x_offsets, &row.y_offsets].into_iter().flatten() {
        s.put(offsets.len() as u32, bundle::count_bits(bw));
        if !offsets.is_empty() {
            s.bit(false);
            for o in offsets {
                s.put(u32::from(o.unsigned_abs()), 4);
                if *o != 0 {
                    s.bit(*o < 0);
                }
            }
        }
    }
    // DC bundles: first value, then groups of 8 deltas with a 4-bit width (11 = room for any delta).
    if let Some(intra) = &row.intra_dc {
        s.put(intra.len() as u32, bundle::count_bits(bw));
        if let Some((first, rest)) = intra.split_first() {
            s.put(u32::from(*first), 11);
            write_deltas(s, i32::from(*first), &rest.iter().map(|v| i32::from(*v)).collect::<Vec<_>>());
        }
    }
    if let Some(inter) = &row.inter_dc {
        s.put(inter.len() as u32, bundle::count_bits(bw));
        if let Some((first, rest)) = inter.split_first() {
            s.put(u32::from(first.unsigned_abs()), 10);
            if *first != 0 {
                s.bit(*first < 0);
            }
            write_deltas(s, i32::from(*first), &rest.iter().map(|v| i32::from(*v)).collect::<Vec<_>>());
        }
    }
    write_symbols(s, bundle::count_bits(bw * 48), &row.runs);
}

fn write_deltas(s: &mut Stream, mut previous: i32, values: &[i32]) {
    for group in values.chunks(8) {
        s.put(11, 4);
        for v in group {
            let delta = v - previous;
            s.put(delta.unsigned_abs(), 11);
            if delta != 0 {
                s.bit(delta < 0);
            }
            previous = *v;
        }
    }
}

/// Decodes one plane from `s`; returns the plane and the stream end offset.
fn decode(width: usize, height: usize, s: &Stream, previous: Option<&[u8]>) -> (Plane, usize, PlaneStats) {
    let tables = tables();
    let mut plane = Plane::new(width, height);
    if let Some(previous) = previous {
        let length = previous.len().min(plane.previous.len());
        plane.previous[..length].copy_from_slice(&previous[..length]);
    }
    let mut state = PlaneState::new(width);
    let data = s.bytes();
    let mut reader = BitReader::new(&data, 0);
    let stats = state.decode_plane(&tables, &mut plane, &mut reader);
    (plane, reader.next_word_offset(), stats)
}

fn pixel(plane: &Plane, x: usize, y: usize) -> u8 {
    plane.current[y * plane.stride + x]
}

fn block(plane: &Plane, bx: usize, by: usize) -> Vec<u8> {
    (0..64).map(|i| pixel(plane, bx + (i & 7), by + (i >> 3))).collect()
}

#[test]
fn tables_match_the_dll() {
    let tables = tables();
    tables.validate().unwrap();
    assert_eq!(tables.huffman_lookup_bits, [4, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 7, 7, 7]);
    assert_eq!(tables.huffman_lookup.iter().map(Vec::len).sum::<usize>(), 0x3D0);
    assert_eq!(tables.rle_lengths, [4, 8, 12, 32]);
    // Integer coefficients the DLL derives at 0x10011CB0 from the f32 matrix at 0x1001B928.
    assert_eq!(ColorCoefficients::from_matrix(&tables.color_matrix), ColorCoefficients {
        y: 4768,
        cr_r: 6536,
        cr_g: -3332,
        cb_g: -1603,
        cb_b: 8265,
        offset_r: -1790,
        offset_g: 1089,
        offset_b: -2224,
    });
}

#[test]
fn tree_symbol_orders() {
    let tables = tables();
    // Table 1 has a 5-bit lookup; the one-bit code `0` is symbol index 0, so decoding zeros returns `symbols[0]`.
    let first_symbol = |s: &mut Stream| {
        s.put(0, 8);
        let data = s.bytes();
        let mut reader = BitReader::new(&data, 0);
        let tree = Tree::read(&mut reader);
        tree.decode(&mut reader, &tables)
    };

    // Table 0: identity 4-bit symbols, nothing else read.
    let mut s = Stream::default();
    s.put(0, 4).put(13, 4);
    let data = s.bytes();
    let mut reader = BitReader::new(&data, 0);
    let tree = Tree::read(&mut reader);
    assert_eq!(tree.decode(&mut reader, &tables), 13);
    assert_eq!(reader.next_word_offset(), 4);

    // Explicit: 2 symbols (count - 1 = 1): 9, 3, then the unused ones ascending.
    let mut s = Stream::default();
    s.put(1, 4).bit(true).put(1, 3).put(9, 4).put(3, 4);
    assert_eq!(first_symbol(&mut s), 9);

    // Shuffle depth 0: first pair swapped.
    let mut s = Stream::default();
    s.put(1, 4).bit(false).put(0, 2).bit(true).put(0, 7);
    assert_eq!(first_symbol(&mut s), 1);

    // Shuffle depth 1: merge of [0,1] and [2,3]; a set bit takes from the second list (0x1000DB30) -> 2, 3, 0, 1.
    let mut s = Stream::default();
    s.put(1, 4).bit(false).put(1, 2).put(0, 8).bit(true).bit(true);
    assert_eq!(first_symbol(&mut s), 2);
}
#[test]
fn block_type_bundle_run_lengths() {
    let tables = tables();
    let mut bundle = Bundle::default();
    bundle.set_limits(bundle_max(4), 4);
    bundle.tree = Tree::default();
    let mut s = Stream::default();
    // count 9: symbol 5, then symbol 12 (run of 4 x 5), then symbol 7, then 13 would need 8 > 3 left: stop.
    s.put(9, bundle::count_bits(4)).bit(false).put(5, 4).put(12, 4).put(7, 4).put(13, 4);
    let data = s.bytes();
    let mut reader = BitReader::new(&data, 0);
    bundle.read_block_types(&mut reader, &tables);
    assert_eq!(&bundle.buffer[..6], &[5, 5, 5, 5, 5, 7]);
    assert_eq!((bundle.read, bundle.end), (0, 9));

    // Not re-read while values are left.
    let before = reader.next_word_offset();
    bundle.read_block_types(&mut reader, &tables);
    assert_eq!(reader.next_word_offset(), before);

    // Zero count kills the bundle for the plane (read 4, end 0).
    let mut bundle = Bundle::default();
    bundle.set_limits(bundle_max(4), 4);
    let mut s = Stream::default();
    s.put(0, bundle::count_bits(4));
    let data = s.bytes();
    let mut reader = BitReader::new(&data, 0);
    bundle.read_block_types(&mut reader, &tables);
    assert_eq!((bundle.read, bundle.end), (4, 0));
}

#[test]
fn symbol_color_pattern_and_motion_bundles() {
    let tables = tables();
    let bits = bundle::count_bits(64);

    let mut runs = Bundle::default();
    runs.set_limits(bundle_max(64), 64);
    let mut s = Stream::default();
    s.put(3, bits).bit(true).put(11, 4);
    let data = s.bytes();
    runs.read_symbols(&mut BitReader::new(&data, 0), &tables);
    assert_eq!(&runs.buffer[..3], &[11, 11, 11]);

    // Colours: high nibble tree is chosen by the previous high nibble; repeat flag fills one value.
    let mut colors = Bundle::default();
    colors.set_limits(bundle_max(64), 64);
    let mut high = [Tree::default(); 16];
    // The tree used after a high nibble of 3: table 1, explicit order starting with 9 (code `0`).
    let mut ts = Stream::default();
    ts.put(1, 4).bit(true).put(0, 3).put(9, 4);
    high[3] = Tree::read(&mut BitReader::new(&ts.bytes(), 0));
    let mut last = 0;
    let mut s = Stream::default();
    s.put(2, bits).bit(false).put(3, 4).put(4, 4).put(0, 1).put(1, 4);
    let data = s.bytes();
    colors.read_colors(&mut BitReader::new(&data, 0), &tables, &high, &mut last);
    assert_eq!(&colors.buffer[..2], &[0x34, 0x91]);
    assert_eq!(last, 9);

    let mut colors = Bundle::default();
    colors.set_limits(bundle_max(64), 64);
    let mut last = 0;
    let mut s = Stream::default();
    s.put(3, bits).bit(true).put(0xA, 4).put(0x5, 4);
    let data = s.bytes();
    colors.read_colors(&mut BitReader::new(&data, 0), &tables, &high, &mut last);
    assert_eq!(&colors.buffer[..3], &[0xA5, 0xA5, 0xA5]);

    // Patterns: low nibble first, no fill flag.
    let mut patterns = Bundle::default();
    patterns.set_limits(bundle_max(64), 64);
    let mut s = Stream::default();
    s.put(1, bits).put(0x3, 4).put(0xC, 4);
    let data = s.bytes();
    patterns.read_patterns(&mut BitReader::new(&data, 0), &tables);
    assert_eq!(patterns.buffer[0], 0xC3);

    // Motion: sign bit only after a non-zero magnitude; fill variant is signed too.
    let mut motion = Bundle::default();
    motion.set_limits(bundle_max(64), 64);
    let mut s = Stream::default();
    s.put(3, bits).bit(false).put(5, 4).bit(true).put(0, 4).put(2, 4).bit(false);
    let data = s.bytes();
    motion.read_motion(&mut BitReader::new(&data, 0), &tables);
    assert_eq!(&motion.buffer[..3], &[(-5i8) as u8, 0, 2]);

    let mut motion = Bundle::default();
    motion.set_limits(bundle_max(64), 64);
    let mut s = Stream::default();
    s.put(2, bits).bit(true).put(7, 4).bit(true);
    let data = s.bytes();
    motion.read_motion(&mut BitReader::new(&data, 0), &tables);
    assert_eq!(&motion.buffer[..2], &[(-7i8) as u8, (-7i8) as u8]);
}

#[test]
fn dc_bundles() {
    let bits = bundle::count_bits(8);
    let mut intra = DcBundle::new(false);
    intra.set_limits(0x410, 8);
    let mut s = Stream::default();
    // 10 values: 1000, then +3, -2, then a width-0 group repeating the last value.
    s.put(10, bits).put(1000, 11);
    s.put(2, 4).put(3, 2).bit(false).put(2, 2).bit(true);
    for _ in 0..6 {
        s.put(0, 2);
    }
    s.put(0, 4);
    let data = s.bytes();
    intra.read_values(&mut BitReader::new(&data, 0));
    assert_eq!(&intra.buffer[..10], &[1000, 1003, 1001, 1001, 1001, 1001, 1001, 1001, 1001, 1001]);

    let mut inter = DcBundle::new(true);
    inter.set_limits(0x410, 8);
    let mut s = Stream::default();
    s.put(1, bits).put(37, 10).bit(true);
    let data = s.bytes();
    inter.read_values(&mut BitReader::new(&data, 0));
    assert_eq!(inter.next(), -37);
}


fn single_block(width: usize, row: Row, extra: impl FnOnce(&mut Stream)) -> Stream {
    let mut s = Stream::default();
    s.identity_trees();
    write_row(&mut s, width, &row);
    extra(&mut s);
    s
}

fn gradient(size: usize) -> Vec<u8> {
    (0..size * (size + 16)).map(|i| (i * 7 % 251) as u8).collect()
}

#[test]
fn block_skip_copies_previous() {
    let previous = gradient(8);
    let s = single_block(8, Row::first(&[0]), |_| {});
    let (plane, end, stats) = decode(8, 8, &s, Some(&previous));
    assert_eq!(block(&plane, 0, 0), previous[..64].to_vec());
    assert_eq!(stats.skipped, 1);
    assert_eq!(end, s.len().div_ceil(32) * 4);
}

#[test]
fn block_scaled_fill_raw_and_odd_row_skip() {
    // 16x16 plane: row 0 has one scaled block (fill), row 1 has the same scaled type, which only advances.
    let mut row = Row::first(&[1]);
    row.sub_block_types = Some(vec![6]);
    row.colors = Some(vec![0x42]);
    let mut s = Stream::default();
    s.identity_trees();
    write_row(&mut s, 16, &row);
    // Row 1 (odd block row): block types, sub-block types and colours are exhausted and read again (zero counts
    // kill the last two); the dead bundles are not read. The scaled block only advances.
    let mut next = Row::next(&[1]);
    next.sub_block_types = Some(Vec::new());
    next.colors = Some(Vec::new());
    write_row(&mut s, 16, &next);
    let (plane, end, _) = decode(16, 16, &s, None);
    assert!((0..256).all(|i| pixel(&plane, i & 15, i >> 4) == 0x42));
    assert_eq!(end, s.len().div_ceil(32) * 4);

    let mut row = Row::first(&[1]);
    row.sub_block_types = Some(vec![9]);
    row.colors = Some((0..64).map(|i| i as u8).collect());
    let mut s = Stream::default();
    s.identity_trees();
    write_row(&mut s, 16, &row);
    write_row(&mut s, 16, &next);
    let (plane, end, _) = decode(16, 16, &s, None);
    assert_eq!(end, s.len().div_ceil(32) * 4);
    assert_eq!(pixel(&plane, 0, 0), 0);
    assert_eq!(pixel(&plane, 1, 1), 0);
    assert_eq!(pixel(&plane, 2, 0), 1);
    assert_eq!(pixel(&plane, 15, 15), 63);
}

#[test]
fn block_motion_with_bounds() {
    let previous = gradient(16);
    // 16x8 plane: block 0 = motion (+8, 0), block 1 = motion out of bounds (+8 again -> skipped, keeps 0).
    let mut row = Row::first(&[2, 2]);
    row.x_offsets = Some(vec![8, 8]);
    row.y_offsets = Some(vec![0, 0]);
    let s = single_block(16, row, |_| {});
    let (plane, _, _) = decode(16, 8, &s, Some(&previous));
    let expected: Vec<u8> = (0..64).map(|i| previous[(i >> 3) * 16 + 8 + (i & 7)]).collect();
    assert_eq!(block(&plane, 0, 0), expected);
    assert_eq!(block(&plane, 8, 0), vec![0; 64]);
}

#[test]
fn motion_bounds_use_the_buffer_height() {
    // An 8x12 plane has a 16-row buffer (0x10003BCF): a reference 8 rows down passes the linear bounds check
    // ((16 - 8) * 8), with the unrounded height it would be skipped.
    let previous = gradient(8);
    let mut row = Row::first(&[2]);
    row.x_offsets = Some(vec![0]);
    row.y_offsets = Some(vec![8]);
    let s = single_block(8, row, |_| {});
    let (plane, _, _) = decode(8, 12, &s, Some(&previous));
    assert_eq!(block(&plane, 0, 0), previous[64..128].to_vec());
}

#[test]
fn block_run_fills_in_pattern_order() {
    let tables = tables();
    let mut row = Row::first(&[3]);
    // Runs of 16 + 16 + 16 + 15 leave one position: the loop ends and index 63 takes one more colour.
    row.runs = Some(vec![15, 15, 15, 14]);
    row.colors = Some(vec![9, 9, 9, 9, 1]);
    let s = single_block(8, row, |s| {
        s.put(0, 4).put(0b1111, 4); // order 0, every run uses one colour
    });
    let (plane, end, _) = decode(8, 8, &s, None);
    assert_eq!(end, s.len().div_ceil(32) * 4);
    let order = tables.run_patterns[0];
    for (i, position) in order.iter().enumerate() {
        let expected = if i < 63 { 9 } else { 1 };
        assert_eq!(pixel(&plane, usize::from(position & 7), usize::from(position >> 3)), expected, "run entry {i}");
    }
}
#[test]
fn block_residue_adds_to_reference() {
    let previous = vec![100u8; 16 * 32];
    let mut row = Row::first(&[4]);
    row.x_offsets = Some(vec![0]);
    row.y_offsets = Some(vec![0]);
    let s = single_block(8, row, |s| {
        // masks 0 (one mask allowed), passes - 1 = 2 (mask 4); skip 4/24/44, entry (0,2) set, coef 0 new, sign 1 -> -4.
        s.put(0, 7).put(2, 3).put(0, 3).bit(true).bit(false).bit(true);
    });
    let (plane, _, _) = decode(8, 8, &s, Some(&previous));
    assert_eq!(pixel(&plane, 0, 0), 96);
    assert_eq!(pixel(&plane, 1, 0), 100);
}

#[test]
fn block_intra_and_inter_dc_only() {
    let tables = tables();
    let mut row = Row::first(&[5]);
    row.intra_dc = Some(vec![700]);
    let s = single_block(8, row, |s| {
        s.put(0, 4).put(3, 4); // no coefficient passes, quantiser 3
    });
    let (plane, _, _) = decode(8, 8, &s, None);
    let mut dct_block = [0i16; 64];
    dct_block[0] = 700;
    let expected = dct::idct(&dct_block, &tables.intra_quant[3]);
    assert_eq!(block(&plane, 0, 0), expected.iter().map(|v| *v as u8).collect::<Vec<_>>());

    let previous = vec![50u8; 16 * 32];
    let mut row = Row::first(&[7]);
    row.x_offsets = Some(vec![0]);
    row.y_offsets = Some(vec![0]);
    row.inter_dc = Some(vec![-300]);
    let s = single_block(8, row, |s| {
        s.put(0, 4).put(1, 4);
    });
    let (plane, _, _) = decode(8, 8, &s, Some(&previous));
    let mut dct_block = [0i16; 64];
    dct_block[0] = -300;
    let expected = dct::idct(&dct_block, &tables.inter_quant[1]);
    assert_eq!(pixel(&plane, 3, 3), 50u8.wrapping_add(expected[27] as u8));
}

#[test]
fn block_fill_pattern_and_raw() {
    let mut row = Row::first(&[6, 8, 9]);
    row.colors = Some([vec![0x11, 0x20, 0x30], (0..64).collect()].concat());
    row.patterns = Some(vec![0b0000_0001, 0x80, 0, 0, 0, 0, 0, 0xFF]);
    let s = single_block(24, row, |_| {});
    let (plane, _, _) = decode(24, 8, &s, None);
    assert_eq!(block(&plane, 0, 0), vec![0x11; 64]);
    assert_eq!(pixel(&plane, 8, 0), 0x30);
    assert_eq!(pixel(&plane, 9, 0), 0x20);
    assert_eq!(pixel(&plane, 15, 1), 0x30);
    assert_eq!(pixel(&plane, 12, 7), 0x30);
    assert_eq!(pixel(&plane, 12, 3), 0x20);
    assert_eq!(block(&plane, 16, 0), (0..64).collect::<Vec<u8>>());
}

/// A small valid BIKi file: `frames` copies of one 16x16 frame (fill blocks).
fn synthetic_file(frames: u32) -> Vec<u8> {
    // Square planes of fill blocks; after row 0 only the block types and colours are read again.
    let plane = |width: usize, color: u8| {
        let blocks = width / 8;
        let mut row = Row::first(&vec![6; blocks]);
        row.colors = Some(vec![color; blocks]);
        let mut s = Stream::default();
        s.identity_trees();
        write_row(&mut s, width, &row);
        let mut next = Row::next(&vec![6; blocks]);
        next.colors = Some(vec![color; blocks]);
        for _ in 1..blocks {
            write_row(&mut s, width, &next);
        }
        s.bytes()
    };
    let luma = plane(16, 0x80);
    let cr = plane(8, 0x60);
    let cb = plane(8, 0xA0);
    let mut packet = ((4 + luma.len()) as u32).to_le_bytes().to_vec();
    packet.extend(&luma);
    packet.extend(&cr);
    packet.extend(&cb);

    let mut file = b"BIKi".to_vec();
    let index_start = 44;
    let data_start = index_start + (frames as usize + 1) * 4;
    let total = data_start + packet.len() * frames as usize;
    for value in [(total - 8) as u32, frames, packet.len() as u32, frames, 16, 16, 30, 1, 0, 0] {
        file.extend(value.to_le_bytes());
    }
    for i in 0..=frames as usize {
        let offset = (data_start + i * packet.len()) as u32 | u32::from(i == 0);
        file.extend(offset.to_le_bytes());
    }
    for _ in 0..frames {
        file.extend(&packet);
    }
    file
}

#[test]
fn synthetic_file_decodes_with_exact_consumption() {
    let mut video = BinkVideo::new(synthetic_file(3), tables()).unwrap();
    assert_eq!((video.width(), video.height(), video.frame_count(), video.frame_rate()), (16, 16, 3, (30, 1)));
    for index in 0..4 {
        let report = video.decode_next().unwrap();
        assert_eq!(report.index, index % 3);
        assert_eq!(report.plane_end[0], report.chroma_offset);
        assert_eq!(report.plane_end[2], report.packet_size);
    }
    let (luma, _) = video.plane(0);
    assert_eq!(luma[0], 0x80);
    assert_eq!(luma[15 * 16 + 15], 0x80);
    let mut rgba = vec![0; 16 * 16 * 4];
    video.write_rgba(&mut rgba);
    assert_eq!(rgba[3], 255);
}

#[test]
fn rejects_bad_headers() {
    let tables = tables();
    assert_eq!(BinkVideo::new(b"nope".to_vec(), tables.clone()).err(), Some(BinkError::NotBink));
    let mut file = synthetic_file(1);
    file[3] = b'f';
    assert_eq!(BinkVideo::new(file, tables.clone()).err(), Some(BinkError::UnsupportedRevision(b'f')));
    let mut file = synthetic_file(1);
    file[20..24].copy_from_slice(&0x10000u32.to_le_bytes());
    assert!(BinkVideo::new(file, tables).is_err());
}

/// Malformed or truncated mod files must never panic.
#[test]
fn fuzz_truncated_and_corrupted_files() {
    let tables = tables();
    let original = synthetic_file(4);
    let decode_all = |data: Vec<u8>| {
        if let Ok(mut video) = BinkVideo::new(data, tables.clone()) {
            let mut rgba = vec![0; video.width() as usize * video.height() as usize * 4];
            for _ in 0..video.frame_count() + 1 {
                let _ = video.decode_next();
                video.write_rgba(&mut rgba);
            }
        }
    };

    for length in 0..original.len() {
        decode_all(original[..length].to_vec());
    }

    // Deterministic xorshift: flip bytes in the header, index and packets.
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..3000 {
        let mut data = original.clone();
        for _ in 0..1 + next() % 8 {
            let at = (next() % data.len() as u64) as usize;
            data[at] = next() as u8;
        }
        decode_all(data);
    }

    // Random packets behind a valid header and index.
    let header_len = 44 + 5 * 4;
    for _ in 0..500 {
        let mut data = original.clone();
        for byte in &mut data[header_len..] {
            *byte = next() as u8;
        }
        decode_all(data);
    }

    // Large dimensions with tiny packets.
    let mut data = original.clone();
    data[20..24].copy_from_slice(&800u32.to_le_bytes());
    data[24..28].copy_from_slice(&480u32.to_le_bytes());
    decode_all(data);
}

/// Every official 2022 `.bik` decodes start to end with exact packet consumption.
/// `BINK_DIR` = folder with the extracted files, `BINK_EVIDENCE_DIR` = where to write PNG frames (optional).
#[test]
#[ignore]
fn official_files() {
    let directory = std::env::var("BINK_DIR").expect("set BINK_DIR");
    let evidence = std::env::var("BINK_EVIDENCE_DIR").ok();
    let mut entries: Vec<_> = std::fs::read_dir(&directory).unwrap().map(|e| e.unwrap().path()).collect();
    entries.retain(|p| p.extension().is_some_and(|e| e == "bik"));
    entries.sort();
    assert!(!entries.is_empty());

    for path in entries {
        let data = std::fs::read(&path).unwrap();
        let header_frames = u32::from_le_bytes(data[8..12].try_into().unwrap());
        let header_size = (
            u32::from_le_bytes(data[20..24].try_into().unwrap()),
            u32::from_le_bytes(data[24..28].try_into().unwrap()),
        );
        let mut video = BinkVideo::new(data, tables()).unwrap();
        assert_eq!(video.frame_count(), header_frames);
        assert_eq!((video.width(), video.height()), header_size);

        let (mut keyframe_skips, mut outside, mut mismatches) = (0, 0, 0);
        let mut rgba = vec![0; video.width() as usize * video.height() as usize * 4];
        for index in 0..video.frame_count() {
            let report = video.decode_next().unwrap();
            let exact = report.plane_end[0] == report.chroma_offset && report.plane_end[2] == report.packet_size;
            if !exact {
                if mismatches < 5 {
                    println!("{}: frame {index} not exact: {report:?}", path.display());
                }
                mismatches += 1;
            }
            if report.keyframe {
                keyframe_skips += report.skipped_blocks;
            }
            outside += report.motion_outside_plane;

            if let Some(evidence) = &evidence
                && (index % 150 == 0 || index + 1 == video.frame_count())
            {
                video.write_rgba(&mut rgba);
                let name = path.file_stem().unwrap().to_string_lossy();
                let file = format!("{evidence}/{name}_{index:04}.png");
                image::save_buffer(&file, &rgba, video.width(), video.height(), image::ColorType::Rgba8).unwrap();
            }
        }
        println!(
            "{}: {}x{} {} frames at {}/{} fps, mismatches {mismatches}, keyframe skip blocks {keyframe_skips}, motion outside plane {outside}",
            path.display(),
            video.width(),
            video.height(),
            video.frame_count(),
            video.frame_rate().0,
            video.frame_rate().1
        );
        assert_eq!(mismatches, 0, "{}", path.display());
    }
}
