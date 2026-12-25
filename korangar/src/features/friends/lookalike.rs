//! The lookalike name predicate of kro_c1.exe 0x850440 (thiscall, `ret 8`, no `this`): `a` is the name typed or received,
//! `b` a name of the friend list (0x867740) or the guild list (0x867660). The exe returns 0 for "similar".
//!
//! The comparison is byte by byte and case sensitive; the only equivalence besides equal bytes is `I` (0x49) and `l`
//! (0x6C) (0x850517 / 0x850575 / 0x8505CA / 0x85061D). Names are the CP949 bytes of the exe (`encoding_rs::EUC_KR`).

/// `true` when the exe's 0x850440 returns 0 (similar). Two equal names are similar too.
pub(crate) fn lookalike(a: &str, b: &str) -> bool {
    let (a, b) = (encode(a), encode(b));
    similar(&a, &b)
}

fn encode(name: &str) -> Vec<u8> {
    encoding_rs::EUC_KR.encode(name).0.into_owned()
}

fn same(x: u8, y: u8) -> bool {
    x == y || (matches!(x, b'I' | b'l') && matches!(y, b'I' | b'l'))
}

fn similar(a: &[u8], b: &[u8]) -> bool {
    let (len_a, len_b) = (a.len() as isize, b.len() as isize);
    // 0x850469: an empty list name is never similar.
    if len_b == 0 {
        return false;
    }
    let minimum = len_a.min(len_b);
    let count = |shift: usize| (0..minimum as usize).filter(|index| same(a[index + shift], b[*index])).count() as isize;
    // 0x8504F7: the query has 2 to 4 extra leading characters.
    if (len_b + 2..=len_b + 4).contains(&len_a) && count(2) == minimum {
        return true;
    }
    // 0x85054C: 1 to 4.
    if (len_b + 1..=len_b + 4).contains(&len_a) && count(1) == minimum {
        return true;
    }
    // 0x8505AF
    if (len_a - len_b).abs() > 2 {
        return false;
    }
    // 0x8505FB: all but two characters equal at the same positions (signed compare).
    if count(0) >= minimum - 2 {
        return true;
    }
    // 0x85060E-0x850664: one skipped character of `b`: the first position where fewer characters matched than were
    // visited keeps the index of `b` for one step.
    let (mut matches, mut index_b, mut skipped) = (0isize, 0usize, false);
    for index_a in 0..minimum as usize {
        if same(a[index_a], b[index_b.min(b.len() - 1)]) {
            matches += 1;
        }
        if matches != index_a as isize + 1 && !skipped {
            skipped = true;
            index_b = index_b.wrapping_sub(1);
        }
        index_b = index_b.wrapping_add(1);
    }
    matches == minimum - 1
}

#[cfg(test)]
mod tests {
    use super::similar;

    #[test]
    fn exe_rules() {
        // Equal names, I / l and one or two differing characters are similar.
        assert!(similar(b"Okbot", b"Okbot"));
        assert!(similar(b"BIue", b"Blue"));
        assert!(similar(b"Okbxt", b"Okbot"));
        assert!(!similar(b"Zzzzzz", b"Okbot"));
        // A one or two character prefix on the query.
        assert!(similar(b"xxOkbot", b"Okbot"));
        assert!(similar(b"xOkbot", b"Okbot"));
        // Case sensitive, no 1 / i / O / 0 table.
        assert!(!similar(b"abcdefgh", b"ABCDEFGH"));
        // An empty list name never matches; two characters or fewer within a difference of 2 always do.
        assert!(!similar(b"abc", b""));
        assert!(similar(b"ab", b"xy"));
        // The list name longer than the query by 3 is out.
        assert!(!similar(b"Okb", b"Okbotx"));
    }
}
