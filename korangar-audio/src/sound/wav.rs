//! RIFF WAVE files the way the original client's sound library reads them: the
//! Miles Sound System 6.1a of the 2022 kRO client (Mss32.dll, read statically).
//!
//! kro_c1.exe loads a wave with `AIL_file_type` (call at 0xA090BF) and keeps
//! the PCM copy of `AIL_decompress_ADPCM` (0xA09128) for IMA ADPCM. Miles plays
//! linear PCM itself and any other format tag only through an ASI codec whose
//! "Input wave tag" matches; the client ships one, Mp3dec.asi (tag 0x55). Every
//! other format loads without a report but stays silent: `AIL_set_sample_file`
//! (Mss32 0x211151F0) fails with "Unsupported wave file format." and
//! `AIL_start_sample` (0x21114300) does nothing without sample data.
//!
//! Linear PCM and tag 0x55 stay with symphonia. IMA ADPCM is decoded here, the
//! formats Miles can't play become silent sounds.

use symphonia::core::conv::IntoSample;

use crate::frame::Frame;
use crate::sound::error::FromFileError;

const WAVE_FORMAT_PCM: u16 = 0x0001;
const WAVE_FORMAT_IMA_ADPCM: u16 = 0x0011;
const WAVE_FORMAT_MPEGLAYER3: u16 = 0x0055;

/// IMA ADPCM step sizes and index changes (IMA "Recommended Practices for
/// Enhancing Digital Audio Compatibility in Multimedia Systems", rev. 3.00).
/// Miles' tables at Mss32 0x2114B840 / 0x2114C360 give the same results.
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143,
    157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552,
    1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487,
    12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
const INDEX_CHANGES: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// A wave that symphonia does not decode.
pub(crate) enum Wave {
    /// IMA ADPCM, decoded to frames.
    Decoded { sample_rate: u32, frames: Vec<Frame> },
    /// A format Miles has no decoder for: it loads but is never audible.
    Silent,
}

/// `None` leaves the file to symphonia: not RIFF WAVE, no format chunk, linear
/// PCM or MPEG layer 3.
pub(crate) fn decode(bytes: &[u8]) -> Option<Result<Wave, FromFileError>> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }

    // Chunks as Miles' AIL_WAV_info (0x21114AD0) walks them: word aligned, the
    // first "fmt ", "fact" and "data" count, a short last chunk is cut.
    let (mut format, mut fact, mut data) = (None, None, &[][..]);
    let mut position = 12;
    while position + 8 <= bytes.len() {
        let size = u32_at(bytes, position + 4) as usize;
        let body = &bytes[position + 8..bytes.len().min((position + 8).saturating_add(size))];
        match &bytes[position..position + 4] {
            b"fmt " if format.is_none() => format = Some(body),
            b"fact" if fact.is_none() && body.len() >= 4 => fact = Some(u32_at(body, 0) as usize),
            b"data" if data.is_empty() => data = body,
            _ => {}
        }
        position = position.saturating_add(8).saturating_add(size).saturating_add(size & 1);
    }

    let format = format.filter(|format| format.len() >= 16)?;
    match (u16_at(format, 0), u16_at(format, 14)) {
        (WAVE_FORMAT_PCM | WAVE_FORMAT_MPEGLAYER3, _) => None,
        // AIL_file_type (0x211277A0) and AIL_decompress_ADPCM (0x21129480) take tag 0x11 with 4 bits only.
        (WAVE_FORMAT_IMA_ADPCM, 4) => Some(decode_ima_adpcm(format, fact, data)),
        _ => Some(Ok(Wave::Silent)),
    }
}

