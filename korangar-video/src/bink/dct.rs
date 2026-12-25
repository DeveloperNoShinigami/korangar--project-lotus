//! DCT coefficients, residues and the inverse DCT of binkw32.dll 1.100r
//! (addresses are binkw32.dll virtual addresses).

use super::bundle::BitReader;

/// List entries are bytes `(coefficient << 2) | mode`; 0 is an empty entry.
struct CoefList {
    entries: [u8; 160],
    start: usize,
    end: usize,
}

impl CoefList {
    fn new(initial: &[u8]) -> Self {
        let mut entries = [0; 160];
        entries[80..80 + initial.len()].copy_from_slice(initial);
        Self {
            entries,
            start: 80,
            end: 80 + initial.len(),
        }
    }

    fn push_front(&mut self, coefficient: usize) -> Option<()> {
        self.start = self.start.checked_sub(1)?;
        self.entries[self.start] = ((coefficient as u8) << 2) | 3;
        Some(())
    }

    fn push_back(&mut self, coefficient: usize) -> Option<()> {
        *self.entries.get_mut(self.end)? = ((coefficient as u8) << 2) | 2;
        self.end += 1;
        Some(())
    }
}

/// Walks the coefficient list of one pass (shared by 0x100189B0 and
/// 0x100193D0). `value` is called for every new coefficient and returns
/// `false` to stop (mask budget of the residue reader used up).
fn list_pass(reader: &mut BitReader, list: &mut CoefList, mut value: impl FnMut(&mut BitReader, usize) -> bool) -> Option<bool> {
    let mut pos = list.start;
    while pos < list.end {
        let entry = list.entries[pos];
        if entry == 0 || !reader.read_bit() {
            pos += 1;
            continue;
        }
        let coefficient = usize::from(entry >> 2);
        let group = match entry & 3 {
            0 => {
                list.entries[pos] = (((coefficient + 4) as u8) << 2) | 1;
                true
            }
            1 => {
                list.entries[pos] = ((coefficient as u8) << 2) | 2;
                for step in 1..=3 {
                    list.push_back(coefficient + step * 4)?;
                }
                false
            }
            2 => {
                list.entries[pos] = 0;
                pos += 1;
                true
            }
            _ => {
                list.entries[pos] = 0;
                pos += 1;
                if !value(reader, coefficient) {
                    return Some(false);
                }
                false
            }
        };
        if group {
            for coefficient in coefficient..(coefficient + 4).min(64) {
                if reader.read_bit() {
                    list.push_front(coefficient)?;
                } else if !value(reader, coefficient) {
                    return Some(false);
                }
            }
        }
    }
    Some(true)
}

/// AC coefficients of an intra/inter block (0x100189B0). `block` is in natural
/// order; the caller has set the DC at index 0.
pub(super) fn read_coefficients(reader: &mut BitReader, scan: &[u8; 64], block: &mut [i16; 64]) {
    let mut coefficients = [0i16; 64];
    let mut list = CoefList::new(&[4 << 2, 24 << 2, 44 << 2, (1 << 2) | 3, (2 << 2) | 3, (3 << 2) | 3]);
    let passes = reader.read(4);

    for bits in (0..passes).rev() {
        let pass = list_pass(reader, &mut list, |reader, coefficient| {
            let value = match bits {
                0 => 1 - 2 * reader.read(1) as i32,
                _ => {
                    let magnitude = (reader.read(bits) | (1 << bits)) as i32;
                    if reader.read_bit() { -magnitude } else { magnitude }
                }
            };
            coefficients[coefficient] = value as i16;
            true
        });
        if pass.is_none() {
            break;
        }
    }

    for (index, value) in coefficients.iter().enumerate().skip(1) {
        block[usize::from(scan[index])] = *value;
    }
}

/// Residue of a motion block (0x100193D0): `masks + 1` bit-planes may be set
/// before the reader stops. Values are `i8` in scan order.
pub(super) fn read_residue(reader: &mut BitReader, masks: u32) -> [i8; 64] {
    let mut residue = [0i8; 64];
    let mut nonzero: Vec<usize> = Vec::with_capacity(64);
    let mut list = CoefList::new(&[4 << 2, 24 << 2, 44 << 2, 2]);
    let passes = reader.read(3) + 1;
    let mut used = 0;

    for shift in (0..passes).rev() {
        let mask = 1i32 << shift;

        for &index in &nonzero {
            if !reader.read_bit() {
                continue;
            }
            let current = i32::from(residue[index]);
            residue[index] = if current < 0 { current - mask } else { current + mask } as i8;
            if used == masks {
                return residue;
            }
            used += 1;
        }

        let pass = list_pass(reader, &mut list, |reader, coefficient| {
            nonzero.push(coefficient);
            residue[coefficient] = if reader.read_bit() { -mask } else { mask } as i8;
            if used == masks {
                return false;
            }
            used += 1;
            true
        });
        if pass != Some(true) {
            break;
        }
    }
    residue
}

