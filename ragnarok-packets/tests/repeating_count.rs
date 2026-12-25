//! A corrupt element count in a file must give an error, never a huge allocation: upstream korangar #108 (a
//! `toto.str` effect whose key frame count made the derived reader reserve 48 GiB and abort the process).
//! The derive macro is shared by every format, so one generic struct covers `#[repeating]` everywhere.

use ragnarok_bytes::{ByteConvertable, ByteReader, FromBytes};

#[derive(Debug, ByteConvertable)]
struct Counted {
    #[new_derive]
    count: i32,
    #[repeating(count)]
    values: Vec<[u8; 64]>,
}

#[test]
fn a_huge_count_is_an_error_not_an_allocation_abort() {
    // i32::MAX elements of 64 bytes would be 128 GiB reserved up front.
    let bytes = i32::MAX.to_le_bytes();
    let mut reader = ByteReader::without_metadata(&bytes);
    assert!(Counted::from_bytes(&mut reader).is_err());
}

#[test]
fn a_negative_count_reads_no_elements() {
    let bytes = (-1i32).to_le_bytes();
    let mut reader = ByteReader::without_metadata(&bytes);
    let counted = Counted::from_bytes(&mut reader).expect("a negative count is an empty list");
    assert!(counted.values.is_empty());
}

#[test]
fn a_valid_count_still_reads_every_element() {
    let mut bytes = 3i32.to_le_bytes().to_vec();
    bytes.extend(std::iter::repeat_n(7u8, 64 * 3));
    let mut reader = ByteReader::without_metadata(&bytes);
    let counted = Counted::from_bytes(&mut reader).unwrap();
    assert_eq!(counted.values.len(), 3);
}
