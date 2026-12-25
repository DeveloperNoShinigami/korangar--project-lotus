//! `msgstringtable` lookup for ZC_MSG 0x0291 and friends.
//!
//! Source order: a loose `data\msgstringtable.txt` (one `text#` entry per id, CP949; the English overlay the
//! original client also reads from its `data` folder, e.g. placed in `korangar\archive\data\`), otherwise
//! `data\msgstringtable.csv` from data.grf (base64 key, base64 UTF-8 Korean text per row, row index = id).

use std::sync::OnceLock;

use korangar_loaders::FileLoader;

use crate::loaders::GameFileLoader;

static TABLE: OnceLock<(Vec<String>, &'static str)> = OnceLock::new();

/// Loads the table on first use; later calls ignore `loader`.
pub(crate) fn table(loader: &GameFileLoader) -> &'static (Vec<String>, &'static str) {
    TABLE.get_or_init(|| {
        if let Ok(bytes) = loader.get("data\\msgstringtable.txt") {
            let (text, ..) = encoding_rs::EUC_KR.decode(&bytes);
            let lines = parse_txt(&text);
            if !lines.is_empty() {
                return (lines, "msgstringtable.txt");
            }
        }
        if let Ok(bytes) = loader.get("data\\msgstringtable.csv") {
            return (parse_csv(&String::from_utf8_lossy(&bytes)), "msgstringtable.csv");
        }
        (Vec::new(), "missing")
    })
}

/// Text of a message id, `None` when the table has no such row.
pub(crate) fn message(loader: &GameFileLoader, id: u32) -> Option<String> {
    table(loader).0.get(id as usize).cloned()
}

fn parse_txt(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text.split("#\r\n").flat_map(|chunk| chunk.split("#\n")).map(str::to_owned).collect();
    // The text after the last terminator is not an entry.
    if lines.last().is_some_and(|last| !last.ends_with('#')) {
        lines.pop();
    }
    lines
}

fn parse_csv(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| {
            let value = line.split(',').nth(1).unwrap_or("");
            String::from_utf8_lossy(&base64_decode(value.trim())).into_owned()
        })
        .collect()
}

/// Standard base64 (padding optional). The `base64` crate is only a dependency of the dev build.
fn base64_decode(input: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let (mut buffer, mut bits) = (0u32, 0);
    for six in input.bytes().filter_map(value) {
        buffer = (buffer << 6) | six as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

/// Fills `%d` / `%s` (first occurrence) like the original client's sprintf of a table line.
pub(crate) fn format_value(template: &str, value: impl std::fmt::Display) -> String {
    for pattern in ["%d", "%s", "%u"] {
        if let Some(index) = template.find(pattern) {
            return format!("{}{}{}", &template[..index], value, &template[index + 2..]);
        }
    }
    template.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_formats() {
        assert_eq!(parse_txt("Do you agree?#\r\nSecond#\r\n"), vec!["Do you agree?", "Second"]);
        assert_eq!(base64_decode("TVNJX0JBTk5FRA=="), b"MSI_BANNED");
        assert_eq!(parse_csv("TVNJ,SGk=\nTVNJ,QQ==\n"), vec!["Hi", "A"]);
        assert_eq!(format_value("%d seconds left until you can use", 7), "7 seconds left until you can use");
    }
}
