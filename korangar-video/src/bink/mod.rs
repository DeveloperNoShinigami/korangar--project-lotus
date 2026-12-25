//! Native decoder for the Bink 1 revision `i` videos of the 2022 kRO data.
//!
//! Implemented from a static reading of binkw32.dll 1.100r (2016-06-02, the
//! DLL shipped with kro_c1.exe) and the public container description on
//! MultimediaWiki. Every DLL table lives in `bink_video.ron` ([`BinkTables`]),
//! the addresses in the comments are binkw32.dll virtual addresses. Audio
//! tracks are skipped (no official file has one).

mod bundle;
mod color;
mod dct;
#[cfg(test)]
mod tests;

use std::fmt;

use serde::Deserialize;

use self::bundle::{BitReader, Bundle, DcBundle, Tree};
pub use self::color::ColorCoefficients;

/// Decoder tables copied from binkw32.dll (see `bink_video.ron`).
#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "RawTables")]
pub struct BinkTables {
    pub huffman_lookup_bits: [u8; 16],
    pub huffman_lookup: [Vec<u8>; 16],
    pub rle_lengths: [u8; 4],
    pub scan: [u8; 64],
    pub run_patterns: [[u8; 64]; 16],
    pub intra_quant: [[u32; 64]; 16],
    pub inter_quant: [[u32; 64]; 16],
    pub color_matrix: [u32; 16],
}

/// The file writes every table as a `[...]` list (RON reads Rust arrays as
/// `(...)` tuples and serde has no impls past 32 entries), so the lengths are
/// checked here.
#[derive(Deserialize)]
struct RawTables {
    huffman_lookup_bits: Vec<u8>,
    huffman_lookup: Vec<Vec<u8>>,
    rle_lengths: Vec<u8>,
    scan: Vec<u8>,
    run_patterns: Vec<Vec<u8>>,
    intra_quant: Vec<Vec<u32>>,
    inter_quant: Vec<Vec<u32>>,
    color_matrix: Vec<u32>,
}

fn fixed<T, const N: usize>(values: Vec<T>) -> Result<[T; N], String> {
    let found = values.len();
    values.try_into().map_err(|_| format!("expected {N} entries, found {found}"))
}

fn rows<T, const R: usize, const N: usize>(rows: Vec<Vec<T>>) -> Result<[[T; N]; R], String> {
    fixed(rows.into_iter().map(fixed).collect::<Result<Vec<_>, _>>()?)
}

impl TryFrom<RawTables> for BinkTables {
    type Error = String;

    fn try_from(raw: RawTables) -> Result<Self, String> {
        Ok(Self {
            huffman_lookup_bits: fixed(raw.huffman_lookup_bits)?,
            huffman_lookup: fixed(raw.huffman_lookup)?,
            rle_lengths: fixed(raw.rle_lengths)?,
            scan: fixed(raw.scan)?,
            run_patterns: rows(raw.run_patterns)?,
            intra_quant: rows(raw.intra_quant)?,
            inter_quant: rows(raw.inter_quant)?,
            color_matrix: fixed(raw.color_matrix)?,
        })
    }
}

impl BinkTables {
    /// Rejects tables a broken mod file could make unsafe to index.
    pub fn validate(&self) -> Result<(), BinkError> {
        let lookups_ok = (0..16).all(|i| self.huffman_lookup_bits[i] <= 16 && self.huffman_lookup[i].len() >= 1 << self.huffman_lookup_bits[i]);
        let scan_ok = self.scan.iter().all(|i| *i < 64);
        let patterns_ok = self.run_patterns.iter().flatten().all(|i| *i < 64);
        match lookups_ok && scan_ok && patterns_ok {
            true => Ok(()),
            false => Err(BinkError::BadTables),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinkError {
    NotBink,
    UnsupportedRevision(u8),
    BadHeader(&'static str),
    BadTables,
    BadFrame(u32),
}

impl fmt::Display for BinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotBink => write!(f, "not a Bink file"),
            Self::UnsupportedRevision(revision) => write!(f, "unsupported Bink revision `{}`", *revision as char),
            Self::BadHeader(reason) => write!(f, "bad Bink header: {reason}"),
            Self::BadTables => write!(f, "bad Bink decoder tables"),
            Self::BadFrame(index) => write!(f, "bad Bink frame {index}"),
        }
    }
}

impl std::error::Error for BinkError {}

/// What a frame decode consumed, for the consumption checks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameReport {
    pub index: u32,
    pub keyframe: bool,
    pub packet_size: usize,
    /// Byte offset (in the video packet) where each plane started and where its
    /// decoder left the stream (next 32-bit word).
    pub plane_start: [usize; 3],
    pub plane_end: [usize; 3],
    /// The first word of the luma data: byte offset of the first chroma plane.
    pub chroma_offset: usize,
    pub skipped_blocks: u32,
    /// Motion vectors that leave the plane in 2D (but pass the DLL's linear bounds check).
    pub motion_outside_plane: u32,
}