/// IMA ADPCM blocks: per channel a 4 byte header (first sample, step index,
/// reserved byte), then per channel groups of 4 bytes with 8 samples, low
/// nibble first. The "fact" sample count limits the output, as the output
/// buffer of AIL_decompress_ADPCM does (mono 0x2111E288, stereo 0x2111E395).
fn decode_ima_adpcm(format: &[u8], fact: Option<usize>, data: &[u8]) -> Result<Wave, FromFileError> {
    let channels = usize::from(u16_at(format, 2));
    let sample_rate = u32_at(format, 4);
    let block_align = usize::from(u16_at(format, 12));
    if channels == 0 || channels > 2 {
        return Err(FromFileError::UnsupportedChannelConfiguration);
    }
    if sample_rate == 0 {
        return Err(FromFileError::UnknownSampleRate);
    }
    if block_align <= 4 * channels {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "IMA ADPCM block align too small").into());
    }

    let limit = fact.unwrap_or(usize::MAX);
    let mut frames = Vec::with_capacity(limit.min(data.len() * 2 / channels + data.len() / block_align + 1));
    for block in data.chunks(block_align) {
        if block.len() < 4 * channels || frames.len() >= limit {
            break;
        }
        // Miles takes the header index as is; one above 88 would read past its tables, so it is clamped here.
        let mut states = [(0i32, 0usize); 2];
        let mut samples = [0i16; 2];
        for channel in 0..channels {
            let header = &block[4 * channel..];
            samples[channel] = u16_at(header, 0) as i16;
            states[channel] = (i32::from(samples[channel]), usize::from(header[2]).min(88));
        }
        frames.push(to_frame(&samples[..channels]));

        let mut nibbles = [[0u8; 8]; 2];
        for group in block[4 * channels..].chunks_exact(4 * channels) {
            for channel in 0..channels {
                for (index, byte) in group[4 * channel..4 * channel + 4].iter().enumerate() {
                    nibbles[channel][2 * index] = byte & 0x0F;
                    nibbles[channel][2 * index + 1] = byte >> 4;
                }
            }
            for sample in 0..8 {
                if frames.len() >= limit {
                    break;
                }
                for channel in 0..channels {
                    samples[channel] = next_sample(&mut states[channel], nibbles[channel][sample]);
                }
                frames.push(to_frame(&samples[..channels]));
            }
        }
    }

    Ok(Wave::Decoded { sample_rate, frames })
}

/// One nibble: the shift-add difference of the step, sign bit 8, the result
/// saturated to 16 bits (as Miles' overflow checks at 0x2111E317 / 0x2111E327).
fn next_sample((predictor, index): &mut (i32, usize), nibble: u8) -> i16 {
    let step = STEPS[*index];
    let mut difference = step >> 3;
    if nibble & 1 != 0 {
        difference += step >> 2;
    }
    if nibble & 2 != 0 {
        difference += step >> 1;
    }
    if nibble & 4 != 0 {
        difference += step;
    }
    if nibble & 8 != 0 {
        difference = -difference;
    }
    *predictor = (*predictor + difference).clamp(i32::from(i16::MIN), i32::from(i16::MAX));
    *index = (*index as i32 + INDEX_CHANGES[usize::from(nibble & 7)]).clamp(0, 88) as usize;
    *predictor as i16
}