fn butterfly(a: [i32; 8]) -> [i32; 8] {
    let mul = |x: i32, k: i32| x.wrapping_mul(k) >> 11;
    let (s04, d04) = (a[0].wrapping_add(a[4]), a[0].wrapping_sub(a[4]));
    let (s26, d26) = (a[2].wrapping_add(a[6]), a[2].wrapping_sub(a[6]));
    let t26 = mul(d26, 2896).wrapping_sub(s26);
    let (e0, e3) = (s04.wrapping_add(s26), s04.wrapping_sub(s26));
    let (e1, e2) = (d04.wrapping_add(t26), d04.wrapping_sub(t26));

    let (s53, d53) = (a[5].wrapping_add(a[3]), a[5].wrapping_sub(a[3]));
    let (s17, d17) = (a[1].wrapping_add(a[7]), a[1].wrapping_sub(a[7]));
    let o0 = s17.wrapping_add(s53);
    let m = mul(d17.wrapping_add(d53), 3784);
    let o1 = mul(d53, -5352).wrapping_sub(o0).wrapping_add(m);
    let o2 = mul(s17.wrapping_sub(s53), 2896).wrapping_sub(o1);
    let o3 = mul(d17, 2217).wrapping_sub(m).wrapping_add(o2);

    [
        e0.wrapping_add(o0),
        e1.wrapping_add(o1),
        e2.wrapping_add(o2),
        e3.wrapping_sub(o3),
        e3.wrapping_add(o3),
        e2.wrapping_sub(o2),
        e1.wrapping_sub(o1),
        e0.wrapping_sub(o0),
    ]
}

/// Dequantise and inverse transform (column pass of 0x10017FB0, then rows with
/// `(x + 0x7F) >> 8`).
pub(super) fn idct(block: &[i16; 64], quant: &[u32; 64]) -> [i32; 64] {
    let mut columns = [0i32; 64];
    for column in 0..8 {
        let input = std::array::from_fn(|row| i32::from(block[row * 8 + column]).wrapping_mul(quant[row * 8 + column] as i32) >> 11);
        for (row, value) in butterfly(input).into_iter().enumerate() {
            columns[row * 8 + column] = value;
        }
    }
    let mut out = [0i32; 64];
    for row in 0..8 {
        let input = std::array::from_fn(|column| columns[row * 8 + column]);
        for (column, value) in butterfly(input).into_iter().enumerate() {
            out[row * 8 + column] = value.wrapping_add(0x7F) >> 8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(bits: &[u8]) -> (Vec<u8>, usize) {
        let mut data = vec![0u8; bits.len().div_ceil(8) + 8];
        for (i, bit) in bits.iter().enumerate() {
            data[i / 8] |= bit << (i % 8);
        }
        (data, bits.len())
    }

    #[test]
    fn idct_of_dc_only_is_flat() {
        let mut block = [0i16; 64];
        block[0] = 1024;
        // Quantiser 1 << 11 leaves the coefficient as is; the rows give (1024 + 0x7F) >> 8 everywhere.
        let out = idct(&block, &[1 << 11; 64]);
        assert!(out.iter().all(|v| *v == (1024 + 0x7F) >> 8));
    }

    #[test]
    fn coefficients_zero_passes_reads_four_bits() {
        let (data, _) = reader(&[0, 0, 0, 0, 1, 1]);
        let mut r = BitReader::new(&data, 0);
        let mut block = [0i16; 64];
        block[0] = 7;
        read_coefficients(&mut r, &std::array::from_fn(|i| i as u8), &mut block);
        assert_eq!(r.next_word_offset(), 4);
        assert_eq!(block[0], 7);
        assert!(block[1..].iter().all(|v| *v == 0));
    }

    #[test]
    fn coefficients_single_mode3_entry() {
        // passes = 1 (bits 0): entries 4,24,44 skipped (bit 0), entry coef 1 mode 3 set (bit 1) with sign 1 -> -1.
        let (data, used) = reader(&[1, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0]);
        let mut r = BitReader::new(&data, 0);
        let mut block = [0i16; 64];
        read_coefficients(&mut r, &std::array::from_fn(|i| i as u8), &mut block);
        assert_eq!(block[1], -1);
        assert!(block[2..].iter().all(|v| *v == 0));
        assert!(r.next_word_offset() * 8 >= used);
    }

    #[test]
    fn residue_mask_budget_stops_reader() {
        // 3 bits passes-1 = 0 (mask 1); entry (0, mode 2) is 4th: skip 4,24,44 then group 0..3:
        // coefficient 0 new (bit 0) with sign 0 -> +1, budget 0 -> stop.
        let (data, _) = reader(&[0, 0, 0, 0, 0, 0, 1, 0, 0]);
        let mut r = BitReader::new(&data, 0);
        let residue = read_residue(&mut r, 0);
        assert_eq!(residue[0], 1);
        assert!(residue[1..].iter().all(|v| *v == 0));
    }
}