struct Plane {
    width: usize,
    height: usize,
    stride: usize,
    current: Vec<u8>,
    previous: Vec<u8>,
}

impl Plane {
    fn new(width: usize, height: usize) -> Self {
        // Block rows of 8 (scaled blocks need 16 left) are written whole, so keep 16 spare rows.
        let stride = width.next_multiple_of(8);
        let rows = height.next_multiple_of(8) + 16;
        // Bink 1 buffers are the plane size rounded up to 8 (BinkGetFrameBuffersInfo 0x10003BCF) and the plane
        // decoder gets those sizes (0x100118D0), e.g. for the motion bounds of a 640x360 file's 320x180 chroma.
        Self {
            width: width.next_multiple_of(8),
            height: height.next_multiple_of(8),
            stride,
            current: vec![0; stride * rows],
            previous: vec![0; stride * rows],
        }
    }
}

pub struct BinkVideo {
    data: Vec<u8>,
    tables: BinkTables,
    colors: ColorCoefficients,
    width: u32,
    height: u32,
    frame_rate: (u32, u32),
    audio_tracks: usize,
    /// Frame index (file offsets, keyframe bit cleared) plus the file end.
    offsets: Vec<usize>,
    keyframes: Vec<bool>,
    planes: [Plane; 3],
    state: PlaneState,
    next_frame: u32,
}

