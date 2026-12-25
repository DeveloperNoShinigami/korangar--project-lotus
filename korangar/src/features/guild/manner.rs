//! The bad-word filter of the guild notice (object 0x1118C00: loader 0x66EE00, check 0x66EBE0 / 0x66EC00) over
//! `data\manner.txt`, on CP949 bytes like the exe.

use std::sync::OnceLock;

use korangar_loaders::FileLoader;

use crate::loaders::GameFileLoader;

static WORDS: OnceLock<Vec<Vec<u8>>> = OnceLock::new();

/// The words of `data\manner.txt`, loaded on first use.
pub(crate) fn words(loader: &GameFileLoader) -> &'static [Vec<u8>] {
    WORDS.get_or_init(|| loader.get("data\\manner.txt").map(|bytes| load_words(&bytes)).unwrap_or_default())
}

/// 0x66EE00: one word per line, leading spaces / tabs trimmed, empty lines skipped, each word normalised.
pub(crate) fn load_words(bytes: &[u8]) -> Vec<Vec<u8>> {
    bytes
        .split(|byte| *byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .map(|line| {
            let start = line.iter().position(|byte| *byte != b' ' && *byte != b'\t').unwrap_or(line.len());
            &line[start..]
        })
        .filter(|word| !word.is_empty())
        .map(normalise)
        .collect()
}

/// CharNextExA(949): a lead byte 0x81..=0xFE takes two bytes.
fn char_len(bytes: &[u8], at: usize) -> usize {
    match bytes[at] {
        0x81..=0xFE if at + 1 < bytes.len() => 2,
        _ => 1,
    }
}

/// 0x66EF00: single-byte A..Z to lower case, stepping by character.
fn normalise(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let mut at = 0;
    while at < out.len() {
        let len = char_len(&out, at);
        if len == 1 {
            out[at] = out[at].to_ascii_lowercase();
        }
        at += len;
    }
    out
}

/// 0x66EC00: at every character, an `<iteml>` .. `</iteml>` link is skipped by (distance + 8) characters, then every
/// word is compared (strncmp) with the text there.
pub(crate) fn has_bad_word(text: &[u8], words: &[Vec<u8>]) -> bool {
    let text = normalise(text);
    let mut at = 0;
    while at < text.len() {
        if text[at..].starts_with(b"<iteml>")
            && let Some(end) = text[at..].windows(8).position(|window| window == b"</iteml>")
        {
            for _ in 0..end + 8 {
                if at >= text.len() {
                    break;
                }
                at += char_len(&text, at);
            }
        }
        if words.iter().any(|word| text[at.min(text.len())..].starts_with(word)) {
            return true;
        }
        if at >= text.len() {
            break;
        }
        at += char_len(&text, at);
    }
    false
}

/// 0x66DED0 (called after 0x66EBE0 matched), ported 1:1. The scan runs over a lower-cased CP949 copy of `text`
/// (0x1118D18, 0x66EF00):
/// - an `<iteml>` at the scan position with a `</iteml>` after it moves the scan (end - start + 8, the size of
///   "</ITEML>" [0xE8EFB4]) characters on (CharNextExA, 0x66E00D-0x66E035), then the words are compared there at once;
/// - the first word of the list that strncmp-matches there (0x66E072) lower-cases the whole output in place (0x66E15F
///   0x66EF00), and its first occurrence in the whole output (wide string find from 0, 0x66E3F7) becomes one '*'
///   (0xD29EF4) per character of the word (0x66E6F8-0x66E796); the scan resumes after the word's characters
///   (0x66E88A -> 0x66EAC3 -> 0x66E514), or one character on when the output does not hold the word (0x66E50B);
/// - no match moves the scan one character on (0x66E08C).
pub(crate) fn censor(text: &str, words: &[Vec<u8>]) -> String {
    let scan = normalise(&encoding_rs::EUC_KR.encode(text).0);
    let next = |at: usize| if at < scan.len() { at + char_len(&scan, at) } else { at };
    let mut output = text.to_owned();
    let mut at = 0;
    while at < scan.len() {
        if scan[at..].starts_with(b"<iteml>")
            && let Some(end) = scan[at..].windows(8).position(|window| window == b"</iteml>")
        {
            for _ in 0..end + 8 {
                at = next(at);
            }
        }
        // 0x66EE00 skips empty lines, so no word is empty (an empty one would never move the scan).
        let step = match words.iter().find(|word| !word.is_empty() && scan[at..].starts_with(word)) {
            None => 1,
            Some(word) => {
                output.make_ascii_lowercase();
                let word_text = encoding_rs::EUC_KR.decode(word).0;
                match output.find(word_text.as_ref()) {
                    None => 1,
                    Some(index) => {
                        let mut characters = 0;
                        let mut byte = 0;
                        while byte < word.len() {
                            byte += char_len(word, byte);
                            characters += 1;
                        }
                        output.replace_range(index..index + word_text.len(), &"*".repeat(characters));
                        characters
                    }
                }
            }
        };
        for _ in 0..step {
            at = next(at);
        }
    }
    output
}

/// 0x66DED0 (the chat replace after a 0x66EBE0 hit, e.g. clan chat 0x7F4DD9 / 0x793CC0), in place on CP949 bytes: the
/// scan runs over a lower-cased copy; at a scan position on `<iteml>` with a `</iteml>` later it jumps (close - open + 8)
/// characters (a byte count used as a character count, like the exe); the first word in file order that starts at the
/// scan position lower-cases the whole text (A..Z), then its first occurrence from the start of the text (on character
/// boundaries) becomes one '*' per CP949 character and the scan skips the word.
pub(crate) fn replace_bad_words(text: &mut Vec<u8>, words: &[Vec<u8>]) {
    let scan = normalise(text);
    let next = |at: usize| if at < scan.len() { at + char_len(&scan, at) } else { at };
    let mut at = 0;
    while at < scan.len() {
        if scan[at..].starts_with(b"<iteml>")
            && let Some(close) = scan[at..].windows(8).position(|window| window == b"</iteml>")
        {
            for _ in 0..close + 8 {
                at = next(at);
            }
        }
        let Some(word) = words.iter().find(|word| !word.is_empty() && scan[at.min(scan.len())..].starts_with(word)) else {
            at = next(at);
            continue;
        };
        let mut characters = 0;
        let mut index = 0;
        while index < word.len() {
            index += char_len(word, index);
            characters += 1;
        }
        *text = normalise(text);
        let mut position = None;
        let mut index = 0;
        while index < text.len() {
            if text[index..].starts_with(word) {
                position = Some(index);
                break;
            }
            index += char_len(text, index);
        }
        match position {
            Some(position) => {
                text.splice(position..position + word.len(), std::iter::repeat_n(b'*', characters));
                for _ in 0..characters {
                    at = next(at);
                }
            }
            None => at = next(at),
        }
    }
}

/// [`replace_bad_words`] on a chat line (UTF-8 in, UTF-8 out through CP949).
pub(crate) fn filter_chat(text: &str, words: &[Vec<u8>]) -> String {
    let mut bytes = encoding_rs::EUC_KR.encode(text).0.into_owned();
    if !has_bad_word(&bytes, words) {
        return text.to_owned();
    }
    replace_bad_words(&mut bytes, words);
    encoding_rs::EUC_KR.decode(&bytes).0.into_owned()
}

/// The check of a notice edit (0x5F95A0): subject first, then body, as CP949.
pub(crate) fn notice_has_bad_word(subject: &str, body: &str, words: &[Vec<u8>]) -> bool {
    [subject, body]
        .iter()
        .any(|text| has_bad_word(&encoding_rs::EUC_KR.encode(text).0, words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_like_the_exe() {
        let words = load_words(b"  Bad\r\n\r\n\tworse\n\xbe\xc6\n");
        assert_eq!(words, vec![b"bad".to_vec(), b"worse".to_vec(), b"\xbe\xc6".to_vec()]);
        assert!(has_bad_word(b"so BAD", &words));
        assert!(has_bad_word(b"xworsex", &words));
        assert!(!has_bad_word(b"good", &words));
        // Korean word on a character boundary only.
        assert!(has_bad_word(b"\xb0\xa1\xbe\xc6", &words));
        assert!(!has_bad_word(b"\xb0\xbe\xc6\xa1", &words));
        // Item links are skipped.
        assert!(!has_bad_word(b"<ITEML>bad</ITEML>", &words));
        assert!(has_bad_word(b"<ITEML>x</ITEML>bad", &words));
        assert!(notice_has_bad_word("hello", "a bad body", &words));
        assert!(!notice_has_bad_word("hello", "body", &words));
        // 0x66DED0: one '*' per character; a match lower-cases the whole line (0x66E15F).
        assert_eq!(censor("so BAD, worse", &words), "so ***, *****");
        assert_eq!(censor("Hello BAD", &words), "hello ***");
        // The scan skips the link, matches the later "bad", and the first "bad" of the whole line is starred.
        assert_eq!(censor("<ITEML>bad</ITEML> bad", &words), "<iteml>***</iteml> bad");
        // No match: the line is kept as it is.
        assert_eq!(censor("Good", &words), "Good");
        // One '*' per CP949 character (가아 -> 가*).
        assert_eq!(censor("\u{AC00}\u{C544}", &words), "\u{AC00}*");
    }

    #[test]
    fn replaces_like_the_exe() {
        let words = load_words(b"bad\n\xbe\xc6\n");
        // One '*' per character; the whole line is lower-cased once a word matched.
        assert_eq!(filter_chat("Name : so BAD here", &words), "name : so *** here");
        let mut korean = b"x\xbe\xc6y".to_vec();
        replace_bad_words(&mut korean, &words);
        assert_eq!(korean, b"x*y");
        // No hit: unchanged casing.
        assert_eq!(filter_chat("Name : Good", &words), "Name : Good");
        // A word inside a skipped link is not looked for, but the replace finds its first occurrence from the start.
        assert_eq!(filter_chat("<ITEML>bad</ITEML> bad", &words), "<iteml>***</iteml> bad");
    }
}
