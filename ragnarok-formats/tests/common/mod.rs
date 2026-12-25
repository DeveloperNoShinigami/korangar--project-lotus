//! Reads the official client GRFs for the integration tests that need the real data.
//!
//! The GRFs are looked up in `$KORANGAR_GRF_DIR`, else in `../korangar` (the client working directory).

#![allow(dead_code)]

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use flate2::read::ZlibDecoder;
use ragnarok_bytes::{ByteReader, FromBytes};
use ragnarok_formats::archive::{FileTableRow, Header};

const GRF_HEADER_SIZE: u64 = 46;
const ENCRYPTED_FLAGS: u8 = 0b110;

pub fn grf_dir() -> PathBuf {
    std::env::var_os("KORANGAR_GRF_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../korangar"))
}

fn inflate(compressed: &[u8], uncompressed_size: usize) -> Vec<u8> {
    let mut data = Vec::with_capacity(uncompressed_size);
    ZlibDecoder::new(compressed).read_to_end(&mut data).expect("can't inflate");
    data
}

/// One GRF 0x200 archive with its file table in memory.
pub struct Grf {
    file: File,
    rows: Vec<FileTableRow>,
    /// Lower case name with backslashes to the row index.
    index: HashMap<String, usize>,
}

impl Grf {
    pub fn open(archive: &str) -> Self {
        let path = grf_dir().join(archive);
        let mut file = File::open(&path).unwrap_or_else(|error| panic!("can't open {}: {error}", path.display()));

        let mut header_bytes = vec![0u8; GRF_HEADER_SIZE as usize];
        file.read_exact(&mut header_bytes).unwrap();
        let header = Header::from_bytes(&mut ByteReader::without_metadata(&header_bytes)).unwrap();
        assert_eq!(header.version, 0x200, "only GRF 0x200 is supported");

        file.seek(SeekFrom::Start(GRF_HEADER_SIZE + header.file_table_offset as u64)).unwrap();
        let mut sizes = [0u8; 8];
        file.read_exact(&mut sizes).unwrap();
        let compressed_size = u32::from_le_bytes(sizes[0..4].try_into().unwrap()) as usize;
        let uncompressed_size = u32::from_le_bytes(sizes[4..8].try_into().unwrap()) as usize;
        let mut compressed = vec![0u8; compressed_size];
        file.read_exact(&mut compressed).unwrap();
        let table = inflate(&compressed, uncompressed_size);

        let mut table_reader = ByteReader::without_metadata(&table);
        let mut rows = Vec::new();
        let mut index = HashMap::new();
        for _ in 0..header.get_file_count() {
            let row = FileTableRow::from_bytes(&mut table_reader).unwrap();
            index.insert(row.file_name.to_lowercase(), rows.len());
            rows.push(row);
        }

        Self { file, rows, index }
    }

    pub fn file_names(&self) -> impl Iterator<Item = &str> {
        self.rows.iter().map(|row| row.file_name.as_str())
    }

    pub fn contains(&self, name: &str) -> bool {
        self.index.contains_key(&name.to_lowercase())
    }

    /// Reads one entry by its (case insensitive) name with backslashes.
    pub fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        let row = &self.rows[*self.index.get(&name.to_lowercase())?];
        assert_eq!(row.flags & ENCRYPTED_FLAGS, 0, "{} is encrypted", row.file_name);

        self.file.seek(SeekFrom::Start(GRF_HEADER_SIZE + row.offset as u64)).unwrap();
        let mut entry = vec![0u8; row.compressed_size_aligned as usize];
        self.file.read_exact(&mut entry).unwrap();
        entry.truncate(row.compressed_size as usize);

        Some(inflate(&entry, row.uncompressed_size as usize))
    }
}
