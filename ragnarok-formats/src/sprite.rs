use ragnarok_bytes::{
    ByteConvertable, ByteReader, ByteWriter, ConversionError, ConversionResult, ConversionResultExt, FromBytes, FromBytesExt, ToBytes,
};

use crate::signature::Signature;
use crate::version::{MinorFirst, Version, VersionMetadata};

#[derive(Clone, Debug)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct PaletteImageData {
    pub width: u16,
    pub height: u16,
    pub data: EncodedData,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct EncodedData(pub Vec<u8>);

impl FromBytes for PaletteImageData {
    fn from_bytes(byte_reader: &mut ByteReader) -> ConversionResult<Self>
    where
        Self: Sized,
    {
        let width = u16::from_bytes(byte_reader).trace::<Self>()?;
        let height = u16::from_bytes(byte_reader).trace::<Self>()?;

        let data = match width as usize * height as usize {
            0 => Vec::new(),
            image_size
                if byte_reader
                    .get_metadata::<Self, dyn VersionMetadata>()?
                    .get_version()
                    .ok_or(ConversionError::from_message("version not set"))?
                    .below(2, 1) =>
            {
                Vec::from_n_bytes(byte_reader, image_size).trace::<Self>()?
            }
            image_size => {
                // The stored length is the exact byte size of the RLE stream. Like the original client we read
                // exactly that many bytes, leave pixels the stream does not reach transparent (index 0, as in
                // Crusader_male frame 110, whose stream is a single "00 5d" run for a 59x71 image) and ignore
                // trailing bytes once the image is full. Only a run that overflows the image is corrupt.
                let encoded = u16::from_bytes(byte_reader).trace::<Self>()? as usize;
                let stream = byte_reader.slice::<Self>(encoded)?;
                let mut data = vec![0; image_size];
                let mut next = 0;
                let mut stream = stream.iter();

                while next < image_size {
                    let Some(&byte) = stream.next() else { break };

                    if byte == 0 {
                        let length = *stream
                            .next()
                            .ok_or(ConversionError::from_message("truncated palette image run"))?;
                        let length = usize::max(length as usize, 1);

                        if next + length > image_size {
                            return Err(ConversionError::from_message("too much data encoded in palette image"));
                        }

                        next += length;
                    } else {
                        data[next] = byte;
                        next += 1;
                    }
                }
                data
            }
        };

        Ok(Self {
            width,
            height,
            data: EncodedData(data),
        })
    }
}

impl ToBytes for PaletteImageData {
    fn to_bytes(&self, _byte_writer: &mut ByteWriter) -> ConversionResult<usize> {
        panic!("PalletteImageData can not be serialized currently because it depends on a version requirement");
    }
}

#[derive(Clone, Debug, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct RgbaImageData {
    pub width: u16,
    pub height: u16,
    #[repeating_expr(width as usize * height as usize * 4)]
    pub data: Vec<u8>,
}

#[derive(Copy, Clone, Debug, Default, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct PaletteColor {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub reserved: u8,
}

#[derive(Clone, Debug, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct Palette {
    pub colors: [PaletteColor; 256],
}

#[derive(Clone, Debug, ByteConvertable)]
#[cfg_attr(feature = "interface", derive(rust_state::RustState, korangar_interface::element::StateElement))]
pub struct SpriteData {
    #[new_default]
    pub signature: Signature<b"SP">,
    #[version]
    pub version: Version<MinorFirst>,
    #[new_derive]
    pub palette_image_count: u16,
    #[version_equals_or_above(1, 2)]
    #[new_derive]
    pub rgba_image_count: Option<u16>,
    #[repeating(palette_image_count)]
    pub palette_image_data: Vec<PaletteImageData>,
    #[repeating_option(rgba_image_count)]
    pub rgba_image_data: Vec<RgbaImageData>,
    #[version_equals_or_above(1, 1)]
    pub palette: Option<Palette>,
}

#[cfg(test)]
mod tests {
    use ragnarok_bytes::{ByteReader, FromBytes};

    use super::SpriteData;
    use crate::version::GenericFormatMetadata;

    /// Builds an SPR 2.1 with one palette image per `(width, height, rle)` entry and a zeroed palette.
    fn sprite(images: &[(u16, u16, &[u8])]) -> Vec<u8> {
        let mut bytes = vec![b'S', b'P', 1, 2];
        bytes.extend((images.len() as u16).to_le_bytes());
        bytes.extend(0u16.to_le_bytes());
        for (width, height, rle) in images {
            bytes.extend(width.to_le_bytes());
            bytes.extend(height.to_le_bytes());
            bytes.extend((rle.len() as u16).to_le_bytes());
            bytes.extend(*rle);
        }
        bytes.extend([0u8; 256 * 4]);
        bytes
    }

    fn load(bytes: &[u8]) -> Result<SpriteData, String> {
        let mut byte_reader = ByteReader::with_default_metadata::<GenericFormatMetadata>(bytes);
        SpriteData::from_bytes(&mut byte_reader).map_err(|error| format!("{error:?}"))
    }

    #[test]
    fn rle_stream_shorter_than_image_leaves_rest_transparent() {
        // Crusader_male frame 110: a 59x71 image whose stream is the single run "00 5d".
        let sprite = load(&sprite(&[(2, 2, &[0, 3])])).unwrap();
        assert_eq!(sprite.palette_image_data[0].data.0, vec![0; 4]);
    }

    #[test]
    fn trailing_stream_bytes_are_skipped_and_next_image_stays_aligned() {
        let sprite = load(&sprite(&[(2, 2, &[7, 0, 2, 8, 9]), (1, 1, &[5])])).unwrap();
        assert_eq!(sprite.palette_image_data[0].data.0, vec![7, 0, 0, 8]);
        assert_eq!(sprite.palette_image_data[1].data.0, vec![5]);
    }

    #[test]
    fn run_overflowing_the_image_is_rejected() {
        assert!(load(&sprite(&[(2, 2, &[0, 5])])).is_err());
    }

    #[test]
    fn run_without_length_byte_is_an_error_not_a_panic() {
        assert!(load(&sprite(&[(2, 2, &[0])])).is_err());
    }
}