/// Header layout per MultimediaWiki "Bink Container"; limits as BinkOpen (0x10004316..0x100043AE).
const HEADER_SIZE: usize = 44;
const MAX_DIMENSION: u32 = 0x7FFF;
/// ponytail: memory cap for mod files, 16M pixels (4096x4096); the DLL only limits each side.
const MAX_PIXELS: u64 = 4096 * 4096;

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    data.get(offset..offset + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl BinkVideo {
    pub fn new(data: Vec<u8>, tables: BinkTables) -> Result<Self, BinkError> {
        tables.validate()?;
        if data.len() < HEADER_SIZE || &data[0..3] != b"BIK" {
            return Err(BinkError::NotBink);
        }
        if data[3] != b'i' {
            return Err(BinkError::UnsupportedRevision(data[3]));
        }
        let field = |offset| u32_at(&data, offset).ok_or(BinkError::BadHeader("truncated"));
        let frame_count = field(8)?;
        let width = field(20)?;
        let height = field(24)?;
        let frame_rate = (field(28)?, field(32)?);
        let flags = field(36)?;
        let audio_tracks = field(40)? as usize;

        if frame_count == 0 || frame_count > 1_000_000 {
            return Err(BinkError::BadHeader("frame count"));
        }
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION || u64::from(width) * u64::from(height) > MAX_PIXELS {
            return Err(BinkError::BadHeader("dimensions"));
        }
        if frame_rate.0 == 0 || frame_rate.1 == 0 {
            return Err(BinkError::BadHeader("frame rate"));
        }
        // Alpha (0x100000) and grayscale (0x20000) planes are not used by the official data.
        if flags & 0x0012_0000 != 0 {
            return Err(BinkError::BadHeader("alpha or grayscale video"));
        }
        if audio_tracks > 256 {
            return Err(BinkError::BadHeader("audio tracks"));
        }

        let index_start = HEADER_SIZE + audio_tracks * 12;
        let mut offsets = Vec::with_capacity(frame_count as usize + 1);
        let mut keyframes = Vec::with_capacity(frame_count as usize);
        for i in 0..=frame_count as usize {
            let raw = u32_at(&data, index_start + i * 4).ok_or(BinkError::BadHeader("frame index"))?;
            let offset = (raw & !1) as usize;
            if offset > data.len() || offsets.last().is_some_and(|last| offset < *last) {
                return Err(BinkError::BadHeader("frame offsets"));
            }
            offsets.push(offset);
            if i < frame_count as usize {
                keyframes.push(raw & 1 != 0);
            }
        }

        let (w, h) = (width as usize, height as usize);
        let planes = [
            Plane::new(w, h),
            Plane::new(w.div_ceil(2), h.div_ceil(2)),
            Plane::new(w.div_ceil(2), h.div_ceil(2)),
        ];
        let state = PlaneState::new(w.next_multiple_of(8));
        let colors = ColorCoefficients::from_matrix(&tables.color_matrix);

        Ok(Self {
            data,
            tables,
            colors,
            width,
            height,
            frame_rate,
            audio_tracks,
            offsets,
            keyframes,
            planes,
            state,
            next_frame: 0,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn frame_count(&self) -> u32 {
        self.keyframes.len() as u32
    }

    /// Frames per second as `(dividend, divider)` from the header.
    pub fn frame_rate(&self) -> (u32, u32) {
        self.frame_rate
    }

    /// Index of the frame the next [`Self::decode_next`] decodes.
    pub fn next_frame(&self) -> u32 {
        self.next_frame
    }

    /// Decodes the next frame; after the last one playback starts again at
    /// frame 0 (the exe's loop mode, 0xA226A0).
    pub fn decode_next(&mut self) -> Result<FrameReport, BinkError> {
        let index = self.next_frame;
        self.next_frame = (index + 1) % self.frame_count();
        self.decode_frame(index)
    }

    fn decode_frame(&mut self, index: u32) -> Result<FrameReport, BinkError> {
        let i = index as usize;
        let mut packet = &self.data[self.offsets[i]..self.offsets[i + 1]];

        // Audio packets come first: per track a u32 size and the data (MultimediaWiki).
        for _ in 0..self.audio_tracks {
            let size = u32_at(packet, 0).ok_or(BinkError::BadFrame(index))? as usize;
            packet = packet.get(4 + size..).ok_or(BinkError::BadFrame(index))?;
        }

        let mut report = FrameReport {
            index,
            keyframe: self.keyframes[i],
            packet_size: packet.len(),
            ..FrameReport::default()
        };

        // BinkDoFrame (0x10005DC8) decodes nothing for an empty video packet.
        if packet.len() < 4 {
            return Ok(report);
        }

        for plane in &mut self.planes {
            std::mem::swap(&mut plane.current, &mut plane.previous);
        }

        // 0x100118D0 without flag 0x8000 (set by BinkOpen only for f/g/h): a word in
        // front of the luma data holds the byte offset of the first chroma plane.
        let chroma_offset = u32_at(packet, 0).ok_or(BinkError::BadFrame(index))? as usize;
        report.chroma_offset = chroma_offset;

        let mut start = 4;
        for plane_index in 0..3 {
            if plane_index == 1 {
                start = chroma_offset;
            }
            // 0x10011AEC / 0x10011B57: a chroma plane starting outside the packet is not decoded.
            if start >= packet.len() + 4 {
                break;
            }
            let mut reader = BitReader::new(packet, start);
            let stats = self.state.decode_plane(&self.tables, &mut self.planes[plane_index], &mut reader);
            report.skipped_blocks += stats.skipped;
            report.motion_outside_plane += stats.outside;
            report.plane_start[plane_index] = start;
            report.plane_end[plane_index] = start + reader.next_word_offset();
            start = report.plane_end[plane_index];
        }

        Ok(report)
    }

    /// Converts the last decoded frame to RGBA (`width * height * 4` bytes).
    pub fn write_rgba(&self, out: &mut [u8]) {
        let [luma, cr, cb] = &self.planes;
        color::write_rgba(
            &self.colors,
            self.width as usize,
            self.height as usize,
            &luma.current,
            luma.stride,
            &cr.current,
            &cb.current,
            cr.stride,
            out,
        );
    }

    /// Raw planes of the last decoded frame (for tests).
    #[cfg(test)]
    fn plane(&self, index: usize) -> (&[u8], usize) {
        (&self.planes[index].current, self.planes[index].stride)
    }
}

#[derive(Default)]
struct PlaneStats {
    skipped: u32,
    outside: u32,
}

/// Bundles and scratch blocks of the plane decoder (0x1000F450). The bundle
/// buffers persist like the DLL's, so a broken stream reads stale values.
struct PlaneState {
    block_types: Bundle,
    sub_block_types: Bundle,
    colors: Bundle,
    patterns: Bundle,
    x_offsets: Bundle,
    y_offsets: Bundle,
    intra_dc: DcBundle,
    inter_dc: DcBundle,
    runs: Bundle,
    high_trees: [Tree; 16],
    last_high: u8,
    run_block: [u8; 64],
}

/// Bundle sizes as 0x1000F5F6..0x1000F94D computes them (`bw` = width / 8).
fn bundle_max(bytes: usize) -> usize {
    (bytes + 0x20F) & !0xF
}

impl PlaneState {
    fn new(max_width: usize) -> Self {
        let mut state = Self {
            block_types: Bundle::default(),
            sub_block_types: Bundle::default(),
            colors: Bundle::default(),
            patterns: Bundle::default(),
            x_offsets: Bundle::default(),
            y_offsets: Bundle::default(),
            intra_dc: DcBundle::new(false),
            inter_dc: DcBundle::new(true),
            runs: Bundle::default(),
            high_trees: [Tree::default(); 16],
            last_high: 0,
            run_block: [0; 64],
        };
        state.set_width(max_width);
        state
    }

    /// Count field widths and limits depend on the plane width (0x1000F5F6..0x1000F94D).
    fn set_width(&mut self, width: usize) {
        let bw = width >> 3;
        self.block_types.set_limits(bundle_max(bw), bw);
        self.sub_block_types.set_limits(bundle_max(width >> 4), width >> 4);
        self.colors.set_limits(bundle_max(bw * 64), bw * 64);
        self.patterns.set_limits(bundle_max(bw * 8), bw * 8);
        self.x_offsets.set_limits(bundle_max(bw), bw);
        self.y_offsets.set_limits(bundle_max(bw), bw);
        self.runs.set_limits(bundle_max(bw * 48), bw * 48);
        self.intra_dc.set_limits((bw * 2 + 0x40F) & !0xF, bw);
        self.inter_dc.set_limits((bw * 2 + 0x40F) & !0xF, bw);
    }

    fn decode_plane(&mut self, tables: &BinkTables, plane: &mut Plane, reader: &mut BitReader) -> PlaneStats {
        let mut stats = PlaneStats::default();
        let (width, height, stride) = (plane.width, plane.height, plane.stride);
        self.set_width(width);

        for bundle in [
            &mut self.block_types,
            &mut self.sub_block_types,
            &mut self.colors,
            &mut self.patterns,
            &mut self.x_offsets,
            &mut self.y_offsets,
            &mut self.runs,
        ] {
            bundle.reset();
        }
        self.intra_dc.reset();
        self.inter_dc.reset();

        // Tree order of 0x1000F992..0x1000FA38; the 16 colour high-nibble trees come first (0x1000E210).
        self.block_types.tree = Tree::read(reader);
        self.sub_block_types.tree = Tree::read(reader);
        for tree in &mut self.high_trees {
            *tree = Tree::read(reader);
        }
        self.colors.tree = Tree::read(reader);
        self.last_high = 0;
        self.patterns.tree = Tree::read(reader);
        self.x_offsets.tree = Tree::read(reader);
        self.y_offsets.tree = Tree::read(reader);
        self.runs.tree = Tree::read(reader);

        // Linear bounds of a motion reference (0x1000F4B1..0x1000F4C8).
        let reference_limit = (height.max(8) - 8) * stride + width - 8;

        let mut y = 0;
        while y < height {
            self.block_types.read_block_types(reader, tables);
            self.sub_block_types.read_block_types(reader, tables);
            self.colors.read_colors(reader, tables, &self.high_trees, &mut self.last_high);
            self.patterns.read_patterns(reader, tables);
            self.x_offsets.read_motion(reader, tables);
            self.y_offsets.read_motion(reader, tables);
            // 0x1000FAE4: x offsets are consumed in lockstep with the y offsets.
            self.x_offsets.read = self.y_offsets.read;
            self.intra_dc.read_values(reader);
            self.inter_dc.read_values(reader);
            self.runs.read_symbols(reader, tables);

            let mut x = 0;
            while x < width {
                let position = y * stride + x;
                let remaining = width - x;
                x += self.decode_block(tables, plane, reader, position, x, y, remaining, reference_limit, &mut stats);
            }
            y += 8;
        }
        stats
    }

    /// One block at `position`; returns how far to advance (8 or 16).
    #[allow(clippy::too_many_arguments)]
    fn decode_block(
        &mut self,
        tables: &BinkTables,
        plane: &mut Plane,
        reader: &mut BitReader,
        position: usize,
        x: usize,
        y: usize,
        remaining: usize,
        reference_limit: usize,
        stats: &mut PlaneStats,
    ) -> usize {
        let stride = plane.stride;
        if reader.at_end() || self.block_types.read >= self.block_types.end {
            return 8;
        }
        let block_type = self.block_types.next();

        match block_type {
            // Skip: copy from the previous frame (0x1000FB94).
            0 => {
                copy_block(&plane.previous, position, &mut plane.current, position, stride);
                stats.skipped += 1;
                8
            }
            1 => self.decode_scaled(tables, plane, reader, position, y, remaining),
            // Motion (0x10010D3F), residue (0x1000107F), inter (0x1001129A).
            2 | 4 | 7 => {
                let Some(reference) = self.motion_reference(position, x, y, plane, reference_limit, stats) else {
                    return 8;
                };
                match block_type {
                    2 => copy_block(&plane.previous, reference, &mut plane.current, position, stride),
                    4 => {
                        let masks = reader.read(7);
                        let residue = dct::read_residue(reader, masks);
                        for (index, value) in residue.iter().enumerate() {
                            let offset = block_offset(tables.scan[index], stride);
                            let source = plane.previous.get(reference + offset).copied().unwrap_or(0);
                            set(&mut plane.current, position + offset, source.wrapping_add(*value as u8));
                        }
                    }
                    _ => {
                        let mut block = [0i16; 64];
                        block[0] = self.inter_dc.next();
                        dct::read_coefficients(reader, &tables.scan, &mut block);
                        let quant = reader.read(4) as usize;
                        let pixels = dct::idct(&block, &tables.inter_quant[quant]);
                        for (index, value) in pixels.iter().enumerate() {
                            let offset = (index >> 3) * stride + (index & 7);
                            let source = plane.previous.get(reference + offset).copied().unwrap_or(0);
                            set(&mut plane.current, position + offset, source.wrapping_add(*value as u8));
                        }
                    }
                }
                8
            }
            // Run (0x10010E38).
            3 => {
                self.read_run_block(tables, reader);
                for (index, value) in self.run_block.iter().enumerate() {
                    set(&mut plane.current, position + (index >> 3) * stride + (index & 7), *value);
                }
                8
            }
            // Intra (0x10011162).
            5 => {
                let pixels = self.read_intra(tables, reader);
                for (index, value) in pixels.iter().enumerate() {
                    set(&mut plane.current, position + (index >> 3) * stride + (index & 7), *value as u8);
                }
                8
            }
            // Fill (0x10011219).
            6 => {
                self.colors.rewind_if_exhausted();
                let color = self.colors.next();
                fill_block(&mut plane.current, position, stride, 8, color);
                8
            }
            // Pattern (0x100113AC).
            8 => {
                let (first, second) = self.read_pattern_colors();
                for row in 0..8 {
                    let bits = self.patterns.next();
                    for column in 0..8 {
                        let color = if bits >> column & 1 != 0 { second } else { first };
                        set(&mut plane.current, position + row * stride + column, color);
                    }
                }
                8
            }
            // Raw (0x10011747).
            9 => {
                self.colors.rewind_if_exhausted();
                for index in 0..64 {
                    let color = self.colors.next();
                    set(&mut plane.current, position + (index >> 3) * stride + (index & 7), color);
                }
                8
            }
            // Out-of-range types advance one block (0x1000FB87).
            _ => 8,
        }
    }

    /// Scaled (16x16) blocks (0x1000FC3A, sub-types via 0x100118AC). Only on even block rows.
    fn decode_scaled(&mut self, tables: &BinkTables, plane: &mut Plane, reader: &mut BitReader, position: usize, y: usize, remaining: usize) -> usize {
        let stride = plane.stride;
        if remaining < 16 {
            return 8;
        }
        if y & 8 != 0 || self.sub_block_types.read >= self.sub_block_types.end {
            return 16;
        }
        let sub_type = self.sub_block_types.next();
        if !matches!(sub_type, 3 | 5 | 6 | 8 | 9) {
            // 4, 7 and out-of-range sub-types advance 16 without writing.
            return 16;
        }
        if plane.height - y < 16 {
            return 8;
        }

        let mut block = [0u8; 64];
        match sub_type {
            3 => {
                self.read_run_block(tables, reader);
                block = self.run_block;
            }
            5 => {
                // Scaled IDCT (0x100182C0) = 8x8 IDCT with every pixel doubled.
                let pixels = self.read_intra(tables, reader);
                block = std::array::from_fn(|i| pixels[i] as u8);
            }
            6 => {
                self.colors.rewind_if_exhausted();
                let color = self.colors.next();
                fill_block(&mut plane.current, position, stride, 16, color);
                return 16;
            }
            8 => {
                let (first, second) = self.read_pattern_colors();
                for chunk in block.chunks_mut(8) {
                    let bits = self.patterns.next();
                    for (column, value) in chunk.iter_mut().enumerate() {
                        *value = if bits >> column & 1 != 0 { second } else { first };
                    }
                }
            }
            _ => {
                self.colors.rewind_if_exhausted();
                for value in &mut block {
                    *value = self.colors.next();
                }
            }
        }

        for (index, value) in block.iter().enumerate() {
            let (row, column) = (index >> 3, index & 7);
            for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                set(&mut plane.current, position + (row * 2 + dy) * stride + column * 2 + dx, *value);
            }
        }
        16
    }

    /// Motion offsets with the "start + 4 when exhausted" fallback; `None` when
    /// the reference fails the DLL's linear bounds check (block skipped).
    fn motion_reference(&mut self, position: usize, x: usize, y: usize, plane: &Plane, limit: usize, stats: &mut PlaneStats) -> Option<usize> {
        if self.y_offsets.read >= self.y_offsets.end {
            self.y_offsets.read = 4;
            self.x_offsets.read = 4;
        }
        let dy = self.y_offsets.next() as i8 as isize;
        let dx = self.x_offsets.next() as i8 as isize;
        let reference = position as isize + dy * plane.stride as isize + dx;
        if reference < 0 || reference as usize > limit {
            return None;
        }
        let (rx, ry) = (x as isize + dx, y as isize + dy);
        if rx < 0 || ry < 0 || rx as usize + 8 > plane.width || ry as usize + 8 > plane.height {
            stats.outside += 1;
        }
        Some(reference as usize)
    }

    fn read_intra(&mut self, tables: &BinkTables, reader: &mut BitReader) -> [i32; 64] {
        let mut block = [0i16; 64];
        block[0] = self.intra_dc.next();
        dct::read_coefficients(reader, &tables.scan, &mut block);
        let quant = reader.read(4) as usize;
        dct::idct(&block, &tables.intra_quant[quant])
    }

    fn read_pattern_colors(&mut self) -> (u8, u8) {
        self.colors.rewind_if_exhausted();
        let first = self.colors.next();
        let second = self.colors.next();
        self.patterns.rewind_if_exhausted();
        (first, second)
    }

    /// Fills `run_block` in one of the 16 orders (0x10010E38). Entries not
    /// reached keep their old value, like the DLL's stack block.
    fn read_run_block(&mut self, tables: &BinkTables, reader: &mut BitReader) {
        let order = &tables.run_patterns[reader.read(4) as usize];
        self.colors.rewind_if_exhausted();
        self.runs.rewind_if_exhausted();
        let mut index = 0;
        let mut left = 64;
        while left > 1 {
            let run = usize::from(self.runs.next()) + 1;
            if run > left {
                break;
            }
            left -= run;
            if reader.read_bit() {
                let color = self.colors.next();
                for _ in 0..run {
                    self.run_block[usize::from(order[index])] = color;
                    index += 1;
                }
            } else {
                for _ in 0..run {
                    self.run_block[usize::from(order[index])] = self.colors.next();
                    index += 1;
                }
            }
        }
        if index == 63 {
            self.run_block[usize::from(order[63])] = self.colors.next();
        }
    }
}

fn block_offset(natural: u8, stride: usize) -> usize {
    usize::from(natural >> 3) * stride + usize::from(natural & 7)
}

fn set(plane: &mut [u8], index: usize, value: u8) {
    if let Some(slot) = plane.get_mut(index) {
        *slot = value;
    }
}

fn copy_block(source: &[u8], from: usize, target: &mut [u8], to: usize, stride: usize) {
    for row in 0..8 {
        let (s, t) = (from + row * stride, to + row * stride);
        if let (Some(source), Some(target)) = (source.get(s..s + 8), target.get_mut(t..t + 8)) {
            target.copy_from_slice(source);
        }
    }
}

fn fill_block(plane: &mut [u8], position: usize, stride: usize, size: usize, color: u8) {
    for row in 0..size {
        let start = position + row * stride;
        if let Some(slot) = plane.get_mut(start..start + size) {
            slot.fill(color);
        }
    }
}
