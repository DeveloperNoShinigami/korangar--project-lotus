//! The client's resource name table, `data\resnametable.txt`.
//!
//! The original client (CResMgr::Get 0x500D00) looks every resource name up in this table before it opens the
//! file, so a map name can stand for another map's files: `izlude_a.rsw#izlude.rsw#` makes `izlude_a` load the
//! files of `izlude`. The table applies to every resource type CResMgr hands out (act, rsw, gnd, gat, bmp, spr,
//! wav, rsm, ...); the shipped files only hold rsw, gnd, gat and bmp rows.
//!
//! Parser: CResMgr::LoadResNameTable 0x5019D0. Lookup: CResMgr::GetResName 0x501210.

use std::collections::HashMap;

use ragnarok_bytes::encoding::EUC_KR;

/// Name to name redirects of `resnametable.txt`. Keys and values are the client's resource names without the type
/// prefix (`izlude_a.rsw`, `유저인터페이스\map\1@twbs.bmp`).
#[derive(Debug, Default, Clone)]
pub struct ResourceNameTable {
    entries: HashMap<String, String>,
}

impl ResourceNameTable {
    /// Reads the file exactly as the exe does (0x5019D0): the bytes are split on `#`, CR and LF are not part of a
    /// token, and the tokens pair up as key, value. A line needs its closing `#`; a line without one leaves its
    /// key pending and pairs it with the first token of the next line, as the exe does. A key that is already in
    /// the table keeps its first value (std::map::insert). Rows are not lowercased and there is no comment syntax
    /// (the `//` lines of the shipped files have no `#`, so they never end a token).
    pub fn parse(bytes: &[u8]) -> Self {
        let mut entries = HashMap::new();
        let mut pending: &[u8] = &[];
        let mut token_start = 0;

        for (index, byte) in bytes.iter().enumerate() {
            match byte {
                b'\r' | b'\n' => token_start = index + 1,
                b'#' => {
                    // The exe measures a token with strlen, so a NUL byte ends it early.
                    let token = bytes[token_start..index].split(|byte| *byte == 0).next().unwrap_or_default();
                    token_start = index + 1;

                    if pending.is_empty() {
                        pending = token;
                    } else {
                        entries.entry(decode(pending)).or_insert_with(|| decode(token));
                        pending = &[];
                    }
                }
                _ => {}
            }
        }

        Self { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The row for exactly this key.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// The row that applies to `name` (CResMgr::GetResName 0x501210 after the lowercasing at the top of
    /// CResMgr::Get): the name is lowercased (ASCII only, the exe's table touches nothing else) and looked up
    /// once, rows are not followed further. When there is no row, the exe tries the name again with the three
    /// bytes in front of its last `@` removed (a name with the `@` at byte 4 or later).
    pub fn redirect(&self, name: &str) -> Option<&str> {
        let lowercase = name.to_ascii_lowercase();

        self.entries
            .get(&lowercase)
            .or_else(|| without_three_bytes_before_last_at(&lowercase).and_then(|key| self.entries.get(&key)))
            .map(String::as_str)
    }

    /// The name the client opens for `name`: the redirect, else the lowercased name.
    pub fn resolve(&self, name: &str) -> String {
        self.redirect(name)
            .map_or_else(|| name.to_ascii_lowercase(), str::to_owned)
    }
}

/// The exe edits the CP949 bytes of the name, so the offsets count bytes of that encoding.
fn without_three_bytes_before_last_at(lowercase: &str) -> Option<String> {
    let (encoded, _, _) = EUC_KR.encode(lowercase);
    let at = encoded.iter().rposition(|byte| *byte == b'@').filter(|at| *at >= 4)?;

    let mut edited = encoded.into_owned();
    edited.drain(at - 4..at - 1);

    EUC_KR
        .decode_without_bom_handling_and_without_replacement(&edited)
        .map(|key| key.into_owned())
}

fn decode(token: &[u8]) -> String {
    EUC_KR.decode_without_bom_handling(token).0.into_owned()
}

#[cfg(test)]
mod parsing {
    use super::ResourceNameTable;

    #[test]
    fn rows_pair_up_and_comments_are_skipped() {
        let table = ResourceNameTable::parse(b"// header\r\n\r\nizlude_a.rsw#izlude.rsw#\r\npvp_y_1-5.gnd#morocc.gnd#\r\n");

        assert_eq!(table.len(), 2);
        assert_eq!(table.get("izlude_a.rsw"), Some("izlude.rsw"));
        assert_eq!(table.get("pvp_y_1-5.gnd"), Some("morocc.gnd"));
    }

    #[test]
    fn first_row_of_a_key_wins() {
        let table = ResourceNameTable::parse(b"a.rsw#b.rsw#\r\na.rsw#c.rsw#\r\n");

        assert_eq!(table.get("a.rsw"), Some("b.rsw"));
    }

    #[test]
    fn a_line_without_its_closing_hash_pairs_with_the_next_line() {
        // 0x5019D0 never drops the pending key at a line end.
        let table = ResourceNameTable::parse(b"a#b\r\nc#d#\r\n");

        assert_eq!(table.len(), 1);
        assert_eq!(table.get("a"), Some("c"));
    }

    #[test]
    fn empty_key_is_skipped_and_empty_value_is_kept() {
        let table = ResourceNameTable::parse(b"#a#b#\r\nc##\r\n");

        assert_eq!(table.get("a"), Some("b"));
        assert_eq!(table.get("c"), Some(""));
        assert_eq!(table.len(), 2);
    }

    #[test]
    fn korean_names_are_decoded_from_cp949() {
        // 유저인터페이스\map\a.bmp in CP949
        let key: &[u8] = &[
            0xC0, 0xAF, 0xC0, 0xFA, 0xC0, 0xCE, 0xC5, 0xCD, 0xC6, 0xE4, 0xC0, 0xCC, 0xBD, 0xBA, b'\\', b'm', b'a', b'p', b'\\', b'a', b'.',
            b'b', b'm', b'p',
        ];
        let mut file = key.to_vec();
        file.extend_from_slice(b"#b.bmp#\r\n");

        assert_eq!(ResourceNameTable::parse(&file).get("유저인터페이스\\map\\a.bmp"), Some("b.bmp"));
    }
}

#[cfg(test)]
mod lookup {
    use super::ResourceNameTable;

    #[test]
    fn a_row_redirects_and_the_name_is_lowercased_first() {
        let table = ResourceNameTable::parse(b"izlude_a.rsw#izlude.rsw#\r\n");

        assert_eq!(table.resolve("izlude_a.rsw"), "izlude.rsw");
        assert_eq!(table.resolve("Izlude_A.RSW"), "izlude.rsw");
    }

    #[test]
    fn a_name_without_a_row_is_returned_lowercased() {
        let table = ResourceNameTable::parse(b"izlude_a.rsw#izlude.rsw#\r\n");

        assert_eq!(table.resolve("Prontera.GAT"), "prontera.gat");
    }

    #[test]
    fn rows_are_not_followed_twice() {
        // new_1-1_evt -> new_1-1 -> new_zone01 in the shipped file: the exe stops after the first row.
        let table = ResourceNameTable::parse(b"new_1-1_evt.rsw#new_1-1.rsw#\r\nnew_1-1.rsw#new_zone01.rsw#\r\n");

        assert_eq!(table.resolve("new_1-1_evt.rsw"), "new_1-1.rsw");
    }

    #[test]
    fn three_bytes_before_the_last_at_are_dropped_when_the_name_has_no_row() {
        // "mapa1@x.rsw" -> "m1@x.rsw" (the three bytes in front of the byte before '@')
        let table = ResourceNameTable::parse(b"m1@x.rsw#target.rsw#\r\n");

        assert_eq!(table.resolve("MapA1@x.rsw"), "target.rsw");
        // '@' before byte 4: the exe does not try the shortened name
        assert_eq!(table.resolve("1@x.rsw"), "1@x.rsw");
        // the shortened name has no row either: the name stays as it was
        assert_eq!(table.resolve("mapb1@y.rsw"), "mapb1@y.rsw");
    }

    #[test]
    fn an_exact_row_beats_the_at_rule() {
        let table = ResourceNameTable::parse(b"mapa1@x.rsw#exact.rsw#\r\nm1@x.rsw#shortened.rsw#\r\n");

        assert_eq!(table.resolve("mapa1@x.rsw"), "exact.rsw");
    }
}