fn to_frame(samples: &[i16]) -> Frame {
    match *samples {
        [left, right] => Frame::new(left.into_sample(), right.into_sample()),
        [mono, ..] => Frame::from_mono(mono.into_sample()),
        [] => Frame::ZERO,
    }
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A RIFF WAVE file with the given format chunk body and data, plus a
    /// "fact" chunk when given.
    fn wave(format: &[u8], fact: Option<u32>, data: &[u8]) -> Vec<u8> {
        let mut chunks = Vec::new();
        chunks.extend_from_slice(b"JUNK\x04\x00\x00\x00abcd");
        chunks.extend_from_slice(b"fmt ");
        chunks.extend_from_slice(&(format.len() as u32).to_le_bytes());
        chunks.extend_from_slice(format);
        if let Some(fact) = fact {
            chunks.extend_from_slice(b"fact\x04\x00\x00\x00");
            chunks.extend_from_slice(&fact.to_le_bytes());
        }
        chunks.extend_from_slice(b"data");
        chunks.extend_from_slice(&(data.len() as u32).to_le_bytes());
        chunks.extend_from_slice(data);
        let mut file = b"RIFF".to_vec();
        file.extend_from_slice(&(chunks.len() as u32 + 4).to_le_bytes());
        file.extend_from_slice(b"WAVE");
        file.extend_from_slice(&chunks);
        file
    }

    fn format(tag: u16, channels: u16, rate: u32, block_align: u16, bits: u16) -> Vec<u8> {
        let mut format = Vec::new();
        format.extend_from_slice(&tag.to_le_bytes());
        format.extend_from_slice(&channels.to_le_bytes());
        format.extend_from_slice(&rate.to_le_bytes());
        format.extend_from_slice(&(rate * u32::from(block_align) / 2041).to_le_bytes());
        format.extend_from_slice(&block_align.to_le_bytes());
        format.extend_from_slice(&bits.to_le_bytes());
        format.extend_from_slice(&[2, 0, 0xF9, 0x07]);
        format
    }

    fn samples(wave: Option<Result<Wave, FromFileError>>) -> (u32, Vec<(i32, i32)>) {
        match wave {
            Some(Ok(Wave::Decoded { sample_rate, frames })) => (
                sample_rate,
                frames
                    .iter()
                    .map(|frame| ((frame.left * 32768.0) as i32, (frame.right * 32768.0) as i32))
                    .collect(),
            ),
            Some(Ok(Wave::Silent)) => panic!("silent"),
            Some(Err(error)) => panic!("error {error}"),
            None => panic!("left to symphonia"),
        }
    }

    #[test]
    fn decodes_ima_adpcm_blocks() {
        // Mono block of 12 bytes: header (100, index 0), then nibbles 7 0 8 F 4 4 1 2.
        // Step 7: 7 -> diff 0+1+3+7=11 -> 111, index 8; step 16: 0 -> 2 -> 113, index 7; ...
        let block = [100, 0, 0, 0, 0x07, 0xF8, 0x44, 0x21];
        let file = wave(&format(0x11, 1, 22050, 8, 4), None, &block);
        let (rate, decoded) = samples(decode(&file));
        assert_eq!(rate, 22050);
        let mono: Vec<i32> = decoded.iter().map(|(left, right)| {
            assert_eq!(left, right);
            *left
        }).collect();
        let mut expected = vec![100];
        let mut state = (100, 0);
        for nibble in [7, 0, 8, 15, 4, 4, 1, 2] {
            expected.push(i32::from(next_sample(&mut state, nibble)));
        }
        assert_eq!(mono, expected);
        assert_eq!(&mono[..3], &[100, 111, 113]);

        // Stereo: 4 bytes left, 4 bytes right; the right channel saturates at the top.
        let block = [0, 0, 0, 0, 0xFF, 0x7F, 88, 0, 0x77, 0x77, 0x77, 0x77, 0x00, 0x00, 0x00, 0x00];
        let file = wave(&format(0x11, 2, 44100, 16, 4), Some(9), &block);
        let (_, decoded) = samples(decode(&file));
        assert_eq!(decoded.len(), 9);
        assert_eq!(decoded[0], (0, 32767));
        assert!(decoded[1].0 > 0 && decoded.iter().all(|(_, right)| *right <= 32767));
    }

    #[test]
    fn fact_limits_the_sample_count() {
        let block = [0u8; 1024];
        let file = wave(&format(0x11, 1, 44100, 1024, 4), Some(3000), &[&block[..], &block[..]].concat());
        assert_eq!(samples(decode(&file)).1.len(), 3000);
        let file = wave(&format(0x11, 1, 44100, 1024, 4), None, &[&block[..], &block[..]].concat());
        assert_eq!(samples(decode(&file)).1.len(), 2 * 2041);
    }

    #[test]
    fn formats_miles_cannot_play_are_silent() {
        for tag in [0x0002u16, 0x0003, 0x0006, 0x0007, 0xFFFE, 0x0000] {
            let file = wave(&format(tag, 1, 22050, 512, 4), None, &[0; 512]);
            assert!(matches!(decode(&file), Some(Ok(Wave::Silent))), "tag {tag:#x}");
        }
        // IMA with 3 bits: AIL_file_type gives OTHER_WAV, AIL_decompress_ADPCM refuses it.
        let file = wave(&format(0x11, 1, 22050, 512, 3), None, &[0; 512]);
        assert!(matches!(decode(&file), Some(Ok(Wave::Silent))));
    }

    #[test]
    fn pcm_and_other_files_stay_with_symphonia() {
        assert!(decode(&wave(&format(1, 1, 22050, 2, 16), None, &[0; 64])).is_none());
        assert!(decode(&wave(&format(0x55, 1, 22050, 1, 0), None, &[0; 64])).is_none());
        assert!(decode(b"ID3 not a wave file").is_none());
        assert!(decode(b"RIFF\x04\x00\x00\x00WAVE").is_none());
    }

    #[test]
    fn truncated_and_garbage_files_do_not_panic() {
        let block: Vec<u8> = (0..1024u32).map(|value| (value * 37 + 11) as u8).collect();
        let full = wave(&format(0x11, 2, 44100, 1024, 4), Some(5000), &[&block[..], &block[..]].concat());
        for length in 0..full.len() {
            let _ = decode(&full[..length]);
        }

        let mut seed = 0x1234_5678u32;
        for _ in 0..2000 {
            let mut file = full.clone();
            for _ in 0..8 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let position = (seed >> 8) as usize % file.len();
                file[position] = (seed >> 24) as u8;
            }
            let _ = decode(&file);
        }

        // Header indices above 88, a zero block align, a zero rate and chunk sizes past the end.
        let mut file = wave(&format(0x11, 1, 44100, 1024, 4), None, &[0xFF; 1024]);
        let _ = samples(decode(&file));
        file[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&file).is_none());
        assert!(matches!(
            decode(&wave(&format(0x11, 1, 44100, 0, 4), None, &[0; 16])),
            Some(Err(_))
        ));
        assert!(matches!(
            decode(&wave(&format(0x11, 1, 0, 1024, 4), None, &[0; 16])),
            Some(Err(FromFileError::UnknownSampleRate))
        ));
        assert!(matches!(
            decode(&wave(&format(0x11, 3, 44100, 1024, 4), None, &[0; 16])),
            Some(Err(FromFileError::UnsupportedChannelConfiguration))
        ));
    }

    /// Cut and damaged waves through the whole sound effect loader (symphonia
    /// for PCM): an error, never a panic. The loader runs in a rayon task, where
    /// a panic aborts the client.
    #[test]
    fn damaged_waves_do_not_panic_the_loader() {
        use crate::sound::static_sound::StaticSoundData;

        let pcm = |channels: u16, bits: u16| {
            let align = channels * bits / 8;
            let mut format = Vec::new();
            format.extend_from_slice(&1u16.to_le_bytes());
            format.extend_from_slice(&channels.to_le_bytes());
            format.extend_from_slice(&22050u32.to_le_bytes());
            format.extend_from_slice(&(22050 * u32::from(align)).to_le_bytes());
            format.extend_from_slice(&align.to_le_bytes());
            format.extend_from_slice(&bits.to_le_bytes());
            let data: Vec<u8> = (0..1200u32).map(|value| (value * 7 + 3) as u8).collect();
            wave(&format, None, &data)
        };
        let block: Vec<u8> = (0..512u32).map(|value| (value * 37 + 11) as u8).collect();
        let files = [
            pcm(1, 16),
            pcm(2, 16),
            pcm(1, 8),
            wave(&format(0x11, 1, 44100, 256, 4), Some(900), &block),
            wave(&format(0x02, 1, 22050, 256, 4), Some(900), &block),
        ];

        let mut seed = 0x9E37_79B9u32;
        for file in &files {
            for length in 0..file.len() {
                let _ = StaticSoundData::from_cursor(std::io::Cursor::new(file[..length].to_vec()));
            }
            for _ in 0..1500 {
                let mut damaged = file.clone();
                for _ in 0..6 {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let position = (seed >> 8) as usize % damaged.len();
                    damaged[position] = (seed >> 24) as u8;
                }
                let _ = StaticSoundData::from_cursor(std::io::Cursor::new(damaged));
            }
        }
        assert!(StaticSoundData::from_cursor(std::io::Cursor::new(files[0].clone())).is_ok_and(|data| data.frames.len() == 600));
    }

    /// Miles plays a wave at the rate of its "fmt " chunk, so after
    /// resampling to the backend rate a wave lasts as long as its header says.
    /// 11025, 11000, 11127 and 8000 Hz are the rates of 26 waves of data.grf
    /// that the FFT resampler has no table for (24000 Hz: BGM 193-197);
    /// 22050 and 44100 Hz stay on the FFT path.
    #[test]
    fn every_rate_keeps_its_duration() {
        use crate::sound::static_sound::StaticSoundData;

        for rate in [11025u32, 11000, 11127, 8000, 24000, 22050, 44100] {
            // 1.5 seconds of mono 16 bit PCM.
            let mut format = Vec::new();
            format.extend_from_slice(&1u16.to_le_bytes());
            format.extend_from_slice(&1u16.to_le_bytes());
            format.extend_from_slice(&rate.to_le_bytes());
            format.extend_from_slice(&(rate * 2).to_le_bytes());
            format.extend_from_slice(&2u16.to_le_bytes());
            format.extend_from_slice(&16u16.to_le_bytes());
            let data: Vec<u8> = (0..rate * 3).map(|value| (value * 13) as u8).collect();
            let header_seconds = data.len() as f64 / 2.0 / f64::from(rate);
            let sound = StaticSoundData::from_cursor(std::io::Cursor::new(wave(&format, None, &data))).unwrap();

            for backend in [48000u32, 44100] {
                let played = sound.clone().resampled(backend).frames.len();
                let expected = header_seconds * f64::from(backend);
                // Within one input frame (rounding at the end of the sound).
                let tolerance = f64::from(backend.div_ceil(rate)) + 1.0;
                assert!(
                    (played as f64 - expected).abs() <= tolerance,
                    "{rate} Hz wave at a {backend} Hz backend: {played} frames, the header says {expected}"
                );
            }
        }
    }

    /// The official IMA ADPCM waves against the Windows ACM decoder
    /// (imaadp32.acm): `ADPCM_ORACLE_DIR` holds `<name>.wav` and the ACM output
    /// `<name>.wav.acm.raw` (16 bit, interleaved) of
    /// work\phase2\w3\adpcm-audio\acm_decode.ps1, which pads the last block to
    /// a whole one (ACM converts whole blocks only). Every sample up to the
    /// "fact" count must be equal.
    #[test]
    #[ignore = "needs ADPCM_ORACLE_DIR with the official waves and their ACM output"]
    fn matches_the_windows_acm_decoder() {
        let directory = std::env::var("ADPCM_ORACLE_DIR").expect("ADPCM_ORACLE_DIR");
        let mut compared = 0;
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "wav") {
                continue;
            }
            let file = std::fs::read(&path).unwrap();
            let Some(Ok(Wave::Decoded { frames, .. })) = decode(&file) else {
                continue;
            };
            let reference = std::fs::read(format!("{}.acm.raw", path.display())).unwrap();
            let reference: Vec<i16> = reference.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
            let channels = if file[22] == 2 { 2 } else { 1 };
            let ours: Vec<i16> = frames
                .iter()
                .flat_map(|frame| [frame.left, frame.right].into_iter().take(channels))
                .map(|sample| (sample * 32768.0) as i16)
                .collect();
            assert!(reference.len() >= ours.len(), "{}: ACM gave fewer samples", path.display());
            let differences = ours.iter().zip(&reference).filter(|(a, b)| a != b).count();
            println!(
                "{}: {} frames, {} samples compared with ACM ({} ACM samples), {} differ",
                path.display(),
                frames.len(),
                ours.len(),
                reference.len(),
                differences
            );
            assert_eq!(differences, 0, "{}", path.display());
            compared += 1;
        }
        assert!(compared >= 5, "only {compared} IMA ADPCM waves compared");
    }

    /// Every wave of `ADPCM_ORACLE_DIR` loads through the sound effect path:
    /// IMA ADPCM decoded here, se_frog02.wav (MS ADPCM) silent, and through
    /// symphonia chunithm_std.wav (a "JUNK" chunk before "fmt ") and
    /// worm_tail_damage.wav as the GRF loader gives it (1409 of 1410 bytes).
    #[test]
    #[ignore = "needs ADPCM_ORACLE_DIR with the official waves"]
    fn loads_the_odd_official_waves() {
        use crate::sound::static_sound::StaticSoundData;

        let directory = std::env::var("ADPCM_ORACLE_DIR").expect("ADPCM_ORACLE_DIR");
        let mut loaded = 0;
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|extension| extension != "wav") {
                continue;
            }
            let data = StaticSoundData::from_cursor(std::io::Cursor::new(std::fs::read(&path).unwrap()))
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            println!("{}: {} Hz, {} frames", path.display(), data.sample_rate, data.frames.len());
            let silent = path.file_name().is_some_and(|name| name == "se_frog02.wav");
            assert_eq!(data.frames.is_empty(), silent, "{}", path.display());
            loaded += 1;
        }
        assert!(loaded >= 8, "only {loaded} waves loaded");
    }
}
